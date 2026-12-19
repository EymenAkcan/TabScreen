//! USB cable support, best effort.
//!
//! With the tablet plugged in and USB debugging on, `adb reverse` forwards the
//! stream port to the tablet and `am start` brings the app to the front. The
//! app is told to connect straight to the forwarded port, so plugging the cable
//! in is enough: no tap needed. Settings stay reachable with Back (the settings
//! screen is the activity underneath the stream). Everything here is optional:
//! no adb, no cable, no harm — Wi-Fi discovery still works.

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;

/// adb is bundled so nothing else has to be installed on the PC: the
/// platform-tools binaries are embedded in the exe and unpacked on first use
/// (see README, Apache 2.0 notice in tools\platform-tools).
const ADB_EXE: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/platform-tools/adb.exe"));
const ADB_WIN_API: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/platform-tools/AdbWinApi.dll"));
const ADB_WIN_USB: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/platform-tools/AdbWinUsbApi.dll"));

/// Writes `data` to `path` unless a file of the same length is already there.
fn unpack(path: &PathBuf, data: &[u8]) -> bool {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() == data.len() as u64 {
            return true;
        }
    }
    std::fs::write(path, data).is_ok()
}

/// adb from this exe itself: extracted once under %LOCALAPPDATA%\TabScreen.
fn bundled_adb() -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let dir = PathBuf::from(local).join(r"TabScreen\platform-tools");
    std::fs::create_dir_all(&dir).ok()?;
    let exe = dir.join("adb.exe");
    if !unpack(&exe, ADB_EXE) {
        return None;
    }
    // adb.exe loads these two next to itself (USB transport).
    unpack(&dir.join("AdbWinApi.dll"), ADB_WIN_API);
    unpack(&dir.join("AdbWinUsbApi.dll"), ADB_WIN_USB);
    Some(exe)
}

/// Launcher activity. It receives the auto-connect request (`--ez auto true`)
/// and opens the stream itself with the settings saved on the tablet, so the
/// size/fps/touch prefs stay authoritative.
///
/// `CLEAR_TOP|SINGLE_TOP` reuses the running settings activity instead of
/// stacking another copy above the stream when the cable is replugged.
const ACTIVITY: &str = "com.eymen.tabscreen/.MainActivity";

fn find_adb() -> Option<PathBuf> {
    // The bundled copy first: the product works without an Android SDK.
    if let Some(adb) = bundled_adb() {
        return Some(adb);
    }

    if let Ok(path) = std::env::var("ADB") {
        let path = PathBuf::from(path);
        if path.exists() {
            return Some(path);
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(&local).join(r"Android\Sdk\platform-tools\adb.exe"));
        candidates.push(PathBuf::from(&local).join(r"Android\platform-tools\adb.exe"));
    }
    candidates.push(PathBuf::from(r"C:\Android\sdk\platform-tools\adb.exe"));
    candidates.push(PathBuf::from(r"C:\platform-tools\adb.exe"));

    for candidate in candidates {
        if candidate.exists() {
            return Some(candidate);
        }
    }

    // Last resort: whatever is on PATH.
    let works = Command::new("adb")
        .arg("version")
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false);
    works.then(|| PathBuf::from("adb"))
}

fn attached(adb: &PathBuf) -> Vec<String> {
    let output = match Command::new(adb).arg("devices").output() {
        Ok(out) => out,
        Err(_) => return Vec::new(),
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let serial = parts.next()?;
            let state = parts.next()?;
            (state == "device").then(|| serial.to_string())
        })
        .collect()
}

/// Watches for tablets that get plugged in and opens the app on them.
pub fn spawn(port: u16) {
    thread::spawn(move || {
        let adb = match find_adb() {
            Some(adb) => adb,
            None => {
                println!("usb     : adb yok, kablo ile otomatik acilma kapali");
                return;
            }
        };
        println!("usb     : adb hazir, kablo takilinca tablet dogrudan baglanir");

        let mut launched: HashSet<String> = HashSet::new();
        loop {
            for serial in attached(&adb) {
                let forward = format!("tcp:{port}");
                // Re-applied on every pass: `adb reverse` mappings vanish when the
                // adb server restarts or another adb client clears them, and then
                // the app's connection to 127.0.0.1 is refused until the cable is
                // replugged. Setting it again is cheap and idempotent.
                let _ = Command::new(&adb)
                    .args(["-s", &serial, "reverse", &forward, &forward])
                    .output();
                if !launched.insert(serial.clone()) {
                    continue;
                }
                let _ = Command::new(&adb)
                    .args([
                        "-s",
                        &serial,
                        "shell",
                        "am",
                        "start",
                        "--activity-clear-top",
                        "--activity-single-top",
                        "-n",
                        ACTIVITY,
                        "--ez",
                        "auto",
                        "true",
                        "--es",
                        "ip",
                        "127.0.0.1",
                    ])
                    .output();
                println!("usb     : {serial} takildi, tablet baglaniyor (kablo)");
            }

            // Forget unplugged devices so plugging one back in relaunches it.
            if !launched.is_empty() {
                let now: HashSet<String> = attached(&adb).into_iter().collect();
                launched.retain(|serial| now.contains(serial));
            }

            thread::sleep(Duration::from_secs(4));
        }
    });
}
