//! Video playback: decode H.264 (openh264), presented via `skin_ui::FrameSource`. ffmpeg is used
//! OFFLINE (tools/transcode_videos.sh) to make the .h264/.ogg files; it is never a dependency here.
pub mod openh264_source;
// `pub use openh264_source::Openh264Source;` lands with the Phase-6 implementation.
