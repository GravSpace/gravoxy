//! TLS termination for the data plane, with certificate selection by SNI.
//!
//! # The rule this module enforces
//!
//! An unknown SNI name aborts the handshake (FR-03, SEC-04). It does not fall back
//! to a default certificate: presenting one certificate for every name would let a
//! probe discover that names exist, and would serve a certificate that cannot match
//! any of them.
//!
//! # Where the material comes from
//!
//! Certificates are read from the TLS directory on first use and cached. The cache
//! is keyed by certificate id, so a revocation or a new import is picked up when the
//! snapshot changes rather than on a timer. A certificate that cannot be loaded is
//! treated as absent, which means the handshake fails closed.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};

use anyhow::{Context, Result};
use gravoxy_core::ids::CertificateId;
use gravoxy_core::snapshot::Snapshot;
use rustls::crypto::ring;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::ServerConfig;

use crate::snapshot_store::SnapshotStore;

/// Loaded certificate chains, keyed by id.
#[derive(Debug, Default)]
pub struct CertificateCache {
    entries: RwLock<HashMap<String, Arc<CertifiedKey>>>,
}

impl CertificateCache {
    /// Load a certificate and key from the TLS directory.
    ///
    /// Cached after the first read. A failure is not cached as a negative, so a
    /// file that appears later is picked up on the next handshake.
    fn get_or_load(&self, tls_dir: &Path, id: &CertificateId) -> Option<Arc<CertifiedKey>> {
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

    /// Forget a certificate, so the next handshake re-reads it from disk.
    ///
    /// Called when a certificate is revoked: the metadata changed, and continuing to
    /// serve a cached chain for it would outlive the revocation.
    pub fn forget(&self, id: &CertificateId) {
        if let Ok(mut map) = self.entries.write() {
            map.remove(id.as_str());
        }
    }
}

fn load_pair(tls_dir: &Path, id: &CertificateId) -> Result<Arc<CertifiedKey>> {
    let chain_path = tls_dir.join(format!("{id}.chain.pem"));
    let key_path = tls_dir.join(format!("{id}.key.pem"));

    let chain_bytes = std::fs::read(&chain_path)
        .with_context(|| format!("read certificate chain {}", chain_path.display()))?;
    let mut chain_reader = std::io::Cursor::new(chain_bytes);
    let chain: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut chain_reader)
        .collect::<std::result::Result<Vec<_>, _>>()
        .context("parse certificate chain")?;
    if chain.is_empty() {
        anyhow::bail!("certificate chain is empty");
    }

    let key_bytes = std::fs::read(&key_path)
        .with_context(|| format!("read private key {}", key_path.display()))?;
    let mut key_reader = std::io::Cursor::new(key_bytes);
    let key: PrivateKeyDer<'static> = rustls_pemfile::private_key(&mut key_reader)
        .context("parse private key")?
        .ok_or_else(|| anyhow::anyhow!("private key file contains no key"))?;

    let signing_key = ring::sign::any_supported_type(&key).context("unsupported key type")?;
    Ok(Arc::new(CertifiedKey::new(chain, signing_key)))
}

/// Picks the certificate for the name in the ClientHello.
pub struct SniResolver {
    snapshots: Arc<SnapshotStore>,
    tls_dir: std::path::PathBuf,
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
        tls_dir: std::path::PathBuf,
        cache: Arc<CertificateCache>,
    ) -> Self {
        Self {
            snapshots,
            tls_dir,
            cache,
        }
    }

    /// The certificate id a name should be served with, if any.
    ///
    /// Exposed separately from `resolve` so the decision can be tested without a
    /// real `ClientHello`.
    pub fn select(&self, server_name: &str) -> Option<CertificateId> {
        let snapshot: Option<Snapshot> = self.snapshots.current();
        let snapshot = snapshot?;
        let canonical = server_name.trim_end_matches('.').to_ascii_lowercase();
        let route = snapshot.lookup(&canonical)?;
        route.certificate.clone()
    }
}

impl ResolvesServerCert for SniResolver {
    fn resolve(&self, client_hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let name = client_hello.server_name()?;
        let id = self.select(name)?;
        self.cache.get_or_load(&self.tls_dir, &id)
    }
}

/// Build the server config used by the TLS listener.
///
/// # Errors
/// Fails when the crypto provider cannot be installed or the config is rejected.
pub fn server_config(resolver: Arc<SniResolver>) -> Result<Arc<ServerConfig>> {
    // Installing the provider twice is a no-op that returns Err; the first install
    // is the one that counts, so the error is ignored on purpose.
    #[allow(deprecated)]
    let _ = ring::default_provider().install_default();

    let config = ServerConfig::builder()
        .with_no_client_auth()
        .with_cert_resolver(resolver);
    Ok(Arc::new(config))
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
    fn select_should_return_none_for_unknown_name() {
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
        assert_eq!(
            resolver.select("unknown.example.com"),
            None,
            "an unknown SNI name must not be given any certificate"
        );
    }

    #[test]
    fn select_should_return_none_without_a_snapshot() {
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
    fn select_should_return_none_when_the_route_has_no_certificate() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        store
            .publish_blocking(&snapshot_with("app.example.com", None))
            .unwrap();

        let resolver = SniResolver::new(
            Arc::new(store),
            dir.path().to_path_buf(),
            Arc::new(CertificateCache::default()),
        );
        assert_eq!(resolver.select("app.example.com"), None);
    }

    #[test]
    fn load_pair_should_build_a_certified_key() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("cert_1234.chain.pem"), CHAIN).unwrap();
        std::fs::write(dir.path().join("cert_1234.key.pem"), KEY).unwrap();

        let cache = CertificateCache::default();
        let id = CertificateId::new("cert_1234").unwrap();
        assert!(cache.get_or_load(dir.path(), &id).is_some());
    }

    #[test]
    fn missing_files_should_yield_none() {
        let dir = tempfile::tempdir().unwrap();
        let cache = CertificateCache::default();
        let id = CertificateId::new("cert_9999").unwrap();
        assert!(cache.get_or_load(dir.path(), &id).is_none());
    }

    #[test]
    fn cache_should_be_reused_on_second_lookup() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("cert_1234.chain.pem"), CHAIN).unwrap();
        std::fs::write(dir.path().join("cert_1234.key.pem"), KEY).unwrap();

        let cache = CertificateCache::default();
        let id = CertificateId::new("cert_1234").unwrap();
        let first = cache.get_or_load(dir.path(), &id).unwrap();

        // Remove the file: a cached entry must still answer, proving it was cached.
        std::fs::remove_file(dir.path().join("cert_1234.key.pem")).unwrap();
        let second = cache.get_or_load(dir.path(), &id).unwrap();
        assert!(Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn forget_should_drop_the_cached_entry() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("cert_1234.chain.pem"), CHAIN).unwrap();
        std::fs::write(dir.path().join("cert_1234.key.pem"), KEY).unwrap();

        let cache = CertificateCache::default();
        let id = CertificateId::new("cert_1234").unwrap();
        assert!(cache.get_or_load(dir.path(), &id).is_some());
        cache.forget(&id);
        std::fs::remove_file(dir.path().join("cert_1234.key.pem")).unwrap();
        assert!(
            cache.get_or_load(dir.path(), &id).is_none(),
            "after revocation the chain must be re-read, not served from cache"
        );
    }

    #[test]
    fn server_config_should_build() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = SnapshotStore::open(dir.path()).unwrap();
        let resolver = Arc::new(SniResolver::new(
            Arc::new(store),
            dir.path().to_path_buf(),
            Arc::new(CertificateCache::default()),
        ));
        assert!(server_config(resolver).is_ok());
    }
}
