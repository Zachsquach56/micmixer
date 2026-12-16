$ErrorActionPreference = 'Stop'
./start.ps1
$dev = 'test-profile/MicMixer/developer'
for ($n=0; $n -lt 600 -and !(Test-Path "$dev/ready"); $n++) {
    if (Test-Path "$dev/failed") { break }
    Start-Sleep -Milliseconds 100
}
try {
    if (!(Test-Path "$dev/ready") -or (Get-Content "$dev/ready" -Raw) -ne (Get-Content VERSION -Raw).Trim()) {
        throw 'DEV did not signal readiness'
    }
    Start-Sleep -Seconds 3
    if (!(Test-Path "$dev/settings.json") -or (Test-Path 'test-profile/MicMixer/settings.json') -or (Test-Path "$dev/exits")) {
        throw 'Profile isolation or startup failed'
    }
    Get-Process -Name "MicMixer-$(Get-Content VERSION)" -ErrorAction Stop
    Write-Host 'DEV mixer ready under 0.9.5, profiles isolated'
} finally {
    Get-Content "$dev/supervisor.log","$dev/log.txt" -ErrorAction SilentlyContinue
    Get-Process -Name launcher -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq "$PWD\launcher.exe" } | ForEach-Object { $_.Kill($true) }
}
