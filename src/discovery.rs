use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::hub::Hub;

pub const DISCOVERY_PORT: u16 = 8100;

/// Answers UDP probes from the tablet app so the user never has to type an IP.
///
/// The tablet broadcasts `TABSCREEN?` to 255.255.255.255:8100 and gets JSON
/// back: `{"t":"tabscreen","ip":"...","port":8099,"w":1152,"h":720,"fps":60}`.
pub fn spawn(stream_port: u16, hub: Arc<Hub>) {
    thread::spawn(move || {
        let socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("discovery disabled (udp {DISCOVERY_PORT}): {e}");
                return;
            }
        };
        let _ = socket.set_broadcast(true);
        let _ = socket.set_read_timeout(Some(Duration::from_secs(2)));

        let mut buf = [0u8; 512];
        loop {
            let (n, from) = match socket.recv_from(&mut buf) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let text = String::from_utf8_lossy(&buf[..n]);
            if !text.contains("TABSCREEN?") {
                continue;
            }

            let cfg = hub.cfg();
            // The address must be the one this tablet reached us on: a VPN or
            // a second NIC can make the default-route address useless.
            let ip = ip_towards(from)
                .map(|ip| ip.to_string())
                .unwrap_or_default();
            let name = host_name();
            let reply = serde_json::json!({
                "t": "tabscreen",
                "name": name,
                "ip": ip,
                "port": stream_port,
                "w": cfg.width,
                "h": cfg.height,
                "fps": cfg.fps,
                "bitrate": cfg.bitrate,
            })
            .to_string();
            let _ = socket.send_to(reply.as_bytes(), from);
        }
    });
}

/// Shown in the tablet's device list (like spacedesk shows the PC name).
fn host_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "PC".to_string())
}

/// Local IPv4 address the OS would use to reach `peer`. UDP connect does not
/// send anything; it only lets the routing table pick the interface.
fn ip_towards(peer: SocketAddr) -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect(peer).ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(addr) => Some(*addr.ip()),
        _ => None,
    }
}
