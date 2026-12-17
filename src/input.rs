use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Touch diagnostics switch. `TABSCREEN_TOUCH_DEBUG` is the current name;
/// `SCREEN_TOUCH_DEBUG` still works so older notes/scripts keep functioning.
fn touch_debug() -> bool {
    std::env::var_os("TABSCREEN_TOUCH_DEBUG").is_some()
        || std::env::var_os("SCREEN_TOUCH_DEBUG").is_some()
}

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO, ScreenToClient};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetDoubleClickTime, SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEINPUT, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSE_EVENT_FLAGS,
};
use windows::Win32::UI::Input::Pointer::{
    InjectTouchInput, InitializeTouchInjection, POINTER_FLAGS, POINTER_FLAG_DOWN,
    POINTER_FLAG_INCONTACT, POINTER_FLAG_INRANGE, POINTER_FLAG_UPDATE, POINTER_FLAG_UP,
    POINTER_TOUCH_INFO, TOUCH_FEEDBACK_DEFAULT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, PostMessageW,
    SetCursorPos, SetForegroundWindow, WindowFromPoint, GA_ROOT, PT_TOUCH, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
};

use crate::hub::Hub;

#[derive(Clone, Copy, Debug)]
pub struct MonitorRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

pub fn monitor_rect(raw: *mut c_void) -> MonitorRect {
    unsafe {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(HMONITOR(raw), &mut info).as_bool() {
            let RECT {
                left,
                top,
                right,
                bottom,
            } = info.rcMonitor;
            MonitorRect {
                left,
                top,
                width: right - left,
                height: bottom - top,
            }
        } else {
            MonitorRect {
                left: 0,
                top: 0,
                width: 1920,
                height: 1080,
            }
        }
    }
}

fn move_to(nx: f64, ny: f64, rect: &MonitorRect) {
    let x = rect.left + (nx.clamp(0.0, 1.0) * rect.width as f64) as i32;
    let y = rect.top + (ny.clamp(0.0, 1.0) * rect.height as f64) as i32;
    unsafe {
        let _ = SetCursorPos(x, y);
    }
}

/// Touch contacts are absolute screen points from the tablet. They are replayed
/// with Windows' own touch injection (`InitializeTouchInjection` +
/// `InjectTouchInput`), so the PC sees a real finger: the mouse pointer never
/// moves, each app uses its native touch handling (panning, pinch,
/// press-and-hold) and nothing depends on `GetCursorPos`.
///
/// Field rules that cost hours: only `ptPixelLocation` may be filled. Setting
/// `touchMask`, `InputState` or any of the raw/himetric copies makes
/// `InjectTouchInput` fail with ERROR_INVALID_PARAMETER (87) for every sample,
/// which is why this path looked impossible earlier.
///
/// If injection is refused (elevated target window, UIPI) the contact falls back
/// to moving the pointer with `SendInput`, then to posted window messages.
struct TouchState {
    down: [bool; 2],
    point: [(i32, i32); 2],
    /// Monitor the current gesture is mapped onto.
    rect: MonitorRect,
    /// Contacts are currently being injected as real touch.
    touch_mode: bool,
    /// `InitializeTouchInjection` already succeeded.
    touch_ready: bool,
    /// Injection is not available at all: never try again.
    touch_off: bool,
    /// Fallback path: pointer position to restore once the gesture ends.
    saved: Option<POINT>,
    /// The fallback injected left button is currently down.
    pressed: bool,
    posted: bool,
    posted_hwnd: isize,
    wheel_last_y: i32,
    wheel_acc: f64,
    last_down_ms: u64,
    last_x: i32,
    last_y: i32,
    dragged: bool,
}

/// MK_LBUTTON: the key-state bit a pressed left button adds to WM_MOUSEMOVE.
const MK_LBUTTON_W: usize = 1;

static TOUCH: Mutex<TouchState> = Mutex::new(TouchState {
    down: [false; 2],
    point: [(0, 0); 2],
    rect: MonitorRect {
        left: 0,
        top: 0,
        width: 1920,
        height: 1080,
    },
    touch_mode: false,
    touch_ready: false,
    touch_off: false,
    saved: None,
    pressed: false,
    posted: false,
    posted_hwnd: 0,
    wheel_last_y: 0,
    wheel_acc: 0.0,
    last_down_ms: 0,
    last_x: 0,
    last_y: 0,
    dragged: false,
});

/// One injected touch sample. `flags` are the POINTER_FLAG_* bits.
///
/// `pointer_id` must be between 1 and the `maxcount` given to
/// `InitializeTouchInjection`, otherwise every call fails with
/// ERROR_INVALID_PARAMETER (87) — that is what made this look unsupported.
fn inject_touch(pointer_id: u32, x: i32, y: i32, flags: POINTER_FLAGS) -> bool {
    let mut info = POINTER_TOUCH_INFO::default();
    info.pointerInfo.pointerType = PT_TOUCH;
    info.pointerInfo.pointerId = pointer_id;
    info.pointerInfo.pointerFlags = flags;
    info.pointerInfo.ptPixelLocation = POINT { x, y };
    match unsafe { InjectTouchInput(&[info]) } {
        Ok(()) => true,
        Err(e) => {
            if touch_debug() {
                println!("touch   : enjeksiyon reddedildi: {e}");
            }
            false
        }
    }
}

/// Initialises touch injection once. `TOUCH_FEEDBACK_DEFAULT` gives the normal
/// touch semantics; `TOUCH_FEEDBACK_INDIRECT` was measured and does not change
/// how legacy windows promote touch to mouse, so the default is kept.
fn touch_ready(state: &mut TouchState) -> bool {
    if state.touch_off {
        return false;
    }
    if state.touch_ready {
        return true;
    }
    match unsafe { InitializeTouchInjection(2, TOUCH_FEEDBACK_DEFAULT) } {
        Ok(()) => {
            state.touch_ready = true;
            true
        }
        Err(e) => {
            state.touch_off = true;
            println!("touch   : gercek dokunmatik enjeksiyonu yok ({e}), fare yolu");
            false
        }
    }
}

/// Feeds one contact sample to touch injection. Returns true when the contact is
/// handled here, so the pointer based fallback must stay away.
fn inject_gesture(state: &mut TouchState, phase: &str, slot: usize, x: i32, y: i32) -> bool {
    let id = slot as u32 + 1;
    match phase {
        "d" => {
            if !touch_ready(state) {
                return false;
            }
            if state.down[slot] {
                // The matching up was lost: close the stale contact first or
                // Windows keeps that pointer down.
                let (px, py) = state.point[slot];
                let _ = inject_touch(id, px, py, POINTER_FLAG_UP | POINTER_FLAG_INRANGE);
                state.down[slot] = false;
            }
            save_pointer(state);
            if !inject_touch(
                id,
                x,
                y,
                POINTER_FLAG_DOWN | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
            ) {
                return false;
            }
            state.down[slot] = true;
            state.point[slot] = (x, y);
            state.touch_mode = true;
            true
        }
        "m" => {
            if !state.touch_mode || !state.down[slot] {
                return false;
            }
            state.point[slot] = (x, y);
            let _ = inject_touch(
                id,
                x,
                y,
                POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
            );
            true
        }
        "u" => {
            if !state.touch_mode || !state.down[slot] {
                return false;
            }
            state.point[slot] = (x, y);
            let _ = inject_touch(id, x, y, POINTER_FLAG_UP | POINTER_FLAG_INRANGE);
            state.down[slot] = false;
            if !state.down[0] && !state.down[1] {
                state.touch_mode = false;
            }
            restore_pointer(state);
            true
        }
        _ => false,
    }
}

fn touch_point(nx: f64, ny: f64, rect: &MonitorRect) -> (i32, i32) {
    let x = rect.left + (nx.clamp(0.0, 1.0) * rect.width as f64) as i32;
    let y = rect.top + (ny.clamp(0.0, 1.0) * rect.height as f64) as i32;
    (
        x.clamp(rect.left, rect.left + rect.width - 1),
        y.clamp(rect.top, rect.top + rect.height - 1),
    )
}

fn hwnd_of(raw: isize) -> Option<HWND> {
    if raw == 0 {
        None
    } else {
        Some(HWND(raw as *mut c_void))
    }
}

fn lparam_of(x: i32, y: i32) -> isize {
    ((((y as u16 as u32) << 16) | (x as u16 as u32)) as i32) as isize
}

fn post(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd), msg, WPARAM(wparam), LPARAM(lparam));
    }
}

/// Window under the point, plus that point in its client coordinates.
fn client_point_at(x: i32, y: i32) -> Option<(HWND, i32, i32)> {
    let hwnd = unsafe { WindowFromPoint(POINT { x, y }) };
    if hwnd.is_invalid() {
        return None;
    }
    let mut p = POINT { x, y };
    unsafe {
        let _ = ScreenToClient(hwnd, &mut p);
    }
    Some((hwnd, p.x, p.y))
}

fn to_client(hwnd: HWND, x: i32, y: i32) -> (i32, i32) {
    let mut p = POINT { x, y };
    unsafe {
        let _ = ScreenToClient(hwnd, &mut p);
    }
    (p.x, p.y)
}

/// Makes `hwnd` the foreground window the way a real click would. A plain
/// SetForegroundWindow is refused for a background process, so share the
/// foreground thread's input state for the call.
fn activate(hwnd: HWND) {
    unsafe {
        // WindowFromPoint lands on the child under the finger; only a top-level
        // window can become foreground.
        let root = GetAncestor(hwnd, GA_ROOT);
        let hwnd = if root.is_invalid() { hwnd } else { root };
        let fg = GetForegroundWindow();
        if fg == hwnd {
            return;
        }
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let own = GetCurrentThreadId();
        let attached = fg_thread != 0
            && fg_thread != own
            && AttachThreadInput(own, fg_thread, true).as_bool();
        let _ = SetForegroundWindow(hwnd);
        if attached {
            let _ = AttachThreadInput(own, fg_thread, false);
        }
    }
}

/// Bumped whenever a contact goes down. Post-release pointer cleanups only
/// act while no newer gesture has started.
static GESTURE_GEN: AtomicU64 = AtomicU64::new(0);

fn pointer_pos() -> Option<POINT> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p).ok().map(|_| p) }
}

fn move_pointer(x: i32, y: i32) -> bool {
    unsafe { SetCursorPos(x, y).is_ok() }
}

/// Puts the pointer back if the touch->mouse promotion has dragged it onto
/// (or towards) the contact. The warp is an accelerated move, so the pointer
/// can stop tens of pixels short of the contact: anything on the contact's
/// monitor that got closer to the contact than the saved spot was counts.
fn restore_toward(saved: POINT, contact: (i32, i32), rect: MonitorRect) {
    if let Some(now) = pointer_pos() {
        let at_saved = (now.x - saved.x).abs() <= 2 && (now.y - saved.y).abs() <= 2;
        if at_saved {
            return;
        }
        let near = (now.x - contact.0).abs() <= 6 && (now.y - contact.1).abs() <= 6;
        let on_screen = now.x >= rect.left
            && now.x < rect.left + rect.width
            && now.y >= rect.top
            && now.y < rect.top + rect.height;
        let d_now = (now.x - contact.0).pow(2) + (now.y - contact.1).pow(2);
        let d_saved = (saved.x - contact.0).pow(2) + (saved.y - contact.1).pow(2);
        if near || (on_screen && d_now < d_saved) {
            if touch_debug() {
                println!("koruma: imlec {},{} -> {},{}", now.x, now.y, saved.x, saved.y);
            }
            unsafe {
                let _ = SetCursorPos(saved.x, saved.y);
            }
        }
    }
}

/// Keeps checking the pointer once a touch gesture ends.
///
/// Windows warps the pointer onto a touch contact while it promotes touch to
/// mouse for a legacy window. Fighting that while the finger is down made
/// clicks and drags unreliable, so the pointer is left alone during the
/// contact; after the last contact the saved spot is re-applied until the
/// late warps stop.
fn spawn_pointer_guard(gen: u64) {
    std::thread::spawn(move || {
        let mut quiet = 0u32;
        loop {
            if GESTURE_GEN.load(Ordering::Relaxed) != gen {
                return;
            }
            let (saved, down, points, rect) = {
                let state = TOUCH.lock().unwrap_or_else(|e| e.into_inner());
                (state.saved, state.down, state.point, state.rect)
            };
            match saved {
                Some(p) => {
                    if down[0] || down[1] {
                        // Finger still down: no fighting, the warp may be needed
                        // for the promoted drag to work.
                        quiet = 0;
                    } else {
                        restore_toward(p, points[0], rect);
                        quiet += 1;
                        if quiet > 300 {
                            return;
                        }
                    }
                }
                None => {
                    quiet += 1;
                    if quiet > 200 {
                        return;
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    });
}

/// Remember where the user's pointer was when the gesture started. It is kept
/// after the gesture too: the pointer guard still needs it to undo a late warp,
/// and the next contact overwrites it.
fn save_pointer(state: &mut TouchState) {
    state.saved = pointer_pos();
}

/// Puts the pointer back once every contact is up. A legacy window can make
/// Windows warp the mouse pointer onto the contact while a touch is promoted to
/// mouse there; putting it back afterwards keeps the user's own cursor where it
/// was. `spawn_pointer_guard` keeps checking for late warps.
fn restore_pointer(state: &mut TouchState) {
    if state.down[0] || state.down[1] {
        return;
    }
    let p = match state.saved {
        Some(p) => p,
        None => return,
    };
    if touch_debug() {
        if let Some(now) = pointer_pos() {
            println!("touch   : imlec {},{} geri {},{}", now.x, now.y, p.x, p.y);
        }
    }
    unsafe {
        let _ = SetCursorPos(p.x, p.y);
    }
}

/// Ends contact 0: injected press or posted messages, whichever was used.
fn release_contact0(state: &mut TouchState, x: i32, y: i32) {
    if state.pressed {
        // Release at the finger if possible; the button must go up regardless.
        move_pointer(x, y);
        let _ = inject_mouse(MOUSEEVENTF_LEFTUP, 0);
        state.pressed = false;
    }
    if state.posted {
        if let Some(hwnd) = hwnd_of(state.posted_hwnd) {
            let (cx, cy) = to_client(hwnd, x, y);
            post(hwnd, WM_LBUTTONUP, 0, lparam_of(cx, cy));
        }
        state.posted = false;
    }
    state.down[0] = false;
}

/// `ph` = d (down) / m (move) / u (up), `i` = contact slot 0..1.
fn handle_touch(phase: &str, slot: usize, nx: f64, ny: f64, rect: &MonitorRect) {
    if slot > 1 {
        return;
    }
    if phase == "d" {
        let gen = GESTURE_GEN.fetch_add(1, Ordering::Relaxed) + 1;
        spawn_pointer_guard(gen);
    }
    let (x, y) = touch_point(nx, ny, rect);
    let trace = touch_debug();
    if trace {
        println!("touch   : {phase} i={slot} {x},{y}");
    }
    // A panic anywhere below must not poison the state and kill every later
    // touch for the rest of the session.
    let mut state = TOUCH.lock().unwrap_or_else(|e| e.into_inner());
    if phase == "d" {
        state.rect = *rect;
    }

    // Preferred path: real touch, both contacts included, so a second finger is
    // a real second finger (pan, pinch) instead of a wheel.
    if inject_gesture(&mut state, phase, slot, x, y) {
        return;
    }

    if slot == 1 {
        // Second finger: vertical drag becomes the wheel, as on the mouse path.
        match phase {
            "d" => {
                // Two fingers mean scrolling; drop a single-finger press first,
                // otherwise the wheel would drag a held selection around.
                if state.down[0] {
                    let (px, py) = state.point[0];
                    release_contact0(&mut state, px, py);
                }
                save_pointer(&mut state);
                state.down[1] = true;
                state.point[1] = (x, y);
                state.wheel_last_y = y;
                state.wheel_acc = 0.0;
            }
            "m" => {
                if !state.down[1] {
                    return;
                }
                state.point[1] = (x, y);
                state.wheel_acc += (state.wheel_last_y - y) as f64;
                state.wheel_last_y = y;
                let mut notches = 0i32;
                while state.wheel_acc >= 40.0 {
                    state.wheel_acc -= 40.0;
                    notches += 1;
                }
                while state.wheel_acc <= -40.0 {
                    state.wheel_acc += 40.0;
                    notches -= 1;
                }
                if notches == 0 {
                    return;
                }
                // Finger up = content up = wheel down (negative delta).
                let delta = (-notches * 120) as i32 as u32;
                let (wx, wy) = if state.down[0] {
                    state.point[0]
                } else {
                    (x, y)
                };
                if move_pointer(wx, wy) && inject_mouse(MOUSEEVENTF_WHEEL, delta) {
                    return;
                }
                // Real input refused (UIPI): post the wheel where the fingers are.
                if let Some((hwnd, _, _)) = client_point_at(x, y) {
                    let wparam = ((delta as u16 as usize) << 16) & 0xffff_0000;
                    post(hwnd, WM_MOUSEWHEEL, wparam, lparam_of(x, y));
                }
            }
            "u" => {
                state.down[1] = false;
                restore_pointer(&mut state);
            }
            _ => {}
        }
        return;
    }

    match phase {
        "d" => {
            let prev_ms = state.last_down_ms;
            let prev_x = state.last_x;
            let prev_y = state.last_y;
            let prev_dragged = state.dragged;

            // A down that arrives while contact 0 is still marked down means the
            // previous up was lost (reconnect, reset). Release it first, or the
            // button stays pressed and eats the next gestures.
            if state.down[0] {
                let (px, py) = state.point[0];
                release_contact0(&mut state, px, py);
            }
            save_pointer(&mut state);
            state.down[0] = true;
            state.point[0] = (x, y);
            state.last_x = x;
            state.last_y = y;
            state.dragged = false;
            state.last_down_ms = unsafe { GetTickCount64() };

            if move_pointer(x, y) && inject_mouse(MOUSEEVENTF_LEFTDOWN, 0) {
                // Real press: hover the point, then press. Windows brings the
                // window forward, captures the drag and detects double-clicks by
                // itself, and apps that ask GetCursorPos agree with the finger.
                state.pressed = true;
                state.posted = false;
            } else if let Some((hwnd, cx, cy)) = client_point_at(x, y) {
                // SendInput refused (elevated window, UIPI): fall back to posted
                // messages, which still work for simple Win32 apps.
                activate(hwnd);
                post(hwnd, WM_MOUSEMOVE, 0, lparam_of(cx, cy));
                let dbl = unsafe { GetDoubleClickTime() } as u64;
                let close = (x - prev_x).abs() <= 4 && (y - prev_y).abs() <= 4;
                if !prev_dragged
                    && state.last_down_ms.saturating_sub(prev_ms) <= dbl
                    && close
                {
                    state.last_down_ms = 0; // a third tap starts over
                    post(hwnd, WM_LBUTTONDBLCLK, MK_LBUTTON_W, lparam_of(cx, cy));
                } else {
                    post(hwnd, WM_LBUTTONDOWN, MK_LBUTTON_W, lparam_of(cx, cy));
                }
                state.posted = true;
                state.posted_hwnd = hwnd.0 as isize;
            } else {
                state.down[0] = false;
                restore_pointer(&mut state);
            }
        }
        "m" => {
            if !state.down[0] {
                return;
            }
            state.point[0] = (x, y);
            if (x - state.last_x).abs() > 3 || (y - state.last_y).abs() > 3 {
                state.dragged = true;
            }
            state.last_x = x;
            state.last_y = y;
            if state.pressed {
                // One call per touch sample: Windows sends the move, keeps mouse
                // capture and every app sees the pointer exactly at the finger.
                move_pointer(x, y);
            } else if state.posted {
                if let Some(hwnd) = hwnd_of(state.posted_hwnd) {
                    let (cx, cy) = to_client(hwnd, x, y);
                    post(hwnd, WM_MOUSEMOVE, MK_LBUTTON_W, lparam_of(cx, cy));
                }
            }
        }
        "u" => {
            if !state.down[0] {
                return;
            }
            state.point[0] = (x, y);
            release_contact0(&mut state, x, y);
            restore_pointer(&mut state);
        }
        _ => {}
    }
}

/// Forgets pressed contacts. A client that disconnects mid-drag never sends the
/// matching up, and a contact left down would swallow the next tap.
pub fn reset_touch() {
    let mut state = TOUCH.lock().unwrap_or_else(|e| e.into_inner());
    if state.touch_mode {
        for slot in 0..2 {
            if state.down[slot] {
                let (x, y) = state.point[slot];
                let _ = inject_touch(
                    slot as u32 + 1,
                    x,
                    y,
                    POINTER_FLAG_UP | POINTER_FLAG_INRANGE,
                );
                state.down[slot] = false;
            }
        }
        state.touch_mode = false;
        return;
    }
    let (x, y) = state.point[0];
    release_contact0(&mut state, x, y);
    state.down[1] = false;
    state.wheel_acc = 0.0;
    state.dragged = false;
    state.last_down_ms = 0;
    restore_pointer(&mut state);
}

fn send_mouse(flags: MOUSE_EVENT_FLAGS, data: u32) {
    let _ = inject_mouse(flags, data);
}

/// Same as `send_mouse`, but says whether the event was actually inserted, so
/// the touch path can fall back to posted messages when UIPI refuses it.
fn inject_mouse(flags: MOUSE_EVENT_FLAGS, data: u32) -> bool {
    unsafe {
        let mut input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: data,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(
            std::slice::from_mut(&mut input),
            std::mem::size_of::<INPUT>() as i32,
        ) == 1
    }
}

fn button_pair(down: MOUSE_EVENT_FLAGS, up: MOUSE_EVENT_FLAGS) {
    send_mouse(down, 0);
    send_mouse(up, 0);
}

/// Handles one JSON line coming from the tablet.
pub fn handle(msg: &str, rect: &MonitorRect, hub: &Hub) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(msg) else {
        return;
    };

    let num = |key: &str| value.get(key).and_then(|v| v.as_f64());

    // While real touch contacts are down, mouse commands are ignored: the app's
    // long-press still emits a convenience right click, and that would click at
    // the user's mouse pointer instead of under the finger. Windows already
    // turns press-and-hold into a context menu for touch.
    let mouse_ok = !TOUCH
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .touch_mode;

    match value.get("t").and_then(|v| v.as_str()) {
        Some("mv") if mouse_ok => {
            if let (Some(x), Some(y)) = (num("x"), num("y")) {
                move_to(x, y, rect);
            }
        }
        Some("dn") if mouse_ok => {
            if let (Some(x), Some(y)) = (num("x"), num("y")) {
                move_to(x, y, rect);
            }
            match value.get("b").and_then(|v| v.as_i64()).unwrap_or(0) {
                1 => send_mouse(MOUSEEVENTF_RIGHTDOWN, 0),
                2 => send_mouse(MOUSEEVENTF_MIDDLEDOWN, 0),
                _ => send_mouse(MOUSEEVENTF_LEFTDOWN, 0),
            }
        }
        Some("up") if mouse_ok => match value.get("b").and_then(|v| v.as_i64()).unwrap_or(0) {
            1 => send_mouse(MOUSEEVENTF_RIGHTUP, 0),
            2 => send_mouse(MOUSEEVENTF_MIDDLEUP, 0),
            _ => send_mouse(MOUSEEVENTF_LEFTUP, 0),
        },
        Some("touch") => {
            let phase = value.get("ph").and_then(|v| v.as_str()).unwrap_or("m");
            let slot = value.get("i").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if let (Some(x), Some(y)) = (num("x"), num("y")) {
                handle_touch(phase, slot, x, y, rect);
            }
        }
        Some("click") if mouse_ok => match value.get("b").and_then(|v| v.as_i64()).unwrap_or(0) {
            1 => button_pair(MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            2 => button_pair(MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            _ => button_pair(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        },
        Some("dbl") if mouse_ok => {
            button_pair(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP);
            button_pair(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP);
        }
        Some("wheel") if mouse_ok => {
            let dy = num("dy").unwrap_or(0.0);
            let dx = num("dx").unwrap_or(0.0);
            if dy.abs() >= 0.01 {
                send_mouse(MOUSEEVENTF_WHEEL, (dy * 120.0) as i32 as u32);
            }
            if dx.abs() >= 0.01 {
                send_mouse(MOUSEEVENTF_HWHEEL, (dx * 120.0) as i32 as u32);
            }
        }
        Some("key") => hub.request_keyframe(),
        Some("set") => {
            let mut cfg = hub.cfg();
            if let Some(w) = num("w") {
                cfg.width = (w as u32).clamp(320, 3840) & !1;
            }
            if let Some(h) = num("h") {
                cfg.height = (h as u32).clamp(200, 2160) & !1;
            }
            if let Some(fps) = num("fps") {
                cfg.fps = (fps as u32).clamp(10, 120);
            }
            if let Some(bps) = num("bitrate") {
                cfg.bitrate = (bps as u32).clamp(1_000_000, 40_000_000);
            }
            cfg.normalize();
            if hub.set_cfg(cfg) {
                println!("settings: {}", cfg.summary());
                hub.request_keyframe();
            }
        }
        _ => {}
    }
}
