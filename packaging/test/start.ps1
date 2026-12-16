$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
foreach ($line in Get-Content SHA256SUMS) {
    $hash, $file = $line -split '  ', 2
    if ((Get-FileHash -LiteralPath $file).Hash -ne $hash) { throw "Checksum mismatch for $file" }
}
$previous = $env:APPDATA
try {
    $env:APPDATA = Join-Path $PSScriptRoot 'test-profile'
    $dev = Join-Path $env:APPDATA 'MicMixer\developer'
    $version = (Get-Content VERSION -Raw).Trim()
    New-Item -Type Directory -Force -Path $dev | Out-Null
    if (!(Test-Path "$dev\initialized")) {
        Copy-Item candidate.exe "$dev\MicMixer-$version.exe"
        $digest = (Get-FileHash candidate.exe).Hash.ToLowerInvariant()
        [IO.File]::WriteAllText("$dev\active", "$version sha256:$digest")
        New-Item -Type File "$dev\enabled","$dev\initialized" | Out-Null
    }
    Start-Process -FilePath "$PSScriptRoot\launcher.exe"
} finally { $env:APPDATA = $previous }
