# Exercise the shipped Windows supervisor with a disposable child and profile.
$ErrorActionPreference = 'Stop'
$root = Join-Path $env:RUNNER_TEMP ([guid]::NewGuid().ToString())
New-Item -ItemType Directory $root | Out-Null
$fixture = Join-Path $root 'fixture.exe'
@'
use std::env;
fn main() {
    let mode = env::var("FIXTURE").unwrap();
    if mode == "startup" { return }
    let folder = std::path::PathBuf::from(env::var_os("APPDATA").unwrap());
    std::fs::write(folder.join("MicMixer/developer/ready"), "99.0.0-dev.1").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    if mode == "crash" { std::process::exit(9) }
}
'@ | Set-Content -Path "$root/fixture.rs"
rustc "$root/fixture.rs" -o $fixture
if ($LASTEXITCODE) { throw 'Could not build child' }
foreach ($mode in 'normal','startup','crash','corrupt') {
    $env:FIXTURE = $mode
    $env:APPDATA = Join-Path $root $mode
    $dev = Join-Path $env:APPDATA 'MicMixer/developer'
    New-Item -ItemType Directory -Force $dev | Out-Null
    Copy-Item $fixture "$dev/MicMixer-99.0.0-dev.1.exe"
    $hash = (Get-FileHash $fixture).Hash.ToLowerInvariant()
    if ($mode -eq 'corrupt') { $hash = 'invalid' }
    Set-Content "$dev/active" "99.0.0-dev.1 sha256:$hash" -NoNewline
    New-Item -ItemType File "$dev/enabled" | Out-Null
    $app = Start-Process -PassThru './MicMixer-Windows-x64.exe'
    try {
        if ($mode -eq 'normal') {
            if (!$app.WaitForExit(30000) -or $app.ExitCode -ne 0 -or !(Test-Path "$dev/ready") -or !(Test-Path "$dev/enabled") -or (Test-Path "$dev/exits")) { throw 'Unexpected rollback' }
        } else {
            for ($n=0; $n -lt 600 -and !(Test-Path "$env:APPDATA/MicMixer/log.txt"); $n++) {
                Start-Sleep -Milliseconds 100
            }
            if (!(Test-Path "$env:APPDATA/MicMixer/log.txt") -or (Test-Path "$dev/enabled") -or (Test-Path "$dev/active")) { throw "No stable startup after $mode" }
            $log = Get-Content "$dev/supervisor.log" -Raw
            if (!$log.Contains("Recovered to stable")) { throw "No recovery notice for $mode" }
            if ($mode -eq 'crash' -and ([regex]::Matches($log,'unexpected exit')).Count -ne 3) { throw 'Incorrect crash threshold' }
        }
        Write-Output "$mode passed"
    } catch {
        Get-ChildItem -Recurse $env:APPDATA | Select-Object Name,Length | Out-Host
        if (Test-Path "$dev/supervisor.log") { Get-Content "$dev/supervisor.log" | Out-Host }
        Write-Host "Mode $mode exited $($app.HasExited), code $($app.ExitCode)"
        throw
    } finally {
        if (!$app.HasExited) { $app.Kill(); $app.WaitForExit() }
    }
}
