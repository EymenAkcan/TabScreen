//! Turns the virtual second screen on only while the tablet is watching.
//!
//! Windows has no public API to "remove" a monitor. Attaching is what Win+P
//! "Extend" does (`SDC_TOPOLOGY_EXTEND`); removing the VDD is done by
//! rewriting the active path list without it
//! (`SDC_USE_SUPPLIED_DISPLAY_CONFIG`), because `SDC_TOPOLOGY_INTERNAL`
//! ("PC screen only") fails with ERROR_INVALID_PARAMETER on this machine.
//! Windows remembers the position, so the VDD returns to the same side of the
//! desktop. No admin rights needed.

use std::mem::size_of;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig, SetDisplayConfig,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
    SDC_ALLOW_CHANGES, SDC_APPLY, SDC_SAVE_TO_DATABASE, SDC_TOPOLOGY_EXTEND,
    SDC_USE_SUPPLIED_DISPLAY_CONFIG,
};

use crate::server;

/// How long the tablet may stay away before the screen is removed. Long enough
/// that a short reconnect or an app pause does not shuffle windows around.
const GRACE: Duration = Duration::from_secs(4);

/// Puts every display back (Win+P "Extend"). Also used when the VDD is missing
/// because the previous run removed it.
pub fn show() -> bool {
    unsafe { SetDisplayConfig(None, None, SDC_APPLY | SDC_TOPOLOGY_EXTEND) == 0 }
}

fn friendly_name(path: &DISPLAYCONFIG_PATH_INFO) -> String {
    let mut name = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
    name.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
    name.header.adapterId = path.targetInfo.adapterId;
    name.header.id = path.targetInfo.id;
    if unsafe { DisplayConfigGetDeviceInfo(&mut name.header) } != 0 {
        return String::new();
    }
    let end = name
        .monitorFriendlyDeviceName
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(name.monitorFriendlyDeviceName.len());
    String::from_utf16_lossy(&name.monitorFriendlyDeviceName[..end])
}

/// Removes the VDD from the desktop by applying the active path list without
/// it. Returns false when Windows refused the configuration.
fn detach_vdd() -> bool {
    unsafe {
        let mut paths = 0u32;
        let mut modes = 0u32;
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes).is_err() {
            return false;
        }
        let mut path_arr = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mode_arr = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            path_arr.as_mut_ptr(),
            &mut modes,
            mode_arr.as_mut_ptr(),
            None,
        )
        .is_err()
        {
            return false;
        }
        path_arr.truncate(paths as usize);
        mode_arr.truncate(modes as usize);

        let keep: Vec<DISPLAYCONFIG_PATH_INFO> = path_arr
            .iter()
            .copied()
            .filter(|p| {
                let name = friendly_name(p);
                !(name.contains("VDD") || name.contains("MTT"))
            })
            .collect();
        if keep.len() == path_arr.len() {
            return true; // VDD not attached
        }
        // Kept paths reference the mode array by their original indices, so it
        // can be passed unchanged.
        SetDisplayConfig(
            Some(&keep),
            Some(&mode_arr),
            SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE,
        ) == 0
    }
}

/// Watch the connection count: any tablet/browser client keeps the second
/// screen alive, none for GRACE seconds removes it.
///
/// The initial state is resolved immediately instead of assumed: the VDD
/// driver re-attaches its monitor on every boot, so at logon the desktop has a
/// phantom second screen even though nothing is streaming to it, and windows
/// can land on it. With no client connected the screen is detached right away;
/// a client that is already connected (server restart) keeps its screen.
pub fn watch() {
    let mut visible = false;
    let mut quiet_since: Option<Instant> = None;

    if server::clients() > 0 {
        if show() {
            visible = true;
            println!("display : tablet baglandi, ikinci ekran acildi");
        }
    } else if detach_vdd() {
        println!("display : tablet yok, ikinci ekran kapatildi");
    }

    loop {
        thread::sleep(Duration::from_millis(500));

        if server::clients() > 0 {
            quiet_since = None;
            if !visible && show() {
                visible = true;
                println!("display : tablet baglandi, ikinci ekran acildi");
            }
        } else if visible {
            let start = *quiet_since.get_or_insert_with(Instant::now);
            if start.elapsed() >= GRACE && detach_vdd() {
                visible = false;
                quiet_since = None;
                println!("display : tablet yok, ikinci ekran kapatildi");
            }
        }
    }
}
