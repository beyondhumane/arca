# Builds the Arca installer: one arca-setup-<version>-x86_64.exe with everything
# it installs inside it.
#
# Requirements: the same as build.ps1 (Rust, the MSVC linker, the Windows SDK).
#
# Usage:  .\build-setup.ps1          release build, the one to hand out
#         .\build-setup.ps1 -Fast    no LTO, several times quicker, for trying it out
#
# The release workflow adds -Target, so the binaries it already built for that
# target are the ones packed, and -Version, the number the release goes out as:
# a preview is one patch ahead of Cargo.toml. A signed arca-shell.msix next to
# arca_shell.dll goes in too; with it the Windows 11 menu works without
# Developer Mode.
#
# The result lands in ..\dist. It has no code signature, so SmartScreen will
# warn the first time it runs.

param([switch]$Fast, [string]$Target = "", [string]$Version = "")

$ErrorActionPreference = "Stop"
$Root  = Split-Path -Parent $PSScriptRoot
$Stage = Join-Path $PSScriptRoot "salida-setup"
$Dist  = Join-Path $Root "dist"

# cargo writes its progress to stderr even when everything is fine, and with
# ErrorActionPreference = Stop that would abort the script. The exit code is the
# only thing that means a real failure.
function Invoke-Tool($program, $arguments) {
    $previous = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    & $program @arguments
    $code = $LASTEXITCODE
    $ErrorActionPreference = $previous
    if ($code -ne 0) {
        throw "$program $($arguments -join ' ') failed with code $code"
    }
}

if ($Fast) {
    $env:CARGO_PROFILE_RELEASE_LTO = "off"
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16"
}

if (-not $Version) {
    $Version = ((Get-Content (Join-Path $Root "Cargo.toml") |
        Where-Object { $_ -match '^version' } | Select-Object -First 1) -split '"')[1]
}

$TargetArgs = @()
$Bin = "$Root\target\release"
$ShellBin = "$PSScriptRoot\arca-shell\target\release"
if ($Target) {
    $TargetArgs = @("--target", $Target)
    $Bin = "$Root\target\$Target\release"
    $ShellBin = "$PSScriptRoot\arca-shell\target\$Target\release"
}

Write-Host "==> Building arca.exe, arca-gui.exe and arca-sfx.exe" -ForegroundColor Cyan
Push-Location $Root
Invoke-Tool "cargo" (@("build", "--release", "-p", "arca-cli", "-p", "arca-gui", "-p", "arca-sfx") + $TargetArgs)
Pop-Location

Write-Host "==> Building arca_shell.dll" -ForegroundColor Cyan
Invoke-Tool "cargo" (@("build", "--release", "--manifest-path", (Join-Path $PSScriptRoot "arca-shell\Cargo.toml")) + $TargetArgs)

Write-Host "==> Gathering the files" -ForegroundColor Cyan
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Force -Path $Stage, "$Stage\Assets" | Out-Null
Copy-Item "$Bin\arca.exe" $Stage
Copy-Item "$Bin\arca-gui.exe" $Stage
Copy-Item "$Bin\arca-sfx.exe" $Stage
Copy-Item "$ShellBin\arca_shell.dll" $Stage
Copy-Item "$PSScriptRoot\AppxManifest.xml" $Stage
Copy-Item "$Root\LICENSE" $Stage
Copy-Item "$Root\README.md" $Stage
Copy-Item "$Root\RAR-NOTICES.txt" $Stage
Copy-Item "$PSScriptRoot\assets\*.png" "$Stage\Assets"
# arca-setup's tests read this line and check that the uninstaller removes
# every one of these files: keep it a single line of quoted names.
$Files = @("arca.exe", "arca-gui.exe", "arca-sfx.exe", "arca_shell.dll", "AppxManifest.xml", "LICENSE", "README.md", "RAR-NOTICES.txt", "Assets")
if (Test-Path "$ShellBin\arca-shell.msix") {
    Copy-Item "$ShellBin\arca-shell.msix" $Stage
    $Files += "arca-shell.msix"
}

# Arca packs its own installer: the reader that opens it is the same one that
# opens every other zip.
Write-Host "==> Packing them with arca" -ForegroundColor Cyan
$Payload = Join-Path $PSScriptRoot "salida-setup.zip"
if (Test-Path $Payload) { Remove-Item -Force $Payload }
Push-Location $Stage
Invoke-Tool "$Bin\arca.exe" (@("create", $Payload) + $Files)
Pop-Location

Write-Host "==> Building the installer" -ForegroundColor Cyan
$env:ARCA_PAYLOAD = $Payload
$env:ARCA_SETUP_VERSION = $Version
Push-Location $Root
Invoke-Tool "cargo" (@("build", "--release", "-p", "arca-setup") + $TargetArgs)
Pop-Location

New-Item -ItemType Directory -Force -Path $Dist | Out-Null
$Out = Join-Path $Dist "arca-setup-$Version-x86_64.exe"
Copy-Item "$Bin\arca-setup.exe" $Out -Force
$Hash = (Get-FileHash $Out -Algorithm SHA256).Hash.ToLower()

Write-Host ""
Write-Host "Done: $Out" -ForegroundColor Green
Write-Host ("Size:   {0:N1} MB" -f ((Get-Item $Out).Length / 1MB))
Write-Host "SHA256: $Hash"
