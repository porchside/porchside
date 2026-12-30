$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$key = "PUBLIC_KEY"
$me = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
$admin = $me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if ($admin) {
  $file = Join-Path $env:ProgramData "ssh\administrators_authorized_keys"
} else {
  $folder = Join-Path $env:USERPROFILE ".ssh"
  New-Item -ItemType Directory -Force $folder | Out-Null
  $file = Join-Path $folder "authorized_keys"
}
$lines = @()
if (Test-Path $file) { $lines = @(Get-Content $file) }
if ($lines -notcontains $key) { Set-Content -Encoding ascii -Path $file -Value ($lines + $key) }
if ($admin) {
  icacls $file /inheritance:r /grant "*S-1-5-32-544:F" /grant "*S-1-5-18:F" | Out-Null
}
exit 0
