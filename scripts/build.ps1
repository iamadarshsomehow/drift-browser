# Builds Drift into the dist folder.
# Needs Rust with the x86_64-pc-windows-gnu toolchain, and w64devkit's bin folder on PATH or in ~\.cargo\w64devkit\bin.
# To update uBlock Origin Lite, change its version and SHA-256 here, delete the packages folder, and run this again.
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = 'Tls12'
$root = Split-Path $PSScriptRoot
$version = '2026.1223.54'
$sha256 = '23786D6EDC047DBB0705BFA23B1ABAEA564E0569BAA8868599F858C35450EBB5'

# Drift may not be handed on without these, so there is no build without them.
$notices = 'LICENSE', 'THIRD-PARTY-NOTICES.md' | ForEach-Object { Join-Path $root $_ }
foreach ($file in $notices) { if (-not (Test-Path $file -PathType Leaf)) { throw "$file is missing" } }

$packages = Join-Path $root 'packages'
$zip = Join-Path $packages "uBOLite_$version.zip"
New-Item -ItemType Directory -Force $packages | Out-Null
if (-not (Test-Path $zip)) {
    Invoke-WebRequest "https://github.com/uBlockOrigin/uBOL-home/releases/download/$version/uBOLite_$version.chromium.zip" -OutFile $zip -UseBasicParsing
}
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $sha256) { throw "$zip does not match its expected hash. Delete it and try again." }

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH;$env:USERPROFILE\.cargo\w64devkit\bin"
foreach ($tool in 'cargo', 'dlltool', 'windres') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool was not found. See the top of this script for what is needed." }
}
# The compiler writes the paths of its sources into the program, and with them the name of whoever built it. These flags take the
# place of the ones in .cargo\config.toml, so the first repeats that.
$env:CARGO_ENCODED_RUSTFLAGS = "-Clink-self-contained=yes$([char]0x1f)--remap-path-prefix=$env:USERPROFILE=~"
Push-Location $root
try {
    # Cargo writes progress to stderr, which Windows PowerShell would otherwise treat as a failure.
    $ErrorActionPreference = 'Continue'
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Compile failed' }
    $meta = cargo metadata --format-version 1 --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
} finally {
    $ErrorActionPreference = 'Stop'; Pop-Location
}

$built = Join-Path $meta.target_directory 'release\drift.exe'
$inside = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($built))
if ($inside.IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw 'The program contains the path of your user folder' }

$loader = Join-Path (Split-Path ($meta.packages | Where-Object name -eq 'webview2-com-sys').manifest_path) 'x64\WebView2Loader.dll'
$sig = Get-AuthenticodeSignature $loader
if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch '^CN=Microsoft Corporation,') { throw "$loader is not signed by Microsoft" }

$dist = Join-Path $root 'dist'
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
New-Item -ItemType Directory $dist | Out-Null
Copy-Item $built, $loader $dist
Expand-Archive $zip (Join-Path $dist 'ublock')   # unmodified; its GPL-3.0 licence is ublock\LICENSE.txt
Copy-Item $notices[0] "$dist\LICENSE.txt"
Copy-Item $notices[1] $dist
"Built $dist\drift.exe"
