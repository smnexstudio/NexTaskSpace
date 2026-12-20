<#
.SYNOPSIS
  Builds the NexTaskSpace installers into .\installers, then deletes the build
  files in src-tauri\target that are only needed while building.

.DESCRIPTION
  Windows: builds the NSIS installer (NexTaskSpace_<version>_x64-setup.exe).
  Linux:   builds the deb, rpm and AppImage in a throwaway Ubuntu 22.04 Docker
           container (needs Docker Desktop running). Nothing is left behind on
           this computer except the installers.

  After building, the cleanup deletes:
    - src-tauri\target\release        (3 GB or more; only the installer is kept)
    - src-tauri\target\debug\incremental  (grows with every test run)
  With -Full it deletes all of src-tauri\target, as cargo clean does.
  The next build or test run rebuilds what it needs, so it takes longer.

.EXAMPLE
  .\scripts\build-installers.ps1                  # Windows and Linux, then clean up
  .\scripts\build-installers.ps1 -Windows         # only the Windows installer
  .\scripts\build-installers.ps1 -Linux           # only the Linux installers
  .\scripts\build-installers.ps1 -Full            # build, then delete all of target
  .\scripts\build-installers.ps1 -CleanOnly       # just clean up, no build
  .\scripts\build-installers.ps1 -CleanOnly -Full # delete all of target
#>
[CmdletBinding()]
param(
  [switch]$Windows,
  [switch]$Linux,
  [switch]$Full,
  [switch]$CleanOnly,
  [switch]$NoClean
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$tauri = Join-Path $root 'src-tauri'
$target = Join-Path $tauri 'target'
$out = Join-Path $root 'installers'

# Neither switch means both.
if (-not $Windows -and -not $Linux) { $Windows = $true; $Linux = $true }

function Get-SizeGB([string]$path) {
  if (-not (Test-Path $path)) { return 0 }
  $sum = (Get-ChildItem -LiteralPath $path -Recurse -File -Force -ErrorAction SilentlyContinue |
      Measure-Object -Property Length -Sum).Sum
  if ($null -eq $sum) { return 0 }
  return [math]::Round($sum / 1GB, 2)
}

function Write-Step([string]$text) { Write-Host "`n== $text" -ForegroundColor Cyan }

function Remove-Folder([string]$path) {
  if (Test-Path -LiteralPath $path) {
    Write-Host "Deleting $path ($(Get-SizeGB $path) GB)"
    Remove-Item -LiteralPath $path -Recurse -Force -Confirm:$false
  }
}

function Invoke-Cleanup {
  Write-Step "Cleaning up src-tauri\target"
  $before = Get-SizeGB $target
  if ($Full) {
    Remove-Folder $target
  } else {
    Remove-Folder (Join-Path $target 'release')
    Remove-Folder (Join-Path $target 'debug\incremental')
  }
  $after = Get-SizeGB $target
  Write-Host "target: $before GB -> $after GB" -ForegroundColor Green
}

if ($CleanOnly) { Invoke-Cleanup; return }

# cargo is often not on PATH in a new terminal.
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
  $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}
New-Item -ItemType Directory -Force -Path $out | Out-Null
$built = @()

if ($Windows) {
  Write-Step "Building the Windows installer"
  foreach ($tool in 'cargo', 'pnpm') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool is not installed or not on PATH." }
  }
  Push-Location $root
  try {
    pnpm install --frozen-lockfile
    if ($LASTEXITCODE -ne 0) { throw "pnpm install failed." }
    pnpm tauri build --bundles nsis
    if ($LASTEXITCODE -ne 0) { throw "The Windows build failed." }
  } finally {
    Pop-Location
  }
  $exe = Get-ChildItem (Join-Path $target 'release\bundle\nsis') -Filter '*-setup.exe' |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
  if ($null -eq $exe) { throw "The build finished but no installer was found in target\release\bundle\nsis." }
  Copy-Item -LiteralPath $exe.FullName -Destination $out -Force
  $built += $exe.Name
}

if ($Linux) {
  Write-Step "Building the Linux installers in Docker (this downloads the toolchain each time)"
  if (-not (Get-Command docker -ErrorAction SilentlyContinue)) { throw "Docker is not installed. Install Docker Desktop, or use -Windows." }
  docker info --format '{{.ServerVersion}}' | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "Docker is not running. Start Docker Desktop and try again." }
  $start = Get-Date
  docker run --rm -v "${root}:/src:ro" -v "${out}:/out" ubuntu:22.04 bash /src/scripts/linux-build.sh
  if ($LASTEXITCODE -ne 0) { throw "The Linux build failed." }
  $built += Get-ChildItem $out -File |
    Where-Object { $_.Extension -in '.deb', '.rpm', '.AppImage' -and $_.Name -notlike 'linuxdeploy*' -and $_.LastWriteTime -ge $start } |
    ForEach-Object { $_.Name }
}

if (-not $NoClean) { Invoke-Cleanup }

Write-Step "Done. Installers in $out"
Get-ChildItem $out -File | Where-Object { $built -contains $_.Name } |
  Format-Table Name, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 1) } }, LastWriteTime -AutoSize
