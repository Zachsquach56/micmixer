# CLAUDE.md: Tab and App Mixer (formerly MicMixer)

Per-app (and per-browser-tab) volume mixer with mic control and a virtual mic for calls.
Linux (PulseAudio/PipeWire) + Windows (WASAPI + VB-CABLE). Rust + egui, single shared codebase.

## Where things live
- **This public repo (`Zachsquach56/micmixer`) is the only active repo.** All development and releases happen here.
  `Zachsquach56/micmixer2` (private) is deprecated, history up to 0.8.0 only; never push there.
- `src/main.rs`: UI (egui). `src/model.rs`: state shared between UI and backends.
- `src/pulse.rs`: Linux audio backend. `src/win.rs`: Windows backend + VB-CABLE mixer thread.
- `src/bridge.rs`: local WebSocket (127.0.0.1:47391) to the browser extension. `src/tab_audio.rs`: shared-tab audio buffers.
- `src/media.rs`: play/pause via MPRIS (Linux) / SMTC (Windows). `src/updater.rs`: self-update + rollback.
- `src/desktop.rs` (Linux self-install/menu entry), `src/autostart.rs`, `src/rebrand.rs` (Windows rename migration),
  `src/extension.rs` (bundles `extension/` into the binary and writes it to a managed folder).
- `extension/`: MV3 extension (Brave/Chrome/Edge). `packaging/`: AppImage/installer/release scripts.

## Never change these (existing installs depend on them)
The app was renamed MicMixer → "Tab and App Mixer" in 0.7.0 **for display names only**. Keep internal names as they are:
- Release asset names: `MicMixer-x86_64.AppImage`, `MicMixer-Windows-x64.exe`, `MicMixer-Setup.exe`,
  `MicMixer-Tab-Control-extension.zip` (the updater looks for these exact names).
- `updater::REPO` = `Zachsquach56/micmixer`; the repo name itself.
- Folders/files: `~/.config/micmixer/`, `%APPDATA%\MicMixer\`, `~/Applications/MicMixer.AppImage`,
  `%LOCALAPPDATA%\Programs\MicMixer\MicMixer.exe`, `micmixer.desktop`, the managed extension folder
  (`…/micmixer/browser-extension`; browsers identify unpacked extensions by path).
- Window app_id / WM_CLASS `micmixer`, Pulse names (`micmixer_mic`, `micmixer_*` sinks; Discord remembers the mic by ID),
  registry Run value `MicMixer` and uninstall key `…\Uninstall\MicMixer`, WebSocket port 47391, `io.github.micmixer`.
- Settings JSON fields: only add new ones with `#[serde(default)]`; never rename/remove.
- Rollback only lists versions ≥ `updater::MIN_ROLLBACK` (0.6.0): older ones can't pause updates.

## Releasing
- Bump `version` in `Cargo.toml` and push to `main` → `.github/workflows/release.yml` builds everything on Linux
  (AppImage via cargo-zigbuild for glibc 2.31, Windows .exe via mingw, NSIS installer, extension zip) and creates the
  `vX.Y.Z` Release. Pushes without a version change publish nothing. Installed copies update from the latest Release.
- If anything in `extension/` changed, also bump `extension/manifest.json` `version`; MicMixer reloads older
  extensions after an update only when its bundled version is newer.
- Repo uses **SHA-256 object IDs**: `actions/checkout` doesn't work (the workflow clones with plain git), and
  some Claude sessions can't push tags or create Releases via the API, hence the version-bump trigger.
- Local full build: `packaging/build-release.sh` (needs Rust + `x86_64-pc-windows-gnu`, libpulse-dev, mingw-w64,
  nsis, zip, cargo-zigbuild + zig, appimagetool via `APPIMAGETOOL=`).
- Keep dependencies light and cross-compilable: rustls with **ring** (not aws-lc), zbus (pure Rust, no libdbus).
- Commits are authored as `Zachsquach56 <Zachsquach56@users.noreply.github.com>`.

## Testing
- **Linux** is tested in a headless container: Xvfb (+ openbox for minimize), a PulseAudio server with a null-sink
  "speakers" and a sine-source "mic", fake apps via `paplay --property=application.name=…` playing distinct tones,
  real Chromium via Playwright with the extension loaded (`--load-extension`, profile with developer mode on),
  a fake MPRIS player on a session D-Bus. Verify by recording `micmixer_mic` / `speakers.monitor` with `parec` and
  measuring each tone (Goertzel), clicks (2nd-difference spikes) and gaps. Test the published release by
  downloading assets via `gh api …/releases/assets/<id>` and running with `APPIMAGE_EXTRACT_AND_RUN=1`.
- Test hooks: `MICMIXER_UPDATE_URL`, `MICMIXER_RELEASES_URL` (point the updater at a local fake GitHub).
- **Windows has never run on real hardware.** Everything Windows-specific is compile-checked only; see the
  `windows` / `needs-testing` issues. Wine doesn't work in the cloud container.
- When measuring performance, compare against a build of the previous version under identical conditions, and make
  sure test sound loops are really stopped between runs.

## Crash reports
- `src/crashlog.rs`: activity log (`log.txt`/`log-previous.txt` next to settings), panic hook, Windows unhandled-
  exception filter, `running.json` marker + heartbeat. Abnormal end < 2 min after start = safe start (virtual mic off).
- Reports are pre-filled GitHub issues (label `crash`) the user submits; no tokens in the app. The URL is kept
  under ~2000 chars (ShellExecute/browser limits); the full report goes to the clipboard and `crash-report.txt`.
  On Windows open URLs/folders with ShellExecuteW, never `explorer.exe <url>` (long URLs open Documents instead). When debugging a
  crash, read the issue's log lines: the last "win mixer:"/"tab audio:" lines show the step it died in. Add `clog!`
  lines around new risky code (especially `unsafe` Windows calls).

## Working with the owner
- Ask clarifying questions before building when anything is ambiguous; propose a design and confirm it.
- "How hard would X be / don't run anything" means discuss only: no commands, builds or commits.
- Lead with the user-visible outcome; be explicit about what's tested on Linux vs untested on Windows.
- Prefer safe changes that keep existing installs working (see "Never change these").
