# Installs, updates and removes Icynook for real, on a machine that is thrown away afterwards. Never run it on your own computer.
param([ValidateSet('published', 'update', 'uninstall')] $step)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'Only for the machines of GitHub Actions' }
$app = "$env:LOCALAPPDATA\Icynook\icynook.exe"
$settings = "$env:APPDATA\Icynook\config.json"

function Setup($file, $options) {
  $p = Start-Process $file $options -PassThru
  if (-not $p.WaitForExit(120000)) { throw "$file did not finish" }
  if ($p.ExitCode) { throw "$file ended with $($p.ExitCode)" }
}

# Starts it, looks at it, quits: Windows must be as it was.
function Try-App($version) {
  $found = (Get-Item $app).VersionInfo.ProductVersion
  if ($found -ne $version) { throw "$found is installed, not $version" }
  & $app --check | Out-Host
  if ($LASTEXITCODE) { throw '--check failed' }
  Start-Process $app
  Start-Sleep 15
  if (-not (Get-Process icynook -ErrorAction Ignore)) { throw 'the application stopped by itself' }
  & $app --state | Out-Host
  & $app --quit | Out-Host
  if ($LASTEXITCODE) { throw '--quit failed' }
  & $app --state | Out-Host
  if (-not (Test-Path $settings)) { throw 'no settings were written' }
}

$new = Get-Item built\bundle\nsis\*-setup.exe
switch ($step) {
  'published' {
    gh release download --pattern '*-setup.exe' --dir published
    if ($LASTEXITCODE) { throw 'no published version' }
    $old = Get-Item published\*-setup.exe
    Setup $old '/S'
    Try-App ($old.Name -split '_')[1]
  }
  'update' {
    $c = Get-Content -Raw $settings | ConvertFrom-Json
    $c.shared.size = 61
    [IO.File]::WriteAllText($settings, ($c | ConvertTo-Json -Depth 20))
    Setup $new '/S /UPDATE'
    Try-App ($new.Name -split '_')[1]
    if ((Get-Content -Raw $settings | ConvertFrom-Json).shared.size -ne 61) { throw 'the settings were lost' }
  }
  'uninstall' {
    Setup "$env:LOCALAPPDATA\Icynook\uninstall.exe" '/S'
    # The uninstaller goes on from a copy of itself.
    foreach ($i in 1..30) { if (Test-Path $app) { Start-Sleep 1 } }
    if (Test-Path $app) { throw 'the application is still there' }
    if (-not (Test-Path $settings)) { throw 'the settings are gone' }
  }
}
