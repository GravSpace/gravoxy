//! Structured in-memory ring buffer and non-blocking daily log writer.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use time::OffsetDateTime;
use tokio::sync::mpsc;

const MAX_BUFFER: usize = 600;

/// Single redacted log record exposed to `/api/logs`.
#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub stream: String,
    pub level: String,
    pub message: String,
}

#[derive(Clone)]
pub struct LogSink {
    buffer: Arc<Mutex<VecDeque<LogEntry>>>,
    file_tx: Option<mpsc::Sender<String>>,
}

impl Default for LogSink {
    fn default() -> Self {
        Self {
            buffer: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_BUFFER))),
            file_tx: None,
        }
    }
}

impl LogSink {
    /// Initialize a log sink backed by a bounded ring buffer and async file writer.
    pub fn with_dir(logs_dir: PathBuf) -> Self {
        let (tx, mut rx) = mpsc::channel::<String>(256);
        tokio::spawn(async move {
            let _ = tokio::fs::create_dir_all(&logs_dir).await;
            while let Some(line) = rx.recv().await {
                let day = OffsetDateTime::now_utc().date();
                let path = logs_dir.join(format!("gravoxy-{day}.log"));
                if let Ok(mut file) = tokio::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .await
                {
                    use tokio::io::AsyncWriteExt;
                    let _ = file.write_all(line.as_bytes()).await;
                    let _ = file.write_all(b"\n").await;
                }
            }
        });
        Self {
            buffer: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_BUFFER))),
            file_tx: Some(tx),
        }
    }

    /// Record a log entry without blocking the caller.
    pub fn record(&self, stream: &str, level: &str, message: &str) {
        let now = OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        let clean_msg = redact_sensitive(message);
        let entry = LogEntry {
            timestamp: now.clone(),
            stream: stream.to_string(),
            level: level.to_string(),
            message: clean_msg.clone(),
        };

        if let Ok(mut guard) = self.buffer.lock() {
            if guard.len() >= MAX_BUFFER {
                guard.pop_front();
            }
            guard.push_back(entry);
        }

        if let Some(tx) = &self.file_tx {
            let line = format!("{now} [{stream}] [{level}] {clean_msg}");
            let _ = tx.try_send(line);
        }
    }

    /// Query recent log entries, newest first.
    pub fn query(
        &self,
        stream: Option<&str>,
        level: Option<&str>,
        search: Option<&str>,
        limit: usize,
    ) -> Vec<LogEntry> {
        let stream_f = stream.map(str::trim).filter(|s| !s.is_empty() && *s != "all");
        let level_f = level.map(str::trim).filter(|s| !s.is_empty() && *s != "all");
        let q_f = search
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase);

        let Ok(guard) = self.buffer.lock() else {
            return Vec::new();
        };
        guard
            .iter()
            .rev()
            .filter(|e| stream_f.is_none_or(|s| e.stream == s))
            .filter(|e| level_f.is_none_or(|l| e.level == l))
            .filter(|e| {
                q_f.as_ref().is_none_or(|q| {
                    e.message.to_ascii_lowercase().contains(q)
                        || e.stream.to_ascii_lowercase().contains(q)
                })
            })
            .take(limit.clamp(1, MAX_BUFFER))
            .cloned()
            .collect()
    }
}

fn redact_sensitive(input: &str) -> String {
    let mut out = input.to_string();
    for needle in ["authorization=", "cookie=", "x-csrf-token=", "password="] {
        let mut search_from = 0;
        while let Some(rel) = out[search_from..].to_ascii_lowercase().find(needle) {
            let start = search_from + rel + needle.len();
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '&' | ';' | ','))
                .map(|off| start + off)
                .unwrap_or(out.len());
            out.replace_range(start..end, "[REDACTED]");
            search_from = start + "[REDACTED]".len();
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn log_sink_should_filter_and_redact() {
        let sink = LogSink::default();
        sink.record("proxy", "info", "GET app.example.com -> 200");
        sink.record("admin", "warn", "login failed authorization=secret123 user=alice");
        let proxy_only = sink.query(Some("proxy"), None, None, 10);
        assert_eq!(proxy_only.len(), 1);
        let admin_only = sink.query(Some("admin"), None, None, 10);
        assert_eq!(admin_only[0].message, "login failed authorization=[REDACTED] user=alice");
        assert!(!admin_only[0].message.contains("secret123"));
    }
}
