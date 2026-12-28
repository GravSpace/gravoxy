//! TCP (Pingora `TransportConnector`) and UDP stream forwarding supervisor reconciled from active snapshots.
//!
//! TCP listens via Tokio so stream ports can hot-reload on revision activation (Pingora's `Server`
//! binds listeners strictly before `run_forever()`), while outbound TCP connections use Pingora's
//! `TransportConnector` + `BasicPeer`. UDP stays on Tokio `UdpSocket` (Pingora has no UDP transport).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gravoxy_core::stream::StreamRoute;
use pingora::connectors::TransportConnector;
use pingora::protocols::l4::socket::SocketAddr as PingoraSocketAddr;
use pingora::upstreams::peer::{BasicPeer, PeerOptions};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::runtime_policy::RuntimePolicy;

use super::dns_cache::resolve_and_check;
use super::log_sink::LogSink;

struct RunningGroup {
    stop_tx: watch::Sender<bool>,
    handles: Vec<JoinHandle<()>>,
}

/// Manages active TCP/UDP listener tasks and replaces them cleanly on activation.
#[derive(Default)]
pub struct StreamSupervisor {
    active: Mutex<Option<RunningGroup>>,
}

impl StreamSupervisor {
    /// Stop previous stream listeners and bind all enabled streams in `routes`.
    pub fn reconcile(
        &self,
        routes: Vec<StreamRoute>,
        runtime_policy: Arc<RuntimePolicy>,
        logs: LogSink,
    ) {
        let prev = self.active.lock().ok().and_then(|mut g| g.take());
        if let Some(group) = prev {
            let _ = group.stop_tx.send(true);
            for handle in group.handles {
                handle.abort();
            }
        }

        if routes.is_empty() {
            return;
        }

        let (stop_tx, stop_rx) = watch::channel(false);
        let tcp_connector = Arc::new(TransportConnector::new(None));
        let mut handles = Vec::new();
        for route in routes.into_iter().filter(|r| r.enabled) {
            if route.tcp {
                handles.push(tokio::spawn(run_tcp_stream(
                    route.clone(),
                    Arc::clone(&runtime_policy),
                    Arc::clone(&tcp_connector),
                    logs.clone(),
                    stop_rx.clone(),
                )));
            }
            if route.udp {
                handles.push(tokio::spawn(run_udp_stream(
                    route,
                    Arc::clone(&runtime_policy),
                    logs.clone(),
                    stop_rx.clone(),
                )));
            }
        }
        if let Ok(mut guard) = self.active.lock() {
            *guard = Some(RunningGroup { stop_tx, handles });
        }
    }

    /// Shut down all active stream listeners cleanly.
    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.active.lock() {
            if let Some(group) = guard.take() {
                let _ = group.stop_tx.send(true);
                for handle in group.handles {
                    handle.abort();
                }
            }
        }
    }
}

async fn run_tcp_stream(
    route: StreamRoute,
    runtime_policy: Arc<RuntimePolicy>,
    connector: Arc<TransportConnector>,
    logs: LogSink,
    mut stop: watch::Receiver<bool>,
) {
    let bind_addr: SocketAddr = ([0, 0, 0, 0], route.listen_port).into();
    let listener = match TcpListener::bind(bind_addr).await {
        Ok(l) => l,
        Err(err) => {
            logs.record("stream", "error", &format!("stream tcp :{} bind failed: {err}", route.listen_port));
            return;
        }
    };
    let conn_limit = Arc::new(tokio::sync::Semaphore::new(1024));
    logs.record("stream", "info", &format!("stream tcp listening on :{} (pingora connector)", route.listen_port));

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((mut inbound, peer)) = accepted else { continue };
                let Ok(permit) = Arc::clone(&conn_limit).try_acquire_owned() else {
                    logs.record("stream", "warn", &format!("stream tcp :{} connection cap reached (peer={peer})", route.listen_port));
                    continue;
                };
                let route = route.clone();
                let runtime_policy = Arc::clone(&runtime_policy);
                let connector = Arc::clone(&connector);
                let logs = logs.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let policy = runtime_policy.upstream_policy();
                    let Ok(addrs) =
                        resolve_and_check(&policy, &route.upstream_host, route.upstream_port).await
                    else {
                        logs.record("stream", "warn", &format!("stream tcp :{} upstream denied (peer={peer})", route.listen_port));
                        return;
                    };
                    let Some(&target_addr) = addrs.first() else {
                        return;
                    };
                    let mut upstream_peer = BasicPeer {
                        _address: PingoraSocketAddr::Inet(target_addr),
                        sni: String::new(),
                        options: PeerOptions::new(),
                    };
                    upstream_peer.options.connection_timeout = Some(Duration::from_secs(10));
                    upstream_peer.options.idle_timeout = Some(Duration::from_secs(60));
                    let Ok(mut outbound) = connector.new_stream(&upstream_peer).await else {
                        return;
                    };
                    let _ = tokio::time::timeout(
                        Duration::from_secs(300),
                        tokio::io::copy_bidirectional(&mut inbound, &mut outbound),
                    ).await;
                    tracing::debug!(port = route.listen_port, %peer, "tcp stream closed");
                });
            }
            _ = stop.changed() => {
                if *stop.borrow() {
                    return;
                }
            }
        }
    }
}

type UdpPeerMap = Arc<Mutex<HashMap<SocketAddr, (Arc<UdpSocket>, Instant)>>>;

async fn run_udp_stream(
    route: StreamRoute,
    runtime_policy: Arc<RuntimePolicy>,
    logs: LogSink,
    mut stop: watch::Receiver<bool>,
) {
    let bind_addr: SocketAddr = ([0, 0, 0, 0], route.listen_port).into();
    let Ok(sock) = UdpSocket::bind(bind_addr).await else {
        logs.record("stream", "error", &format!("stream udp :{} bind failed", route.listen_port));
        return;
    };
    let sock = Arc::new(sock);
    let peers: UdpPeerMap = Arc::new(Mutex::new(HashMap::new()));
    let mut buf = vec![0u8; 65_535];

    loop {
        tokio::select! {
            recv = sock.recv_from(&mut buf) => {
                let Ok((n, peer)) = recv else { continue };
                let existing = peers.lock().ok().and_then(|mut m| {
                    let entry = m.get_mut(&peer)?;
                    if entry.1.elapsed() > Duration::from_secs(60) {
                        m.remove(&peer);
                        return None;
                    }
                    entry.1 = Instant::now();
                    Some(Arc::clone(&entry.0))
                });
                let up_sock = if let Some(s) = existing {
                    s
                } else {
                    let policy = runtime_policy.upstream_policy();
                    let Ok(addrs) =
                        resolve_and_check(&policy, &route.upstream_host, route.upstream_port).await
                    else {
                        continue;
                    };
                    let Some(&target_addr) = addrs.first() else { continue };
                    let Ok(s) = UdpSocket::bind("0.0.0.0:0").await else { continue };
                    if s.connect(target_addr).await.is_err() {
                        continue;
                    }
                    let s = Arc::new(s);
                    if let Ok(mut guard) = peers.lock() {
                        if guard.len() >= 256 {
                            if let Some(oldest_peer) = guard
                                .iter()
                                .min_by_key(|(_, (_, seen))| *seen)
                                .map(|(addr, _)| *addr)
                            {
                                guard.remove(&oldest_peer);
                            }
                        }
                        guard.insert(peer, (Arc::clone(&s), Instant::now()));
                    }
                    let down = Arc::clone(&sock);
                    let up = Arc::clone(&s);
                    tokio::spawn(async move {
                        let mut reply = vec![0u8; 65_535];
                        while let Ok(Ok(len)) = tokio::time::timeout(
                            Duration::from_secs(60),
                            up.recv(&mut reply),
                        ).await {
                            let _ = down.send_to(&reply[..len], peer).await;
                        }
                    });
                    s
                };
                let _ = up_sock.send(&buf[..n]).await;
            }
            _ = stop.changed() => {
                if *stop.borrow() {
                    return;
                }
            }
        }
    }
}
