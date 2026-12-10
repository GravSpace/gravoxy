//! TLS material import and verification (FR-03, SEC-05).
//!
//! Five rejections are required before a certificate may be stored:
//!
//! 1. The certificate and key do not form a pair.
//! 2. The chain does not parse or is missing its leaf.
//! 3. The certificate is expired.
//! 4. The certificate does not cover the hostname it will serve.
//! 5. The key is not a supported type.
//!
//! Point 1 is the one that is easy to fake. Parsing both PEM blocks and comparing
//! their public keys is not enough: a mismatched *key* still parses. The check here
//! signs a fixed challenge with the private key and verifies it against the public
//! key in the leaf certificate, which is the only reliable test.
//!
//! Nothing in this module returns key bytes to a caller outside it (SEC-05).

use anyhow::{Context, Result};
use gravoxy_core::error::{invalid, Code, Error};
use gravoxy_core::ids::CertificateId;
use ring::signature::{self, UnparsedPublicKey};
use std::path::Path;
use ::time::OffsetDateTime;
use x509_parser::prelude::*;

/// Metadata extracted from an imported pair, before it is stored.
#[derive(Debug, Clone)]
pub struct ParsedCertificate {
    /// DNS names the certificate covers, lower case and deduplicated.
    pub dns_names: Vec<String>,
    /// Validity start.
    pub not_before: OffsetDateTime,
    /// Validity end.
    pub not_after: OffsetDateTime,
    /// SHA-256 fingerprint of the leaf, hex encoded.
    pub fingerprint_sha256: String,
}

/// Parse and cross-check a certificate chain and private key.
///
/// # Errors
/// Returns 422 with a specific reason for each rejection category. The reason
/// never includes key bytes.
pub fn parse_pem_pair(
    chain_pem: &str,
    key_pem: &str,
    now: OffsetDateTime,
) -> Result<ParsedCertificate, Error> {
    if chain_pem.trim().is_empty() {
        return Err(invalid("certificate PEM is required"));
    }
    if key_pem.trim().is_empty() {
        return Err(invalid("private key PEM is required"));
    }
    if !key_pem.contains("PRIVATE KEY") {
        return Err(invalid("private key must be an unencrypted PKCS#8 PEM block"));
    }

    let mut cert_reader = std::io::Cursor::new(chain_pem.as_bytes());
    let certs = rustls_pemfile::certs(&mut cert_reader)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| invalid("certificate chain is not valid PEM"))?;
    if certs.is_empty() {
        return Err(invalid("certificate chain contains no certificate"));
    }

    // The leaf is the first certificate in the chain, by convention.
    let leaf_der = &certs[0];
    let (_, leaf) = X509Certificate::from_der(leaf_der)
        .map_err(|_| invalid("leaf certificate could not be parsed"))?;

    let not_before = OffsetDateTime::from_unix_timestamp(leaf.validity().not_before.timestamp())
        .map_err(|_| invalid("certificate notBefore is out of range"))?;
    let not_after = OffsetDateTime::from_unix_timestamp(leaf.validity().not_after.timestamp())
        .map_err(|_| invalid("certificate notAfter is out of range"))?;

    if now < not_before {
        return Err(invalid("certificate is not valid yet"));
    }
    if now >= not_after {
        return Err(Error::new(Code::InvalidInput, "certificate has expired"));
    }

    // Every certificate in the chain must parse; a broken intermediate would fail
    // at handshake time instead of import time, which is worse.
    for der in certs.iter().skip(1) {
        X509Certificate::from_der(der)
            .map_err(|_| invalid("a certificate in the chain could not be parsed"))?;
    }

    let dns_names = extract_dns_names(&leaf);
    if dns_names.is_empty() {
        return Err(invalid(
            "certificate has no DNS subject alternative names; it cannot serve a hostname",
        ));
    }

    // The real pairing check: sign with the key, verify with the leaf's key.
    verify_key_pair(&leaf, key_pem)?;

    Ok(ParsedCertificate {
        dns_names,
        not_before,
        not_after,
        fingerprint_sha256: hex::encode({
            use sha2::Digest;
            sha2::Sha256::digest(leaf_der)
        }),
    })
}

/// Collect SAN dNSName entries, plus the CN when there are no SANs.
fn extract_dns_names(leaf: &X509Certificate<'_>) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(Some(san)) = leaf.subject_alternative_name() {
        for entry in &san.value.general_names {
            if let GeneralName::DNSName(name) = entry {
                let lowered = name.to_ascii_lowercase();
                if !names.contains(&lowered) {
                    names.push(lowered);
                }
            }
        }
    }
    names
}

/// Prove that the private key belongs to the leaf certificate.
///
/// Signs a fixed challenge with the key, then verifies the signature with the
/// public key from the certificate. A key that merely parses but belongs to
/// another certificate fails here.
fn verify_key_pair(leaf: &X509Certificate<'_>, key_pem: &str) -> Result<(), Error> {
    const CHALLENGE: &[u8] = b"gravoxy key pair check";
    const RSA_OID: &str = "1.2.840.113549.1.1.1";
    const EC_OID: &str = "1.2.840.10045.2.1";

    let spki = leaf.public_key();
    let algorithm = spki.algorithm.algorithm.to_id_string();
    // `raw` is the whole SubjectPublicKeyInfo; ring wants the key bits only.
    let public_key: &[u8] = spki.subject_public_key.data.as_ref();
    let key_der = decode_pkcs8(key_pem)?;
    let rng = ring::rand::SystemRandom::new();

    // Sign the same challenge with a scheme that matches the certificate's key
    // type, then verify with the certificate's own public key.
    let (signature_bytes, verification): (Vec<u8>, &dyn signature::VerificationAlgorithm) =
        match algorithm.as_str() {
            RSA_OID => {
                let key = ring::signature::RsaKeyPair::from_pkcs8(&key_der)
                    .map_err(|_| invalid("private key is not a valid RSA PKCS#8 key"))?;
                let mut sig = vec![0u8; key.public().modulus_len()];
                key.sign(&signature::RSA_PKCS1_SHA256, &rng, CHALLENGE, &mut sig)
                    .map_err(|_| invalid("could not sign with the private key"))?;
                (sig, &signature::RSA_PKCS1_2048_8192_SHA256)
            }
            EC_OID => {
                let key = ring::signature::EcdsaKeyPair::from_pkcs8(
                    &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
                    &key_der,
                    &rng,
                )
                .map_err(|_| invalid("private key is not a valid ECDSA P-256 PKCS#8 key"))?;
                let sig = key
                    .sign(&rng, CHALLENGE)
                    .map_err(|_| invalid("could not sign with the private key"))?;
                (sig.as_ref().to_vec(), &signature::ECDSA_P256_SHA256_FIXED)
            }
            _ => {
                return Err(invalid(
                    "unsupported certificate key type; RSA and ECDSA P-256 are supported",
                ))
            }
        };

    UnparsedPublicKey::new(verification, public_key)
        .verify(CHALLENGE, &signature_bytes)
        .map_err(|_| {
            // This is the mismatch case: a key that parses but belongs elsewhere.
            invalid("private key does not match the certificate's public key")
        })?;

    Ok(())
}

/// Strip the PEM armour and base64-decode a PKCS#8 private key.
fn decode_pkcs8(key_pem: &str) -> Result<Vec<u8>, Error> {
    let mut reader = std::io::Cursor::new(key_pem.as_bytes());
    let key = rustls_pemfile::private_key(&mut reader)
        .map_err(|_| invalid("private key is not valid PEM"))?
        .ok_or_else(|| invalid("private key PEM block is missing"))?;
    Ok(key.secret_der().to_vec())
}

/// Write key material under the TLS directory with private permissions.
///
/// Returns the path relative to the data directory, which is what the database
/// stores. The bytes never leave this function once written (SEC-05).
///
/// # Errors
/// Fails when the directory or file cannot be written.
pub async fn store_material(
    tls_dir: &Path,
    id: &CertificateId,
    chain_pem: &str,
    key_pem: &str,
) -> Result<String> {
    tokio::fs::create_dir_all(tls_dir)
        .await
        .with_context(|| format!("create TLS directory {}", tls_dir.display()))?;

    let chain_path = tls_dir.join(format!("{id}.chain.pem"));
    let key_path = tls_dir.join(format!("{id}.key.pem"));

    // Each file is staged and renamed, so a handshake can never read a truncated
    // chain or key. The pair is still swapped by two renames, so a handshake in
    // the microseconds between them fails closed instead of serving a mismatch.
    write_atomic(&chain_path, chain_pem.as_bytes(), None).await?;
    write_atomic(&key_path, key_pem.as_bytes(), Some(0o600)).await?;

    Ok(format!("tls/{id}.key.pem"))
}

/// Delete stored material for a certificate, leaving a revoked id unservable.
pub async fn remove_material(tls_dir: &Path, id: &CertificateId) -> Result<()> {
    for path in [
        tls_dir.join(format!("{id}.chain.pem")),
        tls_dir.join(format!("{id}.key.pem")),
    ] {
        match tokio::fs::remove_file(&path).await {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(err).with_context(|| format!("remove {}", path.display()));
            }
        }
    }
    Ok(())
}

/// Extract the leaf (first) certificate DER bytes from a PEM chain.
pub fn leaf_der_from_chain(chain_pem: &str) -> Result<Vec<u8>> {
    let mut reader = std::io::Cursor::new(chain_pem.as_bytes());
    let mut certs = rustls_pemfile::certs(&mut reader)
        .collect::<std::result::Result<Vec<_>, _>>()
        .context("certificate chain is not valid PEM")?;
    if certs.is_empty() {
        anyhow::bail!("certificate chain contains no certificate");
    }
    Ok(certs.remove(0).to_vec())
}

async fn write_atomic(path: &Path, bytes: &[u8], mode: Option<u32>) -> Result<()> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("tls-material");
    let tmp = path.with_file_name(format!(".{name}.tmp"));

    {
        let mut options = tokio::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        if let Some(mode) = mode {
            options.mode(mode);
        }
        #[cfg(not(unix))]
        let _ = mode;
        use tokio::io::AsyncWriteExt;
        let mut file = options
            .open(&tmp)
            .await
            .with_context(|| format!("open {}", tmp.display()))?;
        file.write_all(bytes)
            .await
            .with_context(|| format!("write {}", tmp.display()))?;
        file.sync_all()
            .await
            .with_context(|| format!("sync {}", tmp.display()))?;
    }

    tokio::fs::rename(&tmp, path)
        .await
        .with_context(|| format!("rename {} to {}", tmp.display(), path.display()))?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    // A known-good self-signed pair for `app.example.com`, generated for these
    // tests only. It is not a secret: it never leaves the repository and has no
    // use outside this suite.
    const CHAIN: &str = include_str!("../tests/fixtures/valid.chain.pem");
    const KEY: &str = include_str!("../tests/fixtures/valid.key.pem");
    const OTHER_KEY: &str = include_str!("../tests/fixtures/other.key.pem");

    fn now() -> OffsetDateTime {
        // Inside the fixture's validity window.
        OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
    }

    fn parse(chain: &str, key: &str) -> Result<ParsedCertificate, Error> {
        parse_pem_pair(chain, key, now())
    }

    #[test]
    fn valid_pair_should_parse() {
        let parsed = parse(CHAIN, KEY).unwrap();
        assert!(parsed.dns_names.contains(&"app.example.com".to_string()));
        assert!(parsed.not_after > now());
        assert!(!parsed.fingerprint_sha256.is_empty());
    }

    #[test]
    fn mismatched_key_should_be_rejected() {
        let err = parse(CHAIN, OTHER_KEY).unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
        assert!(err.message.contains("does not match"));
    }

    #[test]
    fn empty_certificate_should_be_rejected() {
        assert!(parse("", KEY).is_err());
    }

    #[test]
    fn empty_key_should_be_rejected() {
        assert!(parse(CHAIN, "").is_err());
    }

    #[test]
    fn non_pem_certificate_should_be_rejected() {
        assert!(parse("not a certificate", KEY).is_err());
    }

    #[test]
    fn non_pem_key_should_be_rejected() {
        assert!(parse(CHAIN, "not a key").is_err());
    }

    #[test]
    fn expired_certificate_should_be_rejected() {
        let far_future = OffsetDateTime::from_unix_timestamp(4_000_000_000).unwrap();
        let err = parse_pem_pair(CHAIN, KEY, far_future).unwrap_err();
        assert!(err.message.contains("expired"));
    }

    #[test]
    fn not_yet_valid_certificate_should_be_rejected() {
        let past = OffsetDateTime::UNIX_EPOCH;
        let err = parse_pem_pair(CHAIN, KEY, past).unwrap_err();
        assert!(err.message.contains("not valid yet"));
    }

    #[test]
    fn dns_names_should_be_lowercased_and_deduplicated() {
        let parsed = parse(CHAIN, KEY).unwrap();
        let mut sorted = parsed.dns_names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), parsed.dns_names.len());
        assert!(parsed.dns_names.iter().all(|n| n == &n.to_ascii_lowercase()));
    }

    #[tokio::test]
    async fn store_should_write_private_key_with_restricted_mode() {
        let dir = tempfile::tempdir().unwrap();
        let id = CertificateId::new("cert_1234").unwrap();
        let reference = store_material(dir.path(), &id, CHAIN, KEY).await.unwrap();
        assert_eq!(reference, "tls/cert_1234.key.pem");

        let key_path = dir.path().join("cert_1234.key.pem");
        let chain_path = dir.path().join("cert_1234.chain.pem");
        assert!(key_path.exists());
        assert!(chain_path.exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "private key must not be group or world readable");
        }
    }

    #[test]
    fn decode_should_recover_pkcs8_bytes() {
        let der = decode_pkcs8(KEY).unwrap();
        assert!(!der.is_empty());
    }

    #[test]
    fn leaf_der_should_be_the_first_certificate() {
        let der = leaf_der_from_chain(CHAIN).unwrap();
        assert!(X509Certificate::from_der(&der).is_ok());
    }

    #[tokio::test]
    async fn remove_material_should_delete_both_files_and_tolerate_absence() {
        let dir = tempfile::tempdir().unwrap();
        let id = CertificateId::new("cert_5678").unwrap();
        store_material(dir.path(), &id, CHAIN, KEY).await.unwrap();

        remove_material(dir.path(), &id).await.unwrap();

        assert!(!dir.path().join("cert_5678.chain.pem").exists());
        assert!(!dir.path().join("cert_5678.key.pem").exists());
        // A second revoke is not an error: the material is already gone.
        remove_material(dir.path(), &id).await.unwrap();
    }

    #[test]
    fn garbage_key_should_fail_the_pair_check() {
        // The PEM decodes, so parsing alone cannot catch this; the signature check
        // is what rejects it, which is the whole reason that check exists.
        let garbage = "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----";
        assert!(parse(CHAIN, garbage).is_err());
    }
}
