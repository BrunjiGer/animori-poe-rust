
param(
  [ValidatePattern('^v1\.9\.0-preview\.[1-9][0-9]{0,8}$')][string] $Tag = 'v1.9.0-preview.51',
  [Parameter(Mandatory)][string] $Output,
  [switch] $ScanCandidate,
  [switch] $Offline
)
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath (Split-Path $PSScriptRoot)
$original = @{}
foreach ($n in @('ANIMORI_RELEASE_TAG','ANIMORI_SETUP_EMBED','ANIMORI_EMBED_SHA256','CARGO_ENCODED_RUSTFLAGS')) {
  $original[$n] = [Environment]::GetEnvironmentVariable($n, 'Process')
}
try {
  if (Test-Path -LiteralPath $Output) { throw "Choose a new empty release output directory." }
  $out = (New-Item -ItemType Directory -Path $Output).FullName
  $rust = @('--locked','--release','--package','animori-desktop')
  $targetTriple = 'x86_64-pc-windows-msvc'
  $rust += @('--target',$targetTriple)
  if ($Offline) { $rust += '--offline' }
  $targetRoot = if ($env:CARGO_TARGET_DIR) {[IO.Path]::GetFullPath($env:CARGO_TARGET_DIR, (Get-Location).Path)} else {(Join-Path (Get-Location) 'target')}
  $target = Join-Path $targetRoot "$targetTriple/release"
  # Rust retains source locations for panic diagnostics even in stripped release builds.
  # Keep the checkout and the build account out of the published Windows binaries.
  $sep = [char]31
  $flags = @()
  if ($env:CARGO_ENCODED_RUSTFLAGS) {
    $flags += $env:CARGO_ENCODED_RUSTFLAGS.Split($sep)
  } elseif ($env:RUSTFLAGS) {
    $flags += $env:RUSTFLAGS.Trim() -split '\s+'
  }
  foreach ($pair in @(
    @{ Path = $env:USERPROFILE; Replacement = '/build/home' }
    @{ Path = $env:CARGO_HOME; Replacement = '/build/cargo' }
    @{ Path = $targetRoot; Replacement = '/build/target' }
    @{ Path = (Get-Location).Path; Replacement = '/build/animori' }
  )) {
    if ($pair.Path) {
      $prefix = [IO.Path]::GetFullPath($pair.Path)
      $flags += "--remap-path-prefix=$prefix=$($pair.Replacement)"
    }
  }
  $env:CARGO_ENCODED_RUSTFLAGS = $flags -join $sep
  $env:ANIMORI_RELEASE_TAG = $Tag
  Remove-Item Env:ANIMORI_SETUP_EMBED,Env:ANIMORI_EMBED_SHA256 -ErrorAction SilentlyContinue
  $appFeatures = @()
  if ($ScanCandidate) { $appFeatures = @('--features','review-search') }
  & cargo build @rust --bin animori-desktop @appFeatures
  if ($LASTEXITCODE) { throw "Application build failed." }
  $app = Join-Path $out 'AnimoriPoe-App-win-x64.exe'
  Copy-Item -LiteralPath (Join-Path $target 'animori-desktop.exe') -Destination $app
  $env:ANIMORI_SETUP_EMBED = $app
  $env:ANIMORI_EMBED_SHA256 = (Get-FileHash -LiteralPath $app).Hash.ToLowerInvariant()
  $health = Start-Process -FilePath $app -ArgumentList '--distribution-health',$Tag -Wait -PassThru -WindowStyle Hidden
  if ($health.ExitCode -ne 0) { throw "App health-entrypoint check failed." }
  & cargo build @rust --bin animori-setup --no-default-features
  if ($LASTEXITCODE) { throw "Installer build failed." }
  $setup = Join-Path $out 'AnimoriPoe-Setup-win-x64.exe'
  Copy-Item -LiteralPath (Join-Path $target 'animori-setup.exe') -Destination $setup
  (Get-FileHash -LiteralPath $setup,$app | ForEach-Object {"$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))"}) |
    Set-Content -LiteralPath (Join-Path $out 'SHA256SUMS.txt') -Encoding ascii
  Get-ChildItem -LiteralPath $out | Select-Object Name,Length
  Get-Content -LiteralPath (Join-Path $out 'SHA256SUMS.txt')
} finally {
  foreach ($n in $original.Keys) {
    if ($null -eq $original[$n]) { Remove-Item -LiteralPath ('Env:'+$n) -ErrorAction SilentlyContinue }
    else { [Environment]::SetEnvironmentVariable($n, $original[$n], 'Process') }
  }
  Pop-Location
}
