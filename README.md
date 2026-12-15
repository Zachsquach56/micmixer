# MicMixer

Per-app volume mixer with a microphone control and a virtual mic for calls.

- **Linux:** Mint 20/21/22 and most other x86_64 desktops that use PulseAudio or PipeWire.
- **Windows:** Windows 10 (version 2004 or newer) and Windows 11, 64-bit.

## Download

Grab the latest `MicMixer-Windows-x64.exe`, `MicMixer-x86_64.AppImage` and (optional) `MicMixer-Tab-Control-extension.zip` from the **Releases** page (right side of the repository page).

## Install on Linux

1. Download `MicMixer-x86_64.AppImage`.
2. Right-click it → Properties → Permissions → tick "Allow executing file as program"
   (or in a terminal: `chmod +x MicMixer-x86_64.AppImage`).
3. Double-click it.

Nothing else to install. Settings are saved in `~/.config/micmixer/settings.json`.

**Pinning to the panel:** on first launch MicMixer asks to add itself to your app menu (click **Add to menu**).
Then open the Menu, right-click **MicMixer → Add to panel**. If you said "Not now", use the
**Add to app menu** button at the bottom of the window. If you move the AppImage later, the menu entry
updates itself the next time you start it.

## Install on Windows

1. Download `MicMixer-Windows-x64.exe` and double-click it. There's no installer.
2. Windows SmartScreen may say "Windows protected your PC", because the app isn't code-signed.
   Click **More info → Run anyway**.
3. To send apps into calls you also need the free **VB-CABLE** driver: download it from
   https://vb-audio.com/Cable/, unzip it, right-click `VBCABLE_Setup_x64.exe` → **Run as administrator** →
   Install Driver, then restart your PC. MicMixer shows a "Get VB-CABLE" button if it's missing.

Settings are saved in `%APPDATA%\MicMixer\settings.json`.

## Using it

- **Apps list**: "Playing sound" (top) holds apps making sound right now; "Quiet" (below) holds the rest.
  Both are alphabetical. An app moves down after 10 seconds of silence.
- **Volume**: drag a slider, use the mouse wheel over it, or click it and use the arrow keys. 0–150%.
  Each time you go past another 10% step above 100% (110, 120, …) you're asked to confirm.
  Turning it back down re-arms those confirmations.
- **Mute**: the speaker button on each row.
- **Microphone**: pick which mic at the top (or leave it on "System default"), set its level and mute.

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
- Sending into calls is still per browser: ticking Brave sends all of Brave's tabs. To share a video in a call
  without echo, run the call and the video in different browsers.
- Firefox isn't supported.

## Automatic updates

MicMixer checks this repository's Releases page when it starts (and every few hours). If there's a newer version,
it downloads it, replaces itself and shows **Restart now** at the bottom of the window. The only network request is
an anonymous check to api.github.com. Updates work for the AppImage and the Windows .exe.

## Sending apps into a call (virtual mic)

1. Tick **"Virtual mic: send my mic + the apps I tick into calls"**.
2. In Discord / Zoom / OBS / Teams, choose as your microphone:
   - Linux: **"MicMixer Virtual Mic"**
   - Windows: **"CABLE Output (VB-Audio Virtual Cable)"**
3. Tick the checkbox at the left of each app you want people on the call to hear.
   Unticked apps, and any new app that starts making sound, play **only to you**.

You still hear ticked apps normally. Ticks are remembered by app name.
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

Everything at once (AppImage, .exe, extension zip into `dist/`):

    packaging/build-release.sh

### Publishing a new version

Releases are published from the public repository, [Zachsquach56/micmixer](https://github.com/Zachsquach56/micmixer).
Change `version` in `Cargo.toml` (e.g. to `0.4.0`) and push to its `main`. GitHub Actions builds the files and creates
the `v0.4.0` tag and Release automatically, and every installed MicMixer picks it up on its next start. You can also
re-run it from that repository's **Actions** tab. Pushes that don't change the version don't publish anything.

`cargo run --release` works for a quick local build.

## License

GPL-3.0. See [LICENSE.txt](LICENSE.txt).
