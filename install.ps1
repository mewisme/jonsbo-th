# Jonsbo TH installer for Windows (Inno Setup, machine-wide)
#
# irm https://get.mewis.me/jonsbo-th.ps1 | iex
# irm https://raw.githubusercontent.com/mewisme/jonsbo-th/main/install.ps1 | iex
#
# Uninstall (quit the app from its tray icon first):
#   $env:JONSBO_TH_UNINSTALL = '1'; irm https://get.mewis.me/jonsbo-th.ps1 | iex
#
# Environment:
#   JONSBO_TH_VERSION    release tag (default: latest)
#   JONSBO_TH_SIGNIN     0 = do not register the sign-in task (default: register it)
#   JONSBO_TH_UNINSTALL  1 = remove Jonsbo TH instead of installing it
#
# The app needs administrator rights and always installs to C:\Program Files\JonsboTH,
# so there is no per-user mode and no install-dir variable. Windows asks for approval (UAC)
# unless this shell is already elevated. The PawnIO driver is never installed by this script.

$ErrorActionPreference = 'Stop'
$repo = 'mewisme/jonsbo-th'
$appId = '{7E1D3C52-6B0E-4C5C-9D3A-4A9A5B6B2F10}'

if ($PSVersionTable.PSEdition -eq 'Core' -and -not $IsWindows) { throw 'jonsbo-th: Windows only.' }

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
  [Security.Principal.WindowsBuiltInRole]::Administrator)

# Runs an executable that needs administrator rights and returns its exit code.
function Invoke-Elevated([string]$file, [string[]]$setupArgs) {
  $p = if ($isAdmin) {
    Start-Process -FilePath $file -ArgumentList $setupArgs -Wait -PassThru
  } else {
    Start-Process -FilePath $file -ArgumentList $setupArgs -Wait -PassThru -Verb RunAs
  }
  return $p.ExitCode
}

if ($env:JONSBO_TH_UNINSTALL -eq '1') {
  $key = Get-ItemProperty "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\${appId}_is1" -ErrorAction SilentlyContinue
  if (-not $key) { Write-Host 'Jonsbo TH is not installed.'; return }
  $uninstaller = $key.UninstallString -replace '"'
  $code = Invoke-Elevated $uninstaller @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')
  if ($code -ne 0) { throw "jonsbo-th: uninstall failed with exit code $code (quit Jonsbo TH from its tray icon first)." }
  Write-Host 'Jonsbo TH removed. PawnIO and %ProgramData%\JonsboTH (config, logs) were left in place.'
  return
}

if ([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') {
  throw "jonsbo-th: unsupported architecture '$([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture)' (x64 only)."
}
$arch = 'amd64'

$version = $env:JONSBO_TH_VERSION
if (-not $version) {
  $version = (Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest").tag_name
}
if (-not $version) { throw 'jonsbo-th: could not resolve the latest version; set JONSBO_TH_VERSION.' }
if ($version -notmatch '^v') { $version = "v$version" }
$ver = $version.TrimStart('v')

$name = "jonsbo-th_${ver}_windows_${arch}_setup.exe"
$base = "https://github.com/$repo/releases/download/$version"
$tmp = Join-Path $env:TEMP ('jonsbo-th-' + [guid]::NewGuid().ToString())
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
$exe = Join-Path $tmp $name
$log = Join-Path $env:TEMP 'jonsbo-th-setup.log'

try {
  Write-Host "Installing Jonsbo TH $version (windows/$arch)..."
  Invoke-WebRequest -Uri "$base/$name" -OutFile $exe

  # Verify against the release's SHA256SUMS.txt before running anything elevated.
  $sums = (Invoke-WebRequest -Uri "$base/SHA256SUMS.txt" -UseBasicParsing).Content
  if ($sums -is [byte[]]) { $sums = [Text.Encoding]::UTF8.GetString($sums) }
  $line = ($sums -split "`r?`n") | Where-Object { $_ -match ("\s" + [regex]::Escape($name) + '$') } | Select-Object -First 1
  if (-not $line) { throw "jonsbo-th: $name is not listed in SHA256SUMS.txt." }
  $expected = ($line -split '\s+')[0].ToLower()
  $actual = (Get-FileHash -Path $exe -Algorithm SHA256).Hash.ToLower()
  if ($actual -ne $expected) { throw "jonsbo-th: checksum mismatch for $name (expected $expected, got $actual)." }

  $setupArgs = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', "/LOG=`"$log`"")
  if ($env:JONSBO_TH_SIGNIN -eq '0') { $setupArgs += '/TASKS=""' } else { $setupArgs += '/TASKS="gui_signin"' }
  $code = Invoke-Elevated $exe $setupArgs
  if ($code -ne 0) { throw "jonsbo-th: setup failed with exit code $code; see $log" }
} finally {
  Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}

Write-Host "Jonsbo TH $version installed to C:\Program Files\JonsboTH."
if (-not (Test-Path 'HKLM:\SYSTEM\CurrentControlSet\Services\PawnIO')) {
  Write-Host 'The PawnIO driver is not installed (needed for the CPU temperature, not for CPU usage):'
  Write-Host '  winget install namazso.PawnIO'
}
Write-Host 'Open "Jonsbo TH Settings" from the Start menu, or sign out and in: it then starts in the tray.'
