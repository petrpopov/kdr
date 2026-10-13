# muffle — the audio engine (Rust port of `muffle.dll`)

Port of the KDR/ВЗ:ПИ 1.64 engine's audio module: the thin `Muffle::ISound`
façade over a full audio engine (decoders, DirectSound buffers, 3D emitters,
music themes, the ANTLR `.seng` sound-script). Here: `cpal` output +
`symphonia` decode + our mixer + a hand-written `.seng` parser. Pure safe Rust
(`#![forbid(unsafe_code)]`), no C dependencies (iPad-clean).

- Design spec: `docs/superpowers/specs/2026-07-23-muffle-audio-port-design.md`
- Recon (proofs for the gain law, IEmitter vtable, grammar): `recon/RECON.md`
- Ledger: `oracle/portmap.json` (12/12 exports); divergences:
  `oracle/KNOWN_DIVERGENCES.md`

## Layout
`script/` .seng parser -> `SoundDef` · `decode.rs` symphonia pull pump ·
`pcm.rs` sources + offline resampler · `mixer.rs`/`voice.rs` the sum loop +
gain law (`script.volume × api_vol × fade × distance_atten`) · `kernel.rs`
resolve/cache/streaming · `emitter.rs`/`theme.rs` the IEmitter/IThemeSession
seams · `api.rs` the `Sound` singleton · `backends/` cpal (prod) + capture
(tests).

## Tests & oracle
`cargo test -p muffle` — hermetic by default; with game data (`KDR_GAME_DIR`) set the
env-gated oracles also run (golden `.seng` freshness, WAV sample-exact on real
assets, OGG vs ffmpeg). Live smoke:
`cargo run -p muffle --example play` (real speakers) and
`cargo test -p muffle backends::cpal -- --ignored` (device open/close).

Checker: `python3 tools/check_exports.py <muffle.dll> crates/muffle/oracle/portmap.json`
