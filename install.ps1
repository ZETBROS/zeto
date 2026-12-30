<#
.SYNOPSIS
  Official Windows installer wrapper for Zeto by ZetBros.
  Usage: irm https://zetbros.com/install.ps1 | iex
  Optional flags when run as a file: -Version "v0.1.1" -Silent -DryRun
#>
param(
  [string]$Version = "latest",
  [switch]$Silent,
  [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$Repo = "ZETBROS/zeto"
try { [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false) } catch {}

function Expand-BoxGlyph {
  param([string]$Encoded)
  return $Encoded `
    -replace '#', ([string][char]0x2588) `
    -replace '\]', ([string][char]0x2557) `
    -replace '\[', ([string][char]0x255A) `
    -replace '=', ([string][char]0x2550) `
    -replace '\}', ([string][char]0x255D) `
    -replace '\{', ([string][char]0x2554) `
    -replace '\|', ([string][char]0x2551)
}

function Show-ZetoLogoBanner {
  $glyphs = @{
    'Z' = @('#######]','[==###{}','  ###{} ',' ###{}  ','#######]','[======}')
    'E' = @('#######]','##{====}','#####]  ','##{==}  ','#######]','[======}')
    'T' = @('########]','[==##{==}','   ##|   ','   ##|   ','   ##|   ','   [=}   ')
    'O' = @(' ######] ','##{===##]','##|   ##|','##|   ##|','[######{}',' [=====} ')
    'B' = @('######] ','##{==##]','######{}','##{==##]','######{}','[=====} ')
    'Y' = @('##]   ##]','[##] ##{}',' [####{} ','  [##{}  ','   ##|   ','   [=}   ')
    'R' = @('######] ','##{==##]','######{}','##{==##]','##|  ##|','[=}  [=}')
    'S' = @('#######]','##{====}','#######]','[====##|','#######|','[======}')
  }
  $words = @('ZETO', 'BY', 'ZETBROS')
  $maxW = 0
  foreach ($w in $words) {
    $wl = 0
    foreach ($ch in $w.ToCharArray()) { $wl += $glyphs[[string]$ch][0].Length }
    if ($wl -gt $maxW) { $maxW = $wl }
  }
  $width = $maxW + 8
  $useColor = [Environment]::UserInteractive -and -not $env:NO_COLOR
  $esc = [char]27
  $bg = "$esc[48;2;8;20;38m"
  $white = "$esc[38;2;240;246;252m"
  $blue = "$esc[38;2;0;174;207m"
  $reset = "$esc[0m"

  if ($useColor) { Write-Host "$bg$(' ' * $width)$reset" } else { Write-Host "" }
  foreach ($w in $words) {
    $wl = 0
    foreach ($ch in $w.ToCharArray()) { $wl += $glyphs[[string]$ch][0].Length }
    $left = [int][Math]::Floor(($width - $wl) / 2)
    $right = $width - $left - $wl
    for ($i = 0; $i -lt 6; $i++) {
      $line = ""
      foreach ($ch in $w.ToCharArray()) {
        $seg = Expand-BoxGlyph $glyphs[[string]$ch][$i]
        if ($useColor) {
          $fg = if ($ch -eq 'O') { $blue } else { $white }
          $line += "$fg$seg"
        } else {
          $line += $seg
        }
      }
      if ($useColor) {
        Write-Host "$bg$(' ' * $left)$line$(' ' * $right)$reset"
      } else {
        Write-Host "$(' ' * $left)$line"
      }
    }
    if ($useColor) { Write-Host "$bg$(' ' * $width)$reset" } else { Write-Host "" }
  }
  Write-Host ""
}

function Show-ZetoBanner {
  param([string]$Message)
  $frames = @(
    [string][char]0x25DC,
    [string][char]0x25E0,
    [string][char]0x25DD,
    [string][char]0x25DF,
    [string][char]0x25E1,
    [string][char]0x25DE
  )
  if ([Environment]::UserInteractive -and -not $env:NO_COLOR) {
    $cyan = [char]27 + "[38;2;0;174;207m"
    $white = [char]27 + "[38;2;240;246;252m"
    $reset = [char]27 + "[0m"
    for ($i = 0; $i -lt 6; $i++) {
      $o = $frames[$i % $frames.Count]
      Write-Host -NoNewline "`r  ${white}Zet${cyan}${o}${reset}  $Message"
      Start-Sleep -Milliseconds 60
    }
    Write-Host "`r  ${white}Zet${cyan}O${reset}  $Message   "
  } else {
    Write-Host "  ZetO  $Message"
  }
}

Show-ZetoLogoBanner

$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
if ($arch -ne "x64") {
  Write-Warning "Native Windows ARM64 package is not published yet; falling back to x64 build."
}

$baseUrl = if ($Version -eq "latest") {
  "https://github.com/$Repo/releases/latest/download"
} else {
  $tag = if ($Version.StartsWith("v")) { $Version } else { "v$Version" }
  "https://github.com/$Repo/releases/download/$tag"
}

Show-ZetoBanner "Fetching latest Zeto release metadata..."
$latest = Invoke-RestMethod -Uri "$baseUrl/latest.json" -TimeoutSec 20
$ver = $latest.version
$winEntry = $latest.platforms.'windows-x86_64-nsis'
if (-not $winEntry) { $winEntry = $latest.platforms.'windows-x86_64' }
if (-not $winEntry -or -not $winEntry.url) {
  throw "No Windows x64 installer found in latest.json for version $ver."
}

$downloadUrl = $winEntry.url
$fileName = [System.IO.Path]::GetFileName(([System.Uri]$downloadUrl).AbsolutePath)
$tmpDir = Join-Path $env:TEMP "zeto-install-$ver"
New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null
$destExe = Join-Path $tmpDir $fileName

if ($DryRun) {
  Show-ZetoBanner "Dry run OK — would download $fileName ($ver) from $downloadUrl"
  exit 0
}

Show-ZetoBanner "Downloading Zeto v$ver ($fileName)..."
Invoke-WebRequest -Uri $downloadUrl -OutFile $destExe -UseBasicParsing -TimeoutSec 180

# Verify SHA-256 against SHA256SUMS when available
try {
  $sumsText = (Invoke-WebRequest -Uri "$baseUrl/SHA256SUMS" -UseBasicParsing -TimeoutSec 20).Content
  $expectedLine = ($sumsText -split "`r?`n") | Where-Object { $_ -match ("\s+" + [regex]::Escape($fileName) + "$") } | Select-Object -First 1
  if ($expectedLine) {
    $expectedHash = ($expectedLine.Trim() -split "\s+")[0].ToUpper()
    $actualHash = (Get-FileHash $destExe -Algorithm SHA256).Hash.ToUpper()
    if ($actualHash -ne $expectedHash) {
      Remove-Item $destExe -Force -ErrorAction SilentlyContinue
      throw "SHA-256 mismatch for $fileName! Expected $expectedHash, got $actualHash."
    }
    Show-ZetoBanner "Checksum verified ($($actualHash.Substring(0, 12))...)"
  }
} catch {
  if ($_.Exception.Message -match "SHA-256 mismatch") { throw }
  Write-Warning "Could not fetch SHA256SUMS; proceeding with downloaded installer."
}

Show-ZetoBanner "Launching Zeto v$ver installer..."
if ($Silent) {
  $proc = Start-Process -FilePath $destExe -ArgumentList "/S" -Wait -PassThru
  if ($proc.ExitCode -ne 0) {
    throw "Installer exited with code $($proc.ExitCode)."
  }
  Show-ZetoBanner "Zeto v$ver installed!"
} else {
  Start-Process -FilePath $destExe | Out-Null
  Show-ZetoBanner "Installer launched. Follow the prompt to finish installing Zeto v$ver."
}
