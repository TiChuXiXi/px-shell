$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
if (-not $env:GPUI_FXC_PATH) {
    $kits = Get-ItemPropertyValue 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots' -Name KitsRoot10
    $env:GPUI_FXC_PATH = (Get-ChildItem (Join-Path $kits 'bin\*\x64\fxc.exe') | Sort-Object FullName -Descending | Select-Object -First 1).FullName
}
if (-not (Test-Path -LiteralPath $env:GPUI_FXC_PATH)) { throw 'Set GPUI_FXC_PATH to the Windows SDK x64 fxc.exe.' }
cargo build --locked --release
if ($LASTEXITCODE) { throw 'Release build failed' }
cargo test --locked --release
if ($LASTEXITCODE) { throw 'Unit tests failed' }
python scripts/notices.py
if ($LASTEXITCODE) { throw 'Dependency notice generation failed' }
Copy-Item -LiteralPath target/release/px-shell.exe -Destination dist/px-shell.exe -Force
Copy-Item -LiteralPath docs/QUICKSTART.md -Destination dist/QUICKSTART.md -Force
$archive = 'dist/PX-Shell-v0.1.0-Windows-x64.zip'
Compress-Archive -LiteralPath 'dist/px-shell.exe','dist/QUICKSTART.md','dist/THIRD-PARTY-NOTICES.txt' -DestinationPath $archive -Force
Get-FileHash -Algorithm SHA256 -LiteralPath $archive,'dist/px-shell.exe','docs/px-shell.mp4' |
    ForEach-Object { "$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))" } |
    Set-Content -Encoding ascii -LiteralPath dist/SHA256SUMS.txt
Get-Content -LiteralPath dist/SHA256SUMS.txt
