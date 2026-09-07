#![forbid(unsafe_code)]
//! `muffle` — the engine's audio engine (port of `muffle.dll`).
//! Public contract = the original `Muffle::ISound` façade; internals are a thin
//! layer over `symphonia` (decode) + `cpal` (output) + our mixer.
//! See `recon/RECON.md` and `docs/superpowers/specs/2026-07-23-muffle-audio-port-design.md`.

pub mod api;
pub mod backend;
pub mod backends;
pub mod decode;
pub mod emitter;
pub mod kernel;
pub mod math;
pub mod mixer;
pub mod pcm;
pub mod script;
#[doc(hidden)]
pub mod testutil;
pub mod theme;
pub mod voice;

pub use api::{Sound, StreamHandle};
pub use backend::{Backend, BackendError};
pub use backends::{CaptureBackend, CaptureHandle, CpalBackend, NullBackend};
pub use emitter::Emitter;
pub use kernel::{DirSource, FileSource, MllFsSource};
pub use math::{Listener, Vec3};
pub use script::{parse_str, Category, SoundDef};
