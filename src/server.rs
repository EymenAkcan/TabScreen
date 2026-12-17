use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Context as _};
use base64::Engine as _;
use sha1::{Digest, Sha1};

use crate::hub::{Hub, OutMsg};
use crate::input::{self, MonitorRect};

const INDEX_HTML: &str = include_str!("../web/index.html");

/// Clients currently streaming (tablet `/raw` or browser `/stream`). The display
/// watcher keeps the virtual screen alive only while this is non-zero.
static CLIENTS: AtomicUsize = AtomicUsize::new(0);

pub fn clients() -> usize {
    CLIENTS.load(Ordering::Relaxed)
}

struct ClientGuard;

impl ClientGuard {
    fn new() -> Self {
        CLIENTS.fetch_add(1, Ordering::Relaxed);
        ClientGuard
    }
}

impl Drop for ClientGuard {
    fn drop(&mut self) {
        CLIENTS.fetch_sub(1, Ordering::Relaxed);
    }
}

pub fn run(port: u16, hub: Arc<Hub>, rect: MonitorRect) -> anyhow::Result<()> {
    let listener = TcpListener::bind(("0.0.0.0", port))
        .with_context(|| format!("port {port} is not free"))?;

    for incoming in listener.incoming() {
        let stream = match incoming {
            Ok(s) => s,
            Err(e) => {
                eprintln!("accept failed: {e}");
                continue;
            }
        };
        let hub = hub.clone();
        thread::spawn(move || {
            if let Err(e) = handle_client(stream, hub, rect) {
                // Normal disconnects are not interesting.
                let text = e.to_string();
                if !text.contains("aborted") && !text.contains("10054") {
                    eprintln!("client: {text}");
                }
            }
        });
    }
    Ok(())
}

fn handle_client(mut stream: TcpStream, hub: Arc<Hub>, rect: MonitorRect) -> anyhow::Result<()> {
    stream.set_nodelay(true)?; // no Nagle: latency > throughput here
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;

    let (path, headers) = read_request(&mut stream)?;

    if path == "/" || path == "/index.html" {
        let body = INDEX_HTML.as_bytes();
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes())?;
        stream.write_all(body)?;
        return Ok(());
    }

    if path == "/stream" {
        let key = headers
            .iter()
            .find(|(k, _)| k == "sec-websocket-key")
            .map(|(_, v)| v.clone())
            .ok_or_else(|| anyhow!("missing sec-websocket-key"))?;

        stream.set_read_timeout(None)?;
        handshake(&mut stream, &key)?;
        let _client = ClientGuard::new();
        websocket_session(stream, hub, rect)?;
        return Ok(());
    }

    if path == "/raw" {
        stream.set_read_timeout(None)?;
        let _client = ClientGuard::new();
        raw_session(stream, hub, rect)?;
        return Ok(());
    }

    if path == "/favicon.ico" {
        stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    }

    stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
    Ok(())
}

/// Reads the HTTP request head (we never need a body).
fn read_request(stream: &mut TcpStream) -> anyhow::Result<(String, Vec<(String, String)>)> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];

    loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Err(anyhow!("connection closed during handshake"));
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        if buf.len() > 16 * 1024 {
            return Err(anyhow!("request head too large"));
        }
    }

    let text = String::from_utf8_lossy(&buf);
    let mut lines = text.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .split('?')
        .next()
        .unwrap_or("/")
        .to_string();

    let headers = lines
        .filter_map(|line| {
            let (k, v) = line.split_once(':')?;
            Some((k.trim().to_ascii_lowercase(), v.trim().to_string()))
        })
        .collect();

    Ok((path, headers))
}

fn handshake(stream: &mut TcpStream, key: &str) -> anyhow::Result<()> {
    let mut hasher = Sha1::new();
    hasher.update(key.as_bytes());
    hasher.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let accept = base64::engine::general_purpose::STANDARD.encode(hasher.finalize());

    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()?;
    Ok(())
}

fn write_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) -> io::Result<()> {
    let mut header = [0u8; 10];
    header[0] = 0x80 | opcode;
    let header_len = match payload.len() {
        n if n < 126 => {
            header[1] = n as u8;
            2
        }
        n if n <= u16::MAX as usize => {
            header[1] = 126;
            header[2..4].copy_from_slice(&(n as u16).to_be_bytes());
            4
        }
        n => {
            header[1] = 127;
            header[2..10].copy_from_slice(&(n as u64).to_be_bytes());
            10
        }
    };

    stream.write_all(&header[..header_len])?;
    stream.write_all(payload)?;
    stream.flush()
}

fn websocket_session(
    mut stream: TcpStream,
    hub: Arc<Hub>,
    rect: MonitorRect,
) -> anyhow::Result<()> {
    write_frame(&mut stream, 0x1, hub.cfg().json().as_bytes())?;

    let (rx, keys) = hub.subscribe();
    input::reset_touch();
    for key in keys.iter() {
        write_frame(&mut stream, 0x2, &key.to_ws_message())?;
    }
    if keys.is_empty() {
        hub.request_keyframe();
    }

    // Reader thread: input events, pings, close frames.
    let alive = Arc::new(AtomicBool::new(true));
    let mut reader = stream.try_clone()?;
    let reader_alive = alive.clone();
    let hub_for_reader = hub.clone();
    thread::spawn(move || {
        let result = read_loop(&mut reader, &hub_for_reader, &rect);
        reader_alive.store(false, Ordering::Relaxed);
        if let Err(e) = result {
            let text = e.to_string();
            if !text.contains("aborted") && !text.contains("10054") {
                eprintln!("reader: {text}");
            }
        }
    });

    while alive.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(OutMsg::Frames(frames)) => {
                // The browser client is a single-codec 720p path: only the top
                // slice is meaningful there. The app gets every slice.
                let mut failed = false;
                for frame in frames.iter() {
                    if frame.part == 0
                        && write_frame(&mut stream, 0x2, &frame.to_ws_message()).is_err()
                    {
                        failed = true;
                        break;
                    }
                }
                if failed {
                    break;
                }
            }
            Ok(OutMsg::Text(text)) => {
                if write_frame(&mut stream, 0x1, text.as_bytes()).is_err() {
                    break;
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                if !alive.load(Ordering::Relaxed) {
                    break;
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }
    }

    Ok(())
}

/// Native tabletn stream: plain TCP, no WebSocket framing.
///
/// Server â†’ client packets: `[u8 type][u32 len LE][payload]`
///   type 1 = cfg JSON, type 2 = `[u8 keyflag][u8 part][annex-b]`
/// Client â†’ server: one JSON command per line.
fn raw_session(mut stream: TcpStream, hub: Arc<Hub>, rect: MonitorRect) -> anyhow::Result<()> {
    stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
    )?;
    stream.flush()?;

    write_raw(&mut stream, 1, hub.cfg().json().as_bytes())?;

    let (rx, keys) = hub.subscribe();
    input::reset_touch();
    for key in keys.iter() {
        write_raw(&mut stream, 2, &key.to_raw_message())?;
    }
    if keys.is_empty() {
        hub.request_keyframe();
    }

    let alive = Arc::new(AtomicBool::new(true));
    let mut reader = stream.try_clone()?;
    let reader_alive = alive.clone();
    let hub_for_reader = hub.clone();
    thread::spawn(move || {
        let result = read_lines(&mut reader, &hub_for_reader, &rect);
        reader_alive.store(false, Ordering::Relaxed);
        if let Err(e) = result {
            let text = e.to_string();
            if !text.contains("aborted") && !text.contains("10054") {
                eprintln!("raw reader: {text}");
            }
        }
    });

    while alive.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(OutMsg::Frames(frames)) => {
                let mut failed = false;
                for frame in frames.iter() {
                    if write_raw(&mut stream, 2, &frame.to_raw_message()).is_err() {
                        failed = true;
                        break;
                    }
                }
                if failed {
                    break;
                }
            }
            Ok(OutMsg::Text(text)) => {
                if write_raw(&mut stream, 1, text.as_bytes()).is_err() {
                    break;
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                if !alive.load(Ordering::Relaxed) {
                    break;
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }
    }

    Ok(())
}

fn write_raw(stream: &mut TcpStream, kind: u8, payload: &[u8]) -> io::Result<()> {
    let mut head = [0u8; 5];
    head[0] = kind;
    head[1..5].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    stream.write_all(&head)?;
    stream.write_all(payload)?;
    stream.flush()
}

fn read_lines(stream: &mut TcpStream, hub: &Hub, rect: &MonitorRect) -> anyhow::Result<()> {
    let mut buf = Vec::with_capacity(256);
    let mut chunk = [0u8; 256];
    loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        for &byte in &chunk[..n] {
            if byte == b'\n' {
                let line = String::from_utf8_lossy(&buf).trim().to_string();
                buf.clear();
                if !line.is_empty() {
                    input::handle(&line, rect, hub);
                }
            } else if buf.len() < 4096 {
                buf.push(byte);
            }
        }
    }
}

fn read_loop(stream: &mut TcpStream, hub: &Hub, rect: &MonitorRect) -> anyhow::Result<()> {
    loop {
        let frame = read_frame(stream)?;
        match frame.opcode {
            0x1 | 0x2 => {
                let text = String::from_utf8_lossy(&frame.payload);
                for line in text.lines().filter(|l| !l.trim().is_empty()) {
                    input::handle(line, rect, hub);
                }
            }
            0x8 => return Ok(()),
            0x9 => write_frame(stream, 0xA, &frame.payload)?,
            _ => {}
        }
    }
}

struct WsFrame {
    opcode: u8,
    payload: Vec<u8>,
}

fn read_exact(stream: &mut TcpStream, buf: &mut [u8]) -> anyhow::Result<()> {
    stream.read_exact(buf)?;
    Ok(())
}

fn read_frame(stream: &mut TcpStream) -> anyhow::Result<WsFrame> {
    let mut head = [0u8; 2];
    read_exact(stream, &mut head)?;
    let opcode = head[0] & 0x0f;
    let masked = head[1] & 0x80 != 0;
    let len7 = head[1] & 0x7f;

    let mut len = len7 as u64;
    if len7 == 126 {
        let mut ext = [0u8; 2];
        read_exact(stream, &mut ext)?;
        len = u16::from_be_bytes(ext) as u64;
    } else if len7 == 127 {
        let mut ext = [0u8; 8];
        read_exact(stream, &mut ext)?;
        len = u64::from_be_bytes(ext);
    }

    if len > 1 << 20 {
        return Err(anyhow!("websocket frame too large: {len}"));
    }

    let mut mask = [0u8; 4];
    if masked {
        read_exact(stream, &mut mask)?;
    }

    let mut payload = vec![0u8; len as usize];
    read_exact(stream, &mut payload)?;
    if masked {
        for (i, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[i % 4];
        }
    }

    Ok(WsFrame { opcode, payload })
}
