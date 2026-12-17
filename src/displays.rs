//! Turns the virtual second screen on only while the tablet is watching.
//!
//! Windows has no public API to "remove" a monitor, but changing the display
//! topology does exactly what Win+P does: `SDC_TOPOLOGY_INTERNAL` detaches every
//! other display (their windows move back to the main screen), and
//! `SDC_TOPOLOGY_EXTEND` puts them back. Windows remembers the position, so the
//! VDD returns to the same side of the desktop. No admin rights needed.

use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Devices::Display::{
    SetDisplayConfig, SDC_APPLY, SDC_TOPOLOGY_EXTEND, SDC_TOPOLOGY_INTERNAL,
    SET_DISPLAY_CONFIG_FLAGS,
};

use crate::server;

/// How long the tablet may stay away before the screen is removed. Long enough
/// that a short reconnect or an app pause does not shuffle windows around.
const GRACE: Duration = Duration::from_secs(4);

fn apply(flags: SET_DISPLAY_CONFIG_FLAGS) -> bool {
    unsafe { SetDisplayConfig(None, None, SDC_APPLY | flags) == 0 }
}

/// Put every display back (Win+P "Extend"). Also used at startup when the VDD
/// is missing because the previous run removed it.
pub fn show() {
    let _ = apply(SDC_TOPOLOGY_EXTEND);
}

/// Watch the connection count: any tablet/browser client keeps the second
/// screen alive, none for GRACE seconds removes it.
///
/// The initial state is resolved immediately instead of assumed: the VDD
/// driver re-attaches its monitor on every boot, so at logon the desktop has a
/// phantom second screen even though nothing is streaming to it, and windows
/// can land on it. With no client connected the screen is detached right away;
/// a client that is already connected (server restart) keeps/get its screen.
pub fn watch() {
    let mut visible = false;
    let mut quiet_since: Option<Instant> = None;

    if server::clients() > 0 {
        if apply(SDC_TOPOLOGY_EXTEND) {
            visible = true;
            println!("display : tablet baglandi, ikinci ekran acildi");
        }
    } else if apply(SDC_TOPOLOGY_INTERNAL) {
        println!("display : tablet yok, ikinci ekran kapatildi");
    }

    loop {
        thread::sleep(Duration::from_millis(500));

        if server::clients() > 0 {
            quiet_since = None;
            if !visible && apply(SDC_TOPOLOGY_EXTEND) {
                visible = true;
                println!("display : tablet baglandi, ikinci ekran acildi");
            }
        } else if visible {
            let start = *quiet_since.get_or_insert_with(Instant::now);
            if start.elapsed() >= GRACE && apply(SDC_TOPOLOGY_INTERNAL) {
                visible = false;
                quiet_since = None;
                println!("display : tablet yok, ikinci ekran kapatildi");
            }
        }
    }
}
