//! Lock-free/low-overhead runtime copy of non-security-boundary global settings.
//!
//! Updated on server startup and after `PUT /api/settings` so the data plane
//! respects `access_log_enabled`, `anonymize_ip`, `log_retention_days`, and
//! unknown-host behavior without hitting libSQL per request.

use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU8, Ordering};
use std::sync::RwLock;

use crate::store::settings::{AppSettings, UnknownHostBehavior};

const MODE_NOT_FOUND: u8 = 0;
const MODE_UNAVAILABLE: u8 = 1;
const MODE_REDIRECT: u8 = 2;

/// Shared snapshot of operator-editable runtime settings.
pub struct RuntimeSettings {
    access_log_enabled: AtomicBool,
    anonymize_ip: AtomicBool,
    log_retention_days: AtomicU16,
    unknown_host_mode: AtomicU8,
    default_redirect_url: RwLock<String>,
}

impl Default for RuntimeSettings {
    fn default() -> Self {
        Self::from_settings(&AppSettings::default())
    }
}

impl RuntimeSettings {
    /// Initialize from persisted [`AppSettings`].
    pub fn from_settings(settings: &AppSettings) -> Self {
        Self {
            access_log_enabled: AtomicBool::new(settings.access_log_enabled),
            anonymize_ip: AtomicBool::new(settings.anonymize_ip),
            log_retention_days: AtomicU16::new(settings.log_retention_days),
            unknown_host_mode: AtomicU8::new(encode_mode(settings.default_unknown_host)),
            default_redirect_url: RwLock::new(settings.default_redirect_url.trim().to_string()),
        }
    }

    /// Apply updated [`AppSettings`] atomically after persistence succeeds.
    pub fn apply(&self, settings: &AppSettings) {
        self.access_log_enabled
            .store(settings.access_log_enabled, Ordering::Relaxed);
        self.anonymize_ip
            .store(settings.anonymize_ip, Ordering::Relaxed);
        self.log_retention_days
            .store(settings.log_retention_days, Ordering::Relaxed);
        self.unknown_host_mode
            .store(encode_mode(settings.default_unknown_host), Ordering::Relaxed);
        if let Ok(mut guard) = self.default_redirect_url.write() {
            guard.clear();
            guard.push_str(settings.default_redirect_url.trim());
        }
    }

    /// Whether structured proxy access events should be persisted.
    pub fn access_log_enabled(&self) -> bool {
        self.access_log_enabled.load(Ordering::Relaxed)
    }

    /// Whether client IPs should be masked (`/24` IPv4, `/48` IPv6) before storage.
    pub fn anonymize_ip(&self) -> bool {
        self.anonymize_ip.load(Ordering::Relaxed)
    }

    /// Retention period in days for `access_events`.
    pub fn log_retention_days(&self) -> u16 {
        self.log_retention_days.load(Ordering::Relaxed).clamp(1, 365)
    }

    /// Current unknown-host behavior and optional redirect base URL.
    pub fn unknown_host_action(&self) -> (UnknownHostBehavior, String) {
        let mode = match self.unknown_host_mode.load(Ordering::Relaxed) {
            MODE_UNAVAILABLE => UnknownHostBehavior::Unavailable,
            MODE_REDIRECT => UnknownHostBehavior::Redirect,
            _ => UnknownHostBehavior::NotFound,
        };
        let url = self
            .default_redirect_url
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();
        (mode, url)
    }
}

const fn encode_mode(mode: UnknownHostBehavior) -> u8 {
    match mode {
        UnknownHostBehavior::NotFound => MODE_NOT_FOUND,
        UnknownHostBehavior::Unavailable => MODE_UNAVAILABLE,
        UnknownHostBehavior::Redirect => MODE_REDIRECT,
    }
}
