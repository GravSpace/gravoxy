//! Revision payload comparison for the review step and audit trail.

use serde::{Deserialize, Serialize};

use crate::revision::{ProxyHost, RevisionPayload};
use crate::stream::StreamRoute;

/// Difference between two payloads, in stable order for UI and audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RevisionDiff {
    /// Hostnames or stream keys present only in the newer revision.
    pub added: Vec<String>,
    /// Hostnames or stream keys present only in the older revision.
    pub removed: Vec<String>,
    /// Hostnames or stream keys present in both with different settings.
    pub changed: Vec<String>,
}

impl RevisionDiff {
    /// Whether the two revisions hold the same routing decisions.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// Compare two payloads by canonical hostname and stream listen port.
pub fn diff_payloads(from: &RevisionPayload, to: &RevisionPayload) -> RevisionDiff {
    let mut diff = RevisionDiff::default();
    for host in &to.hosts {
        match from.find(host.hostname.as_str()) {
            None => diff.added.push(host.hostname.as_str().to_string()),
            Some(previous) if !same_routing(previous, host) => {
                diff.changed.push(host.hostname.as_str().to_string());
            }
            Some(_) => {}
        }
    }
    for host in &from.hosts {
        if to.find(host.hostname.as_str()).is_none() {
            diff.removed.push(host.hostname.as_str().to_string());
        }
    }
    diff_streams(&from.streams, &to.streams, &mut diff);
    diff.added.sort();
    diff.removed.sort();
    diff.changed.sort();
    diff
}

fn diff_streams(from: &[StreamRoute], to: &[StreamRoute], diff: &mut RevisionDiff) {
    for stream in to {
        let key = format!("stream:{}", stream.listen_port);
        match from.iter().find(|s| s.listen_port == stream.listen_port) {
            None => diff.added.push(key),
            Some(prev) if !same_stream(prev, stream) => diff.changed.push(key),
            Some(_) => {}
        }
    }
    for stream in from {
        if !to.iter().any(|s| s.listen_port == stream.listen_port) {
            diff.removed.push(format!("stream:{}", stream.listen_port));
        }
    }
}

fn same_stream(a: &StreamRoute, b: &StreamRoute) -> bool {
    a.upstream_host == b.upstream_host
        && a.upstream_port == b.upstream_port
        && a.tcp == b.tcp
        && a.udp == b.udp
        && a.enabled == b.enabled
}

fn same_routing(a: &ProxyHost, b: &ProxyHost) -> bool {
    a.host_type == b.host_type
        && a.upstream == b.upstream
        && a.load_balance == b.load_balance
        && a.redirect == b.redirect
        && a.access_list == b.access_list
        && a.websockets == b.websockets
        && a.block_exploits == b.block_exploits
        && a.certificate == b.certificate
        && a.force_https == b.force_https
        && a.custom_config == b.custom_config
        && a.enabled == b.enabled
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::hostname::Hostname;
    use crate::upstream::Upstream;

    fn host(name: &str, upstream: &str) -> ProxyHost {
        ProxyHost::proxy(
            Hostname::parse(name).unwrap(),
            Upstream::parse(upstream).unwrap(),
        )
    }

    #[test]
    fn diff_should_report_added_removed_and_changed() {
        let from = RevisionPayload::new(vec![
            host("keep.example.com", "http://203.0.113.10"),
            host("gone.example.com", "http://203.0.113.11"),
            host("edit.example.com", "http://203.0.113.12"),
        ]);
        let to = RevisionPayload::new(vec![
            host("keep.example.com", "http://203.0.113.10"),
            host("edit.example.com", "http://203.0.113.13"),
            host("new.example.com", "http://203.0.113.14"),
        ]);
        let diff = diff_payloads(&from, &to);
        assert_eq!(diff.added, vec!["new.example.com"]);
        assert_eq!(diff.removed, vec!["gone.example.com"]);
        assert_eq!(diff.changed, vec!["edit.example.com"]);
    }

    #[test]
    fn diff_should_be_empty_for_identical_payloads() {
        let a = RevisionPayload::new(vec![host("app.example.com", "http://203.0.113.10")]);
        assert!(diff_payloads(&a, &a).is_empty());
    }
}
