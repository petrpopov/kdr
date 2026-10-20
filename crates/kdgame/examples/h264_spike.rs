//! Spike: prove openh264 0.6 decodes our ffmpeg-transcoded Annex-B streams.
//! Run: cargo run -p kdgame --example h264_spike -- "$KDR_GAME_DIR/Video/intro.h264"
use openh264::formats::YUVSource;

fn main() {
    let path = std::env::args().nth(1).expect("usage: spike <file.h264>");
    let bytes = std::fs::read(&path).expect("read");
    let mut decoder = openh264::decoder::Decoder::new().expect("decoder");
    let mut frames = 0usize;
    for nal in openh264::nal_units(&bytes) {
        match decoder.decode(nal) {
            Ok(Some(yuv)) => {
                let (w, h) = yuv.dimensions();
                if frames == 0 {
                    println!("frame 0: {w}x{h}");
                }
                frames += 1;
            }
            Ok(None) => {}
            Err(e) => println!("decode err (non-fatal): {e}"),
        }
    }
    println!("total frames decoded: {frames}");
}
