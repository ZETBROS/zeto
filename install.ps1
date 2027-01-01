<#
.SYNOPSIS
  Official Windows installer wrapper for Zeto by ZetBros.
  Usage: irm https://raw.githubusercontent.com/ZETBROS/zeto/main/install.ps1 | iex
  Downloads the installer, checks its SHA-256 against SHA256SUMS, installs Zeto silently
  and opens it.
  Optional flags when run as a file: -Version "v0.1.1" -Interactive -Silent -DryRun -AllowUnsigned
    -Interactive    open the normal installer window instead of installing silently
    -Silent         install silently and do not open Zeto afterwards
    -DryRun         say what would be downloaded, then stop
    -AllowUnsigned  accept an unsigned build although a publisher is pinned below
  A silent install is refused while Zeto is running, because the installer would force it
  closed. Releases are not code signed unless a publisher is pinned below.
  From an administrator PowerShell, Zeto is installed but not opened.
#>
param(
  [string]$Version = "latest",
  [switch]$Interactive,
  [switch]$Silent,
  [switch]$DryRun,
  [switch]$AllowUnsigned
)

# Everything runs in a child scope so "irm ... | iex" leaves the terminal session as it was.
# Never use "exit" in this script: under iex it would close the user's window.
& {
Set-StrictMode -Off
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$Repo = "ZETBROS/zeto"
# Release signing pin, set by the maintainer: the exact Subject of the Authenticode
# certificate that signs Zeto releases. While empty, only the checksum is enforced.
$ExpectedPublisher = ""
# Where the NSIS installer (install mode "currentUser") records an installation.
$ProductKey = "HKCU:\Software\ZetBros\Zeto"
$UninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Zeto"
# Whether this PowerShell runs as administrator. Kept on one line: the tests replace it.
$Elevated = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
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

function ConvertTo-ZetoText {
  param($Content)
  # Windows PowerShell and PowerShell 7 return byte[] for application/octet-stream assets.
  if ($Content -is [byte[]]) {
    $text = [System.Text.Encoding]::UTF8.GetString($Content)
  } elseif ($Content -is [string]) {
    $text = $Content
  } else {
    throw "SHA256SUMS response has an unsupported content type. Refusing to install."
  }
  return $text.TrimStart([char]0xFEFF)
}

function Assert-ZetoChecksum {
  param([string]$Path, [string]$FileName, [string]$SumsUrl)
  try {
    $response = Invoke-WebRequest -Uri $SumsUrl -UseBasicParsing -TimeoutSec 20
  } catch {
    throw "Could not download SHA256SUMS from $SumsUrl ($($_.Exception.Message)). Refusing to install an unverified download."
  }
  $digests = @()
  foreach ($line in ((ConvertTo-ZetoText $response.Content) -split "`r?`n")) {
    if ($line -match '^\s*(\S+)[ \t]+\*?(\S.*?)\s*$' -and $Matches[2] -ceq $FileName) {
      $digests += $Matches[1]
    }
  }
  if ($digests.Count -ne 1) {
    throw "Expected exactly one SHA256SUMS entry for $FileName, found $($digests.Count). Refusing to install."
  }
  $expected = $digests[0]
  if ($expected -notmatch '^[0-9a-fA-F]{64}$') {
    throw "Malformed SHA-256 entry for $FileName in SHA256SUMS. Refusing to install."
  }
  if (-not (Get-Command Get-FileHash -ErrorAction SilentlyContinue)) {
    throw "Get-FileHash is not available, so the download cannot be verified. Refusing to install."
  }
  $actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
  if ($actual -ine $expected) {
    throw "SHA-256 mismatch for $FileName! Expected $expected, got $actual."
  }
  Show-ZetoBanner "Checksum verified ($($actual.Substring(0, 12))...)"
}

function Assert-ZetoSignature {
  param([string]$Path, [string]$FileName)
  $signature = Get-AuthenticodeSignature -LiteralPath $Path
  $status = [string]$signature.Status
  if ($status -ne "Valid" -and $status -ne "NotSigned") {
    # A broken or untrusted signature is refused in every mode.
    throw "Authenticode verification failed for $FileName (status: $status). Refusing to run it."
  }
  if (-not $ExpectedPublisher) {
    if ($status -eq "Valid") {
      Write-Host "  Note: no publisher is pinned in this script, so only the SHA-256 checksum was verified."
    } else {
      Write-Host "  Note: Zeto is not code signed. Only the SHA-256 checksum was verified."
    }
    return
  }
  if ($status -eq "Valid") {
    $subject = [string]$signature.SignerCertificate.Subject
    if ($subject -cne $ExpectedPublisher) {
      throw "$FileName is signed by an unexpected publisher ($subject). Refusing to run it."
    }
    Show-ZetoBanner "Publisher signature verified"
    return
  }
  if (-not $AllowUnsigned) {
    throw "$FileName is not Authenticode signed. Refusing to run it. To accept an unsigned build, run this script as a file with -AllowUnsigned."
  }
  Write-Warning "$FileName is not Authenticode signed."
  Write-Warning "-AllowUnsigned: running an installer whose publisher is NOT verified. The checksum only shows it matches the release listing."
}

# The folder the installer will write to: the one it recorded last time, else its default.
function Get-ZetoTargetExe {
  $dir = [string](Get-ItemProperty -LiteralPath $ProductKey -ErrorAction SilentlyContinue).'(default)'
  if (-not $dir) { $dir = Join-Path $env:LOCALAPPDATA "Zeto" }
  return Join-Path $dir "zeto.exe"
}

# The silent installer force-closes a running Zeto without asking, so never let it.
function Assert-ZetoNotRunning {
  $target = Get-ZetoTargetExe
  foreach ($process in @(Get-Process -Name "zeto" -ErrorAction SilentlyContinue)) {
    # The zeto command-line tool shares the name, so compare paths. A path that cannot be
    # read (an elevated app, for example) counts as running.
    if (-not $process.Path -or $process.Path -ieq $target) {
      throw "Zeto is running, and installing now would force it closed. Save your work, quit Zeto, then run the install command again. Nothing was changed."
    }
  }
}

# What Windows records about the installation, or nothing if there is none.
function Get-ZetoInstall {
  $entry = Get-ItemProperty -LiteralPath $UninstallKey -ErrorAction SilentlyContinue
  $dir = ([string]$entry.InstallLocation).Trim('"')
  if (-not $dir) { return $null }
  $binary = [string]$entry.MainBinaryName
  if (-not $binary) { $binary = "zeto.exe" }
  $exe = Join-Path $dir $binary
  if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { return $null }
  return [pscustomobject]@{ Exe = $exe; Version = [string]$entry.DisplayVersion }
}

Show-ZetoLogoBanner

if ($Interactive -and $Silent) {
  throw "-Interactive and -Silent cannot be used together."
}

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

if ($DryRun) {
  Show-ZetoBanner "Dry run OK - would download $fileName ($ver) from $downloadUrl"
  return
}

# The installer window asks before closing a running Zeto; the silent installer does not.
if (-not $Interactive) { Assert-ZetoNotRunning }

$tmpDir = Join-Path $env:TEMP "zeto-install-$ver"
New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null
$destExe = Join-Path $tmpDir $fileName

Show-ZetoBanner "Downloading Zeto v$ver ($fileName)..."
try {
  Invoke-WebRequest -Uri $downloadUrl -OutFile $destExe -UseBasicParsing -TimeoutSec 180
  Assert-ZetoChecksum -Path $destExe -FileName $fileName -SumsUrl "$baseUrl/SHA256SUMS"
  Assert-ZetoSignature -Path $destExe -FileName $fileName
  # Zeto may have been opened while the download ran.
  if (-not $Interactive) { Assert-ZetoNotRunning }
} catch {
  Remove-Item -LiteralPath $destExe -Force -ErrorAction SilentlyContinue
  throw
}

$blockedHint = "Smart App Control or antivirus software may be blocking unsigned apps."
if ($Interactive) {
  try { Start-Process -FilePath $destExe | Out-Null }
  catch { throw "Windows would not run the installer: $($_.Exception.Message) $blockedHint" }
  Show-ZetoBanner "Installer launched. Follow the prompt to finish installing Zeto v$ver."
  return
}

Show-ZetoBanner "Installing Zeto v$ver..."
try { $proc = Start-Process -FilePath $destExe -ArgumentList "/S" -Wait -PassThru }
catch { throw "Windows would not run the installer: $($_.Exception.Message) $blockedHint" }
if ($proc.ExitCode -ne 0) {
  throw "The installer failed with exit code $($proc.ExitCode), so Zeto is not properly installed. Run this script as a file with -Interactive to see why."
}

$installed = Get-ZetoInstall
if (-not $installed) {
  throw "The installer finished, but Zeto could not be found afterwards. Run this script as a file with -Interactive to see why."
}
if ($installed.Version -ne ([string]$ver).TrimStart("v")) {
  throw "The installer finished, but Windows reports Zeto version '$($installed.Version)' instead of $ver."
}
Show-ZetoBanner "Zeto v$ver is installed."
if ($Silent) { return }
# Opened from here, Zeto and its agent tools would inherit administrator rights.
if ($Elevated) {
  Write-Host "  Zeto is installed. Open it from the Start menu; it was not opened here because this PowerShell runs as administrator."
  return
}

try { Start-Process -FilePath $installed.Exe | Out-Null }
catch { throw "Zeto v$ver is installed but could not be opened: $($_.Exception.Message) The program is $($installed.Exe). $blockedHint" }
Show-ZetoBanner "Opening Zeto..."
}
