use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use openh264::encoder::{
    BitRate, Complexity, Encoder, EncoderConfig, FrameRate, Profile, QpRange, RateControlMode,
    SpsPpsStrategy, UsageType, VuiConfig,
};
use openh264::formats::YUVSource;
use openh264::OpenH264API;
use rayon::prelude::*;

use crate::frame::{Cfg, EncodedFrame, FrameSlot};
use crate::hub::Hub;

/// Planar I420 frame in full range (0..255), BT.709 matrix.
pub struct I420 {
    width: usize,
    height: usize,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

impl I420 {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            y: vec![0; width * height],
            u: vec![128; (width / 2) * (height / 2)],
            v: vec![128; (width / 2) * (height / 2)],
        }
    }

    fn sharpen(&mut self) {
        sharpen_luma(&mut self.y, self.width, self.height);
    }
}

impl YUVSource for I420 {
    fn dimensions(&self) -> (usize, usize) {
        (self.width, self.height)
    }
    fn strides(&self) -> (usize, usize, usize) {
        (self.width, self.width / 2, self.width / 2)
    }
    fn y(&self) -> &[u8] {
        &self.y
    }
    fn u(&self) -> &[u8] {
        &self.u
    }
    fn v(&self) -> &[u8] {
        &self.v
    }
}

/// Box-filter downscale fused with BGRA8 -> full-range BT.709 I420 conversion.
///
/// Luma and chroma are produced in two separate row-parallel passes. Each pass
/// touches every source pixel exactly once, and every pixel needs a single
/// integer division, which keeps a 1920x1080 -> 1152x720 conversion well inside
/// the 16 ms budget of 60 fps.
struct Scaler {
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    xs: Vec<(usize, usize)>,
    ys: Vec<(usize, usize)>,
}

fn ranges(src: usize, dst: usize) -> Vec<(usize, usize)> {
    (0..dst)
        .map(|d| {
            let start = (d * src) / dst;
            let end = (((d + 1) * src + dst - 1) / dst).clamp(start + 1, src);
            (start, end)
        })
        .collect()
}

impl Scaler {
    fn new(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Self {
        Self {
            src_w: src_w as usize,
            src_h: src_h as usize,
            dst_w: dst_w as usize,
            xs: ranges(src_w as usize, dst_w as usize),
            ys: ranges(src_h as usize, dst_h as usize),
        }
    }

    fn convert(&self, src: &[u8], dst: &mut I420) {
        let src_stride = self.src_w * 4;
        let dst_w = self.dst_w;
        let src_w = self.src_w;
        let xs = &self.xs;
        let ys = &self.ys;

        // ---- luma ----
        const LUMA_BAND: usize = 8;
        dst.y
            .par_chunks_mut(LUMA_BAND * dst_w)
            .enumerate()
            .for_each(|(band, y_out)| {
                let first = band * LUMA_BAND;
                let rows = y_out.len() / dst_w;
                for local in 0..rows {
                    let dy = first + local;
                    let (y0, y1) = ys[dy];
                    let rows_src = &src[y0 * src_stride..y1 * src_stride];
                    let row_count = (y1 - y0) as u32;
                    let out = &mut y_out[local * dst_w..local * dst_w + dst_w];

                    for (dx, &(x0, x1)) in xs.iter().enumerate() {
                        let mut sb = 0u32;
                        let mut sg = 0u32;
                        let mut sr = 0u32;
                        for row in rows_src.chunks_exact(src_stride) {
                            for px in row[x0 * 4..x1 * 4].chunks_exact(4) {
                                sb += px[0] as u32;
                                sg += px[1] as u32;
                                sr += px[2] as u32;
                            }
                        }
                        let div = 256 * row_count * (x1 - x0) as u32;
                        // BT.709, full range, fixed point /256, folded into one division.
                        out[dx] = ((54 * sr + 183 * sg + 19 * sb) / div).min(255) as u8;
                    }
                }
            });

        // ---- chroma ----
        let chroma_w = dst_w / 2;
        dst.u
            .par_chunks_mut(chroma_w)
            .zip(dst.v.par_chunks_mut(chroma_w))
            .enumerate()
            .for_each(|(cy, (u_row, v_row))| {
                for cx in 0..chroma_w {
                    let (x0, _) = xs[2 * cx];
                    let (_, x1) = xs[2 * cx + 1];
                    let (y0, _) = ys[2 * cy];
                    let (_, y1) = ys[2 * cy + 1];

                    let mut sb = 0u32;
                    let mut sg = 0u32;
                    let mut sr = 0u32;
                    for y in y0..y1 {
                        let row = &src[y * src_stride..y * src_stride + src_w * 4];
                        for px in row[x0 * 4..x1 * 4].chunks_exact(4) {
                            sb += px[0] as u32;
                            sg += px[1] as u32;
                            sr += px[2] as u32;
                        }
                    }
                    let n = ((x1 - x0) * (y1 - y0)) as i32;
                    let div = 256 * n;
                    let (sb, sg, sr) = (sb as i32, sg as i32, sr as i32);
                    let cb = 128 + (128 * sb - 29 * sr - 99 * sg) / div;
                    let cr = 128 + (128 * sr - 116 * sg - 12 * sb) / div;
                    u_row[cx] = cb.clamp(0, 255) as u8;
                    v_row[cx] = cr.clamp(0, 255) as u8;
                }
            });
    }
}

/// Light unsharp mask on luma. The area-average downscale plus the H.264 loop
/// filter both soften text and 1 px lines; giving the detail back before
/// encoding costs ~1 ms and makes small UI text readable again.
fn sharpen_luma(y: &mut [u8], w: usize, h: usize) {
    const AMOUNT: i32 = 6; // /16
    if w < 3 || h < 3 {
        return;
    }
    let src = y.to_vec();
    y.par_chunks_mut(w).enumerate().for_each(|(row, out)| {
        if row == 0 || row + 1 == h {
            return;
        }
        let up = &src[(row - 1) * w..row * w];
        let cur = &src[row * w..(row + 1) * w];
        let dn = &src[(row + 1) * w..(row + 2) * w];
        out[0] = cur[0];
        out[w - 1] = cur[w - 1];
        for x in 1..w - 1 {
            let c = cur[x] as i32;
            let blur = (cur[x - 1] as i32 + cur[x + 1] as i32 + up[x] as i32 + dn[x] as i32) >> 2;
            out[x] = (c + ((c - blur) * AMOUNT) / 16).clamp(0, 255) as u8;
        }
    });
}

fn is_keyframe(annexb: &[u8]) -> bool {
    let mut i = 0;
    while i + 4 < annexb.len() {
        if annexb[i] == 0 && annexb[i + 1] == 0 && annexb[i + 2] == 1 {
            if annexb[i + 3] & 0x1f == 5 {
                return true;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    false
}

struct PartPipe {
    scaler: Option<Scaler>,
    yuv: I420,
    encoder: Encoder,
    /// Source row covered by this slice.
    src_row0: usize,
    src_rows: usize,
    /// Frame counter for this slice, sent to the app so it can spot drops.
    seq: u32,
}

struct Pipeline {
    cfg: Cfg,
    part_h: u32,
    parts: Vec<PartPipe>,
}

impl Pipeline {
    fn new(cfg: Cfg) -> Option<Self> {
        let n = cfg.parts();
        let part_h = cfg.part_h();
        let part_bitrate = (cfg.bitrate / n).max(500_000);

        let mut parts = Vec::with_capacity(n as usize);
        for _ in 0..n {
            let config = EncoderConfig::new()
                .bitrate(BitRate::from_bps(part_bitrate))
                .max_frame_rate(FrameRate::from_hz(cfg.fps as f32))
                .usage_type(UsageType::ScreenContentRealTime)
                .complexity(Complexity::Medium)
                .profile(Profile::Baseline)
                .rate_control_mode(RateControlMode::Bitrate)
                .sps_pps_strategy(SpsPpsStrategy::ConstantId)
                .num_threads(1)
                // Screen-content mode rejects AQ/background detection anyway; set it
                // explicitly to stop OpenH264 printing warnings every start.
                .adaptive_quantization(false)
                .background_detection(false)
                // Keep the quantizer in a detail-preserving band: without a cap the
                // rate controller happily starves static text down to QP 40+.
                .qp(QpRange::new(18, 30))
                .vui(VuiConfig::bt709().full_range(true));

            let encoder = Encoder::with_api_config(OpenH264API::from_source(), config).ok()?;
            parts.push(PartPipe {
                scaler: None,
                yuv: I420::new(cfg.width as usize, part_h as usize),
                encoder,
                src_row0: 0,
                src_rows: part_h as usize,
                seq: 0,
            });
        }

        Some(Self { cfg, part_h, parts })
    }

    fn ensure_scaler(&mut self, frame_w: u32, frame_h: u32) {
        let n = self.parts.len();
        let base = frame_h as usize / n;
        let last = frame_h as usize - base * (n - 1);

        let mut rebuild = false;
        for (i, part) in self.parts.iter_mut().enumerate() {
            part.src_row0 = i * base;
            part.src_rows = if i + 1 == n { last } else { base };
            let ok = part
                .scaler
                .as_ref()
                .map_or(false, |s| s.src_w == frame_w as usize && s.src_h == part.src_rows);
            if !ok {
                rebuild = true;
            }
        }
        if !rebuild {
            return;
        }

        for part in self.parts.iter_mut() {
            part.scaler = Some(Scaler::new(
                frame_w,
                part.src_rows as u32,
                self.cfg.width,
                self.part_h,
            ));
            part.yuv = I420::new(self.cfg.width as usize, self.part_h as usize);
        }
    }

    /// Converts and sharpens every slice into its own I420 buffer.
    fn convert(&mut self, data: &[u8], frame_w: u32) {
        let stride = frame_w as usize * 4;
        for part in self.parts.iter_mut() {
            let start = part.src_row0 * stride;
            let end = start + part.src_rows * stride;
            if end > data.len() {
                continue;
            }
            part.scaler
                .as_ref()
                .unwrap()
                .convert(&data[start..end], &mut part.yuv);
            part.yuv.sharpen();
        }
    }
}

pub fn run(slot: Arc<FrameSlot>, hub: Arc<Hub>) {
    let mut cfg = hub.cfg();
    let mut pipeline = match Pipeline::new(cfg) {
        Some(p) => p,
        None => {
            eprintln!("encoder init failed");
            return;
        }
    };

    let mut last_key = Instant::now() - Duration::from_secs(10);
    let mut next_at = Instant::now();
    let mut fps_win = Instant::now();
    let mut fps_count = 0u32;
    let mut acc_conv = 0f32;
    let mut acc_enc = 0f32;
    let mut acc_bytes = 0f32;
    let mut announced = false;
    let mut have_frame = false;

    loop {
        // Pace to cfg.fps without ever holding a stale frame: wait for the next
        // slot, then pull the newest capture. Encoding a frame takes the same
        // budget as the interval, so the deadline is measured from the start.
        if let Some(rest) = next_at.checked_duration_since(Instant::now()) {
            thread::sleep(rest);
        }

        // An idle desktop produces no DXGI frames at all, which would leave a
        // freshly connected client on a black screen until something changes.
        // Re-encode the last converted frame every 400 ms instead.
        let frame = slot.take_timeout(Duration::from_millis(400));
        if frame.is_none() && !have_frame {
            continue;
        }

        // Live settings: rebuild the encoder when the client asks for new ones.
        let wanted = hub.cfg();
        if wanted != cfg {
            if let Some(p) = Pipeline::new(wanted) {
                pipeline = p;
                cfg = wanted;
                announced = false;
                last_key = Instant::now() - Duration::from_secs(10);
            }
        }

        if !announced {
            // Tell every client the stream geometry before the first frame that
            // uses it, so their decoder is ready.
            hub.broadcast_text(cfg.json());
            announced = true;
        }

        let interval = Duration::from_micros(1_000_000 / cfg.fps.max(1) as u64);
        let start = Instant::now();

        let t0 = Instant::now();
        if let Some(frame) = frame {
            pipeline.ensure_scaler(frame.width, frame.height);
            pipeline.convert(&frame.data, frame.width);
            have_frame = true;
        }
        let t_conv = t0.elapsed().as_secs_f32() * 1000.0;

        let want_key = last_key.elapsed() > Duration::from_secs(4) || hub.take_key_request();
        if want_key {
            for part in pipeline.parts.iter_mut() {
                part.encoder.force_intra_frame();
            }
            last_key = Instant::now();
        }

        // Every slice is its own H.264 stream for its own hardware decoder, but
        // all of them make up one picture: encode them first, then publish the
        // whole frame at once so a client never gets half of it. The slices are
        // independent streams, so they encode in parallel.
        let t1 = Instant::now();
        let encoded: Vec<(usize, Vec<u8>)> = pipeline
            .parts
            .par_iter_mut()
            .enumerate()
            .map(|(index, part)| {
                let payload = match part.encoder.encode(&part.yuv) {
                    Ok(b) => b.to_vec(),
                    Err(e) => {
                        eprintln!("encode error: {e}");
                        Vec::new()
                    }
                };
                (index, payload)
            })
            .collect();
        let mut bytes = 0usize;
        let mut group: Vec<Arc<EncodedFrame>> = Vec::with_capacity(pipeline.parts.len());
        for (index, payload) in encoded {
            if payload.is_empty() {
                continue;
            }
            bytes += payload.len();
            let part = &mut pipeline.parts[index];
            let seq = part.seq;
            part.seq = part.seq.wrapping_add(1);
            group.push(Arc::new(EncodedFrame {
                key: is_keyframe(&payload),
                payload,
                part: index as u8,
                seq,
            }));
        }
        if !group.is_empty() {
            hub.broadcast_frame(group);
        }

        if bytes == 0 {
            next_at = start + interval;
            continue;
        }
        let t_enc = t1.elapsed().as_secs_f32() * 1000.0;
        next_at = start + interval;

        fps_count += 1;
        acc_conv += t_conv;
        acc_enc += t_enc;
        acc_bytes += bytes as f32;

        if fps_win.elapsed() >= Duration::from_secs(2) {
            let secs = fps_win.elapsed().as_secs_f32();
            let n = fps_count.max(1) as f32;
            println!(
                "{:>5.1} fps   convert {:>4.1} ms   encode {:>4.1} ms   {:>5.1} KB/frame   {}",
                fps_count as f32 / secs,
                acc_conv / n,
                acc_enc / n,
                acc_bytes / n / 1024.0,
                cfg.summary()
            );
            fps_win = Instant::now();
            fps_count = 0;
            acc_conv = 0.0;
            acc_enc = 0.0;
            acc_bytes = 0.0;
        }
    }
}
