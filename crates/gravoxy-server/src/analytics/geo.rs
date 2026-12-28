//! Optional offline GeoLite2 City & ASN MMDB resolver (no external API calls).

use std::net::IpAddr;
use std::path::Path;

use maxminddb::{geoip2, Reader};

use super::privacy::classify_ip_scope;

/// Geographic and network ownership metadata resolved locally from MMDB files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeoInfo {
    pub country: Option<String>,
    pub city: Option<String>,
    pub asn: Option<u32>,
    pub asn_org: Option<String>,
}

/// Optional read-only holder for GeoLite2 City and ASN readers.
#[derive(Default)]
pub struct GeoResolver {
    city: Option<Reader<Vec<u8>>>,
    asn: Option<Reader<Vec<u8>>>,
}

impl GeoResolver {
    /// Open configured MMDB files if present; log a warning and continue if unreadable.
    pub fn open(city_path: Option<&Path>, asn_path: Option<&Path>) -> Self {
        let city = city_path.and_then(|path| load_reader(path, "GeoIP City"));
        let asn = asn_path.and_then(|path| load_reader(path, "GeoIP ASN"));
        Self { city, asn }
    }

    /// True when the City MMDB file is loaded.
    pub fn has_city(&self) -> bool {
        self.city.is_some()
    }

    /// True when the ASN MMDB file is loaded.
    pub fn has_asn(&self) -> bool {
        self.asn.is_some()
    }

    /// Resolve country, city, ASN, and organization for a public IP address.
    pub fn lookup(&self, ip: IpAddr) -> GeoInfo {
        if classify_ip_scope(ip) != "public" {
            return GeoInfo::default();
        }
        let mut info = GeoInfo::default();
        if let Some(reader) = &self.city {
            if let Ok(record) = reader.lookup::<geoip2::City<'_>>(ip) {
                info.country = record
                    .country
                    .and_then(|c| c.iso_code)
                    .map(str::to_string);
                info.city = record
                    .city
                    .and_then(|c| c.names)
                    .and_then(|names| names.get("en").copied())
                    .map(str::to_string);
            }
        }
        if let Some(reader) = &self.asn {
            if let Ok(record) = reader.lookup::<geoip2::Asn<'_>>(ip) {
                info.asn = record.autonomous_system_number;
                info.asn_org = record
                    .autonomous_system_organization
                    .map(str::to_string);
            }
        }
        info
    }
}

fn load_reader(path: &Path, label: &str) -> Option<Reader<Vec<u8>>> {
    if !path.exists() {
        tracing::info!(path = %path.display(), "{label} MMDB not found; skipping");
        return None;
    }
    match Reader::open_readfile(path) {
        Ok(reader) => {
            tracing::info!(path = %path.display(), "{label} MMDB loaded");
            Some(reader)
        }
        Err(err) => {
            tracing::warn!(error = %err, path = %path.display(), "failed to open {label} MMDB");
            None
        }
    }
}
