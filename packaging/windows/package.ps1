<#
.SYNOPSIS
  Build, sign and package Craneye CAD for Windows. (craneye: names, stage and version are Craneye CAD's.)

.DESCRIPTION
  Produces, in $env:DIST (default: dist/release):
    craneye-cad-<version>-windows-<arch>.msi            per-machine installer (WiX v5)
    craneye-cad-<version>-windows-<arch>-portable.zip   cadcraft.exe
  The CLI is not packaged: it would be the product without the sign-in (Craneye ruling 3). The coding
  agent launcher (craneye-cad-mcp.exe, a console program) is, beside the app in both, built with the app
  and so for the same stage.
  <version> is Craneye CAD's own (brand::VERSION). CRANEYE_STAGE (dev or prod) is required.

  The binaries link the C runtime statically (+crt-static), so neither the MSI nor the portable
  zip needs the Visual C++ redistributable. Signing is delegated to sign.ps1 (skipped with a
  warning when no signing secrets are set).

  Needs: Rust (MSVC toolchain + the target), the Windows SDK (rc.exe, signtool.exe),
  and WiX v5 with its UI extension (the setup wizard):
    dotnet tool install --global wix --version 5.0.2
    wix extension add -g WixToolset.UI.wixext/5.0.2

.EXAMPLE
  pwsh packaging/windows/package.ps1 -Arch x64
  pwsh packaging/windows/package.ps1 -Arch x86 -SkipBuild
  pwsh packaging/windows/package.ps1 -Arch arm64     # cross-compiled; needs the MSVC ARM64 build tools
#>
param(
  [ValidateSet('x64', 'x86', 'arm64')] [string] $Arch = 'x64',
  [switch] $SkipBuild,
  [switch] $Nightly,
  [switch] $BuildOnly
)
$ErrorActionPreference = 'Stop'
# craneye: a package must name its stage (the server it signs in to); nothing is chosen by default.
if (-not $env:CRANEYE_STAGE) { throw 'CRANEYE_STAGE is required: dev or prod (test builds use dev)' }
if ($env:CRANEYE_STAGE -cnotin @('dev', 'prod')) { throw "CRANEYE_STAGE must be dev or prod, not $($env:CRANEYE_STAGE)" }
# craneye: a prod package says so in its file names; dev keeps the plain names.
$StageSuffix = if ($env:CRANEYE_STAGE -eq 'prod') { '-prod' } else { '' }
if ($BuildOnly -and -not $Nightly) { throw '-BuildOnly is only for secret-free nightly compilation' }
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path


function Invoke-Native([string] $What, [scriptblock] $Block) {
  Write-Output "==> $What"
  & $Block
  if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

# The version lives in one place: [workspace.package] version in the root Cargo.toml.
$Version = $env:CADCRAFT_VERSION
if (-not $Version) {
  $inPkg = $false
  foreach ($line in Get-Content (Join-Path $Root 'Cargo.toml')) {
    if ($line -match '^\s*\[') { $inPkg = ($line.Trim() -eq '[workspace.package]'); continue }
    if ($inPkg -and $line -match '^\s*version\s*=\s*"([^"]+)"') { $Version = $Matches[1]; break }
  }
}
if (-not $Version) { throw 'could not read [workspace.package] version from Cargo.toml' }
# craneye: packages carry Craneye CAD's own version (brand::VERSION), not the CADCraft workspace version.
if (-not $Nightly) {
  $brand = Select-String -LiteralPath (Join-Path $Root 'crates\ui-egui\src\brand.rs') -Pattern '^pub const VERSION: &str = "([^"]+)";' | Select-Object -First 1
  if (-not $brand) { throw 'no VERSION in crates/ui-egui/src/brand.rs' }
  $Version = $brand.Matches[0].Groups[1].Value
}
# MSI ProductVersion is numeric (major.minor.build); pre-release tags are dropped there.
$MsiVersion = ($Version -split '-')[0]

$Target = switch ($Arch) { 'x64' { 'x86_64-pc-windows-msvc' } 'x86' { 'i686-pc-windows-msvc' } 'arm64' { 'aarch64-pc-windows-msvc' } }
$Dist = if ($env:DIST) { $env:DIST } else { Join-Path $Root 'dist\release' }
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root 'target' }
New-Item -ItemType Directory -Force -Path $Dist | Out-Null

# Nightly requires the prepared commit and original run date explicitly; nightly.ps1 checks both.
if (-not $env:CADCRAFT_BUILD_SHA) { $env:CADCRAFT_BUILD_SHA = (git -C $Root rev-parse HEAD 2>$null) }
if (-not $env:CADCRAFT_BUILD_DATE) { $env:CADCRAFT_BUILD_DATE = (Get-Date).ToUniversalTime().ToString('yyyy-MM-dd') }

Write-Output "Craneye CAD $Version ($($env:CRANEYE_STAGE)) for Windows $Arch ($Target)" # craneye: was CADCraft

# A nightly build is a separate channel: it delegates to nightly.ps1 before any stable packaging.
if ($Nightly) {
  & (Join-Path $PSScriptRoot 'nightly.ps1') -Arch $Arch -Version $Version -Target $Target -TargetDir $TargetDir -Dist $Dist -SkipBuild:$SkipBuild -BuildOnly:$BuildOnly
  return
}

if (-not $SkipBuild) {
  $env:CADCRAFT_BUILD_CHANNEL = 'stable'
  # Static CRT: no VC++ redistributable needed. Scoped to the target so host build scripts and
  # proc-macros are unaffected.
  $flagVar = 'CARGO_TARGET_' + ($Target.ToUpper() -replace '-', '_') + '_RUSTFLAGS'
  [Environment]::SetEnvironmentVariable($flagVar, '-C target-feature=+crt-static')
  # Fail the build (rather than warn) if the icon/VERSIONINFO can't be embedded.
  $env:CADCRAFT_REQUIRE_WINRES = '1'
  Invoke-Native "cargo build ($Target)" { cargo build --release --locked -p cadcraft -p craneye-cad-mcp --target $Target } # craneye: no CLI; the launcher too
}

$Bin = Join-Path $TargetDir "$Target\release"

# Check both binaries' PE headers before packaging. Machine (COFF header) must match -Arch, so an
# x64 build can never ship labelled arm64. Subsystem (optional header): 2 = Windows GUI, 3 = console.
# The app must be GUI (no console window opens with it); the CLI must stay console so its output
# reaches the terminal.
function Get-PeHeader([string] $Path) {
  $bytes = [System.IO.File]::ReadAllBytes($Path)
  $pe = [BitConverter]::ToInt32($bytes, 0x3C)
  return @{ Machine = [BitConverter]::ToUInt16($bytes, $pe + 4); Subsystem = [BitConverter]::ToUInt16($bytes, $pe + 0x5C) }
}
$Machine = switch ($Arch) { 'x64' { 0x8664 } 'x86' { 0x14C } 'arm64' { 0xAA64 } }
foreach ($check in @(@('cadcraft.exe', 2), @('craneye-cad-mcp.exe', 3))) { # craneye: the app (GUI) and the coding agent launcher (console); no CLI
  $h = Get-PeHeader (Join-Path $Bin $check[0])
  if ($h.Machine -ne $Machine) { throw "$($check[0]) is for machine 0x$('{0:X}' -f $h.Machine), expected 0x$('{0:X}' -f $Machine) ($Arch)" }
  if ($h.Subsystem -ne $check[1]) { throw "$($check[0]) has PE subsystem $($h.Subsystem), expected $($check[1])" }
  Write-Output "ok $($check[0]): $Arch, PE subsystem $($h.Subsystem)"
}
if ((Get-Item -LiteralPath (Join-Path $Bin 'cadcraft.exe')).VersionInfo.ProductName -eq 'CADCraft Nightly') {
  throw 'a nightly executable cannot be packaged as stable'
}
$Stage = Join-Path $TargetDir "windows-package\$Arch"
Remove-Item -Recurse -Force $Stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Stage | Out-Null
Copy-Item (Join-Path $Bin 'cadcraft.exe') $Stage # craneye: no CLI
Copy-Item (Join-Path $Bin 'craneye-cad-mcp.exe') $Stage # craneye: the coding agent launcher

& (Join-Path $PSScriptRoot 'sign.ps1') (Join-Path $Stage 'cadcraft.exe') # craneye: no CLI
& (Join-Path $PSScriptRoot 'sign.ps1') (Join-Path $Stage 'craneye-cad-mcp.exe') # craneye: the launcher is signed like the app

# ---- font notices for the MSI ------------------------------------------------------------------
# The portable ZIP already carries these notices; stage the complete files before MSI creation too.
$Docs = Join-Path $Stage 'font-licences'
New-Item -ItemType Directory -Force -Path $Docs | Out-Null
# Bundled dependency font notices are required even without optional craft-fonts.
Copy-Item -LiteralPath (Join-Path $Root 'NOTICE'), (Join-Path $Root 'ATTRIBUTION.md') -Destination $Docs
$HasCraftFontLicences = 1
if ($env:CRAFT_FONTS_DIR) {
  foreach ($ofl in Get-ChildItem -Path (Join-Path $env:CRAFT_FONTS_DIR 'fonts\*\OFL.txt') -File -ErrorAction SilentlyContinue) {
    Copy-Item -LiteralPath $ofl.FullName -Destination (Join-Path $Docs "OFL-$($ofl.Directory.Name).txt")
    $HasCraftFontLicences = 1
  }
}
# ---- end font notices for the MSI --------------------------------------------------------------

# ---- MSI ---------------------------------------------------------------------------------------
$Msi = Join-Path $Dist "craneye-cad-$Version-windows-$Arch$StageSuffix.msi" # craneye: was cadcraft-
Invoke-Native 'wix build' {
  wix build (Join-Path $PSScriptRoot 'cadcraft.wxs') -arch $Arch -ext WixToolset.UI.wixext `
    -d "Version=$MsiVersion" -d "BinDir=$Stage" -d "IconPath=$(Join-Path $Root 'assets\app-icon\cadcraft.ico')" `
    -d "DocsDir=$Docs" -d "HasCraftFontLicences=$HasCraftFontLicences" `
    -o $Msi
}
# Check the compiled scope, path and registration contract before signing.
& (Join-Path $PSScriptRoot 'check-install-policy.ps1') -MsiPath $Msi
# wix writes its debug symbols (.wixpdb) next to the MSI; keep them out of the release assets.
Remove-Item -Force -ErrorAction SilentlyContinue ([IO.Path]::ChangeExtension($Msi, '.wixpdb'))
& (Join-Path $PSScriptRoot 'sign.ps1') $Msi

# ---- portable zip ------------------------------------------------------------------------------
$Portable = Join-Path $TargetDir "windows-package\craneye-cad-$Version-windows-$Arch$StageSuffix-portable" # craneye: was cadcraft-
Remove-Item -Recurse -Force $Portable -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Portable | Out-Null
Copy-Item (Join-Path $Stage '*.exe') $Portable
# The ZIP is portable by default; keep the marker out of the MSI staging directory.
Set-Content -LiteralPath (Join-Path $Portable 'portable.txt') -Encoding Ascii -Value 'Craneye CAD portable mode: settings and logs are stored in CADCraftData beside the executable.' # craneye: product name (the folder keeps its name)
foreach ($f in 'README.md', 'LICENSE', 'LICENSE-MIT', 'LICENSE-APACHE', 'NOTICE', 'ATTRIBUTION.md') {
  $p = Join-Path $Root $f
  if (Test-Path $p) { Copy-Item $p $Portable }
}
# Builds made with craft-fonts (CRAFT_FONTS_DIR) embed its fonts: ship their licences.
if ($env:CRAFT_FONTS_DIR) {
  foreach ($ofl in Get-ChildItem -Path (Join-Path $env:CRAFT_FONTS_DIR 'fonts\*\OFL.txt') -ErrorAction SilentlyContinue) {
    Copy-Item $ofl.FullName (Join-Path $Portable "OFL-$($ofl.Directory.Name).txt")
  }
}
$Zip = Join-Path $Dist "craneye-cad-$Version-windows-$Arch$StageSuffix-portable.zip" # craneye: was cadcraft-
Remove-Item -Force $Zip -ErrorAction SilentlyContinue
Compress-Archive -Path $Portable -DestinationPath $Zip

# craneye: the CLI smoke test is gone with the CLI (it is not packaged).
Get-Item $Msi, $Zip | Format-Table Name, Length
