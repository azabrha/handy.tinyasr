<div align="center">

<p>
  <a href="README.fa.md">فارسی</a>
  &nbsp;|&nbsp;
  <a href="README.md"><strong>English</strong></a>
</p>

</div>

# TinyDict

TinyDict is a small push-to-talk dictation app for Persian and English.
Hold the hotkey, speak, and release it. The text is pasted into the app that has focus.
Speech recognition runs offline on your computer with [tinyasr](vendor/tinyasr).

The app lives in the system tray. It has no window.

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

- Hold the hotkey (default `Ctrl+Shift+Space`), speak, then release it.
- Tray menu:
  - **Language**: `Auto (fa/en)` (detect Persian or English), `Persian`, `English`.
  - **Hotkey**: `Ctrl+Shift+Space`, `Ctrl+Alt+Space`, `F9`.
  - **Start at login**: start TinyDict when you log in.
  - **Recent**: the last 10 texts; click one to paste it again.
  - **Quit**.
- Settings are saved in `%APPDATA%\tinydict\settings.txt`.

## Repository layout

```text
crates/core/          engine, audio, settings, history, push-to-talk flow (no GUI)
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
