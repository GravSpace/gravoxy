//! TCP and UDP stream forwarding supervisor reconciled from active snapshots.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gravoxy_core::stream::StreamRoute;
use gravoxy_core::UpstreamPolicy;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::forward::resolve_and_check;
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
        policy: Arc<UpstreamPolicy>,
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
        let mut handles = Vec::new();
        for route in routes.into_iter().filter(|r| r.enabled) {
            if route.tcp {
                handles.push(tokio::spawn(run_tcp_stream(
                    route.clone(),
                    Arc::clone(&policy),
                    logs.clone(),
                    stop_rx.clone(),
                )));
            }
            if route.udp {
                handles.push(tokio::spawn(run_udp_stream(
                    route,
                    Arc::clone(&policy),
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
    policy: Arc<UpstreamPolicy>,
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
    logs.record("stream", "info", &format!("stream tcp listening on :{}", route.listen_port));

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((mut inbound, peer)) = accepted else { continue };
                let route = route.clone();
                let policy = Arc::clone(&policy);
                let logs = logs.clone();
                tokio::spawn(async move {
                    if resolve_and_check(&policy, &route.upstream_host, route.upstream_port)
                        .await
                        .is_err()
                    {
                        logs.record("stream", "warn", &format!("stream tcp :{} upstream denied", route.listen_port));
                        return;
                    }
                    let target = format!("{}:{}", route.upstream_host, route.upstream_port);
                    let Ok(Ok(mut outbound)) = tokio::time::timeout(
                        Duration::from_secs(10),
                        TcpStream::connect(&target),
                    ).await else {
                        return;
                    };
                    let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
                    let _ = peer;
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

async fn run_udp_stream(
    route: StreamRoute,
    policy: Arc<UpstreamPolicy>,
    logs: LogSink,
    mut stop: watch::Receiver<bool>,
) {
    let bind_addr: SocketAddr = ([0, 0, 0, 0], route.listen_port).into();
    let Ok(sock) = UdpSocket::bind(bind_addr).await else {
        logs.record("stream", "error", &format!("stream udp :{} bind failed", route.listen_port));
        return;
    };
    let sock = Arc::new(sock);
    let peers: Arc<Mutex<HashMap<SocketAddr, Arc<UdpSocket>>>> =
        Arc::new(Mutex::new(HashMap::new()));
    let mut buf = vec![0u8; 65_535];

    loop {
        tokio::select! {
            recv = sock.recv_from(&mut buf) => {
                let Ok((n, peer)) = recv else { continue };
                if resolve_and_check(&policy, &route.upstream_host, route.upstream_port)
                    .await
                    .is_err()
                {
                    continue;
                }
                let existing = peers.lock().ok().and_then(|m| m.get(&peer).cloned());
                let up_sock = if let Some(s) = existing {
                    s
                } else {
                    let Ok(s) = UdpSocket::bind("0.0.0.0:0").await else { continue };
                    let target = format!("{}:{}", route.upstream_host, route.upstream_port);
                    if s.connect(&target).await.is_err() {
                        continue;
                    }
                    let s = Arc::new(s);
                    if let Ok(mut guard) = peers.lock() {
                        if guard.len() > 256 {
                            guard.clear();
                        }
                        guard.insert(peer, Arc::clone(&s));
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
