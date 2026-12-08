//! Typed identifiers.
//!
//! Every entity gets its own newtype so a revision id can never be passed where
//! a certificate id is expected. Validation happens on construction, which means
//! an id from a URL is rejected before it reaches a query.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::{invalid, Result};

macro_rules! typed_id {
    ($name:ident, $prefix:literal, $label:literal) => {
        #[doc = concat!("Identifier for a ", $label, ".")]
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// Prefix shared by every value of this type.
            pub const PREFIX: &'static str = $prefix;

            #[doc = concat!("Validate an existing ", $label, " id.")]
            ///
            /// # Errors
            /// Returns 422 when the value is empty, too long, or does not start
            /// with the type's prefix.
            pub fn new(raw: impl Into<String>) -> Result<Self> {
                let value = raw.into();
                if !value.starts_with($prefix) {
                    return Err(invalid(concat!($label, " id has the wrong prefix")));
                }
                if value.len() > 64 {
                    return Err(invalid(concat!($label, " id is too long")));
                }
                if value.len() <= $prefix.len() {
                    return Err(invalid(concat!($label, " id is missing its body")));
                }
                // Bodies are hex from uuid or a test fixture; keep the alphabet
                // tight so an id can never smuggle SQL or a path separator.
                let body = &value[$prefix.len()..];
                if !body
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() || b == b'_' || b == b'-')
                {
                    return Err(invalid(concat!($label, " id contains invalid characters")));
                }
                Ok(Self(value))
            }

            /// Borrow the stored value.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl TryFrom<String> for $name {
            type Error = crate::error::Error;

            fn try_from(value: String) -> Result<Self> {
                Self::new(value)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

typed_id!(RevisionId, "rev_", "revision");
typed_id!(CertificateId, "cert_", "certificate");
typed_id!(HostId, "host_", "proxy host");
typed_id!(AuditId, "aud_", "audit event");
typed_id!(UserId, "usr_", "user");
typed_id!(AccessListId, "acl_", "access list");
typed_id!(StreamId, "stm_", "stream");
typed_id!(CredentialId, "crd_", "credential");

impl RevisionId {
    /// Mint an id from a fresh UUIDv4 body.
    pub fn generate() -> Self {
        Self(format!("rev_{}", uuid_hex()))
    }
}

impl CertificateId {
    /// Mint an id from a fresh UUIDv4 body.
    pub fn generate() -> Self {
        Self(format!("cert_{}", uuid_hex()))
    }
}

impl HostId {
    /// Mint an id from a fresh UUIDv4 body.
    pub fn generate() -> Self {
        Self(format!("host_{}", uuid_hex()))
    }
}

impl AuditId {
    /// Mint an id from a fresh UUIDv4 body.
    pub fn generate() -> Self {
        Self(format!("aud_{}", uuid_hex()))
    }
}

impl UserId {
    /// Mint an id from a fresh UUIDv4 body.
    pub fn generate() -> Self {
        Self(format!("usr_{}", uuid_hex()))
    }
}

impl AccessListId {
    /// Mint an id from a fresh UUIDv4 body.
    pub fn generate() -> Self {
        Self(format!("acl_{}", uuid_hex()))
    }
}

impl StreamId {
    /// Mint an id from a fresh UUIDv4 body.
    pub fn generate() -> Self {
        Self(format!("stm_{}", uuid_hex()))
    }
}

impl CredentialId {
    /// Mint an id from a fresh UUIDv4 body.
    pub fn generate() -> Self {
        Self(format!("crd_{}", uuid_hex()))
    }
}

/// Random hex body without pulling a uuid dependency into the domain crate.
fn uuid_hex() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::error::Code;

    #[test]
    fn revision_id_should_reject_certificate_prefix() {
        let err = RevisionId::new("cert_abc123").unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
    }

    #[test]
    fn revision_id_should_accept_valid_value() {
        let id = RevisionId::new("rev_0123456789abcdef").unwrap_or_else(|_| unreachable!());
        assert_eq!(id.as_str(), "rev_0123456789abcdef");
    }

    #[test]
    fn id_should_reject_bare_prefix() {
        assert!(RevisionId::new("rev_").is_err());
    }

    #[test]
    fn id_should_reject_sql_payload() {
        assert!(RevisionId::new("rev_1' OR 1=1--").is_err());
    }

    #[test]
    fn id_should_reject_path_separator() {
        assert!(CertificateId::new("cert_../../etc/passwd").is_err());
    }

    #[test]
    fn generated_ids_should_round_trip() {
        let id = RevisionId::generate();
        assert!(RevisionId::new(id.as_str()).is_ok());
    }

    #[test]
    fn types_should_not_interchange() {
        // Compile-time guarantee expressed as a runtime check that the prefixes
        // really differ; a future refactor that collapses them fails here.
        assert_ne!(RevisionId::PREFIX, CertificateId::PREFIX);
        assert_ne!(HostId::PREFIX, AuditId::PREFIX);
    }
}
