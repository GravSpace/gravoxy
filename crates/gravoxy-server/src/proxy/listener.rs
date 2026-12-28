//! TCP listener loop with optional strict HTTP-only / TLS-only separation.

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Context, Result};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio::sync::watch;

use super::{serve_http, ProxyState};

/// Protocol acceptance mode for a proxy listener.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerMode {
    /// Multiplex plaintext HTTP and TLS on one port (default when no dedicated TLS listener is set).
    Auto,
    /// Accept plaintext HTTP only; drop connections that begin with a TLS ClientHello.
    HttpOnly,
    /// Accept TLS only; drop connections that do not begin with a TLS ClientHello.
    TlsOnly,
}

fn looks_like_tls(first_byte: u8) -> bool {
    first_byte == 0x16
}

fn resolve_protocol(mode: ListenerMode, first_byte: u8) -> Option<bool> {
    let is_tls = looks_like_tls(first_byte);
    match mode {
        ListenerMode::Auto => Some(is_tls),
        ListenerMode::HttpOnly => (!is_tls).then_some(false),
        ListenerMode::TlsOnly => is_tls.then_some(true),
    }
}

/// Run a listener in [`ListenerMode::Auto`] mode until `shutdown` fires.
#[allow(dead_code)]
pub async fn serve(
    addr: SocketAddr,
    state: ProxyState,
    shutdown: watch::Receiver<bool>,
) -> Result<()> {
    serve_with_mode(addr, state, ListenerMode::Auto, shutdown).await
}

/// Run a proxy listener with the requested protocol mode until `shutdown` fires.
pub async fn serve_with_mode(
    addr: SocketAddr,
    state: ProxyState,
    mode: ListenerMode,
    mut shutdown: watch::Receiver<bool>,
) -> Result<()> {
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("bind proxy listener {addr}"))?;
    let max_conns = Arc::new(tokio::sync::Semaphore::new(2048));
    tracing::info!(%addr, ?mode, max_connections = 2048, "proxy listener ready");

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((stream, peer)) = accepted else { continue };
                let Ok(permit) = Arc::clone(&max_conns).try_acquire_owned() else {
                    tracing::warn!(%peer, %addr, "proxy connection limit reached");
                    continue;
                };
                let state = state.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    if let Err(err) = handle_connection(stream, peer, state, mode).await {
                        tracing::debug!(error = %err, %peer, "connection ended with an error");
                    }
                });
            }
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::info!(%addr, ?mode, "proxy listener shutting down");
                    return Ok(());
                }
            }
        }
    }
}

async fn handle_connection(
    stream: tokio::net::TcpStream,
    peer: SocketAddr,
    state: ProxyState,
    mode: ListenerMode,
) -> Result<()> {
    let mut probe = [0u8; 1];
    let n = stream.peek(&mut probe).await.context("peek connection")?;
    if n == 0 {
        return Ok(());
    }

    let Some(is_tls) = resolve_protocol(mode, probe[0]) else {
        tracing::debug!(%peer, ?mode, first_byte = probe[0], "rejected unexpected protocol on listener");
        return Ok(());
    };

    if is_tls {
        let Some(resolver) = state.tls.clone() else {
            return Ok(());
        };
        let config = crate::tls_listener::server_config(resolver)?;
        let acceptor = tokio_rustls::TlsAcceptor::from(config);
        let tls_stream = match acceptor.accept(stream).await {
            Ok(stream) => stream,
            Err(err) => {
                tracing::debug!(error = %err, %peer, "TLS handshake refused");
                return Ok(());
            }
        };
        let sni = tls_stream.get_ref().1.server_name().map(str::to_string);
        serve_http(TokioIo::new(tls_stream), peer, state, true, sni).await
    } else {
        serve_http(TokioIo::new(stream), peer, state, false, None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_protocol_should_enforce_listener_modes() {
        // 0x16 = TLS Handshake record; b'G' = plaintext HTTP GET
        assert_eq!(resolve_protocol(ListenerMode::Auto, 0x16), Some(true));
        assert_eq!(resolve_protocol(ListenerMode::Auto, b'G'), Some(false));

        assert_eq!(resolve_protocol(ListenerMode::HttpOnly, b'G'), Some(false));
        assert_eq!(resolve_protocol(ListenerMode::HttpOnly, 0x16), None);

        assert_eq!(resolve_protocol(ListenerMode::TlsOnly, 0x16), Some(true));
        assert_eq!(resolve_protocol(ListenerMode::TlsOnly, b'G'), None);
    }
}
