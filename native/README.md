# Dawsha 2

The Rust workspace of the app. `docs/native/` holds the design system, how data moves over from Dawsha 1, and accessibility. After changing dependencies, run `packaging/notices.py` to renew the licence notices.

## Programs

- `crates/desktop`: the window, `dawsha-native.exe`.
- `crates/supervisor`: keeps the terminals and their agents alive when the window closes, and talks to it over a named pipe.
- `crates/cli`: the `dawsha-native` command.

The other crates are the parts behind them, one subject each: `terminal`, `sessions`, `git`, `http`, `missions` and so on. `core` has no dependencies.

## Build and check

```
cargo build --release -p dawsha-desktop -p dawsha-supervisor -p dawsha-cli
cargo clippy -p dawsha-desktop --all-targets -- -D warnings
cargo test -p dawsha-core
```

On macOS 12 or later, run `packaging/build-mac.sh` to build the app bundle and zip in `target/dist` for this machine, or `packaging/build-mac.sh arm64` or `x64` for one architecture; the other one needs `rustup target add aarch64-apple-darwin` or `x86_64-apple-darwin`. It needs .NET 8, Xcode command-line tools and Rust. Set `CARGO_TARGET_DIR` to change the output directory, or `DAWSHA_SKIP_BUILD=1` to package existing release binaries. `DAWSHA_SIGN_IDENTITY` selects a signing identity; the default is ad-hoc signing.

GitHub runs the lint, all tests on Windows and macOS, the installer and the Mac apps on every push (`.github/workflows/native.yml`). A release uses the installer and the Mac apps its pull request built from the same files. `native-release.yml`, started by hand, makes a draft release and never publishes one.

## Try it without touching your own data

Set these before starting the window:

- `DAWSHA_NATIVE_PIPE`: a pipe name of its own, so it does not talk to your running Dawsha.
- `DAWSHA_NATIVE_HOME`: another data folder.
- `DAWSHA_NATIVE_CLAUDE`, `DAWSHA_NATIVE_CODEX`, `DAWSHA_NATIVE_AGY`, `DAWSHA_NATIVE_SHELL`: programs to run instead of the real agents and shell.
- `DAWSHA_NATIVE_LAYOUT=gallery`: every interface component on one page.
