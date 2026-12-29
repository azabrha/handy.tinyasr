<div align="center">

<p>
  <a href="README.fa.md">فارسی</a>
  &nbsp;|&nbsp;
  <a href="README.md"><strong>English</strong></a>
</p>

</div>

<p align="center"><img src="docs/logo.svg" width="96" height="96" alt="TinyDict logo"></p>

# TinyDict

TinyDict is a small dictation app for Persian and English.
Press the hotkey, speak, and press it again. The text is pasted into the app that has focus.
Speech recognition runs offline on your computer with [tinyasr](vendor/tinyasr).

The app lives in the system tray. A small panel shows the status and the text while you speak.
The tray icon is grey when the app waits, green while it listens, and soft green while it writes the text.

## Platforms

| Platform | State |
| --- | --- |
| Windows x64 | built and packaged by CI |
| macOS ARM (Apple silicon) | built and packaged by CI (ad-hoc signed); not tested on a Mac yet |

## Install (Windows)

1. Download `TinyDict-windows-x64.zip` from the Releases page of this repository.
2. Unpack it to any folder. Keep `tinydict.exe` and the `models` folder together.
3. Run `tinydict.exe`. The icon appears in the system tray.

## Install (macOS)

1. Download `TinyDict-macos-arm64.zip` from the Releases page and unpack it.
   Move `TinyDict.app` to `Applications`.
2. Open it. The app is ad-hoc signed, so macOS blocks it the first time: open
   **System Settings** > **Privacy & Security** and click **Open Anyway**.
3. Allow the microphone when macOS asks. For the paste, allow TinyDict in
   **Privacy & Security** > **Accessibility** (the app opens this page when it needs it).
   With ad-hoc signing, a new version needs this permission again.
4. Updates on macOS: the app finds a new version, and **Open the page** opens its release page.

## Use

- Press the hotkey (default `Ctrl+Shift+B`, left or right Ctrl and Shift), speak, then press
  it again or click **Stop**. `Esc` (or **Cancel**) drops the recording: nothing is pasted.
- The panel (an HTML page in WebView2, light or dark like Windows) shows the status and the
  live text, updated about once a second. Its buttons:
  - **Listen** starts a recording; while it runs it becomes **Stop**.
  - **Copy** works when there is text.
  - **Cancel** shows while a recording or its transcription runs and drops it.
  - The gear opens the settings; **-** (or Esc when nothing runs) hides the panel. `Ctrl+Shift+M` hides it or
    shows it again, from any app.
- Tray menu: **Show panel**, **Settings** (opens the settings), **Recent** (the last 10 texts;
  click one to copy it) and **Quit**.
- Settings: the window grows and shows four categories. Changes are saved at once. The dictate hotkey brings the text view back.
  - **General** > **Start at login**: start TinyDict when you log in.
  - **General** > **Updates**: the version, **Check for updates** and **Update automatically**
    (on by default: a check once a day, the install only while you do not dictate). An update
    downloads only the new `tinydict.exe`, puts it in place of the old one and starts it again.
    Your settings stay, because they are stored apart from the program. A release with new
    models needs the full zip: then the app opens the release page.
  - **Recording** > **Language**: `Auto (Persian / English)` (detect Persian or English),
    `Persian`, `English`.
  - **Recording** > **Auto stop on silence**: `Off`, `1 s`, `2 s`, `3 s`, `5 s`. The recording stops after this
    much silence that follows speech.
  - **Recording** > **After stop**: `Paste` (default) into the app you work in, `Copy` to the
    clipboard, or `Show` in the panel only. With `Paste`:
    - **Then press**: keys pressed after the paste, for example `Enter` to send a chat message.
      Click the key box, then press the keys; a key alone is allowed.
    - **Also keep it in the clipboard**: otherwise the clipboard gets its old text back.
  - **Recording** > **Hide the panel** (with `Paste` or `Copy`): hide the panel when the text is out.
  - **Recording** > **Accuracy / speed**: the beam width of tinyasr, `1`, `2` or `4` (default). Measured on the
    test audio: English WER 11% with beam 1 and 9% with beam 2 or 4; Persian 4% with all.
    Beam 1 was not faster either, so `4` is the best choice.
    Beam 8 is not offered: it was no more accurate than 4.
  - **Shortcuts** > **Dictate** (default `Ctrl+Shift+B`), **Cancel** (default `Esc`) and
    **Show / hide panel** (default `Ctrl+Shift+M`), all from any app: click one, then press the
    new keys (Esc keeps the old ones, except for Cancel, where Esc is a valid key). The three
    must differ. **Cancel** is registered only while a recording or its transcription runs,
    so `Esc` works as usual in other apps the rest of the time.
  - **Panel**: show or hide the Listen, Copy and Settings buttons.
- Settings are saved in `%APPDATA%\tinydict\settings.txt`.
- Errors are written to `tinydict.log`, next to `tinydict.exe`.
- The panel needs the WebView2 Runtime. It is part of Windows 11 and of updated Windows 10.

## Repository layout

```text
crates/core/          engine, audio, settings, history, dictation flow (no GUI)
crates/app/           tray app and platform code (Windows, macOS)
docs/logo.svg         logo
packaging/            Windows zip and macOS bundle scripts
tools/tinyasr-ref/    reference transcriber for the acceptance tests
tools/tinyasr-test-data.sh  downloads and checks the model files
tools/next-version.sh       prints the next release version for CI
tests/tinyasr/        test audio and its sources
tests/panel/          tests of the panel page (Node.js, jsdom)
vendor/tinyasr/       tinyasr, unchanged
models.rev            model revision
models.sha256         model checksums
```

## Build and test

All builds and tests run on GitHub Actions (`.github/workflows/ci.yml`):

- `lint`: `cargo fmt --check` and `cargo clippy`.
- `panel`: tests of the panel page (`crates/app/src/panel.html`) in jsdom (`tests/panel`).
- `core`: unit tests of `crates/core` on Linux x64 and Linux ARM.
- `accept`: the app engine must give exactly the same text as `tools/tinyasr-ref`,
  for Persian and English, on Linux x64 and Linux ARM.
- `app`: builds `tinydict.exe` and packs `TinyDict-windows-x64.zip` (Windows), and on Linux cross-builds, signs (`rcodesign`) and zips `TinyDict.app` for macOS ARM
  (`TinyDict-macos-arm64.zip`), with the macOS SDK and `rust-lld`.

- `release`: when every job on `main` passes, the zip is published on the Releases page
  with the next patch version (`v1.0.1`, `v1.0.2`, ...). A failed run uses no version.
  The `app` job builds this version into the program (`TINYDICT_VERSION`). The release also
  has `tinydict-windows-x64.exe` and `models.sha256` for the self-update.

To build by hand:

```bash
cargo build -p tinydict --profile ci
bash tools/tinyasr-test-data.sh fa en-ru-uk
pwsh packaging/windows/package.ps1
```

## License

GPL-3.0-or-later, see [LICENSE](LICENSE). tinyasr has its own license files in
[vendor/tinyasr](vendor/tinyasr). Sources of the test audio: [tests/tinyasr/SOURCES.txt](tests/tinyasr/SOURCES.txt).
