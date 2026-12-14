$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath (Split-Path $PSScriptRoot)
try {
  # Explicit opt-in, confined to this verification's child processes.
  $original = @{}
  foreach ($name in 'ANIMORI_SOURCE_FIXTURES','ANIMORI_LOCAL_CATALOG_GZ','ANIMORI_LOCAL_RECOGNITION','ANIMORI_TEST_FILTER','ANIMORI_PROOF_FILTER','ANIMORI_FILTER_JUNCTION_FIXTURE','LOCALAPPDATA') {
    $original[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
  }
  $tmp = Join-Path ([IO.Path]::GetTempPath()) ('animori-source-proof-' + [Guid]::NewGuid().ToString('N'))
  $null = New-Item -Path $tmp -ItemType Directory
  $env:LOCALAPPDATA = $tmp
  $env:ANIMORI_SOURCE_FIXTURES = '1'
  foreach ($name in 'ANIMORI_LOCAL_CATALOG_GZ','ANIMORI_LOCAL_RECOGNITION','ANIMORI_TEST_FILTER','ANIMORI_PROOF_FILTER','ANIMORI_FILTER_JUNCTION_FIXTURE') {
    Remove-Item -LiteralPath ('Env:' + $name) -ErrorAction SilentlyContinue
  }
  cargo test --workspace --locked --offline
  if ($LASTEXITCODE) { throw "Offline tests failed ($LASTEXITCODE)" }
  cargo build --workspace --locked --offline
  if ($LASTEXITCODE) { throw "Offline build failed ($LASTEXITCODE)" }
  $target = if ($env:CARGO_TARGET_DIR) {
    [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR, (Get-Location).Path)
  } else {
    Join-Path (Get-Location).Path 'target'
  }
  $exe = Join-Path $target 'debug\animori-desktop.exe'
  foreach ($flag in '--selftest','--ui-selftest','--labels-selftest','--window-selftest') {
    $child = Start-Process -FilePath $exe -ArgumentList $flag -Wait -PassThru -WindowStyle Hidden
    if ($child.ExitCode) { throw "$flag failed ($($child.ExitCode))" }
  }
  "Source-only verification passed. No production install requested."
} finally {
  foreach ($name in $original.Keys) {
    [Environment]::SetEnvironmentVariable($name, $original[$name], 'Process')
  }
  Pop-Location
}
