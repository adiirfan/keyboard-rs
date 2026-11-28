# keyboard-rs (Holo Keyboard)

A fast, **100% local-only** Dark Holo (Android 4) Android keyboard written in **Rust** with direct **OpenGL ES 3.0 GPU rendering** (`InputMethodService` + `SurfaceView` → `ANativeWindow` → single-draw-call GPU renderer).

## Privacy
- **Zero `INTERNET` permission** — nothing ever leaves your device.
- Learned words, bigrams, clipboard history, and recent emojis live strictly in app-private storage and can be cleared anytime.

## Features
- **Gboard-style layout**: Clean 4-row letter layout with subtle `1`–`0` top-row long-press hints (optional dedicated number row in Settings), `?123` and `=\<` symbol pages, floating Holo key popups, auto-capitalization, double-space period, multi-touch rollover, spacebar horizontal cursor scrubbing, and swipe-left on Backspace to delete a word.
- **Local previously-used-word suggestions**: Learns words and next-word bigrams on-device; long-press any suggestion to forget it.
- **Built-in Clipboard history & tools**: Local clipboard history with pin (`PIN`) / delete (`×`) / `CLEAR` and quick `COPY` / `CUT` / `PASTE` buttons.
- **Color Emoji picker**: Offline categories + `REC` (recent) grid, rasterized from Android's system color emoji font directly into the GPU texture atlas.
- **Dark Holo Settings**: Accent color (`Holo blue`, `Purple`, `Green`, `Orange`), height (`Compact`, `Normal`, `Tall`), number row toggle, haptics, and a built-in test text box.
