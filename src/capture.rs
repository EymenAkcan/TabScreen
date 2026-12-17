use std::ffi::c_void;
use std::mem::size_of;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::anyhow;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    DeleteDC, DeleteObject, GetDIBits, GetObjectW, InvalidateRect, RedrawWindow, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, CreateCompatibleDC, DIB_RGB_COLORS, HBITMAP, HGDIOBJ, RGBQUAD,
    RDW_ALLCHILDREN, RDW_INVALIDATE, RDW_UPDATENOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorInfo, GetDesktopWindow, GetIconInfo, CURSORINFO, CURSOR_SHOWING, HCURSOR, ICONINFO,
};
use windows_capture::d3d11::StagingTexture;
use windows_capture::dxgi_duplication_api::{
    DxgiDuplicationApi, DxgiDuplicationFormat, Error as DupError,
};
use windows_capture::monitor::Monitor;

use crate::frame::{CapturedFrame, FrameSlot};
use crate::input::MonitorRect;

/// Captures the monitor through DXGI Desktop Duplication.
///
/// The Graphics Capture API always draws a yellow "you are recording" border on
/// Windows 10 19045 (the border toggle is not supported there), so duplication it
/// is. The price is that the desktop image contains no cursor, which we composite
/// ourselves from the live cursor bitmap on every frame.
pub fn run(
    target: Target,
    slot: Arc<FrameSlot>,
    rect: MonitorRect,
    show_cursor: bool,
) -> anyhow::Result<()> {
    let mut session = Session::open(&target)?;

    let mut packed: Vec<u8> = Vec::new();
    let mut cursor = CursorCache::default();
    // Cursor-free copy of the last desktop image, used to repaint the cursor
    // while the virtual desktop itself is idle.
    let mut background: Vec<u8> = Vec::new();
    let mut last_cursor_put = Instant::now();

    println!(
        "capture : DXGI duplication {}x{} (no border)",
        session.width, session.height
    );

    let mut win = Instant::now();
    let mut offered = 0u32;
    let mut timeouts = 0u32;
    let mut kept = 0u32;
    let mut dumped = false;
    let mut primed = false;

    loop {
        if win.elapsed() >= Duration::from_secs(2) {
            let s = win.elapsed().as_secs_f32();
            println!(
                "capture : {:.1} new/s  {:.1} timeout/s  {:.1} kept/s",
                offered as f32 / s,
                timeouts as f32 / s,
                kept as f32 / s
            );
            win = Instant::now();
            offered = 0;
            timeouts = 0;
            kept = 0;

            // A topology change can swap the HMONITOR of the same display
            // without DXGI ever reporting AccessLost; the old duplication then
            // sits on a dead output and only ever times out (black picture).
            if let Ok(live) = target.resolve() {
                if live.as_raw_hmonitor() as isize != session.hmon {
                    println!("capture : monitor degisti, yeniden baglaniyor");
                    session = Session::reopen_after(session, &target);
                    packed.clear();
                    cursor = CursorCache::default();
                    background.clear();
                    primed = false;
                }
            }
        }

        // Take frames as fast as DXGI hands them out; the encoder is what paces
        // the stream. Blocking for 4 ms keeps the loop from spinning when the
        // desktop is idle without adding measurable latency.
        let mut frame = match session.api.acquire_next_frame(4) {
            Ok(f) => {
                offered += 1;
                f
            }
            Err(DupError::Timeout) => {
                timeouts += 1;
                // A still desktop hands out no frames, but the cursor can still
                // move (or leave for the primary screen). Repaint it onto the
                // last desktop image so the streamed pointer never freezes.
                if show_cursor
                    && !background.is_empty()
                    && last_cursor_put.elapsed() >= Duration::from_millis(16)
                {
                    let snap = cursor_snapshot();
                    if snap.is_some()
                        && snap != cursor.last
                        && (near_rect(snap, &rect) || near_rect(cursor.last, &rect))
                    {
                        let mut data = background.clone();
                        cursor.draw(
                            &mut data,
                            session.width as usize,
                            session.height as usize,
                            rect,
                        );
                        last_cursor_put = Instant::now();
                        slot.put(CapturedFrame {
                            width: session.width,
                            height: session.height,
                            data,
                        });
                        kept += 1;
                    }
                }
                continue;
            }
            Err(e) => {
                // Never let the capture thread die: a failed reopen would leave
                // clients on a frozen frame forever.
                if !matches!(e, DupError::AccessLost) {
                    eprintln!("capture : dxgi error {e}, reopening");
                }
                session = Session::reopen_after(session, &target);
                packed.clear();
                cursor = CursorCache::default();
                background.clear();
                primed = false;
                continue;
            }
        };

        if frame.width() != session.width || frame.height() != session.height {
            continue;
        }

        // DXGI can hand out an empty image before the first real present; do not
        // stream (or dump) that one.
        if !primed {
            if frame.frame_info().LastPresentTime == 0 {
                continue;
            }
            primed = true;
        }

        let copied = match frame.buffer_with(&mut session.staging) {
            Ok(b) => Ok(b.as_nopadding_buffer(&mut packed).to_vec()),
            Err(e) => Err(e.to_string()),
        };
        drop(frame);
        let mut data = match copied {
            Ok(data) => data,
            Err(e) => {
                eprintln!("capture : buffer error {e}, reopening");
                session = Session::reopen_after(session, &target);
                packed.clear();
                cursor = CursorCache::default();
                background.clear();
                primed = false;
                continue;
            }
        };

        if show_cursor {
            // Remember the cursor-free image first: a later cursor-only repaint
            // starts from exactly this.
            if background.len() != data.len() {
                background.clone_from(&data);
            } else {
                background.copy_from_slice(&data);
            }
            cursor.draw(&mut data, session.width as usize, session.height as usize, rect);
            last_cursor_put = Instant::now();
        }

        if !dumped {
            dumped = true;
            if let Ok(path) = std::env::var("SCREEN_DUMP") {
                dump_bmp(&path, session.width, session.height, &data);
                println!("frame dumped: {path}");
            }
        }

        slot.put(CapturedFrame {
            width: session.width,
            height: session.height,
            data,
        });
        kept += 1;
    }
}

/// Identifies the monitor across Windows display topology changes.
///
/// The raw `Monitor` is just an HMONITOR: detaching and re-attaching the virtual
/// display (which the display watcher does) can invalidate or reuse it, and a
/// duplication session left on the old value only ever times out. Storing the
/// GDI device name plus the fallback rules lets every (re)open look the display
/// up again instead of trusting a possibly dead handle.
#[derive(Clone, Debug)]
pub struct Target {
    kind: Kind,
    device: Option<String>,
    size: (u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Auto mode: prefer the virtual display, else the primary one.
    Vdd,
    /// Explicit `--monitor N` (1-based).
    Index(usize),
}

impl Target {
    pub fn auto(monitor: Monitor) -> Self {
        Self {
            kind: Kind::Vdd,
            device: monitor.device_name().ok(),
            size: (monitor.width().unwrap_or(0), monitor.height().unwrap_or(0)),
        }
    }

    pub fn index(monitor: Monitor, index: usize) -> Self {
        Self {
            kind: Kind::Index(index),
            device: monitor.device_name().ok(),
            size: (monitor.width().unwrap_or(0), monitor.height().unwrap_or(0)),
        }
    }

    fn resolve(&self) -> anyhow::Result<Monitor> {
        let all = Monitor::enumerate()?;

        // Same \\.\DISPLAYn as before is the strongest match.
        if let Some(device) = &self.device {
            let hit = all.iter().find(|m| {
                m.device_name()
                    .map(|n| n.eq_ignore_ascii_case(device))
                    .unwrap_or(false)
            });
            if let Some(m) = hit {
                return Ok(*m);
            }
        }

        match self.kind {
            Kind::Vdd => {
                let vdd = all.iter().find(|m| {
                    m.name()
                        .map(|n| n.to_ascii_lowercase().contains("vdd"))
                        .unwrap_or(false)
                });
                // While the watcher has the screen detached there is nothing to
                // duplicate; retrying (instead of silently streaming the primary
                // display) is what the reopen loop wants.
                return match vdd {
                    Some(m) => Ok(*m),
                    None => Err(anyhow!("sanal ekran takili degil")),
                };
            }
            Kind::Index(index) if index >= 1 => {
                if let Some(m) = all.get(index - 1) {
                    return Ok(*m);
                }
            }
            Kind::Index(_) => {}
        }

        if let Some(m) = all.iter().find(|m| {
            (m.width().ok(), m.height().ok()) == (Some(self.size.0), Some(self.size.1))
        }) {
            return Ok(*m);
        }

        Ok(Monitor::primary()?)
    }
}

/// Asks the desktop to redraw once.
///
/// A virtual display that nobody is drawing on does not present anything, so
/// after attaching it DXGI would only ever report timeouts and the client would
/// keep staring at the last frame (black when the session is new). Invalidating
/// the desktop window is enough to make Windows compose one fresh frame for the
/// captured monitor without touching the real mouse or the user's windows.
fn nudge() {
    unsafe {
        let desktop = GetDesktopWindow();
        let _ = InvalidateRect(Some(desktop), None, false);
        let _ = RedrawWindow(
            Some(desktop),
            None,
            None,
            RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
    }
}

/// One duplication session plus its staging texture.
struct Session {
    api: DxgiDuplicationApi,
    staging: StagingTexture,
    /// HMONITOR this session was opened on, so a topology swap can be noticed
    /// even when DXGI keeps reporting timeouts instead of an error.
    hmon: isize,
    width: u32,
    height: u32,
}

impl Session {
    fn open(target: &Target) -> anyhow::Result<Self> {
        let monitor = target.resolve()?;
        let api = DxgiDuplicationApi::new_options(monitor, &[DxgiDuplicationFormat::Bgra8])
            .map_err(|e| anyhow!("DXGI duplication unavailable: {e}"))?;
        let width = api.width();
        let height = api.height();
        let staging =
            StagingTexture::new(api.device(), width, height, DXGI_FORMAT_B8G8R8A8_UNORM)
                .map_err(|e| anyhow!("staging texture failed: {e}"))?;
        Ok(Self {
            api,
            staging,
            hmon: monitor.as_raw_hmonitor() as isize,
            width,
            height,
        })
    }

    /// Releases the old duplication before creating a new one: DXGI allows a
    /// single desktop-duplication client per output, so opening the next session
    /// while the previous one is still alive loses access immediately.
    fn reopen_after(old: Session, target: &Target) -> Self {
        drop(old);
        std::thread::sleep(Duration::from_millis(150));
        let session = Self::reopen(target);
        nudge();
        session
    }

    /// Reopens until the new session is actually usable.
    ///
    /// Right after a display is attached, DXGI will happily create a duplication
    /// that reports AccessLost (or an empty frame) on every acquire. Latching
    /// onto that session is what left the tablet black, so confirm it with one
    /// acquire: a frame or a timeout means the desktop is there, AccessLost
    /// means "not composed yet, try again".
    fn reopen(target: &Target) -> Self {
        loop {
            match Self::open(target) {
                Ok(mut session) => match session.api.acquire_next_frame(20) {
                    Ok(frame) => {
                        drop(frame);
                        println!("capture : DXGI duplication reopened");
                        return session;
                    }
                    Err(DupError::Timeout) => {
                        println!("capture : DXGI duplication reopened");
                        return session;
                    }
                    Err(e) => {
                        eprintln!("capture : yeni oturum hazir degil ({e}), retrying");
                        std::thread::sleep(Duration::from_millis(250));
                    }
                },
                Err(e) => {
                    eprintln!("capture : reopen failed ({e}), retrying");
                    std::thread::sleep(Duration::from_millis(400));
                }
            }
        }
    }
}

// ---------------------------------------------------------------- cursor ----

/// Cursor position, shape handle and visibility at one instant.
type CursorSnap = (i32, i32, isize, bool);

struct CursorImage {
    width: usize,
    height: usize,
    hot_x: i32,
    hot_y: i32,
    /// Top-down BGRA with straight alpha.
    px: Vec<u8>,
}

#[derive(Default)]
struct CursorCache {
    handle: isize,
    image: Option<CursorImage>,
    /// State seen on the last composite, so the capture loop can tell whether a
    /// cursor-only repaint would change anything.
    last: Option<CursorSnap>,
}

impl CursorCache {
    fn draw(&mut self, dst: &mut [u8], fw: usize, fh: usize, rect: MonitorRect) {
        unsafe {
            let mut ci = CURSORINFO {
                cbSize: size_of::<CURSORINFO>() as u32,
                ..Default::default()
            };
            if GetCursorInfo(&mut ci).is_err() {
                return;
            }
            let visible = ci.flags.0 & CURSOR_SHOWING.0 != 0 && !ci.hCursor.is_invalid();
            self.last = Some((
                ci.ptScreenPos.x,
                ci.ptScreenPos.y,
                ci.hCursor.0 as isize,
                visible,
            ));
            if !visible {
                return;
            }

            let handle = ci.hCursor.0 as isize;
            if handle != self.handle {
                self.handle = handle;
                self.image = load_cursor(ci.hCursor);
                if let Some(img) = self.image.as_ref() {
                    cursor_info(img);
                }
            }

            let Some(img) = self.image.as_ref() else {
                return;
            };

            let x0 = ci.ptScreenPos.x - img.hot_x - rect.left;
            let y0 = ci.ptScreenPos.y - img.hot_y - rect.top;

            let dx = x0.max(0) as usize;
            let dy = y0.max(0) as usize;
            let sx = if x0 < 0 { (-x0) as usize } else { 0 };
            let sy = if y0 < 0 { (-y0) as usize } else { 0 };

            let cols = img.width.saturating_sub(sx).min(fw.saturating_sub(dx));
            let rows = img.height.saturating_sub(sy).min(fh.saturating_sub(dy));
            if cols == 0 || rows == 0 {
                return;
            }

            for row in 0..rows {
                let so = ((sy + row) * img.width + sx) * 4;
                let src = &img.px[so..so + cols * 4];
                let dof = ((dy + row) * fw + dx) * 4;
                let dst_row = &mut dst[dof..dof + cols * 4];
                for (s, d) in src.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                    let a = s[3] as u32;
                    if a == 0 {
                        continue;
                    }
                    if a >= 255 {
                        d.copy_from_slice(s);
                        continue;
                    }
                    let inv = 255 - a;
                    for c in 0..3 {
                        d[c] = ((s[c] as u32 * a + d[c] as u32 * inv) / 255) as u8;
                    }
                }
            }
        }
    }
}

/// GDI writes the colour table of a 1 bpp bitmap into `BITMAPINFO`, so the struct
/// must carry a full 256-entry palette or the stack gets smashed.
#[repr(C)]
struct BigBitmapInfo {
    header: BITMAPINFOHEADER,
    colors: [RGBQUAD; 256],
}

fn dib_bits(hdc: windows::Win32::Graphics::Gdi::HDC, hbm: HBITMAP, w: i32, h: i32, bpp: u16) -> Option<Vec<u8>> {
    let stride = ((w as usize * bpp as usize + 31) / 32) * 4;
    let mut buf = vec![0u8; stride * h as usize];
    let mut bmi = Box::new(BigBitmapInfo {
        header: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down rows
            biPlanes: 1,
            biBitCount: bpp,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        colors: [RGBQUAD::default(); 256],
    });
    let lines = unsafe {
        GetDIBits(
            hdc,
            hbm,
            0,
            h as u32,
            Some(buf.as_mut_ptr() as *mut c_void),
            &mut bmi.header as *mut BITMAPINFOHEADER as *mut BITMAPINFO,
            DIB_RGB_COLORS,
        )
    };
    if lines == 0 {
        None
    } else {
        Some(buf)
    }
}

fn bitmap_size(hbm: HBITMAP) -> Option<(i32, i32)> {
    if hbm.is_invalid() {
        return None;
    }
    let mut bm = BITMAP::default();
    let got = unsafe {
        GetObjectW(
            HGDIOBJ(hbm.0),
            size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut c_void),
        )
    };
    if got == 0 {
        None
    } else {
        Some((bm.bmWidth, bm.bmHeight))
    }
}

fn load_cursor(hcursor: HCURSOR) -> Option<CursorImage> {
    unsafe {
        let mut ii = ICONINFO::default();
        GetIconInfo(hcursor.into(), &mut ii).ok()?;

        let hdc = CreateCompatibleDC(None);
        let image = build_cursor(&ii, hdc);

        if !ii.hbmMask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(ii.hbmMask.0));
        }
        if !ii.hbmColor.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(ii.hbmColor.0));
        }
        let _ = DeleteDC(hdc);

        image
    }
}

fn build_cursor(ii: &ICONINFO, hdc: windows::Win32::Graphics::Gdi::HDC) -> Option<CursorImage> {
    let (w, h) = bitmap_size(if ii.hbmColor.is_invalid() {
        ii.hbmMask
    } else {
        ii.hbmColor
    })?;
    if w <= 0 || h == 0 {
        return None;
    }

    let mut px = vec![0u8; w as usize * h as usize * 4];

    if !ii.hbmColor.is_invalid() {
        // Modern cursors: 32 bpp BGRA with a real alpha channel.
        let bits = dib_bits(hdc, ii.hbmColor, w, h, 32)?;
        let stride = w as usize * 4;
        px.copy_from_slice(&bits[..stride * h as usize]);

        let has_alpha = px.chunks_exact(4).any(|p| p[3] != 0);
        if !has_alpha {
            // Legacy 32 bpp cursor without alpha: fall back to the AND mask.
            let mask = dib_bits(hdc, ii.hbmMask, w, h, 1)?;
            let mask_stride = ((w as usize + 31) / 32) * 4;
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let bit = (mask[y * mask_stride + x / 8] >> (7 - (x & 7))) & 1;
                    px[(y * w as usize + x) * 4 + 3] = if bit == 1 { 0 } else { 255 };
                }
            }
        }
    } else {
        // Monochrome cursor: AND mask on top, XOR mask below.
        let mask = dib_bits(hdc, ii.hbmMask, w, h * 2, 1)?;
        let mask_stride = ((w as usize + 31) / 32) * 4;
        let rows = h as usize;
        for y in 0..rows {
            for x in 0..w as usize {
                let byte = x / 8;
                let shift = 7 - (x & 7);
                let and = (mask[y * mask_stride + byte] >> shift) & 1;
                let xor = (mask[(rows + y) * mask_stride + byte] >> shift) & 1;
                let i = (y * w as usize + x) * 4;
                match (and, xor) {
                    (1, 0) => { /* transparent */ }
                    (0, 0) => {
                        px[i] = 0;
                        px[i + 1] = 0;
                        px[i + 2] = 0;
                        px[i + 3] = 255;
                    }
                    _ => {
                        px[i] = 255;
                        px[i + 1] = 255;
                        px[i + 2] = 255;
                        px[i + 3] = 255;
                    }
                }
            }
        }
    }

    Some(CursorImage {
        width: w as usize,
        height: h as usize,
        hot_x: ii.xHotspot as i32,
        hot_y: ii.yHotspot as i32,
        px,
    })
}

fn cursor_info(image: &CursorImage) {
    if std::env::var_os("SCREEN_CURSOR_INFO").is_none() {
        return;
    }
    let opaque = image.px.chunks_exact(4).filter(|p| p[3] != 0).count();
    println!(
        "cursor : {}x{} hot=({},{}) opaque={}",
        image.width, image.height, image.hot_x, image.hot_y, opaque
    );
}

/// Screen point of the cursor, mostly for tests and logs.
#[allow(dead_code)]
fn cursor_position() -> Option<POINT> {
    unsafe {
        let mut ci = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        GetCursorInfo(&mut ci).ok()?;
        Some(ci.ptScreenPos)
    }
}

/// Cursor state right now, without loading the bitmap.
fn cursor_snapshot() -> Option<CursorSnap> {
    unsafe {
        let mut ci = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        GetCursorInfo(&mut ci).ok()?;
        let visible = ci.flags.0 & CURSOR_SHOWING.0 != 0 && !ci.hCursor.is_invalid();
        Some((
            ci.ptScreenPos.x,
            ci.ptScreenPos.y,
            ci.hCursor.0 as isize,
            visible,
        ))
    }
}

/// True when the cursor is on, or just beside, the captured monitor. A repaint
/// only matters then; the cursor moving around the primary screen is ignored.
fn near_rect(snap: Option<CursorSnap>, rect: &MonitorRect) -> bool {
    let Some((x, y, _, visible)) = snap else {
        return false;
    };
    visible
        && x >= rect.left - 64
        && x < rect.left + rect.width + 64
        && y >= rect.top - 64
        && y < rect.top + rect.height + 64
}
fn dump_bmp(path: &str, width: u32, height: u32, bgra: &[u8]) {
    let stride = width as usize * 4;
    let image_size = stride * height as usize;
    let mut out = Vec::with_capacity(54 + image_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + image_size) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(image_size as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..height as usize).rev() {
        out.extend_from_slice(&bgra[y * stride..(y + 1) * stride]);
    }
    if let Err(e) = std::fs::write(path, out) {
        eprintln!("dump failed: {e}");
    }
}