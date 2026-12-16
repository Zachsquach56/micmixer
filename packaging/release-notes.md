## Developer Mode in 0.9.5

Open **Settings & About → Developer Mode** to opt in to experimental update notifications.
Stable stays installed and continues running until you confirm a newer developer download.
An orange **DEV** and version identify a running experimental build. Use your usual stable
shortcut or AppImage for both channels. The developer executable requires that launcher.

Stable updates pause while you are opted in. Choose **Disable and restore stable** and confirm
to resume the stable channel with your original settings. Developer settings start with defaults
and stay in the `developer` subfolder alongside separate logs. The browser extension and
system audio devices are still shared. Manage startup and shortcuts in stable.

The launcher verifies the download against GitHub's SHA-256 digest. It restores stable offline
if startup fails, the first mixer frame takes longer than 45 seconds, or three unexpected exits
occur within five minutes. The first two crashes restart DEV. Recovery opens an editable
report. **Send public report** publishes it on GitHub. Closing the preview sends nothing.
**Check relay** makes a health request only. **Force test crash** really terminates DEV after
confirmation, so avoid using it during calls.

## Download

| File | For |
|---|---|
| **MicMixer-Setup.exe** | **Windows 10 (2004+) / 11: start here.** A setup wizard: installs Tab and App Mixer (no admin needed), adds Start menu/desktop shortcuts and an uninstaller, can start it with Windows, and helps you get the free VB-CABLE driver for the virtual mic. SmartScreen may warn because it isn't code-signed: **More info → Run anyway**. |
| **MicMixer-x86_64.AppImage** | **Linux** (Mint 20/21/22 and most x86_64 distros). Right-click → Properties → Permissions → *Allow executing file as program*, then double-click. On first run click **Install**: it moves itself to your Applications folder, adds itself to the Menu (so you can pin it) and can start on login. |
| MicMixer-Windows-x64.exe | Windows portable version (no install). Installed copies also update from this file. |
| MicMixer-Tab-Control-extension.zip | Not needed if you use the app: click **Browser tab control** in Tab and App Mixer for the folder to load. Same extension, for manual installs. |

After installing, Tab and App Mixer **updates itself**: it checks this page when it starts, installs new versions and shows **Restart now**.

## Features
- Per-app volume, mute and live level meters. Apps making sound are listed on top, quiet apps below, both alphabetical.
- Per-tab volume, pause/play and mute for Brave / Chrome / Edge (with the extension), nested under the browser.
- Send individual browser tabs into calls: tick one tab or ten; ticked apps and tabs are listed first.
- Hear / Send per app and tab: your headset, the call, or both ("Send only" = the call hears it, you don't).
  On Windows, Send only for apps may not work on every Windows version; hover "Windows note" in the app for the fix.
- Pause/play for desktop media apps that support the system media controls (Spotify, VLC, most players).
- Microphone picker, level and mute.
- Confirmation popup at every 10% step above 100%.
- Virtual mic for Discord / Zoom / OBS: your mic plus only the apps you tick.
- Start when you log in (optional), automatic updates.
- Settings & About: version, update status and "Check for updates now", what it can and can't do.
- Go back to an earlier version (Settings & About → Other versions); automatic updates pause until you resume them.
- Light on resources: level meters pause while the window is minimized, and background wake-ups are kept low.

The Windows build has not been tested on real Windows hardware yet. Please report any problems.
