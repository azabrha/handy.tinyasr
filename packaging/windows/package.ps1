# Packs target\ci\tinydict.exe and the model files into TinyDict-windows-x64.zip
# (at the repository root). Run it after `cargo build -p tinydict --profile ci` and
# `tools/tinyasr-test-data.sh fa en-ru-uk`.
$ErrorActionPreference = 'Stop'

$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$stage = Join-Path $root 'target\package\windows'
$zip = Join-Path $root 'TinyDict-windows-x64.zip'

if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
if (Test-Path $zip) { Remove-Item -Force $zip }
New-Item -ItemType Directory -Force (Join-Path $stage 'models') | Out-Null

Write-Host '== copy tinydict.exe'
Copy-Item (Join-Path $root 'target\ci\tinydict.exe') $stage
foreach ($f in 'fa.tzf', 'en-ru-uk.tzf', 'silero_vad.onnx', 'tinylid.bin') {
    Write-Host "== copy models\$f"
    Copy-Item (Join-Path $root "target\tinyasr-test-data\models\$f") (Join-Path $stage 'models')
}

# The program file alone, for the self-update (only the exe changes in most releases).
Write-Host '== copy tinydict-windows-x64.exe'
Copy-Item (Join-Path $root 'target\ci\tinydict.exe') (Join-Path $root 'tinydict-windows-x64.exe')

Write-Host "== zip $zip"
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip, 'Optimal', $false)
Write-Host ("== done: {0:N1} MB" -f ((Get-Item $zip).Length / 1MB))
