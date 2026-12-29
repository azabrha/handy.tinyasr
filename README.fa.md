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
- پنل (یک صفحهٔ HTML در WebView2، روشن یا تیره مانند Windows) وضعیت و متن زنده را نشان می‌دهد که
  تقریباً هر یک ثانیه به‌روز می‌شود. دکمه‌های آن:
  - **Listen** ضبط را شروع می‌کند و در طول ضبط به **Stop** تبدیل می‌شود.
  - **Copy** و **Paste** وقتی متنی هست فعال‌اند. **Paste** متن را در برنامه‌ای که با آن کار می‌کنید درج می‌کند.
  - نماد چرخ‌دنده تنظیمات را باز می‌کند و **-** (یا Esc) پنل را پنهان می‌کند. `Ctrl+Shift+M` از هر
    برنامه‌ای پنل را پنهان یا دوباره آشکار می‌کند.
- منوی tray: **Show panel**، **Settings** (باز کردن تنظیمات)، **Recent** (ده متن آخر؛ با کلیک کپی
  می‌شود) و **Quit**.
- تنظیمات: پنجره بزرگ‌تر می‌شود و چهار دسته نشان می‌دهد. تغییرات بی‌درنگ ذخیره می‌شوند.
  - **General** > **Start at login**: اجرای TinyDict هنگام ورود به سیستم.
  - **Recording** > **Language**: گزینهٔ `Auto (Persian / English)` (تشخیص خودکار فارسی یا
    انگلیسی)، `Persian` و `English`.
  - **Recording** > **Auto stop on silence**: یکی از `Off`، `1 s`، `2 s`، `3 s` و `5 s`. ضبط پس از این مقدار
    سکوت (بعد از صحبت) خودکار متوقف می‌شود.
  - **Recording** > **After stop**: یکی از `Paste into the app` (پیش‌فرض)، `Copy to clipboard` یا `Only show` (فقط نمایش در پنل).
  - **Recording** > **Accuracy / speed**: پهنای beam در tinyasr، یکی از `1`، `2` یا `4` (پیش‌فرض). اندازه‌گیری روی صداهای
    آزمون: WER انگلیسی با beam 1 برابر ۱۱٪ و با beam 2 یا 4 برابر ۹٪ است؛ فارسی در همه ۴٪.
    beam 1 سریع‌تر هم نبود، پس `4` بهترین انتخاب است.
    beam 8 ارائه نمی‌شود، چون از beam 4 دقیق‌تر نبود.
  - **Shortcuts** > **Dictate** (پیش‌فرض `Ctrl+Shift+B`) و **Show / hide panel** (پیش‌فرض
    `Ctrl+Shift+M`): روی یکی کلیک کنید و کلیدهای تازه را فشار دهید (Esc لغو می‌کند). این دو باید متفاوت باشند.
  - **Panel**: نمایش یا پنهان کردن دکمه‌های Listen، Copy، Paste و Settings.
- تنظیمات در `%APPDATA%\tinydict\settings.txt` ذخیره می‌شود.
- خطاها در فایل `tinydict.log` کنار `tinydict.exe` نوشته می‌شوند.
- پنل به WebView2 Runtime نیاز دارد که بخشی از Windows 11 و Windows 10 به‌روز است.

## ساختار مخزن

<div dir="ltr" align="left">

```text
crates/core/          engine, audio, settings, history, dictation flow (no GUI)
crates/app/           tray app and platform code (Windows, macOS)
packaging/            Windows zip and macOS bundle scripts
tools/tinyasr-ref/    reference transcriber for the acceptance tests
tools/tinyasr-test-data.sh  downloads and checks the model files
tests/tinyasr/        test audio and its sources
tests/panel/          tests of the panel page (Node.js, jsdom)
vendor/tinyasr/       tinyasr, unchanged
models.rev            model revision
models.sha256         model checksums
```

</div>

## ساخت و آزمون

همهٔ ساخت‌ها و آزمون‌ها روی GitHub Actions اجرا می‌شوند (`.github/workflows/ci.yml`):

- `lint`: اجرای `cargo fmt --check` و `cargo clippy`.
- `panel`: آزمون صفحهٔ پنل (`crates/app/src/panel.html`) در jsdom (`tests/panel`).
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
