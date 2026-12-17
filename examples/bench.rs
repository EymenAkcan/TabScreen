use std::time::Instant;

use openh264::encoder::{
    BitRate, Complexity, Encoder, EncoderConfig, FrameRate, Profile, RateControlMode,
    SpsPpsStrategy, UsageType, VuiConfig,
};
use openh264::formats::{BgraSliceU8, YUVBuffer};
use openh264::OpenH264API;

fn run(label: &str, usage: UsageType, complexity: Complexity, threads: u16) {
    let (w, h) = (1280usize, 720usize);
    let mut data = vec![30u8; w * h * 4];
    for px in data.chunks_exact_mut(4) {
        px[3] = 255;
    }

    let cfg = EncoderConfig::new()
        .bitrate(BitRate::from_bps(6_000_000))
        .max_frame_rate(FrameRate::from_hz(30.0))
        .usage_type(usage)
        .complexity(complexity)
        .profile(Profile::Baseline)
        .rate_control_mode(RateControlMode::Bitrate)
        .sps_pps_strategy(SpsPpsStrategy::ConstantId)
        .num_threads(threads)
        .vui(VuiConfig::bt709());

    let mut enc = Encoder::with_api_config(OpenH264API::from_source(), cfg).unwrap();

    let mut total_bytes = 0usize;
    let frames = 60;
    let start = Instant::now();
    for i in 0..frames {
        // paint a moving rectangle so inter prediction has work to do
        let bx = (i * 13) % (w - 200);
        for y in 100..300 {
            let row = y * w * 4;
            for x in bx..bx + 200 {
                let o = row + x * 4;
                data[o] = 200;
                data[o + 1] = 200;
                data[o + 2] = 220;
            }
        }
        let yuv = YUVBuffer::from_bgra8_source(BgraSliceU8::new(&data, (w, h)));
        let bs = enc.encode(&yuv).unwrap();
        total_bytes += bs.to_vec().len();
    }
    let elapsed = start.elapsed();
    println!(
        "{label:<28} {:>7.1} ms/frame  {:>6.1} fps  {:>6.1} KB/frame",
        elapsed.as_secs_f64() * 1000.0 / frames as f64,
        frames as f64 / elapsed.as_secs_f64(),
        total_bytes as f64 / frames as f64 / 1024.0
    );
}

fn main() {
    run(
        "screen-rt / low / 1t",
        UsageType::ScreenContentRealTime,
        Complexity::Low,
        1,
    );
    run(
        "screen-rt / low / 0t",
        UsageType::ScreenContentRealTime,
        Complexity::Low,
        0,
    );
    run(
        "camera-rt / low / 1t",
        UsageType::CameraVideoRealTime,
        Complexity::Low,
        1,
    );
    run(
        "camera-rt / medium / 1t",
        UsageType::CameraVideoRealTime,
        Complexity::Medium,
        1,
    );
}
