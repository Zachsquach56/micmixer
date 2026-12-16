# GitHub Windows runners lack a hardware OpenGL driver. Use software rendering
# only on the test runner. No third-party DLLs go into the user artifact.
$ErrorActionPreference = 'Stop'
$archive = Join-Path $env:RUNNER_TEMP 'mesa.7z'
$folder = Join-Path $env:RUNNER_TEMP 'mesa'
Invoke-WebRequest 'https://github.com/pal1000/mesa-dist-win/releases/download/26.3.1/mesa3d-26.3.1-release-msvc.7z' -OutFile $archive
if ((Get-FileHash $archive).Hash -ne '64e84cf13d67dd354640bf443ed0445e6a83afd06a5729f0750b3744d633b3f1') { throw 'Unexpected Mesa digest' }
7z x $archive "-o$folder" -y 'x64/*'
if ($LASTEXITCODE) { throw 'Mesa extraction failed' }
$dev = 'test-profile/MicMixer/developer'
New-Item -ItemType Directory -Force $dev | Out-Null
Get-ChildItem "$folder/x64" -Filter '*.dll' | Select-Object Name
Copy-Item "$folder/x64/*.dll" $dev
if (!(Test-Path "$dev/opengl32.dll")) { throw 'Missing software OpenGL' }
$env:GALLIUM_DRIVER = 'llvmpipe'
