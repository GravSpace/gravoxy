//! TLS termination for Pingora via OpenSSL dynamic SNI callbacks.
//!
//! # The rule this module enforces
//!
//! An unknown SNI name aborts the handshake (FR-03, SEC-04). It does not fall back
//! to a default certificate: presenting one certificate for every name would let a
//! probe discover that names exist, and would serve a certificate that cannot match
//! any of them.

use std::any::Any;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use anyhow::{Context, Result};
use async_trait::async_trait;
use gravoxy_core::ids::CertificateId;
#[cfg(test)]
use gravoxy_core::snapshot::Snapshot;
use pingora::listeners::TlsAccept;
use pingora::tls::ext::{ssl_add_chain_cert, ssl_use_certificate, ssl_use_private_key};
use pingora::tls::pkey::{PKey, Private};
use pingora::tls::ssl::{NameType, SslRef};
use pingora::tls::x509::X509;

use crate::snapshot_store::SnapshotStore;

/// Validated client SNI hostname attached to Pingora's `SslDigest::extension`.
#[derive(Debug, Clone)]
pub struct SniName(pub String);

/// Parsed leaf certificate, intermediate chain, and private key cached in memory.
pub struct CachedCertPair {
    pub leaf: X509,
    pub chain: Vec<X509>,
    pub key: PKey<Private>,
}

/// Loaded certificate chains, keyed by certificate id.
#[derive(Default)]
pub struct CertificateCache {
    entries: RwLock<HashMap<String, Arc<CachedCertPair>>>,
}

impl std::fmt::Debug for CertificateCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CertificateCache").finish_non_exhaustive()
    }
}

impl CertificateCache {
    /// Load a certificate chain and private key from the TLS directory.
    ///
    /// Cached after the first read. Failures are not cached so newly written
    /// certificates are picked up on the next handshake.
    fn get_or_load(&self, tls_dir: &Path, id: &CertificateId) -> Option<Arc<CachedCertPair>> {
        if let Ok(map) = self.entries.read() {
            if let Some(found) = map.get(id.as_str()) {
                return Some(Arc::clone(found));
            }
        }

        let loaded = load_pair(tls_dir, id).ok()?;
        if let Ok(mut map) = self.entries.write() {
            map.insert(id.as_str().to_string(), Arc::clone(&loaded));
        }
        Some(loaded)
    }

    /// Forget a certificate so the next handshake re-reads it from disk.
    ///
    /// Called when a certificate is revoked or renewed.
    pub fn forget(&self, id: &CertificateId) {
        if let Ok(mut map) = self.entries.write() {
            map.remove(id.as_str());
        }
    }
}

fn load_pair(tls_dir: &Path, id: &CertificateId) -> Result<Arc<CachedCertPair>> {
    let chain_path = tls_dir.join(format!("{id}.chain.pem"));
    let key_path = tls_dir.join(format!("{id}.key.pem"));

    let chain_bytes = std::fs::read(&chain_path)
        .with_context(|| format!("read certificate chain {}", chain_path.display()))?;
    let mut certs = X509::stack_from_pem(&chain_bytes).context("parse certificate chain PEM")?;
    if certs.is_empty() {
        anyhow::bail!("certificate chain is empty");
    }
    let leaf = certs.remove(0);

    let key_bytes = std::fs::read(&key_path)
        .with_context(|| format!("read private key {}", key_path.display()))?;
    let key = PKey::private_key_from_pem(&key_bytes).context("parse private key PEM")?;

    Ok(Arc::new(CachedCertPair {
        leaf,
        chain: certs,
        key,
    }))
}

/// Picks the certificate for the SNI name presented in the TLS ClientHello.
#[derive(Clone)]
pub struct SniResolver {
    snapshots: Arc<SnapshotStore>,
    tls_dir: PathBuf,
    cache: Arc<CertificateCache>,
}

impl std::fmt::Debug for SniResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SniResolver")
            .field("tls_dir", &self.tls_dir)
            .finish_non_exhaustive()
    }
}

impl SniResolver {
    /// Build a resolver reading material from `tls_dir`.
    pub fn new(
        snapshots: Arc<SnapshotStore>,
        tls_dir: PathBuf,
        cache: Arc<CertificateCache>,
    ) -> Self {
        Self {
            snapshots,
            tls_dir,
            cache,
        }
    }

    /// The certificate id a name should be served with, if any.
    pub fn select(&self, server_name: &str) -> Option<CertificateId> {
        let snapshot = self.snapshots.current()?;
        let canonical = server_name.trim_end_matches('.').to_ascii_lowercase();
        let route = snapshot.lookup(&canonical)?;
        route.certificate.clone()
    }
}

#[async_trait]
impl TlsAccept for SniResolver {
    async fn certificate_callback(&self, ssl: &mut SslRef) {
        let Some(name) = ssl.servername(NameType::HOST_NAME) else {
            return;
        };
        let Some(id) = self.select(name) else {
            // No default certificate is registered, so returning without setting
            // one causes OpenSSL to abort the handshake (fail-closed).
            return;
        };
        let Some(pair) = self.cache.get_or_load(&self.tls_dir, &id) else {
            return;
        };
        if ssl_use_certificate(ssl, &pair.leaf).is_err() {
            return;
        }
        if ssl_use_private_key(ssl, &pair.key).is_err() {
            return;
        }
        for extra in &pair.chain {
            let _ = ssl_add_chain_cert(ssl, extra);
        }
    }

    async fn handshake_complete_callback(
        &self,
        ssl: &SslRef,
    ) -> Option<Arc<dyn Any + Send + Sync>> {
        let name = ssl.servername(NameType::HOST_NAME)?;
        Some(Arc::new(SniName(name.to_string())))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    const CHAIN: &str = include_str!("../tests/fixtures/valid.chain.pem");
    const KEY: &str = include_str!("../tests/fixtures/valid.key.pem");

    fn snapshot_with(host: &str, cert: Option<&str>) -> Snapshot {
        use gravoxy_core::ids::RevisionId;
        use gravoxy_core::revision::{ProxyHost, RevisionPayload};
        use gravoxy_core::{Hostname, Upstream};
        use time::OffsetDateTime;

        let certificate = cert.map(|raw| CertificateId::new(raw).unwrap());
        let mut h = ProxyHost::proxy(
            Hostname::parse(host).unwrap(),
            Upstream::parse("http://203.0.113.10:8080").unwrap(),
        );
        h.certificate = certificate;
        h.force_https = true;
        Snapshot::build(
            &RevisionId::new("rev_aaaa").unwrap(),
            &RevisionPayload::new(vec![h]),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    #[test]
    fn select_should_return_the_routes_certificate() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        let id = CertificateId::new("cert_1234").unwrap();
        store
            .publish_blocking(&snapshot_with("app.example.com", Some(id.as_str())))
            .unwrap();

        let resolver = SniResolver::new(
            Arc::new(store),
            dir.path().to_path_buf(),
            Arc::new(CertificateCache::default()),
        );
        assert_eq!(resolver.select("app.example.com"), Some(id));
    }

    #[test]
    fn select_should_ignore_case_and_root_dot() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        let id = CertificateId::new("cert_1234").unwrap();
        store
            .publish_blocking(&snapshot_with("app.example.com", Some(id.as_str())))
            .unwrap();

        let resolver = SniResolver::new(
            Arc::new(store),
            dir.path().to_path_buf(),
            Arc::new(CertificateCache::default()),
        );
        assert_eq!(resolver.select("APP.Example.COM."), Some(id));
    }

    #[test]
    fn select_should_return_none_for_unknown_name_and_empty_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        let resolver = SniResolver::new(
            Arc::new(store),
            dir.path().to_path_buf(),
            Arc::new(CertificateCache::default()),
        );
        assert_eq!(resolver.select("app.example.com"), None);
    }

    #[test]
    fn cache_should_load_reuse_and_forget_pair() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("cert_1234.chain.pem"), CHAIN).unwrap();
        std::fs::write(dir.path().join("cert_1234.key.pem"), KEY).unwrap();

        let cache = CertificateCache::default();
        let id = CertificateId::new("cert_1234").unwrap();
        let first = cache.get_or_load(dir.path(), &id).unwrap();
        std::fs::remove_file(dir.path().join("cert_1234.key.pem")).unwrap();
        let second = cache.get_or_load(dir.path(), &id).unwrap();
        assert!(Arc::ptr_eq(&first, &second));

        cache.forget(&id);
        assert!(cache.get_or_load(dir.path(), &id).is_none());
    }
}
