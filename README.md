<div align="center">

<p>
  <a href="README.fa.md">فارسی</a>
  &nbsp;|&nbsp;
  <a href="README.md"><strong>English</strong></a>
</p>

</div>

# TinyDict

TinyDict is a small dictation app for Persian and English.
Press the hotkey, speak, and press it again. The text is pasted into the app that has focus.
Speech recognition runs offline on your computer with [tinyasr](vendor/tinyasr).

The app lives in the system tray. A small panel shows the status and the text while you speak.

## Platforms

| Platform | State |
| --- | --- |
| Windows x64 | built and packaged by CI |
| macOS ARM | code is in the repository; the CI build is paused for now |

## Install (Windows)

1. Download `TinyDict-windows-x64.zip` from the Releases page of this repository.
2. Unpack it to any folder. Keep `tinydict.exe` and the `models` folder together.
3. Run `tinydict.exe`. The icon appears in the system tray.

## Use

- Press the hotkey (default `Ctrl+Shift+B`, left or right Ctrl and Shift), speak, then press
  it again or click **Stop**.
- The panel shows the status and the live text (updated about once a second). It never takes
  the focus from your app. **Copy** copies the text, **Close** hides the panel.
- Tray menu:
  - **Language**: `Auto (fa/en)` (detect Persian or English), `Persian`, `English`.
  - **Hotkey**: `Ctrl+Shift+B`, `Ctrl+Shift+Space`, `Ctrl+Alt+Space`, `F9`, or
    **Record a new hotkey...**: press the keys you want (Esc cancels).
  - **Auto stop on silence**: `Off`, `1 s`, `2 s`, `3 s`, `5 s`. The recording stops after this
    much silence that follows speech.
  - **After stop**: `Paste into the app` (default), `Copy to clipboard`, or `Only show` in the panel.
  - **Start at login**: start TinyDict when you log in.
  - **Recent**: the last 10 texts; click one to copy it.
  - **Quit**.
- Settings are saved in `%APPDATA%\tinydict\settings.txt`.
- Errors are written to `tinydict.log`, next to `tinydict.exe`.

## Repository layout

```text
crates/core/          engine, audio, settings, history, dictation flow (no GUI)
crates/app/           tray app and platform code (Windows, macOS)
packaging/            Windows zip and macOS bundle scripts
tools/tinyasr-ref/    reference transcriber for the acceptance tests
tools/tinyasr-test-data.sh  downloads and checks the model files
tests/tinyasr/        test audio and its sources
vendor/tinyasr/       tinyasr, unchanged
models.rev            model revision
models.sha256         model checksums
```

## Build and test

All builds and tests run on GitHub Actions (`.github/workflows/ci.yml`):

- `lint`: `cargo fmt --check` and `cargo clippy`.
- `core`: unit tests of `crates/core` on Linux x64 and Linux ARM.
- `accept`: the app engine must give exactly the same text as `tools/tinyasr-ref`,
  for Persian and English, on Linux x64 and Linux ARM.
- `app`: builds `tinydict.exe` and packs `TinyDict-windows-x64.zip`.

- `release`: when every job on `main` passes, the zip is published on the Releases page
  with the next patch version (`v1.0.1`, `v1.0.2`, ...). A failed run uses no version.

To build by hand:

```bash
cargo build -p tinydict --profile ci
bash tools/tinyasr-test-data.sh fa en-ru-uk
pwsh packaging/windows/package.ps1
```

## License

GPL-3.0-or-later, see [LICENSE](LICENSE). tinyasr has its own license files in
[vendor/tinyasr](vendor/tinyasr). Sources of the test audio: [tests/tinyasr/SOURCES.txt](tests/tinyasr/SOURCES.txt).
