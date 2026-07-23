//! The output seam (≙ the original's injected `SndServices`): something that
//! owns an output stream and pulls interleaved stereo f32 from a render fn.

use crate::pcm::AudioFormat;

pub type RenderFn = Box<dyn FnMut(&mut [f32]) + Send>;

#[derive(Debug)]
pub struct BackendError(pub String);

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "audio backend error: {}", self.0)
    }
}
impl std::error::Error for BackendError {}

pub trait Backend: Send {
    /// Device output format (rate + 2 channels), known BEFORE start —
    /// the Kernel normalizes all sources to this rate.
    fn format(&self) -> AudioFormat;
    fn start(&mut self, render: RenderFn) -> Result<(), BackendError>;
    fn stop(&mut self);
}
