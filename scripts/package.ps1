# Build without launching the app or installer.
$ErrorActionPreference = 'Stop'
& "$PSScriptRoot\build.ps1"

Push-Location "$PSScriptRoot\..\src-tauri"
try {
  $started = [DateTime]::UtcNow
  npx --yes '@tauri-apps/cli@2.13.0' bundle --bundles nsis
  if ($LASTEXITCODE) { throw 'Tauri NSIS bundling failed' }

  $installers = @(Get-ChildItem 'target\release\bundle\nsis' -Filter '*-setup.exe' -File |
    Where-Object { $_.LastWriteTimeUtc -ge $started -and $_.Length -gt 0 })
  if ($installers.Count -ne 1) { throw 'Expected one newly built NSIS installer' }
  Write-Host "OK: $($installers[0].FullName) ($($installers[0].Length) bytes)"
} finally {
  Pop-Location
}
