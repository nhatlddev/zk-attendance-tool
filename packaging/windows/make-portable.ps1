<#
.SYNOPSIS
  Assemble the portable Windows package (folder + .zip) for zk-attendance-tool.

.DESCRIPTION
  Copies zk-api.exe and zk-attendance-tool.exe from the cargo release
  output (plus README/LICENSE/CHANGELOG and the user/deployment guides)
  into a versioned folder and zips it. No installation, no admin rights:
  unzip anywhere and run. The SQLite database (zk-attendance.db) is
  created next to wherever zk-api.exe is started from.

  Used by .github/workflows/release.yml on version tags; can also be
  run locally after `cargo build --release -p zk-api -p zk-app`.

.EXAMPLE
  pwsh packaging/windows/make-portable.ps1 -Version 0.3.0
  pwsh packaging/windows/make-portable.ps1 -Version 0.3.0 -BinDir target/release -OutDir dist
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Version,

    # Directory containing zk-api.exe / zk-attendance-tool.exe.
    [string]$BinDir = "target/release",

    # Where the folder + zip are written.
    [string]$OutDir = "."
)

$ErrorActionPreference = "Stop"

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot "..\..")
$name = "zk-attendance-tool-v$Version-windows"
$stage = Join-Path $OutDir $name

foreach ($exe in @("zk-api.exe", "zk-attendance-tool.exe")) {
    $path = Join-Path $BinDir $exe
    if (-not (Test-Path $path)) {
        throw "Missing $path - run 'cargo build --release -p zk-api -p zk-app' first."
    }
}

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage | Out-Null
New-Item -ItemType Directory -Path (Join-Path $stage "docs") | Out-Null

Copy-Item (Join-Path $BinDir "zk-api.exe") $stage
Copy-Item (Join-Path $BinDir "zk-attendance-tool.exe") $stage
foreach ($doc in @("README.md", "LICENSE", "CHANGELOG.md")) {
    Copy-Item (Join-Path $repoRoot $doc) $stage
}
foreach ($doc in @("user-guide.md", "deployment.md")) {
    Copy-Item (Join-Path $repoRoot "docs\$doc") (Join-Path $stage "docs")
}

$zip = Join-Path $OutDir "$name.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path $stage -DestinationPath $zip

Write-Host "Portable package: $zip"
