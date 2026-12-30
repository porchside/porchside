$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$key = "PUBLIC_KEY"
$files = (Join-Path $env:ProgramData "ssh\administrators_authorized_keys"), (Join-Path $env:USERPROFILE ".ssh\authorized_keys")
foreach ($file in $files) {
  # An ordinary account can't even look at the first one.
  try { $lines = [IO.File]::ReadAllLines($file) } catch { continue }
  $others = @($lines | Where-Object { -not $_.Contains($key) })
  if ($others.Count -ne $lines.Count) { [IO.File]::WriteAllLines($file, [string[]]$others) }
}
exit 0
