# MicMixer

*Previously called Tab and App Mixer. Stable 0.9.5 keeps its original name and shortcuts.*
**0.9.6-dev.1 test build** — Download the Windows or Linux test artifact from GitHub Actions. Extract the whole folder and follow README.txt. See Diagnostics for audio, browser connections, CPU and memory. The bundled 0.9.5 launcher uses a separate test profile.


Per-app volume mixer with a microphone control and a virtual mic for calls.

- **Linux:** Mint 20/21/22 and most other x86_64 desktops that use PulseAudio or PipeWire.
- **Windows:** Windows 10 (version 2004 or newer) and Windows 11, 64-bit.

## Download

From the **Releases** page (right side of the repository page):
- **Windows:** `MicMixer-Setup.exe` (setup wizard). `MicMixer-Windows-x64.exe` is a portable no-install version.
- **Linux:** `MicMixer-x86_64.AppImage` (installs itself on first run).

## Install on Linux

1. Download `MicMixer-x86_64.AppImage`.
2. Right-click it → Properties → Permissions → tick "Allow executing file as program"
   (or in a terminal: `chmod +x MicMixer-x86_64.AppImage`).
3. Double-click it, and click **Install** when asked (tick "Start MicMixer when I log in" if you want).

Installing moves MicMixer to `~/Applications/MicMixer.AppImage`, adds it and its icon to your Menu, and restarts it
from there. No password is needed and nothing is installed system-wide. If you clicked "Not now", the **Install**
button at the bottom of the window does the same.

**Pinning to the panel:** open the Menu, right-click **MicMixer → Add to panel**.

Settings are saved in `~/.config/micmixer/settings.json`. To uninstall, delete `~/Applications/MicMixer.AppImage`,
`~/.local/share/applications/micmixer.desktop` and (if present) `~/.config/autostart/micmixer.desktop`.

## Install on Windows

1. Download `MicMixer-Setup.exe` and double-click it.
2. Windows SmartScreen may say "Windows protected your PC", because the app isn't code-signed.
   Click **More info → Run anyway**.
3. Follow the wizard. It installs to `%LOCALAPPDATA%\Programs\MicMixer` (no admin rights needed), adds Start menu and
   (optionally) desktop shortcuts, can start MicMixer with Windows, and registers an uninstaller under
   **Settings → Apps**.
4. To send apps into calls you also need the free **VB-CABLE** driver. The wizard's "Get VB-CABLE" option opens the
   download page: unzip it, right-click `VBCABLE_Setup_x64.exe` → **Run as administrator** → Install Driver, then
   restart your PC. MicMixer also shows a "Get VB-CABLE" button if it's missing.

Settings are saved in `%APPDATA%\MicMixer\settings.json` (kept if you uninstall).

## Using it

- **Apps list**: "Playing sound" (top) holds apps making sound right now; "Quiet" (below) holds the rest.
  Both are alphabetical. An app moves down after 10 seconds of silence.
- **Volume**: drag a slider, use the mouse wheel over it, or click it and use the arrow keys. 0–150%.
  Each time you go past another 10% step above 100% (110, 120, …) you're asked to confirm.
  Turning it back down re-arms those confirmations.
- **Mute**: the speaker button on each row.
- **Microphone**: pick which mic at the top (or leave it on "System default"), set its level and mute.
- **Start when I log in**: checkbox at the bottom of the window (starts MicMixer minimized).
- **Settings & About** (top of the window): version, when it was built and updated, update status with
  **Check for updates now**, what MicMixer can and can't do, links and the license.

## Pause / play

- **Browser tabs** (with the extension below): each tab row has a pause/play button. It works on YouTube, X,
  Pandora, Spotify's web player and any site with audio/video, and the site's own player stays in sync.
- **Desktop apps** that support the system media controls, such as the Spotify app, VLC and most music/video players,
  get a pause/play button on their row, the same control your keyboard's media keys use. Apps without it
  (and browsers that have per-tab rows) show no button.

## Per-tab control (Brave, Chrome, Edge)

Linux and Windows only know which *program* plays sound. A small browser extension shows each tab that plays
sound, such as "YouTube – Video 1" or "Discord | #general", nested under its browser, with its own volume (0–100%),
pause/play and mute.

Install it once per browser. MicMixer keeps the extension in its own folder and updates it for you:
1. In MicMixer, click **Browser tab control** (bottom of the window) and **Copy folder path**.
2. Open `brave://extensions` (or `chrome://extensions`, `edge://extensions`).
3. Turn on **Developer mode** (top right). If an older "MicMixer Tab Control" is listed, click **Remove**.
4. Click **Load unpacked** and paste or choose that folder.

That's it. While MicMixer is running, tabs that play sound appear under the browser's row. After MicMixer updates,
it reloads the extension with the new version automatically. (`MicMixer-Tab-Control-extension.zip` on the Releases
page is the same extension, for manual installs.)
The extension only talks to MicMixer on your own computer (127.0.0.1), and nothing is sent anywhere else.

Notes:
- Tab volume works on normal audio and video, such as YouTube, X, Twitch, Discord calls and most sites. Sound that a
  page generates itself (some web games) only responds to mute.
- The website keeps its own volume slider, and MicMixer's tab slider scales on top of it.
- Each tab has its own "send to call" checkbox (with the virtual mic on): tick one tab or ten, and only those go
  into the call, so a Discord call in another tab doesn't echo. On Linux, ticking the browser itself sends all its
  tabs. On Windows that is turned off (capturing a whole browser crashes there), so tick tabs one by one.
  Copy-protected audio (Spotify's web player, Netflix) and sound a page generates itself can't be sent per tab
  (on Linux, tick the whole browser for those). Shared tabs reach the call about two tenths of a second late.
- Firefox isn't supported.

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

## Automatic updates

MicMixer checks this repository's Releases page when it starts (and every few hours). If there's a newer version,
it downloads it, replaces itself and shows **Restart now** at the bottom of the window. Update checks use api.github.com; crash reports use a separate Cloudflare relay only when you approve submission. Updates work for the AppImage and the Windows .exe.

**Going back to an earlier version:** Settings & About → **Other versions** → **Install** next to the version you want, then
**Restart now**. Installing an older version pauses automatic updates so you stay on it; **Resume automatic
updates** (Settings & About page) brings you back to the newest. Versions from 0.6.0 on are listed (older ones can't pause
updates, so they'd update themselves straight back).

## Sending apps into a call (virtual mic)

1. Tick **"Virtual mic: send my mic + the apps I tick into calls"**.
2. In Discord / Zoom / OBS / Teams, choose as your microphone:
   - Linux: **"MicMixer Virtual Mic"**
   - Windows: **"CABLE Output (VB-Audio Virtual Cable)"**
3. Tick the checkbox at the left of each app (or browser tab) you want people on the call to hear.
   Unticked apps, and any new app that starts making sound, play **only to you**. Ticked apps and tabs are listed
   first in each section, alphabetically.

Each row has two checkboxes, **Hear** and **Send** (labelled above the list; hover them for help):

| Hear | Send | Result |
|---|---|---|
| ✓ | – | You hear it; the call doesn't (default) |
| ✓ | ✓ | You and the call hear it |
| – | ✓ | **Send only**: the call hears it, you don't |

Hear can only be unticked while Send is on (an app you neither hear nor send is just muted). This works for apps and
for browser tabs. Choices are remembered by app name.

**Windows note on Send only (apps):** Windows has no private audio channel, so Send only mutes the app in Windows while
MicMixer keeps copying its sound into the call. On some Windows versions muting an app also silences that copy.
If people on your call can't hear a Send only app, tick Hear again, or set that app's **Output device** to
**"CABLE Input (VB-Audio Virtual Cable)"** in Windows Settings → System → Sound → Volume mixer (and untick Send for it in
MicMixer so it isn't sent twice). Browser tabs aren't affected. The app shows this as **"(i) Windows note"**
above the list.
When MicMixer closes, the virtual mic is removed and every app goes back to your normal output.
The call app then falls back to your real mic.

## Windows differences

- Windows caps app and mic volume at 100% for what you hear. With the virtual mic on, the mic
  slider goes to 150%, but the part above 100% only boosts your voice in the call. The "Ticked apps in mix"
  slider also goes to 150% for the call only.
- Apps are never rerouted on Windows. MicMixer copies the ticked apps' sound, so they keep playing to
  your speakers exactly as before.
- Don't set "CABLE Input" as your Windows default speaker, or everything would go into the call.
- The mic level meter only moves while something is using the mic (the virtual mic counts).

## Troubleshooting and crash reports

MicMixer keeps a short activity log next to its settings (`log.txt`; the previous run's is `log-previous.txt`):
`~/.config/micmixer/` on Linux, `%APPDATA%\MicMixer\` on Windows.

- If it closes unexpectedly right after starting, the next start is a **safe start**: the virtual mic is turned off
  (it says so at the top), so it can't get stuck crashing.
- **Send crash report** (shown after a crash) and **Settings & About → Report a problem** open an editable preview of your version, system and recent log lines. Review and remove private information before selecting **Send public report**. The Cloudflare relay creates a public GitHub issue without requiring a GitHub account and can recognize identical reports. Nothing is submitted automatically. **Open GitHub manually** remains available as a fallback and saves the full report locally and to the clipboard.
- Still stuck? Rename `settings.json` in that folder and start again; it starts with everything off.

## Notes

- Ticked apps reach your own speakers through a short internal loop, adding roughly 20–40 ms of delay
  for those apps only.
- Apps are grouped by name, so all Firefox tabs are one "Firefox" row.
- Level meters show sound after volume/mute. A muted app that was playing stays in "Playing sound"
  while it keeps playing, so you can find it to unmute.

## Building from source

Linux AppImage. Requires Rust, `libpulse-dev`, `cargo-zigbuild` + zig, and `appimagetool`:

    packaging/build-appimage.sh

Windows .exe, either on Windows (`cargo build --release`) or cross-compiled from Linux with `mingw-w64`:

    cargo build --release --target x86_64-pc-windows-gnu

Everything at once (AppImage, Windows installer + .exe, extension zip into `dist/`; also needs `nsis`):

    packaging/build-release.sh

### Publishing a new version

Releases are published from the public repository, [Zachsquach56/micmixer](https://github.com/Zachsquach56/micmixer).
Change `version` in `Cargo.toml` (e.g. to `0.4.0`) and push to its `main`. GitHub Actions builds the files and creates
the `v0.4.0` tag and Release automatically, and every installed MicMixer picks it up on its next start. You can also
re-run it from that repository's **Actions** tab. Pushes that don't change the version don't publish anything.

`cargo run --release` works for a quick local build.

## License

GPL-3.0. See [LICENSE.txt](LICENSE.txt).
