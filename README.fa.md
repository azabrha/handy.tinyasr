<div dir="rtl" align="right">

<div dir="ltr" align="center">

<p>
  <a href="README.fa.md"><strong>فارسی</strong></a>
  &nbsp;|&nbsp;
  <a href="README.md">English</a>
</p>

</div>

# TinyDict

TinyDict یک برنامهٔ کوچک دیکته برای فارسی و انگلیسی است.
کلید میان‌بر را بزنید، صحبت کنید و دوباره آن را بزنید. متن در برنامه‌ای که فعال است درج می‌شود.
تشخیص گفتار به‌صورت آفلاین و روی رایانهٔ خود شما با [tinyasr](vendor/tinyasr) انجام می‌شود.

برنامه در system tray قرار دارد. هنگام صحبت، یک پنل کوچک وضعیت و متن را نشان می‌دهد.

## سکوها

<div dir="ltr" align="left">

| Platform | State |
| --- | --- |
| Windows x64 | built and packaged by CI |
| macOS ARM | code is in the repository; the CI build is paused for now |

</div>

## نصب (Windows)

1. فایل `TinyDict-windows-x64.zip` را از صفحهٔ Releases این مخزن دریافت کنید.
2. آن را در هر پوشه‌ای باز کنید. `tinydict.exe` و پوشهٔ `models` باید کنار هم بمانند.
3. `tinydict.exe` را اجرا کنید. نماد برنامه در system tray ظاهر می‌شود.

## استفاده

- کلید میان‌بر (پیش‌فرض `Ctrl+Shift+B`، با Ctrl و Shift چپ یا راست) را بزنید، صحبت کنید و سپس
  دوباره آن را بزنید یا روی **Stop** کلیک کنید.
- پنل، وضعیت و متن زنده را (تقریباً هر یک ثانیه) نشان می‌دهد و هرگز فوکوس را از برنامهٔ شما نمی‌گیرد.
  **Copy** متن را کپی می‌کند و **Close** پنل را پنهان می‌کند.
- منوی tray:
  - **Language**: گزینهٔ `Auto (fa/en)` (تشخیص خودکار فارسی یا انگلیسی)، `Persian` و `English`.
  - **Hotkey**: یکی از `Ctrl+Shift+B`، `Ctrl+Shift+Space`، `Ctrl+Alt+Space` و `F9`، یا
    **Record a new hotkey...**: کلیدهای دلخواه را فشار دهید (Esc لغو می‌کند).
  - **Auto stop on silence**: یکی از `Off`، `1 s`، `2 s`، `3 s` و `5 s`. ضبط پس از این مقدار
    سکوت (بعد از صحبت) خودکار متوقف می‌شود.
  - **After stop**: یکی از `Paste into the app` (پیش‌فرض)، `Copy to clipboard` یا `Only show` (فقط نمایش در پنل).
  - **Start at login**: اجرای TinyDict هنگام ورود به سیستم.
  - **Recent**: ده متن آخر؛ با کلیک روی هر کدام کپی می‌شود.
  - **Quit**: خروج.
- تنظیمات در `%APPDATA%\tinydict\settings.txt` ذخیره می‌شود.
- خطاها در فایل `tinydict.log` کنار `tinydict.exe` نوشته می‌شوند.

## ساختار مخزن

<div dir="ltr" align="left">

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

</div>

## ساخت و آزمون

همهٔ ساخت‌ها و آزمون‌ها روی GitHub Actions اجرا می‌شوند (`.github/workflows/ci.yml`):

- `lint`: اجرای `cargo fmt --check` و `cargo clippy`.
- `core`: آزمون‌های واحد `crates/core` روی Linux x64 و Linux ARM.
- `accept`: موتور برنامه باید برای فارسی و انگلیسی دقیقاً همان متنی را بدهد که `tools/tinyasr-ref` می‌دهد؛ روی Linux x64 و Linux ARM.
- `app`: ساخت `tinydict.exe` و بسته‌بندی `TinyDict-windows-x64.zip`.

- `release`: وقتی همهٔ کارها روی `main` موفق شوند، فایل zip با نسخهٔ patch بعدی (`v1.0.1`، `v1.0.2`، ...) در صفحهٔ Releases منتشر می‌شود. اجرای ناموفق هیچ نسخه‌ای مصرف نمی‌کند.

برای ساخت دستی:

<div dir="ltr" align="left">

```bash
cargo build -p tinydict --profile ci
bash tools/tinyasr-test-data.sh fa en-ru-uk
pwsh packaging/windows/package.ps1
```

</div>

## مجوز

مجوز GPL-3.0-or-later؛ متن آن در [LICENSE](LICENSE) است. tinyasr فایل‌های مجوز خود را در [vendor/tinyasr](vendor/tinyasr) دارد. منابع صداهای آزمون: [tests/tinyasr/SOURCES.txt](tests/tinyasr/SOURCES.txt).

</div>
