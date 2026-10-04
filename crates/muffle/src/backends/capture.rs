//! Test backends: `CaptureBackend` drives the render fn synchronously from the
//! test thread (deterministic, no device); `NullBackend` discards everything.

use crate::backend::{Backend, BackendError, RenderFn};
use crate::pcm::AudioFormat;
use std::sync::{Arc, Mutex};

struct Shared {
    render: Option<RenderFn>,
    captured: Vec<f32>,
}

pub struct CaptureBackend {
    format: AudioFormat,
    shared: Arc<Mutex<Shared>>,
}

#[derive(Clone)]
pub struct CaptureHandle {
    shared: Arc<Mutex<Shared>>,
}

impl CaptureBackend {
    pub fn new(format: AudioFormat) -> (Self, CaptureHandle) {
        let shared = Arc::new(Mutex::new(Shared {
            render: None,
            captured: Vec::new(),
        }));
        (
            CaptureBackend {
                format,
                shared: shared.clone(),
            },
            CaptureHandle { shared },
        )
    }
}

impl Backend for CaptureBackend {
    fn format(&self) -> AudioFormat {
        self.format
    }
    fn start(&mut self, render: RenderFn) -> Result<(), BackendError> {
        self.shared
            .lock()
            .expect("mutex poisoned: a holder panicked")
            .render = Some(render);
        Ok(())
    }
    fn stop(&mut self) {
        self.shared
            .lock()
            .expect("mutex poisoned: a holder panicked")
            .render = None;
    }
}

impl CaptureHandle {
    /// Pull one block of `frames` stereo frames through the render fn.
    pub fn render_block(&self, frames: usize) -> Vec<f32> {
        let mut s = self
            .shared
            .lock()
            .expect("mutex poisoned: a holder panicked");
        let mut buf = vec![0.0f32; frames * 2];
        if let Some(r) = s.render.as_mut() {
            r(&mut buf);
        }
        s.captured.extend_from_slice(&buf);
        buf
    }

    pub fn captured(&self) -> Vec<f32> {
        self.shared
            .lock()
            .expect("mutex poisoned: a holder panicked")
            .captured
            .clone()
    }

    pub fn started(&self) -> bool {
        self.shared
            .lock()
            .expect("mutex poisoned: a holder panicked")
            .render
            .is_some()
    }
}

pub struct NullBackend {
    pub format: AudioFormat,
}

impl NullBackend {
    pub fn new(format: AudioFormat) -> Self {
        NullBackend { format }
    }
}

impl Backend for NullBackend {
    fn format(&self) -> AudioFormat {
        self.format
    }
    fn start(&mut self, _render: RenderFn) -> Result<(), BackendError> {
        Ok(())
    }
    fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_backend_pulls_and_records() {
        let fmt = AudioFormat {
            rate: 48000,
            channels: 2,
        };
        let (mut be, handle) = CaptureBackend::new(fmt);
        assert!(!handle.started());
        let mut counter = 0.0f32;
        be.start(Box::new(move |out| {
            for s in out.iter_mut() {
                *s = counter;
                counter += 1.0;
            }
        }))
        .unwrap();
        assert!(handle.started());
        let b1 = handle.render_block(2);
        assert_eq!(b1, vec![0.0, 1.0, 2.0, 3.0]);
        let b2 = handle.render_block(1);
        assert_eq!(b2, vec![4.0, 5.0]);
        assert_eq!(handle.captured().len(), 6);
        be.stop();
        assert!(!handle.started());
    }
}
