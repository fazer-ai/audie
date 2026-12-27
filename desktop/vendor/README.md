# Vendored crates

Each is the published crate with a change of ours, and goes away when a published version has it. `[patch.crates-io]` in `desktop/Cargo.toml` puts it in place of the original.

## pulseaudio 0.3.2

The microphone and the sound on Linux go through it. Its reactor took an interrupted system call for the end of the connection, so a signal at the wrong moment ended a recording or a reading. In `src/client/reactor.rs`, the three system calls try again. The test is `crates/audio/tests/pulse_interrupted.rs`.
