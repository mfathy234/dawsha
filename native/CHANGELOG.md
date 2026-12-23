# Changelog

Changes to Dawsha Native, the preview written in Rust. The released Dawsha app has its own notes.

## [0.9.0] - 2026-12-23

### Added

- **A native app:** Dawsha rewritten in Rust, as a preview you can install beside Dawsha. It has its own window, data folder (`%LOCALAPPDATA%\DawshaNative`), Start menu entry and updates.
- **Portable zip:** unzip it anywhere you can write; its own data stays in the `data` folder beside it. A new version is a new zip.
- **Update channels:** Settings, Updates picks **Stable** or **Preview**. Changing back to Stable never downgrades by itself; **Go back** does, after asking.
- **dawsha-native command:** off until you turn it on in Settings, General. The `dawsha` command of the released app is not changed.

### Changed

- **For people coming from Dawsha:** screens and controls are drawn natively, so some look or behave differently, and some things may be missing or work less well. Keep Dawsha installed while you try it.
- **Your projects and settings:** the preview keeps its own. Settings, Import and the start guide offer **Bring everything over from Dawsha** (projects, layouts, prompts, preferences, missions, history; no passwords).
- **Installing an update** ends running sessions; you are asked first, with how many.
