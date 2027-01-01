<#
  Offline tests for install.ps1. Downloads, signature inspection, process listing and launch,
  and the registry are mocked, so nothing is fetched, executed or installed. Run with
  Windows PowerShell or PowerShell 7:
    powershell -NoProfile -ExecutionPolicy Bypass -File packaging/installers/tests/test-install.ps1
#>
$ErrorActionPreference = "Stop"
$installer = Join-Path $PSScriptRoot "..\..\..\install.ps1"
$engine = (Get-Process -Id $PID).Path
$root = Join-Path ([System.IO.Path]::GetTempPath()) ("zeto-test-" + [guid]::NewGuid().ToString("N"))
$fileName = "Zeto_9.9.9_x64-setup.exe"
$publisher = "CN=Zeto Test Publisher, O=Test"
$elevationLine = [regex]'(?m)^\$Elevated = [^\r\n]+'
$script:passed = 0
$script:failed = 0

# Mocks live in the harness; functions take precedence over the cmdlets they replace.
$harness = @'
$env:TEMP = Join-Path $env:ZT_CASE "tmp"
$env:LOCALAPPDATA = Join-Path $env:ZT_CASE "localappdata"
$env:NO_COLOR = "1"
$global:ztProcessListings = 0
function Invoke-RestMethod {
  param($Uri, $TimeoutSec)
  $url = "https://example.invalid/Zeto_9.9.9_x64-setup.exe"
  [pscustomobject]@{ version = "9.9.9"; platforms = [pscustomobject]@{ "windows-x86_64" = [pscustomobject]@{ url = $url } } }
}
function Invoke-WebRequest {
  param($Uri, $OutFile, [switch]$UseBasicParsing, $TimeoutSec)
  Add-Content -Path (Join-Path $env:ZT_CASE "requests.log") -Value $Uri
  if ($OutFile) { Copy-Item (Join-Path $env:ZT_CASE "download.bin") $OutFile; return }
  if ($env:ZT_SUMS -eq "unavailable") { throw "The remote server returned an error: (404) Not Found." }
  $bytes = [System.IO.File]::ReadAllBytes((Join-Path $env:ZT_CASE "SHA256SUMS"))
  if ($env:ZT_SUMS -eq "string") { return [pscustomobject]@{ Content = [System.Text.Encoding]::UTF8.GetString($bytes) } }
  return [pscustomobject]@{ Content = $bytes }
}
function Get-AuthenticodeSignature {
  param($LiteralPath)
  [pscustomobject]@{ Status = $env:ZT_STATUS; SignerCertificate = [pscustomobject]@{ Subject = $env:ZT_SUBJECT } }
}
# The registry: the two keys the NSIS installer writes, kept as files.
function Get-ItemProperty {
  param($LiteralPath)
  $name = if ($LiteralPath -like "*\Uninstall\*") { "uninstall.reg" } else { "product.reg" }
  $path = Join-Path $env:ZT_CASE $name
  if (Test-Path -LiteralPath $path) { Get-Content -LiteralPath $path -Raw | ConvertFrom-Json }
}
# ZT_RUNNING is the program path of a running "zeto", "unreadable", or empty for none.
function Get-Process {
  param($Name)
  $global:ztProcessListings++
  if ($env:ZT_RUNNING -and $global:ztProcessListings -ge [int]$env:ZT_RUNNING_FROM) {
    $path = if ($env:ZT_RUNNING -eq "unreadable") { $null } else { $env:ZT_RUNNING }
    [pscustomobject]@{ Name = "zeto"; Path = $path }
  }
}
function Start-Process {
  param($FilePath, $ArgumentList, [switch]$Wait, [switch]$PassThru)
  Add-Content -Path (Join-Path $env:ZT_CASE "launched.log") -Value "$FilePath|$ArgumentList"
  if ($FilePath -notlike "*-setup.exe") {
    if ($env:ZT_FAULT -eq "open") { throw "This app cannot run on your PC." }
    return
  }
  if ($env:ZT_FAULT -eq "blocked") { throw "An Application Control policy has blocked this file." }
  $code = if ($env:ZT_FAULT -eq "exitcode") { 2 } else { 0 }
  # Behave like the silent installer: write the program and record it.
  if ($ArgumentList -eq "/S" -and $code -eq 0 -and $env:ZT_FAULT -ne "norecord") {
    New-Item -ItemType Directory -Force -Path $env:ZT_INSTALLDIR | Out-Null
    if ($env:ZT_FAULT -ne "noprogram") { Set-Content -LiteralPath (Join-Path $env:ZT_INSTALLDIR "zeto.exe") -Value "fake" }
    $version = if ($env:ZT_FAULT -eq "oldversion") { "9.9.8" } else { "9.9.9" }
    @{ InstallLocation = "`"$env:ZT_INSTALLDIR`""; DisplayVersion = $version; MainBinaryName = "zeto.exe" } |
      ConvertTo-Json | Set-Content -LiteralPath (Join-Path $env:ZT_CASE "uninstall.reg")
  }
  [pscustomobject]@{ ExitCode = $code }
}
function Start-Sleep {}
$script = Join-Path $env:ZT_CASE "install.ps1"
$flags = @{}
foreach ($name in ($env:ZT_FLAGS -split ",")) { if ($name) { $flags[$name] = $true } }
if ($env:ZT_MODE -eq "iex") {
  # As "irm <url> | iex" runs it, or with flags the documented scriptblock form: the text is
  # evaluated in the session itself. The last line only prints if the script neither exited
  # nor changed the session's preferences.
  $ErrorActionPreference = "Continue"
  $text = [System.IO.File]::ReadAllText($script)
  try {
    if ($flags.Count) { & ([scriptblock]::Create($text)) @flags } else { Invoke-Expression $text }
  } catch { [Console]::Out.WriteLine($_.Exception.Message) }
  [Console]::Out.WriteLine("SESSION-ALIVE eap=$ErrorActionPreference progress=$ProgressPreference")
  exit 0
}
# Report the message as one plain line: PowerShell 7 wraps and colours error records.
try {
  & $script @flags
} catch {
  [Console]::Out.WriteLine($_.Exception.Message)
  exit 1
}
'@

# launched: succeeded; refused: installer never run and the download removed;
# failed: the installer ran but success is not claimed; dryrun: nothing downloaded.
function Test-Installer {
  param(
    [string]$Name,
    [string]$Sums = "bytes",
    [string[]]$SumLines,
    [string]$SignatureStatus = "NotSigned",
    [string]$Subject = $publisher,
    [string]$Pin = "",
    [string]$Flags = "",
    [switch]$Bom,
    [switch]$Alter,
    [switch]$Iex,
    [switch]$Elevated,
    [string]$Fault = "",
    [string]$Running = "",
    [int]$RunningFrom = 1,
    [string]$CustomDir = "",
    [ValidateSet("launched", "refused", "failed", "dryrun")][string]$Expect,
    [string[]]$Message,
    [string[]]$NotMessage
  )
  $case = Join-Path $root $Name
  New-Item -ItemType Directory -Force -Path (Join-Path $case "tmp"), (Join-Path $case "localappdata") | Out-Null
  $download = Join-Path $case "download.bin"
  [System.IO.File]::WriteAllText($download, "fake installer payload")
  $hash = (Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash.ToLower()
  if ($Alter) { [System.IO.File]::AppendAllText($download, "tampered") }
  if ($null -eq $SumLines) { $SumLines = @("{hash}  $fileName") }
  $manifest = (($SumLines -join "`n") -replace '\{hash\}', $hash) + "`n"
  [System.IO.File]::WriteAllText((Join-Path $case "SHA256SUMS"), $manifest, (New-Object System.Text.UTF8Encoding($Bom.IsPresent)))

  $installDir = Join-Path $case "localappdata\Zeto"
  if ($CustomDir) {
    $installDir = Join-Path $case $CustomDir
    @{ "(default)" = $installDir } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $case "product.reg")
  }
  $installedExe = Join-Path $installDir "zeto.exe"

  $source = Get-Content -LiteralPath $installer -Raw -Encoding UTF8
  $emptyPin = '$ExpectedPublisher = ""'
  if (-not $source.Contains($emptyPin)) { throw "install.ps1 no longer declares an empty publisher pin." }
  $source = $source.Replace($emptyPin, "`$ExpectedPublisher = `"$Pin`"")
  # Never depend on how the suite itself was started; CI runners are elevated.
  if (-not $elevationLine.IsMatch($source)) { throw "install.ps1 no longer declares the elevation check on one line." }
  $source = $elevationLine.Replace($source, ('$$Elevated = ' + $(if ($Elevated) { '$$true' } else { '$$false' })))
  Set-Content -LiteralPath (Join-Path $case "install.ps1") -Value $source -Encoding UTF8
  Set-Content -LiteralPath (Join-Path $case "harness.ps1") -Value $harness -Encoding UTF8

  $env:ZT_CASE = $case
  $env:ZT_SUMS = $Sums
  $env:ZT_STATUS = $SignatureStatus
  $env:ZT_SUBJECT = $Subject
  $env:ZT_FLAGS = $Flags
  $env:ZT_MODE = if ($Iex) { "iex" } else { "file" }
  $env:ZT_FAULT = $Fault
  # "installed" stands for the program in the install folder, "cli" for the command-line tool.
  $env:ZT_RUNNING = switch ($Running) {
    "installed" { $installedExe }
    "cli" { Join-Path $case "cli\zeto.exe" }
    default { $Running }
  }
  $env:ZT_RUNNING_FROM = $RunningFrom
  $env:ZT_INSTALLDIR = $installDir
  $previous = $ErrorActionPreference
  $ErrorActionPreference = "Continue"
  $output = (& $engine -NoProfile -ExecutionPolicy Bypass -File (Join-Path $case "harness.ps1") 2>&1 | ForEach-Object { "$_" }) -join "`n"
  $status = $LASTEXITCODE
  $ErrorActionPreference = $previous

  $log = Join-Path $case "launched.log"
  $launches = @(if (Test-Path $log) { Get-Content $log })
  $setup = @($launches | Where-Object { $_ -like "*-setup.exe|*" })
  $opened = @($launches | Where-Object { $_ -eq "$installedExe|" })
  $kept = Test-Path (Join-Path $case "tmp\zeto-install-9.9.9\$fileName")
  $interactive = $Flags -split "," -contains "Interactive"
  $silent = $Flags -split "," -contains "Silent"
  $problems = @()
  if (-not $Iex) {
    if ($Expect -in "launched", "dryrun") {
      if ($status -ne 0) { $problems += "exit status $status" }
    } elseif ($status -eq 0) { $problems += "exit status 0" }
  } elseif (-not $output.Contains("SESSION-ALIVE eap=Continue progress=Continue")) {
    $problems += "the session was closed or its preferences changed"
  }
  switch ($Expect) {
    "launched" {
      if ($setup.Count -ne 1) { $problems += "installer not launched once" }
      elseif (($setup[0] -split "\|")[1] -ne $(if ($interactive) { "" } else { "/S" })) { $problems += "wrong installer arguments: $($setup[0])" }
      $wantOpened = if ($silent -or $interactive -or $Elevated) { 0 } else { 1 }
      if ($opened.Count -ne $wantOpened) { $problems += "app opened $($opened.Count) times, expected $wantOpened" }
    }
    "refused" {
      if ($launches.Count -ne 0) { $problems += "something was launched" }
      if ($kept) { $problems += "download not deleted" }
    }
    "failed" {
      if ($setup.Count -ne 1) { $problems += "installer not launched once" }
      if ($opened.Count -ne $(if ($Fault -eq "open") { 1 } else { 0 })) { $problems += "app opened $($opened.Count) times" }
      if ($output.Contains("Opening Zeto")) { $problems += "claims to open the app" }
    }
    "dryrun" {
      if ($launches.Count -ne 0 -or $kept -or (Test-Path (Join-Path $case "requests.log"))) { $problems += "dry run downloaded or launched" }
    }
  }
  # Console output is wrapped at the window width, so compare without line breaks.
  $flat = $output -replace "`r?`n", ""
  foreach ($text in $Message) { if ($text -and -not $flat.Contains($text)) { $problems += "output lacks '$text'" } }
  foreach ($text in $NotMessage) { if ($text -and $flat.Contains($text)) { $problems += "output contains '$text'" } }
  if ($problems.Count -eq 0) {
    $script:passed++
    Write-Host "ok   $Name"
  } else {
    $script:failed++
    Write-Host "FAIL $Name : $($problems -join '; ')"
    Write-Host "     | $output"
  }
}

function Test-Script {
  param([string]$Name, [bool]$Ok)
  if ($Ok) { $script:passed++; Write-Host "ok   $Name" }
  else { $script:failed++; Write-Host "FAIL $Name" }
}

# "irm <url> | iex" keeps a byte-order mark, which breaks param(); Windows PowerShell also
# misreads non-ASCII text in a BOM-less file. The script therefore has to be plain ASCII.
Test-Script "script-is-plain-ascii" (@([System.IO.File]::ReadAllBytes($installer) | Where-Object { $_ -gt 127 }).Count -eq 0)
# Under iex, "exit" closes the user's terminal.
$parseErrors = $null
$tree = [System.Management.Automation.Language.Parser]::ParseFile((Resolve-Path $installer).Path, [ref]$null, [ref]$parseErrors)
$exits = @($tree.FindAll({ param($node) $node -is [System.Management.Automation.Language.ExitStatementAst] }, $true))
Test-Script "script-parses-and-never-exits" ($parseErrors.Count -eq 0 -and $exits.Count -eq 0)

# The tests replace the elevation check, so run the real one here against the token's groups.
$check = $elevationLine.Match((Get-Content -LiteralPath $installer -Raw)).Value
$isAdmin = [Security.Principal.WindowsIdentity]::GetCurrent().Groups.Value -contains "S-1-5-32-544"
Test-Script "elevation-check-matches-this-shell" ([bool]$check -and (Invoke-Expression "$check; `$Elevated") -eq $isAdmin)

$pinned = @{ Pin = $publisher; SignatureStatus = "Valid" }
$notSigned = "Zeto is not code signed. Only the SHA-256 checksum was verified."
try {
  # Download verification.
  Test-Installer "dry-run" -Flags "DryRun" -Expect dryrun -Message "Dry run OK"
  Test-Installer "checksums-as-bytes" -Expect launched -Message "Checksum verified"
  Test-Installer "checksums-as-bytes-with-bom" -Bom -Expect launched -Message "Checksum verified"
  Test-Installer "checksums-as-string" -Sums string -Expect launched -Message "Checksum verified"
  Test-Installer "checksums-unavailable" -Sums unavailable -Flags "AllowUnsigned" -Expect refused -Message "Could not download SHA256SUMS"
  Test-Installer "entry-absent" -SumLines "{hash}  other.exe", "{hash}  old-$fileName" -Expect refused -Message "found 0"
  Test-Installer "entry-duplicated" -SumLines "{hash}  $fileName", "{hash}  $fileName" -Expect refused -Message "found 2"
  Test-Installer "entry-malformed" -SumLines "abc123  $fileName" -Expect refused -Message "Malformed SHA-256 entry"
  Test-Installer "altered-download" -Alter -Flags "AllowUnsigned" -Expect refused -Message "SHA-256 mismatch"

  # No publisher pinned: the checksum is enough, and the user is told.
  Test-Installer "unpinned-unsigned" -Expect launched -Message $notSigned, "Zeto v9.9.9 is installed." -NotMessage "signature verified", "WARNING"
  Test-Installer "unpinned-unsigned-with-flag" -Flags "AllowUnsigned" -Expect launched -Message $notSigned
  Test-Installer "unpinned-signed" -SignatureStatus Valid -Expect launched -Message "no publisher is pinned" -NotMessage "signature verified"
  Test-Installer "unpinned-broken-signature" -SignatureStatus HashMismatch -Flags "AllowUnsigned" -Expect refused -Message "status: HashMismatch"
  Test-Installer "unpinned-untrusted-signature" -SignatureStatus UnknownError -Expect refused -Message "status: UnknownError"

  # Publisher pinned.
  Test-Installer "pinned-signed" @pinned -Expect launched -Message "Publisher signature verified"
  Test-Installer "pinned-unsigned-rejected" -Pin $publisher -Expect refused -Message "not Authenticode signed"
  Test-Installer "pinned-unsigned-allowed" -Pin $publisher -Flags "AllowUnsigned" -Expect launched -Message "publisher is NOT verified"
  Test-Installer "pinned-other-publisher" @pinned -Subject "CN=Someone Else" -Flags "AllowUnsigned" -Expect refused -Message "unexpected publisher"
  Test-Installer "pinned-broken-signature" -Pin $publisher -SignatureStatus HashMismatch -Flags "AllowUnsigned" -Expect refused -Message "status: HashMismatch"

  # Install, confirm, open.
  Test-Installer "elevated-installs-without-opening" -Elevated -Expect launched -Message "Zeto v9.9.9 is installed.", "Open it from the Start menu" -NotMessage "Opening Zeto"
  Test-Installer "elevated-iex" -Elevated -Iex -Expect launched -Message "Open it from the Start menu" -NotMessage "Opening Zeto"
  Test-Installer "elevated-failed-install" -Elevated -Fault exitcode -Expect failed -Message "exit code 2" -NotMessage "Start menu"
  Test-Installer "not-elevated-opens" -Expect launched -Message "Opening Zeto" -NotMessage "Start menu"
  Test-Installer "silent-switch-does-not-open" -Flags "Silent" -Expect launched -Message "is installed." -NotMessage "Opening Zeto"
  Test-Installer "interactive" -Flags "Interactive" -Expect launched -Message "Follow the prompt" -NotMessage "is installed."
  Test-Installer "interactive-with-silent" -Flags "Interactive,Silent" -Expect refused -Message "cannot be used together"
  Test-Installer "recorded-custom-folder" -CustomDir "Apps\Zeto" -Expect launched -Message "is installed."
  Test-Installer "installer-exit-code" -Fault exitcode -Expect failed -Message "exit code 2" -NotMessage "is installed."
  Test-Installer "installer-blocked" -Fault blocked -Expect failed -Message "would not run the installer", "Smart App Control" -NotMessage "is installed."
  Test-Installer "install-not-recorded" -Fault norecord -Expect failed -Message "could not be found" -NotMessage "v9.9.9 is installed."
  Test-Installer "program-missing" -Fault noprogram -Expect failed -Message "could not be found" -NotMessage "v9.9.9 is installed."
  Test-Installer "other-version-recorded" -Fault oldversion -Expect failed -Message "version '9.9.8' instead of 9.9.9" -NotMessage "v9.9.9 is installed."
  Test-Installer "app-cannot-be-opened" -Fault open -Expect failed -Message "installed but could not be opened"

  # Zeto already running: the silent installer would force it closed.
  Test-Installer "running" -Running installed -Expect refused -Message "Zeto is running", "Nothing was changed"
  Test-Installer "running-custom-folder" -CustomDir "Apps\Zeto" -Running installed -Expect refused -Message "Zeto is running"
  Test-Installer "running-unreadable-path" -Running unreadable -Expect refused -Message "Zeto is running"
  Test-Installer "started-during-download" -Running installed -RunningFrom 2 -Expect refused -Message "Zeto is running", "Checksum verified"
  Test-Installer "running-command-line-tool" -Running cli -Expect launched -Message "is installed."
  Test-Installer "running-interactive" -Running installed -Flags "Interactive" -Expect launched -Message "Follow the prompt"

  # As "irm ... | iex".
  Test-Installer "iex-install" -Iex -Expect launched -Message $notSigned, "Zeto v9.9.9 is installed."
  Test-Installer "iex-refused" -Iex -Alter -Expect refused -Message "SHA-256 mismatch"
  Test-Installer "iex-running" -Iex -Running installed -Expect refused -Message "Zeto is running"
  Test-Installer "iex-installer-failed" -Iex -Fault exitcode -Expect failed -Message "exit code 2"

  Test-Installer "scriptblock-dry-run" -Iex -Flags "DryRun" -Expect dryrun -Message "Dry run OK"
} finally {
  Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ""
Write-Host "install.ps1 (PowerShell $($PSVersionTable.PSVersion)): $script:passed passed, $script:failed failed"
if ($script:failed -ne 0) { exit 1 }
# Explicit, or CI shells would report the exit code of the last child process.
exit 0
