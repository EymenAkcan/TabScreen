use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// One raw BGRA8 frame straight from the desktop.
/// `data` is tightly packed, i.e. len == width * height * 4.
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// A finished H.264 Annex-B access unit.
/// Byte 0 is the frame-type marker (1 = keyframe), payload starts at byte 1.
pub struct EncodedFrame {
    pub payload: Vec<u8>,
    pub key: bool,
    /// Which vertical slice of the picture this carries (0 when the stream is
    /// a single piece). The tablet decodes slices in separate codecs because
    /// the MT6580 hardware decoder tops out at 1280x720.
    pub part: u8,
    /// Per-slice frame counter. The app compares it against the previous frame
    /// of the same slice: a gap means a frame was dropped on the socket and the
    /// decoded picture is corrupt until an IDR arrives.
    pub seq: u32,
}

impl EncodedFrame {
    /// Bytes handed to the browser client: [key flag][annex-b stream]
    pub fn to_ws_message(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.payload.len() + 1);
        out.push(u8::from(self.key));
        out.extend_from_slice(&self.payload);
        out
    }

    /// Bytes handed to the app: [key flag][part][seq LE][annex-b stream]
    pub fn to_raw_message(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.payload.len() + 6);
        out.push(u8::from(self.key));
        out.push(self.part);
        out.extend_from_slice(&self.seq.to_le_bytes());
        out.extend_from_slice(&self.payload);
        out
    }
}

/// Stream settings, shared between the CLI, the encoder and the web UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cfg {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
}

impl Cfg {
    /// Highest frame rate the tablet can decode when the picture arrives as
    /// stacked slices. Two 1280x400 codecs share the MT6580 VPU: at 30 fps both
    /// slices finish comfortably inside one refresh interval, at 50+ they start
    /// to slip and one half ends up a frame behind the other.
    pub const MAX_SLICED_FPS: u32 = 30;

    /// Highest frame rate the tablet decodes even as one 1280x720 codec.
    /// Measured: 40 fps holds (dec≈net, no drops), 55 makes the MTK decoder wedge
    /// and the watchdog restarts it every second.
    pub const MAX_FPS: u32 = 40;

    /// Clamps settings to what the target hardware can actually handle.
    pub fn normalize(&mut self) {
        self.fps = self.fps.min(Self::MAX_FPS);
        if self.parts() > 1 && self.fps > Self::MAX_SLICED_FPS {
            self.fps = Self::MAX_SLICED_FPS;
        }
    }

    /// Number of vertical slices the picture is split into.
    ///
    /// One codec handles at most 1280x720 on this tablet, so anything taller is
    /// encoded as stacked hardware-friendly slices (1280x800 -> 2x 1280x400).
    pub fn parts(&self) -> u32 {
        if self.height <= 720 {
            return 1;
        }
        let mut n = (self.height + 719) / 720;
        while n < 8 && (self.height % n != 0 || (self.height / n) % 2 != 0) {
            n += 1;
        }
        if self.height % n != 0 || (self.height / n) % 2 != 0 {
            return 1;
        }
        n
    }

    /// Height of one slice; the whole picture is `parts() * part_h()`.
    pub fn part_h(&self) -> u32 {
        (self.height / self.parts()).max(16) & !1
    }

    /// Client-facing config message.
    pub fn json(&self) -> String {
        serde_json::json!({
            "t": "cfg",
            "w": self.width,
            "h": self.height,
            "fps": self.fps,
            "bitrate": self.bitrate,
            "parts": self.parts(),
            "partH": self.part_h(),
            "encoder": "h264-baseline",
        })
        .to_string()
    }

    /// Same settings, meant for the server log.
    pub fn summary(&self) -> String {
        format!(
            "{}x{} @ {} fps, {:.1} Mbit/s",
            self.width,
            self.height,
            self.fps,
            self.bitrate as f64 / 1e6
        )
    }
}

/// Single-slot frame mailbox: the producer always overwrites, so the encoder
/// can never fall behind and add latency.
pub struct FrameSlot {
    slot: Mutex<Option<CapturedFrame>>,
    ready: Condvar,
}

impl FrameSlot {
    pub fn new() -> Self {
        Self {
            slot: Mutex::new(None),
            ready: Condvar::new(),
        }
    }

    /// Replaces whatever is pending; never blocks.
    pub fn put(&self, frame: CapturedFrame) {
        *self.slot.lock().unwrap() = Some(frame);
        self.ready.notify_one();
    }

    /// Blocks until a frame is available, or returns None after `timeout`.
    pub fn take_timeout(&self, timeout: Duration) -> Option<CapturedFrame> {
        let mut slot = self.slot.lock().unwrap();
        if slot.is_none() {
            let (guard, _) = self.ready.wait_timeout(slot, timeout).unwrap();
            slot = guard;
        }
        slot.take()
    }

}

impl Default for FrameSlot {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(width: u32, height: u32, fps: u32) -> Cfg {
        Cfg {
            width,
            height,
            fps,
            bitrate: 8_000_000,
        }
    }

    #[test]
    fn full_panel_is_two_slices() {
        let c = cfg(1280, 800, 30);
        assert_eq!(c.parts(), 2);
        assert_eq!(c.part_h(), 400);
    }

    #[test]
    fn p720_is_one_slice() {
        let c = cfg(1280, 720, 30);
        assert_eq!(c.parts(), 1);
        assert_eq!(c.part_h(), 720);
    }

    #[test]
    fn p1080_splits_evenly() {
        let c = cfg(1920, 1080, 30);
        assert_eq!(c.parts(), 2);
        assert_eq!(c.part_h(), 540);
    }

    #[test]
    fn fps_is_clamped_per_layout() {
        let mut sliced = cfg(1280, 800, 55);
        sliced.normalize();
        assert_eq!(sliced.fps, Cfg::MAX_SLICED_FPS);

        let mut single = cfg(1280, 720, 55);
        single.normalize();
        assert_eq!(single.fps, Cfg::MAX_FPS);

        let mut slow = cfg(1280, 800, 24);
        slow.normalize();
        assert_eq!(slow.fps, 24);
    }
}
