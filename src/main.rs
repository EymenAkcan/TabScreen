mod capture;
mod discovery;
mod displays;
mod encode;
mod frame;
mod hub;
mod input;
mod server;
mod usb;

use std::net::{Ipv4Addr, UdpSocket};
use std::sync::Arc;
use std::thread;

use clap::Parser;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Console::GetConsoleWindow;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
use windows_capture::monitor::Monitor;

use crate::frame::{Cfg, FrameSlot};
use crate::hub::Hub;

fn find_vdd() -> anyhow::Result<Option<Monitor>> {
    Ok(Monitor::enumerate()?.into_iter().find(|m| {
        m.name()
            .map(|n| n.to_ascii_lowercase().contains("vdd"))
            .unwrap_or(false)
    }))
}

/// True when the virtual display driver is installed (its files are deployed
/// by tools\vdd-install.ps1). Right after logon the driver can take a while to
/// bring its monitor up; without the driver there is nothing to wait for.
fn vdd_driver_present() -> bool {
    std::path::Path::new("C:\\ProgramData\\screen-vdd").is_dir()
}

/// Stream a Windows monitor to an old Android tablet (app or browser).
#[derive(Parser, Debug, Clone)]
#[command(name = "tabscreen", version, about)]
struct Args {    /// Monitor index, 1-based (0 = auto: virtual VDD monitor, else primary)
    #[arg(long, default_value_t = 0)]
    monitor: usize,

    /// Stream width in pixels
    #[arg(long, default_value_t = 1280)]
    width: u32,

    /// Stream height; 0 = keep the monitor aspect ratio. Above 720 the picture is sliced
    #[arg(long, default_value_t = 800)]
    height: u32,

    /// List monitors and exit
    #[arg(long)]
    list_monitors: bool,

    /// Target frame rate (capped at 30 for sliced pictures, 40 for one slice)
    #[arg(long, default_value_t = 30)]
    fps: u32,

    /// H.264 bitrate in bits per second
    #[arg(long, default_value_t = 16_000_000)]
    bitrate: u32,

    /// HTTP/WebSocket port
    #[arg(long, default_value_t = 8099)]
    port: u16,

    /// Do not composite the mouse cursor into the stream
    #[arg(long)]
    no_cursor: bool,

    /// Disable the UDP LAN discovery responder (port 8100)
    #[arg(long)]
    no_discover: bool,

    /// Do not open the app automatically when a tablet is plugged in over USB
    #[arg(long)]
    no_usb: bool,

    /// Keep the virtual screen attached while the tablet is away (primary screen
    /// blinks briefly on each topology change, so this is the opt-out)
    #[arg(long)]
    keep_display: bool,

    /// Hide the console window (used by the logon autostart shortcut)
    #[arg(long, hide = true)]
    hidden: bool,
}

fn lan_ip() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    match socket.local_addr().ok()? {
        std::net::SocketAddr::V4(addr) => Some(*addr.ip()),
        _ => None,
    }
}

fn target_size(src_w: u32, src_h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let width = src_w.min(max_w).max(16) & !1;
    let height = if max_h > 0 {
        max_h.max(16) & !1
    } else {
        ((src_h as u64 * width as u64 / src_w.max(1) as u64) as u32).max(16) & !1
    };
    (width, height)
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    if args.hidden {
        // Started by the logon shortcut: no console window, it is a background
        // server. The window still exists, so hiding it keeps the process alive
        // (unlike FreeConsole, which would break println and the logon session).
        unsafe {
            let hwnd = GetConsoleWindow();
            if !hwnd.is_invalid() {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    if args.list_monitors {
        for monitor in Monitor::enumerate()? {
            let name = monitor.name().unwrap_or_default();
            println!(
                "#{}  {}x{}  {}Hz  {}",
                monitor.index()?,
                monitor.width()?,
                monitor.height()?,
                monitor.refresh_rate()?,
                name
            );
        }
        return Ok(());
    }

    unsafe {
        // Physical pixel coordinates everywhere: DXGI frames and SendInput agree.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // One server per user session: a second copy would fight over the port and
    // over the display watcher (attach/detach flapping).
    let _single_instance = unsafe {
        let name: Vec<u16> = "Local\\TabScreenServer\0".encode_utf16().collect();
        let handle = CreateMutexW(None, false, PCWSTR(name.as_ptr()))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            println!("TabScreen zaten calisiyor.");
            return Ok(());
        }
        handle
    };

    let monitor = if args.monitor == 0 {
        // The tablet is only a second screen if a virtual display exists, so
        // prefer it over the physical primary and fall back to mirroring.
        let mut found = find_vdd()?;
        if found.is_none() {
            // The watcher removes the second screen while the tablet is away, so
            // a cold start often sees no VDD at all: put it back before falling
            // back to streaming the primary display. Right after logon the
            // driver can take a while to enumerate, so wait as long as the
            // driver is installed instead of giving up after a few seconds
            // (giving up ment that the tablet mirrored the main screen).
            displays::show();
            let tries = if vdd_driver_present() { 60 } else { 2 };
            for i in 0..tries {
                thread::sleep(std::time::Duration::from_millis(1000));
                found = find_vdd()?;
                if found.is_some() {
                    break;
                }
                if i == 4 {
                    println!("ekran   : sanal ekran bekleniyor (VDD surucusu kurulu)");
                }
            }
        }
        match found {
            Some(m) => m,
            None => {
                println!(
                    "ekran   : sanal ekran yok, birincil ekran aynalaniyor \
                     (ikinci masaustu icin tools\\vdd-install.ps1)"
                );
                Monitor::primary()?
            }
        }
    } else {
        Monitor::from_index(args.monitor)?
    };
    let is_vdd = monitor
        .name()
        .map(|n| n.to_ascii_lowercase().contains("vdd"))
        .unwrap_or(false);

    let src_w = monitor.width()?;
    let src_h = monitor.height()?;
    let rect = input::monitor_rect(monitor.as_raw_hmonitor());
    let (width, height) = target_size(src_w, src_h, args.width, args.height);

    // Keeps the display lookup alive across topology changes instead of
    // freezing on the startup HMONITOR.
    let target = if args.monitor == 0 && is_vdd {
        capture::Target::auto(monitor)
    } else {
        capture::Target::index(monitor, monitor.index().unwrap_or(1))
    };

    let mut cfg = Cfg {
        width,
        height,
        fps: args.fps,
        bitrate: args.bitrate,
    };

    // The tablet's decoder averages ~54 Mpixel/s no matter how the picture is
    // sliced, so a 1280x800 stream tops out at ~53 fps: asking for 60 makes the
    // two codecs fall behind and the driver resets them (visible stutter).
    let asked_fps = cfg.fps;
    cfg.normalize();
    if cfg.fps != asked_fps {
        println!(
            "fps     : {} -> {} ({} parcali akista tablet cozucu siniri)",
            asked_fps,
            cfg.fps,
            cfg.parts()
        );
    }

    println!(
        "capture : monitor #{} {}x{}",
        monitor.index()?,
        src_w,
        src_h
    );
    println!("stream  : {}", cfg.summary());

    let hub = Arc::new(Hub::new(cfg));
    let slot = Arc::new(FrameSlot::new());

    let capture_slot = slot.clone();
    let show_cursor = !args.no_cursor;
    thread::spawn(move || {
        let mut failures = 0u32;
        loop {
            match capture::run(target.clone(), capture_slot.clone(), rect, show_cursor) {
                Ok(()) => break,
                Err(e) => {
                    failures += 1;
                    // The virtual screen is detached while the tablet is away;
                    // retrying is expected then, so keep the log quiet.
                    if failures == 1 || failures % 60 == 0 {
                        eprintln!("capture stopped: {e} (retrying)");
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
            }
        }
    });

    let encoder_hub = hub.clone();
    thread::spawn(move || encode::run(slot, encoder_hub));

    if !args.no_discover {
        discovery::spawn(args.port, hub.clone());
    }

    if !args.no_usb {
        usb::spawn(args.port);
    }

    match lan_ip() {
        Some(_) => println!("\n  tablet app  : otomatik bulur (UDP {})", discovery::DISCOVERY_PORT),
        None => println!("\n  tablet app  : IP gir"),
    }
    match lan_ip() {
        Some(ip) => println!("  tarayici    : http://{ip}:{}/", args.port),
        None => println!("  tarayici    : http://<bu-pc-nin-ip-adresi>:{}/", args.port),
    }
    println!("  ayni Wi-Fi aginda olmali\n");

    if is_vdd && !args.keep_display {
        println!("  ekran       : tablet baglaninca acilir, uygulama kapaninca kapanir\n");
        thread::spawn(displays::watch);
    }

    server::run(args.port, hub, rect)
}
