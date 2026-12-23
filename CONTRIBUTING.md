# Contributing to Dawsha

Thanks for helping. Dawsha is a native Windows app written in Rust, in `native/`. Changes are easiest to review when they are focused.

## Set up

```
cd native
cargo run -p dawsha-desktop
```

Requirements: Windows and the stable Rust toolchain (MSVC). [native/README.md](native/README.md) says what each crate does and how to try the app without touching your own data.

## Before you open a pull request

- `cargo clippy -p <crate> --all-targets -- -D warnings` and `cargo fmt -p <crate>` are clean for the crates you changed. GitHub runs both, and all tests, on every pull request.
- Add a test where a bug would lose data, leak a secret or break a main flow. Tests use temporary folders and stand-in agent commands, never your real settings, sign-ins or the network.
- Build screens from the pieces in `native/crates/desktop/src/ui/`, described in [docs/native/design-system.md](docs/native/design-system.md).
- Never commit images or fixtures that show real project names, session titles or personal paths.

The Electron code of Dawsha 1 is in `src/`. It gets no new features.

## Commits and pull requests

Use short, imperative Conventional Commit messages (`feat:`, `fix:`, `refactor:`, `docs:`, `test:`, `chore:`). One logical change per pull request, with a description of what changed and how you tested it.

## Reporting bugs

Open an issue using the bug template. Include the Dawsha version, Windows version, which agent was involved and steps to reproduce.

## License

By contributing you agree that your contributions are licensed under the MIT License.
