//! Global Gravoxy settings stored in libSQL (non-security-boundary defaults).

use anyhow::{Context, Result};
use gravoxy_core::error::{invalid, Code, Error};
use libsql::Connection;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::audit::{insert_audit_tx, AuditEntry};
use super::ts;

/// ACME Let's Encrypt directory environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcmeDirectory {
    #[default]
    Production,
    Staging,
}

impl AcmeDirectory {
    pub const fn directory_url(self) -> &'static str {
        match self {
            Self::Production => "https://acme-v02.api.letsencrypt.org/directory",
            Self::Staging => "https://acme-staging-v02.api.letsencrypt.org/directory",
        }
    }
}

/// Default response when an unknown HTTP(S) host hits the public proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownHostBehavior {
    #[default]
    NotFound,
    Unavailable,
    Redirect,
}

/// UI color scheme preference default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

/// Persisted global application settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub acme_directory: AcmeDirectory,
    pub acme_email: String,
    pub auto_renew_enabled: bool,
    pub renew_days_before_expiry: u16,
    pub default_unknown_host: UnknownHostBehavior,
    pub default_redirect_url: String,
    pub access_log_enabled: bool,
    pub anonymize_ip: bool,
    pub log_retention_days: u16,
    pub default_theme: ThemePreference,
    pub webhook_url: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            acme_directory: AcmeDirectory::Production,
            acme_email: String::new(),
            auto_renew_enabled: true,
            renew_days_before_expiry: 30,
            default_unknown_host: UnknownHostBehavior::NotFound,
            default_redirect_url: String::new(),
            access_log_enabled: true,
            anonymize_ip: false,
            log_retention_days: 14,
            default_theme: ThemePreference::System,
            webhook_url: String::new(),
        }
    }
}

impl AppSettings {
    pub fn validate(&self) -> Result<(), Error> {
        if !self.acme_email.trim().is_empty() && !self.acme_email.contains('@') {
            return Err(invalid("ACME contact email must be a valid email address"));
        }
        if self.renew_days_before_expiry == 0 || self.renew_days_before_expiry > 85 {
            return Err(invalid("renewal window must be between 1 and 85 days"));
        }
        if self.log_retention_days == 0 || self.log_retention_days > 365 {
            return Err(invalid("log retention must be between 1 and 365 days"));
        }
        if !self.webhook_url.trim().is_empty() && !self.webhook_url.trim().starts_with("https://") {
            return Err(invalid("webhook URL must start with https://"));
        }
        if self.default_unknown_host == UnknownHostBehavior::Redirect {
            let url = self.default_redirect_url.trim();
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err(invalid(
                    "default redirect URL must start with http:// or https://",
                ));
            }
        }
        Ok(())
    }
}

const SETTINGS_KEY: &str = "global";

pub async fn load_settings(conn: &Connection) -> Result<AppSettings> {
    let mut rows = conn
        .query(
            "SELECT value_json FROM settings WHERE key = ?1",
            libsql::params![SETTINGS_KEY],
        )
        .await
        .context("select settings")?;
    let Some(row) = rows.next().await? else {
        return Ok(AppSettings::default());
    };
    let raw: String = row.get(0)?;
    let parsed: AppSettings = serde_json::from_str(&raw).context("decode settings")?;
    Ok(parsed)
}

pub async fn save_settings(
    conn: &Connection,
    settings: &AppSettings,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> std::result::Result<(), Error> {
    settings.validate()?;
    let encoded = serde_json::to_string(settings)
        .map_err(|err| Error::new(Code::Internal, err.to_string()))?;
    let stamp = ts(at).map_err(|_| Error::new(Code::Internal, "timestamp format failed"))?;

    let tx = conn
        .transaction()
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot begin settings transaction"))?;
    tx.execute(
        "INSERT INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        libsql::params![SETTINGS_KEY, encoded, stamp],
    )
    .await
    .map_err(|_| Error::new(Code::Internal, "cannot save settings"))?;

    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "settings.update",
            outcome: "success",
            detail: &format!(
                "auto_renew={} log_days={}",
                settings.auto_renew_enabled, settings.log_retention_days
            ),
            at,
        },
    )
    .await
    .map_err(|_| Error::new(Code::Internal, "cannot audit settings"))?;
    tx.commit()
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot commit settings"))?;
    Ok(())
}
