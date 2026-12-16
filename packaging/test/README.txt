MicMixer development test

Close all other copies of MicMixer first. Extract the whole artifact to a writable
local folder. Start from that folder using bash start.sh on Linux or Run with
PowerShell on start.ps1 on Windows. Keep the launcher and candidate together.

The included unchanged 0.9.5 launcher supervises DEV. The orange DEV version
confirms which app is running. Open Diagnostics to check audio, extensions and
process statistics. Copy diagnostic summary copies local text to your clipboard.
Test settings and logs live in test-profile. This is a separate test profile,
but the system audio server, browser bridge, shortcuts and devices are shared.

After restoring stable or automatic rollback, this folder stays on stable.
To retest from scratch, close the test copy and extract into another empty folder.
Return to your everyday installation by closing the test copy and using your
original shortcut. Do not install the bundled launcher or enable autostart.
