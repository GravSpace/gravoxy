//! Compact raw access event sent from proxy workers to the background analytics writer.
//!
//! Defers CPU-heavy string parsing (`parse_user_agent`, `split_path_query`, IP masking,
//! GeoIP lookup, and truncation) off the Pingora hot path while keeping persisted rows identical.

use std::borrow::Cow;
use std::net::IpAddr;
use std::sync::Arc;

use super::geo::GeoResolver;
use super::privacy::{
    classify_ip_scope, extract_referer_host, format_stored_ip, split_path_query, truncate_utf8,
};
use super::ua::parse_user_agent;
use super::AccessEvent;

/// Unprocessed telemetry record captured on the proxy hot path with minimal allocations.
#[derive(Debug, Clone)]
pub struct RawAccessEvent {
    pub ts: i64,
    pub client_ip: IpAddr,
    pub anonymize_ip: bool,
    pub actor: String,
    pub host: Arc<str>,
    pub method: Cow<'static, str>,
    pub path_and_query: String,
    pub status: u16,
    pub outcome: &'static str,
    pub scheme: &'static str,
    pub upstream: Option<Arc<str>>,
    pub latency_ms: i64,
    pub resp_bytes: i64,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    pub origin: Option<String>,
    pub acl_id: Option<String>,
}

impl RawAccessEvent {
    /// Convert raw fields into a redacted [`AccessEvent`] on the background writer task.
    pub fn into_access_event(self, geo: &GeoResolver) -> AccessEvent {
        let ip_scope = classify_ip_scope(self.client_ip);
        let stored_ip = format_stored_ip(self.client_ip, self.anonymize_ip);
        let geo_info = geo.lookup(self.client_ip);

        let (path, query_redacted) = split_path_query(&self.path_and_query);
        let ua_raw = self.user_agent.as_deref();
        let agent = parse_user_agent(ua_raw);

        let referer = self.referer.as_deref().map(|s| truncate_utf8(s, 384));
        let referer_host = referer.as_deref().and_then(extract_referer_host);
        let origin = self.origin.as_deref().map(|s| truncate_utf8(s, 192));

        AccessEvent {
            ts: self.ts,
            // Deferred to `flush_batch` so RFC3339 formatting stays off the hot path.
            created_at: String::new(),
            client_ip: stored_ip,
            ip_scope,
            country: geo_info.country,
            city: geo_info.city,
            asn: geo_info.asn,
            asn_org: geo_info.asn_org,
            actor: truncate_utf8(&self.actor, 64),
            host: if self.host.is_empty() {
                "(none)".to_string()
            } else {
                self.host.to_string()
            },
            method: self.method.into_owned(),
            path,
            query_redacted,
            status: self.status,
            outcome: self.outcome,
            scheme: self.scheme,
            upstream: self.upstream.map(|u| u.to_string()),
            latency_ms: self.latency_ms,
            resp_bytes: self.resp_bytes,
            origin,
            referer_host,
            referer,
            user_agent: ua_raw.map(|s| truncate_utf8(s, 384)),
            agent_kind: agent.kind,
            agent_name: agent.name,
            os_name: agent.os,
            acl_id: self.acl_id,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn raw_event_should_redact_query_mask_ip_and_parse_ua() {
        let raw = RawAccessEvent {
            ts: 1_700_000_000,
            client_ip: "203.0.113.42".parse().unwrap(),
            anonymize_ip: true,
            actor: "alice".to_string(),
            host: Arc::from("app.example.com"),
            method: Cow::Borrowed("GET"),
            path_and_query: "/login?token=secret&ok=1".to_string(),
            status: 200,
            outcome: "proxied",
            scheme: "https",
            upstream: Some(Arc::from("10.0.0.5:8080")),
            latency_ms: 4,
            resp_bytes: 128,
            user_agent: Some("curl/8.7.1".to_string()),
            referer: Some("https://Docs.Example.COM/page".to_string()),
            origin: Some("https://app.example.com".to_string()),
            acl_id: None,
        };
        let ev = raw.into_access_event(&GeoResolver::default());
        assert_eq!(ev.client_ip, "203.0.113.0/24");
        assert_eq!(ev.ip_scope, "public");
        assert_eq!(ev.path, "/login");
        assert_eq!(ev.query_redacted.as_deref(), Some("token=[REDACTED]&ok=1"));
        assert_eq!(ev.agent_kind, "cli");
        assert_eq!(ev.agent_name, "curl");
        assert_eq!(ev.referer_host.as_deref(), Some("docs.example.com"));
        assert_eq!(ev.upstream.as_deref(), Some("10.0.0.5:8080"));
    }
}
