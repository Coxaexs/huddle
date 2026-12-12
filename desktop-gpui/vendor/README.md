Source-only copies of crates.io `webrtc-sys` 0.3.53 and `libwebrtc` 0.4.0 (the versions in Cargo.lock),
wired by `[patch.crates-io]` in Cargo.toml. Only change: `set_volume(f64)` on the audio track
(webrtc-sys: audio_track.h/.cpp/.rs; libwebrtc: native/audio_track.rs, audio_track.rs), which calls
libwebrtc's AudioTrackInterface::SetVolume (per-remote-track gain). The prebuilt libwebrtc is still downloaded as before.
