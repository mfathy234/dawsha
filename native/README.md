# Native Dawsha (prototype)

The Rust workspace from `docs/plans/2026-12-15-native-rust-port.md`. Electron Dawsha keeps shipping; nothing here is part of a release yet.

- `crates/core`: portable session logic, standard library only: versioned frames, generation and sequence dedup, byte-capped scrollback, dirty rows and a bounded byte queue for backpressure.

```
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --all --check
```
