//! Gravoxy domain layer.
//!
//! Pure decision logic, no I/O: hostname canonicalisation, upstream policy,
//! certificate coverage, access lists, load balancing, streams, immutable
//! revisions, and routing snapshots.

#![deny(missing_docs)]

pub mod access_list;
pub mod cert;
pub mod custom_config;
pub mod diff;
pub mod error;
pub mod hostname;
pub mod ids;
pub mod load_balance;
pub mod policy;
pub mod revision;
pub mod routing;
pub mod snapshot;
pub mod stream;
pub mod upstream;

pub use access_list::{evaluate_ip, AccessAuthUser, AccessList, IpAction, IpRule};
pub use cert::Certificate;
pub use custom_config::{
    parse_custom_config, CustomDirectives, DirectiveScope, InlineRedirect, InlineReturn,
    LocationBlock, RateLimitRule, RewriteFlag, RewriteRule,
};
pub use diff::{diff_payloads, RevisionDiff};
pub use error::{Code, Error, Result};
pub use hostname::Hostname;
pub use ids::{
    AccessListId, AuditId, CertificateId, CredentialId, HostId, RevisionId, StreamId, UserId,
};
pub use load_balance::{LbStrategy, LoadBalanceConfig, UpstreamTarget};
pub use policy::{Network, UpstreamPolicy};
pub use revision::{ApplyState, ProxyHost, Revision, RevisionPayload, ValidationContext};
pub use routing::{HostType, RedirectConfig, RedirectScheme};
pub use snapshot::{Route, Snapshot};
pub use stream::{validate_streams, StreamPortPolicy, StreamRoute};
pub use upstream::{Scheme, Upstream};

/// Instant helper so callers agree on a single clock source.
pub fn now() -> time::OffsetDateTime {
    time::OffsetDateTime::now_utc()
}
