use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, Receiver, Sender};

use crate::frame::{Cfg, EncodedFrame};

/// What a connected client receives: one whole encoded frame (every slice of
/// it) or a JSON control message.
///
/// Slices must travel as one item: the tablet decodes them with separate
/// hardware codecs and shows them side by side, so delivering only the top half
/// of a frame left the picture visibly split ("one half is a different moment")
/// and kept it that way until the next IDR.
pub enum OutMsg {
    Frames(Arc<Vec<Arc<EncodedFrame>>>),
    Text(String),
}

/// Fan-out of encoded frames to connected clients, plus the newest keyframe so
/// a fresh tab can start decoding immediately.
pub struct Hub {
    cfg: Mutex<Cfg>,
    clients: Mutex<Vec<Sender<OutMsg>>>,
    latest_key: Mutex<Vec<Option<Arc<EncodedFrame>>>>,
    key_requested: AtomicBool,
    /// When a full client queue last forced a keyframe.
    drop_key_at: Mutex<Option<Instant>>,
    pub stats: Mutex<HubStats>,
}

#[derive(Default, Clone)]
pub struct HubStats {
    pub clients: usize,
    pub last_frame_bytes: usize,
    pub total_frames: u64,
    pub total_bytes: u64,
}

impl Hub {
    pub fn new(cfg: Cfg) -> Self {
        Self {
            cfg: Mutex::new(cfg),
            clients: Mutex::new(Vec::new()),
            latest_key: Mutex::new(vec![None; cfg.parts() as usize]),
            key_requested: AtomicBool::new(false),
            drop_key_at: Mutex::new(None),
            stats: Mutex::new(HubStats::default()),
        }
    }

    pub fn cfg(&self) -> Cfg {
        *self.cfg.lock().unwrap()
    }

    /// Updates the stream settings. The encoder notices on its next frame and
    /// reconfigures itself, then announces the new config to every client.
    pub fn set_cfg(&self, cfg: Cfg) -> bool {
        let mut current = self.cfg.lock().unwrap();
        if *current == cfg {
            return false;
        }
        *current = cfg;
        drop(current);
        self.latest_key
            .lock()
            .unwrap()
            .resize(cfg.parts().max(1) as usize, None);
        true
    }

    pub fn subscribe(&self) -> (Receiver<OutMsg>, Vec<Arc<EncodedFrame>>) {
        let (tx, rx) = bounded(2); // two whole frames at most: always newest
        self.clients.lock().unwrap().push(tx);
        // A fresh client cannot decode mid-GOP: ask the encoder for an IDR now.
        self.request_keyframe();
        let parts = self.cfg().parts().max(1) as usize;
        let keys: Vec<Arc<EncodedFrame>> = self
            .latest_key
            .lock()
            .unwrap()
            .iter()
            .take(parts)
            .flatten()
            .cloned()
            .collect();
        (rx, keys)
    }

    /// Publishes every slice of one frame as a single queue item, so a slow
    /// client drops the whole frame instead of half of it.
    ///
    /// The old code queued each slice separately into a 2-slot channel: with two
    /// slices per frame the second one was routinely refused, which froze or
    /// corrupted one half of the picture while the other half kept moving. That
    /// is the "top and bottom show different moments" tearing.
    pub fn broadcast_frame(&self, frames: Vec<Arc<EncodedFrame>>) {
        if frames.is_empty() {
            return;
        }

        {
            let mut keys = self.latest_key.lock().unwrap();
            for frame in &frames {
                if frame.key {
                    let index = frame.part as usize;
                    if index < keys.len() {
                        keys[index] = Some(frame.clone());
                    }
                }
            }
        }

        let bytes: usize = frames.iter().map(|f| f.payload.len()).sum();
        let count = frames.len() as u64;
        let group = Arc::new(frames);

        {
            let mut stats = self.stats.lock().unwrap();
            let mut clients = self.clients.lock().unwrap();
            let mut dropped = false;
            clients.retain(|tx| {
                match tx.try_send(OutMsg::Frames(group.clone())) {
                    Ok(()) => true,
                    Err(crossbeam_channel::TrySendError::Full(_)) => {
                        // The client is behind. The whole frame is gone, so both
                        // slices stay in step; ask for an IDR, rate limited so a
                        // saturated link does not turn into a keyframe storm.
                        dropped = true;
                        true
                    }
                    Err(crossbeam_channel::TrySendError::Disconnected(_)) => false,
                }
            });
            stats.clients = clients.len();
            stats.last_frame_bytes = bytes;
            stats.total_frames += count;
            stats.total_bytes += bytes as u64;
            drop(clients);
            drop(stats);
            if dropped {
                self.request_keyframe_throttled();
            }
        }
    }

    /// Requests an IDR at most once a second, for recovery after dropped frames.
    fn request_keyframe_throttled(&self) {
        let mut at = self.drop_key_at.lock().unwrap();
        if at.map_or(true, |last| last.elapsed() >= Duration::from_millis(1000)) {
            *at = Some(Instant::now());
            self.key_requested.store(true, Ordering::Relaxed);
        }
    }

    /// Sends a control message (config change, notice) to every client.
    /// Control messages must not be dropped, so this one may block briefly while
    /// a slow socket drains.
    pub fn broadcast_text(&self, text: String) {
        let mut clients = self.clients.lock().unwrap();
        clients.retain(|tx| tx.send(OutMsg::Text(text.clone())).is_ok());
    }

    pub fn request_keyframe(&self) {
        self.key_requested.store(true, Ordering::Relaxed);
    }

    pub fn take_key_request(&self) -> bool {
        self.key_requested.swap(false, Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Cfg {
        Cfg {
            width: 1280,
            height: 800,
            fps: 30,
            bitrate: 8_000_000,
        }
    }

    fn frame(part: u8, key: bool) -> Arc<EncodedFrame> {
        Arc::new(EncodedFrame {
            payload: vec![part; 10],
            key,
            part,
            seq: 0,
        })
    }

    #[test]
    fn all_slices_of_a_frame_arrive_as_one_item() {
        let hub = Hub::new(cfg());
        let (rx, keys) = hub.subscribe();
        assert!(keys.is_empty());

        hub.broadcast_frame(vec![frame(0, true), frame(1, true)]);

        match rx.try_recv().expect("one whole frame") {
            OutMsg::Frames(f) => {
                assert_eq!(f.len(), 2);
                assert_eq!(f[0].part, 0);
                assert_eq!(f[1].part, 1);
            }
            OutMsg::Text(_) => panic!("expected frames"),
        }
        assert!(rx.try_recv().is_err(), "no second half-frame item");

        // Both keyframes are cached for the next client.
        let (_rx, keys) = hub.subscribe();
        assert_eq!(keys.len(), 2);
    }

    #[test]
    fn full_queue_drops_whole_frames_and_asks_for_a_keyframe() {
        let hub = Hub::new(cfg());
        let (rx, _) = hub.subscribe();
        hub.take_key_request(); // subscribe() asked once; ignore that

        for _ in 0..3 {
            hub.broadcast_frame(vec![frame(0, false), frame(1, false)]);
        }

        let first = rx.try_recv().expect("first frame");
        let second = rx.try_recv().expect("second frame");
        for item in [first, second] {
            match item {
                OutMsg::Frames(f) => assert_eq!(f.len(), 2, "never half a frame"),
                OutMsg::Text(_) => panic!("expected frames"),
            }
        }
        assert!(rx.try_recv().is_err(), "queue held exactly two whole frames");
        assert!(hub.take_key_request(), "a dropped frame requests an IDR");
    }
}
