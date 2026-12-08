//! Pure-`ring` ECDSA P-256 key generation and PKCS#10 DER CSR builder.

use anyhow::Result;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};

/// Generated ECDSA P-256 key pair and PKCS#10 CSR in both DER and PEM forms.
pub struct GeneratedCsr {
    pub csr_der: Vec<u8>,
    pub csr_pem: String,
    pub key_pem: String,
}

/// Generate a fresh ECDSA P-256 PKCS#8 private key and PKCS#10 CSR covering `domains`.
pub fn generate_p256_csr(domains: &[String]) -> Result<GeneratedCsr> {
    anyhow::ensure!(!domains.is_empty(), "at least one domain is required for CSR");
    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng)
        .map_err(|_| anyhow::anyhow!("failed to generate P-256 key"))?;
    let key_pair =
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng)
            .map_err(|_| anyhow::anyhow!("failed to parse generated P-256 key"))?;

    let cri = build_certification_request_info(&domains[0], domains, key_pair.public_key().as_ref());
    let sig = key_pair
        .sign(&rng, &cri)
        .map_err(|_| anyhow::anyhow!("failed to sign CSR"))?;

    // ecdsa-with-SHA256 OID: 1.2.840.10045.4.3.2
    let sig_alg = der_seq(&[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02]);
    let sig_bits = der_bit_string(sig.as_ref());
    let mut csr_inner = Vec::with_capacity(cri.len() + sig_alg.len() + sig_bits.len());
    csr_inner.extend_from_slice(&cri);
    csr_inner.extend_from_slice(&sig_alg);
    csr_inner.extend_from_slice(&sig_bits);
    let csr_der = der_seq(&csr_inner);

    let csr_pem = wrap_pem("CERTIFICATE REQUEST", &csr_der);
    let key_pem = wrap_pem("PRIVATE KEY", pkcs8.as_ref());
    Ok(GeneratedCsr {
        csr_der,
        csr_pem,
        key_pem,
    })
}

pub fn wrap_pem(label: &str, der: &[u8]) -> String {
    let encoded = B64.encode(der);
    let mut out = format!("-----BEGIN {label}-----\n");
    for chunk in encoded.as_bytes().chunks(64) {
        if let Ok(line) = std::str::from_utf8(chunk) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.push_str(&format!("-----END {label}-----\n"));
    out
}

fn build_certification_request_info(cn: &str, domains: &[String], pub_key: &[u8]) -> Vec<u8> {
    // version INTEGER 0
    let version = [0x02, 0x01, 0x00];
    // Subject: SEQUENCE { SET { SEQUENCE { OID 2.5.4.3 (CN), UTF8String(cn) } } }
    let cn_oid = [0x06, 0x03, 0x55, 0x04, 0x03];
    let mut cn_tv = Vec::from(cn_oid);
    cn_tv.extend_from_slice(&der_tlv(0x0c, cn.as_bytes()));
    let subject = der_seq(&der_tlv(0x31, &der_seq(&cn_tv)));

    // SubjectPublicKeyInfo: id-ecPublicKey (1.2.840.10045.2.1) + prime256v1 (1.2.840.10045.3.1.7)
    let ec_alg = der_seq(&[
        0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, // id-ecPublicKey
        0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, // prime256v1
    ]);
    let mut spki_inner = ec_alg;
    spki_inner.extend_from_slice(&der_bit_string(pub_key));
    let spki = der_seq(&spki_inner);

    // SAN extension (2.5.29.17) inside extensionRequest attribute (1.2.840.113549.1.9.14)
    let mut san_names = Vec::new();
    for d in domains {
        san_names.extend_from_slice(&der_tlv(0x82, d.as_bytes())); // [2] dNSName
    }
    let san_seq = der_seq(&san_names);
    let mut san_ext_inner = vec![0x06, 0x03, 0x55, 0x1d, 0x11]; // OID 2.5.29.17
    san_ext_inner.extend_from_slice(&der_tlv(0x04, &san_seq)); // OCTET STRING
    let extensions = der_seq(&der_seq(&san_ext_inner));
    let mut ext_req_inner = vec![
        0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x0e, // 1.2.840.113549.1.9.14
    ];
    ext_req_inner.extend_from_slice(&der_tlv(0x31, &extensions));
    let attrs = der_tlv(0xa0, &der_seq(&ext_req_inner));

    let mut body = Vec::new();
    body.extend_from_slice(&version);
    body.extend_from_slice(&subject);
    body.extend_from_slice(&spki);
    body.extend_from_slice(&attrs);
    der_seq(&body)
}

fn der_seq(content: &[u8]) -> Vec<u8> {
    der_tlv(0x30, content)
}

fn der_bit_string(content: &[u8]) -> Vec<u8> {
    let mut inner = Vec::with_capacity(1 + content.len());
    inner.push(0x00); // 0 unused bits
    inner.extend_from_slice(content);
    der_tlv(0x03, &inner)
}

fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + content.len());
    out.push(tag);
    let len = content.len();
    if len < 0x80 {
        out.push(len as u8);
    } else if len <= 0xff {
        out.push(0x81);
        out.push(len as u8);
    } else {
        out.push(0x82);
        out.push((len >> 8) as u8);
        out.push((len & 0xff) as u8);
    }
    out.extend_from_slice(content);
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use x509_parser::prelude::*;

    #[test]
    fn generated_csr_should_parse_and_verify_signature_with_san() {
        let domains = vec!["app.example.com".to_string(), "*.example.com".to_string()];
        let generated = generate_p256_csr(&domains).unwrap();
        assert!(generated.key_pem.contains("BEGIN PRIVATE KEY"));
        assert!(generated.csr_pem.contains("BEGIN CERTIFICATE REQUEST"));

        let (_, req) = X509CertificationRequest::from_der(&generated.csr_der).unwrap();
        req.verify_signature().unwrap();
        let exts = req.requested_extensions().unwrap().collect::<Vec<_>>();
        assert!(!exts.is_empty());
    }
}
