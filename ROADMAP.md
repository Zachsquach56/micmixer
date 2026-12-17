# MicMixer release history and roadmap

**Release history through 0.9.6-dev.7** · Windows and Linux Mint · x86-64

> **Required for every future version** — Update this roadmap before tagging any developer build, stable release or hotfix. Record new ideas and questions as they arise, including items deferred or declined. Follow the [release checklist](#how-to-maintain-this-document).

MicMixer lets you choose what you hear and what other people hear through a virtual microphone. The desktop mixer should stay lightweight, work offline without an account and leave new sources out of the outgoing mix until you select them.

| Where things stand | Version | What to use it for |
|---|---|---|
| [Latest stable release](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.5) | **0.9.5** · Tab and App Mixer | Everyday use and launching experimental builds |
| [Latest prerelease](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.6-dev.7) | **0.9.6-dev.7** · MicMixer | Testing all seven development builds’ combined features |
| Next decision | **0.9.6 stable candidate** | Review hardware results, fix regressions and decide whether to promote |
| Longer-term goal | **1.0** | A dependable, private mixer for everyday calls, presentations and games |

[Stable history](#stable-history) · [Developer releases](#developer-releases) · [Testing and promotion](#testing-and-promotion) · [Road to 10](#road-to-10) · [Testing dashboard](#testing-dashboard) · [Beyond 10](#beyond-10) · [Research and deferred ideas](#research-and-deferred-ideas)

## Stable history

Each entry records what changed. Later entries carry earlier features forward unless a change or restriction is called out. The early archive includes two release names for one build. The current repository has 14 published stable releases from 0.3.0 through 0.9.5.

### Early MicMixer builds

| Version | Features and changes |
|---|---|
| **0.1.0** · initial source | Per-app volume, mute and live meters. Alphabetical **Playing sound** and **Quiet** groups with a ten-second hold before moving quiet apps. Microphone picker, level and mute. Confirmation every ten points above 100% on supported sliders. Mix the microphone with selected applications. Linux used PulseAudio or PipeWire’s PulseAudio service. Windows used process loopback and VB-CABLE. The version is confirmed in source. No separate 0.1.0 release was found. |
| **0.2.0** · archived release | Optional unpacked extension for Brave, Chrome and Edge. Audible tabs appeared under their browser with individual 0–100% volume and mute, connected through a local WebSocket. Added window icons, Linux menu integration, panel pinning and menu repair when moving the AppImage. Distributed a Windows executable, Linux AppImage and extension ZIP. |
| **MicMixer Linux** · archived release | Separate AppImage download from the same 0.2.0 commit. It introduced no additional feature set. |

### Installation, playback and sharing

| Version | Features and changes |
|---|---|
| [0.3.0](https://github.com/Zachsquach56/micmixer/releases/tag/v0.3.0) | Added play and pause for browser media and supported desktop players through Linux MPRIS and Windows media controls. Improved detection of page-created media elements. Bundled and maintained the extension files, exposed their folder, and added self-update with a restart prompt. Tab playback controls existed here. Sending individual tabs arrived in 0.6.0. |
| [0.4.0](https://github.com/Zachsquach56/micmixer/releases/tag/v0.4.0) | Windows per-user setup wizard, shortcuts, uninstaller, login startup and VB-CABLE guidance. Linux AppImage self-installation under `~/Applications`, menu entry, icon and optional login startup. Added the in-app login preference. |
| [0.5.0](https://github.com/Zachsquach56/micmixer/releases/tag/v0.5.0) | Reduced background wake-ups and CPU use. Paused meters while minimized. Added About with version, update state, manual checking, capabilities, limitations, links and licensing. |
| [0.6.0](https://github.com/Zachsquach56/micmixer/releases/tag/v0.6.0) | Send one or several individual browser tabs into the virtual mic. Show selected apps and tabs first. Added **Other versions** for stable rollback and paused automatic updates after a downgrade until resumed. Older builds below 0.6.0 cannot safely pause updates. |
| [0.7.0](https://github.com/Zachsquach56/micmixer/releases/tag/v0.7.0) | Renamed the visible app to **Tab and App Mixer**. Preserved settings, pins, browser integration, virtual microphone identity, internal names and download filenames. |
| [0.8.0](https://github.com/Zachsquach56/micmixer/releases/tag/v0.8.0) | Added independent **Hear** and **Send** routing choices per app and tab. Users could listen locally, send only, or do both. Improved buffering to reduce crackle in shared tabs. Separate gain sliders came later. |
| [0.8.1](https://github.com/Zachsquach56/micmixer/releases/tag/v0.8.1) | Gave tab titles more room with shorter sliders and narrower activity indicators. Aligned percentages, transport and mute controls. Removed redundant site suffixes while retaining hover details. |
| [0.8.2](https://github.com/Zachsquach56/micmixer/releases/tag/v0.8.2) | Added a tooltip and persistent warning when sending a whole browser, including future tabs. Kept new sources unshared by default, remembered selections and preserved microphone-only use. |

### Diagnostics, crash recovery and update channels

| Version | Features and changes |
|---|---|
| [0.9.0](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.0) | Added current and previous activity logs, startup and audio diagnostics, panic and Windows exception capture, a heartbeat and abnormal-exit detection. An early crash triggered a safe start with the virtual mic off. Added prefilled GitHub reports, username and home-path removal, copy details, log-folder access and manual problem reporting. |
| [0.9.1](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.1) | Fixed Windows report and log-folder opening. Shortened issue URLs, copied the complete report to the clipboard and saved a local crash-report text file. |
| [0.9.2](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.2) | Reworked asynchronous Windows process-loopback activation, completion handling and parameter lifetime. Added step-by-step diagnostics for capture startup failures. |
| [0.9.3](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.3) | Disabled whole-browser Send on Windows after crashes. Removed saved browser-wide sends at startup, blocked capture in the backend and pointed users to individual tabs. Linux retained browser-wide sharing. |
| [0.9.4](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.4) | Integrated the Cloudflare crash-report relay with a consent preview and manual fallback. The relay handles GitHub credentials, rate limiting and duplicate protection. Reports submitted to GitHub are public. |
| [0.9.5](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.5) | Separated stable and developer update channels, protected stable updates from prereleases, added opt-in notifications, confirmed installation, SHA-256 verification, an orange DEV badge, isolated DEV settings and logs, session locks and manual return to stable. Added supervised startup, offline rollback, editable recovery reports, a relay health check, a test issue preview and a confirmed crash test. Improved Windows startup verification and AppImage icon packaging. |

**How recovery works.** The installed stable executable supervises the selected DEV build. Failed startup, a missing first-frame signal after 45 seconds, or three unexpected exits within five minutes trigger offline recovery. After an ordinary crash, the first two attempts restart DEV. Stable preferences remain separate. DEV builds share one developer profile, and all channels share system audio devices and browser connections.

## Developer releases

All seven 0.9.6 builds are published GitHub prereleases. Each includes the earlier changes. Stable 0.9.5 remains installed. A commit to `develop` or a test ZIP alone does not make a build discoverable through the updater.

### [0.9.6-dev.1](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.6-dev.1) · MicMixer name and diagnostics

- Restored **MicMixer** branding for the developer build and added a Diagnostics page.
- Show the audio backend, physical and virtual mic status, app streams, browser connection count and extension versions.
- Show process CPU, current and peak memory, first mixer frame time and uptime. Copy a local summary that excludes private device names, tab titles, paths, logs and recordings.
- Added supervised test packages with the stable launcher, verification and isolated test profiles.

### [0.9.6-dev.2](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.6-dev.2) · Hear what the virtual mic sends

- Capture ten seconds from the virtual input with a live meter. Replay locally, save a stereo WAV explicitly or discard the in-memory recording. Send a short outgoing test tone.
- Added troubleshooting for silent sources and ALSA-only applications. Linux capture and replay use `parec` and `paplay` from `pulseaudio-utils`.
- Extension 0.8.1 added tab and window focus from the arrow or title context menu. Test packages began including their checklist and extension folder.

### [0.9.6-dev.3](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.6-dev.3) · Independent application levels

- Added per-app send gain, mute and meters. New sends start at 50%. Remember app send settings and expose the controls while sharing.
- Linux separates Hear and Send downstream of the source volume. Windows uses playback sessions and process capture. The media control scales shared content separately from voice.
- A source’s own volume can still affect both paths. Verify local silence using **Hear** and compare with a recording of the outgoing mix.

### [0.9.6-dev.4](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.6-dev.4) · Individual tab sends

- Added per-tab send gain, mute and meters, separate from browser playback. A fresh connection can reset tab levels.
- Extension 0.8.2 reports capabilities and supports refresh. Retained compatible older controls, gated tab focus by support and rejected incoming audio from tabs outside the shared selection.
- Added extension compatibility documentation. Verify navigation, reload, reconnect and transitions between individual tabs and whole-browser sharing on Mint.

### [0.9.6-dev.5](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.6-dev.5) · Output protection and monitoring

- Added master output gain, mute, meter and a clearable peak warning. Output mute covers voice and media together.
- Added individually confirmed ten-point boosts up to 150% on supported controls. Reducing a level re-arms higher steps. Some native playback controls stop at 100%.
- Enabled soft limiting by default with a warning before disabling it. Added opt-in headphone monitoring of the full outgoing mix, including voice, at 25% playback level and a feedback warning.

### [0.9.6-dev.6](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.6-dev.6) · Routing recovery and measurement

- Separate virtual input availability, output signal and active capture sessions. A connected recorder can still receive silence. The test recorder itself counts as a session.
- Added audio reconnect, Mint default-input selection and restoration within the same session, and a Windows recording-device shortcut for manual selection.
- Added resettable CPU sampling with initial memory and elapsed time, buffer cleanup, repeated-routing tests and checks for stale audio, device changes and recovery.

### [0.9.6-dev.7](https://github.com/Zachsquach56/micmixer/releases/tag/v0.9.6-dev.7) · Developer version management

- List compatible developer releases newest first, distinguish running and latest versions, show dates, and link each release to its notes and checklist.
- Confirm upgrades and downgrades. Verify stored or downloaded packages. Allow notifications, pinning and optional automatic installation at launch. Automatic installation defaults off. Pinning and manual downgrades disable it.
- A directly opened dev.7 executable runs the standalone manager while the mixer is closed. Copy its path before downgrading. Older builds can still check for the newest developer release. They may reset settings they do not understand.
- Added the cumulative master checklist and offline fillable copy after publication. The form supports independent platform results, comments, progress, saving a filled copy and exporting text. It does not sync automatically.

## Testing and promotion

**Next action** — Run the [master checklist](https://github.com/Zachsquach56/micmixer/blob/develop/docs/testing/0.9.6-dev.7.md) once per platform on dev.7. The [offline form](https://github.com/Zachsquach56/micmixer/releases/download/v0.9.6-dev.7/MicMixer-dev7-checklist.html) has 26 core checks and five optional compatibility, switching and recovery checks. Use an older build to isolate a regression. A clean dev.7 run establishes how the combined features work today.

The 22 automated tests passed, and packaged launch checks passed on Windows and Linux. Linux testing exercised a dev.7 downgrade, a published dev.2 → dev.7 upgrade and standalone switching. The owner confirmed Linux installation through Developer Mode. Complete physical hardware results for both platforms remain open.

- [ ] Record Pass, Fail or Partial for Windows and Mint. Leave untested rows blank and record blockers. Capture steps and expected versus actual behavior for failures.
- [ ] Verify mic-only use, simultaneous app and tab audio, independent Hear and Send, no duplicate capture, mute behavior, clipping protection, WAV playback and headphone feedback safety.
- [ ] Exercise Chrome and Brave on both systems and Edge on Windows. Verify extension refresh, send-only recovery, tab focus and Windows whole-browser blocking. Track [Windows capture issue #14](https://github.com/Zachsquach56/micmixer/issues/14).
- [ ] Check physical Windows switching, profile separation, normal shutdown, startup failure, repeated-crash rollback offline and restoration to stable. Use disposable test profiles for intentional crashes.
- [ ] Verify Mint packaging, taskbar icon, startup, device changes, sleep and wake, app cleanup, default-input restoration and OBS capture. Check crash-report consent and relay duplicate handling without submitting unintended public reports.
- [ ] Compare idle, active, minimized and extended-run CPU, memory, startup and audio quality. Preserve measurements before refactoring. Fix reproducible faults in small builds and retest affected paths.
- [ ] Review results, remaining risks, release notes and rollback readiness. Obtain explicit owner approval before stable promotion. No stable 0.9.6 release has been scheduled.

## Road to 1.0

**Target for 1.0.** Someone can install MicMixer on Windows or Mint, pick their microphone, share exactly the intended apps or tabs, check what others hear, stop transmission immediately and recover from a failed update. Everyday use needs no account, cloud profile or permanent internet connection.

The following numbers are proposed planning slots. Completed builds have a release link above. Future slots can move after hardware testing. Build one related set of changes at a time and reserve small emergency patches for faults that block testing.

### 0.9.6 follow-up · Close the audio and recovery gaps

- [ ] Give the master test results priority over new features. Record each failure by test ID, operating system and first affected build. Verify fixes independently on both systems.
- [ ] Confirm that local muting can preserve outgoing audio wherever the backend supports it. Keep the microphone usable alone, make source-level dependencies obvious and distinguish master media, physical mic and final output.
- [ ] Evaluate optional linked playback and send sliders, a preference for showing send controls and an independent headphone mix. The existing 25% monitor previews the final output.
- [ ] Confirm the ten-second test recording stays local, can be discarded and is saved only by explicit action. Investigate protected-player silence without claiming a cause from a silent meter.

### 0.9.7 · Privacy and transmission safety

- [ ] Add a dedicated Privacy area with a Standard preset and stricter options. Keep individual controls available. Standard shows prominent transmission indicators and continues playback when the computer locks.
- [ ] Add one emergency stop for all outgoing audio, including voice. Require a deliberate resume. Keep local listening independent.
- [ ] In stricter modes, stop sending on lock. Check wake, reconnect and profile import cannot silently restart a stopped transmission.
- [ ] Exclude communication and output sources that could create feedback. Save per-app blocks and require user approval to remove a block. Explain why an app is blocked.
- [ ] Show what leaves the computer during update checks and optional reporting. Keep credentials out of binaries, diagnostic summaries local and public reports reviewable.

**Done when** a user can identify every outgoing source, stop the mix immediately and trust their exclusions across relaunches.

### 0.9.8 · Mixer navigation, appearance and sound history

- [ ] Pin starred apps to the top of their current activity group. Sort favorites and remaining entries alphabetically by default. Support manual ordering as an option. Keep names and controls readable as apps move between Playing sound and Quiet.
- [ ] Add an optional short-sound history under Settings or Diagnostics. Show the source and timestamp of sounds lasting up to three seconds by default. Allow roughly 0.5–10 seconds. Keep the latest 50 minutes in memory, clear on exit and provide an obvious off switch. Observe app activity only, with no microphone listening or stored audio.
- [ ] Retain Classic dark mode. Prototype a warm, low-glare light theme with bone, ivory, champagne, muted gold and dusty rose. Use the dashboard as a visual trial before applying it to the desktop app.
- [ ] Explore optional DEV styling with a thin orange outline, gunmetal accents and restrained diagonal stripes outside the content. Keep the DEV badge readable in every theme. Check contrast, small windows and scaling.

**Done when** a user can find a playing source, identify a brief notification and distinguish an experimental build without relying on color alone.

### 0.9.9 · Offline profiles, resilience and everyday controls

- [ ] Support three complementary profile methods. Save named profiles locally, export or import one profile as a file, and copy a portable text code between computers. No account or profile server. Treat the code as configuration data and exclude secrets.
- [ ] Preview imports, ask before activation and flag unavailable devices or platform-specific routes. Preserve local privacy blocks. Never start sending just because a profile was imported.
- [ ] Keep a last-known-good settings backup. After repeated crashes following a settings change, pause loading and offer to undo the change. Consider a 15-minute detection window. Keep this separate from the existing five-minute DEV executable rollback.
- [ ] Provide a reset path that works even when the normal interface cannot open. Clarify which settings, logs and recordings are kept during reset or uninstall.
- [ ] Add optional voice-triggered ducking. Let users choose how far media drops under speech and how it returns. Verify that disabling it preserves the chosen mix.
- [ ] Target daily stable checks with automatic updates enabled by default and an easy manual-approval option. Check the developer channel at launch. Show release notes around an update, allow dismissal and avoid repeated prompts. Stable 0.9.5 currently checks at startup and about every six hours.
- [ ] Use the performance samples to guide refactoring. Compare startup, idle, minimized, active and long-run costs before and after each change. Set numeric budgets only after collecting representative hardware data.

### 0.9.9.9 · Shortcuts and final usability pass

This is a late milestone label. Use a compatible three-part version and prerelease suffix when tagging builds.

- [ ] Make shortcuts opt-in. Let users capture a key or button, review the binding, see conflicts, disable individual commands and switch all bindings off.
- [ ] Start with keyboard, multimedia keys and mouse buttons where supported. Try basic Stream Deck commands through mapped keystrokes. Defer native controller and hardware integrations.
- [ ] Check startup, installation, device guidance, permission messages, update recovery and extension setup with a clean profile. Remove unnecessary prompts and keep troubleshooting out of the main mixer.

### 1.0 release decision

| Area | Evidence needed |
|---|---|
| Audio | Voice-only, app-only, tab-only and mixed output work on both platforms. Muting, gain, monitoring and boost protections behave predictably. |
| Privacy | Visible sends, emergency stop, explicit resume, saved blocks, lock behavior and consent checks pass. |
| Usability | Fresh installation, device setup, offline profiles, reset, themes and basic shortcuts pass on real hardware. |
| Reliability | Channel separation, recovery, reconnect, sleep and wake, long runs and performance comparisons have documented results. |
| Compatibility | Publish supported systems, browser and extension versions, known limitations and workarounds. Separate confirmed defects from research questions. |
| Release | Resolve blocking failures or document an explicit scope decision. Review release notes, checksums, rollback and both packages. Obtain the owner's stable-release approval. |

## Platform expansion

**1.0 targets** — Windows and Linux Mint remain the primary platforms. Aim for official support on Debian stable, Ubuntu LTS and Fedora Workstation. Keep Arch Linux experimental and last in line for official support because its rolling updates require frequent retesting. macOS is a distant aspiration with no scheduled port.

- **Official** means the named configuration passes release checks including physical audio validation and receives ongoing maintenance.
- **Experimental** means coverage is limited or compatibility may change. Report the exact configuration and limitations. A target earns official status only after review.

### Platform work by release

| Milestone | Planned work alongside the main feature schedule |
|---|---|
| 0.9.6 | Establish repeatable audio diagnostics and recovery tests on Windows and Mint. |
| 0.9.7 | Check the same x86-64 AppImage on Debian, Ubuntu, Fedora and Arch. Identify missing dependencies and audio or desktop differences. |
| 0.9.8 | Automate clean VM checks for Debian stable, Ubuntu LTS, Fedora Workstation and a dated Arch installation. Keep Mint as the Linux baseline. |
| 0.9.9 | Fix compatibility issues and recruit hardware testers. Retest Arch after major desktop or audio updates. |
| 1.0 | Publish the exact supported versions, tier, limitations and workarounds for each system. Keep unverified targets outside official support. |
| 1.1 | Consider native Linux packages where they simplify installation enough to justify maintenance. |
| 1.2 | Revisit whether a Mac feasibility study is worthwhile only if resources and hardware become available. |
| 1.2.5 and beyond | Consider Mac distribution only after a successful prototype and a separate decision on ongoing support. No delivery date is promised. |

### Reporting automated tests

Publish one row per environment and check in the release checklist. Link it from release notes. Use actual values captured during the run. Debian, Ubuntu and Mint share packages but can differ in kernel, desktop and audio defaults. Test them separately. A result for Arch also applies only to the named setup.

| Build and date | Environment | Guest system | Desktop and audio | Check and outcome |
|---|---|---|---|---|
| Version, commit, UTC date | VM product and version, or physical hardware or container | Distribution, exact release, edition, architecture and kernel | Desktop version, X11 or Wayland, audio server version and devices | Action, expected and observed output, Pass / Partial / Fail / Not run, log link |

Use “Confirmed working in VirtualBox” only for the specific checks that passed there. Include the VirtualBox version and guest OS version. Name the actual runner if different. For Arch record the installation image date, last full upgrade date and relevant package versions. Label simulated audio separately from real headset tests. Launching the app alone establishes only that it launched.

### Linux validation plan

1. Reuse the existing Linux backend. It uses libpulse and the monitoring code launches parec and paplay. Check which dependencies ship inside the AppImage and which the host needs. Verify FUSE availability and try extraction if mounting fails. Check MPRIS media controls over the session bus.
2. Use clean virtual machines for dependency, launch, restart, upgrade and rollback checks. Play a known unprotected clip and record the virtual mic in a second application. Verify microphone alone, app alone, a single browser tab and combined output. Confirm excluded audio stays silent.
3. Ask a tester on each target desktop to repeat with a physical headset, unplug and reconnect, suspend and resume, switch channels and restore stable. Record distro release, desktop, session type, audio server, package version and results in the build checklist. Distinguish ALSA-only discovery problems from missing output across all consumers.
4. Prefer one downloadable build while it passes. Consider native Debian, RPM or Arch packages only if installation friction warrants maintaining them. Give the package manager control of upgrades for managed installations.

### macOS · deferred indefinitely

No Mac engineering is scheduled. If the project reopens this question, use the following criteria.

Reuse the Rust interface and profile logic where possible. First prove that one selected app and a microphone can reach a virtual input seen by a second app without feedback. Evaluate [Core Audio process taps](https://developer.apple.com/documentation/coreaudio/capturing-system-audio-with-core-audio-taps) on macOS 14.2 or later and a user-installed virtual device such as BlackHole. Independent local app volume needs its own proof. A bundled virtual audio driver would add installation, cleanup and compatibility work.

Test microphone and system audio permissions, denial and recovery, device switching, browser integration and sleep on a real Mac. Hosted builds can catch compilation errors. Arrange a volunteer Mac tester before promising support. Review app signing and notarization costs against the zero-spend goal before choosing a distribution method.

## Testing dashboard

**Separate project · proposed before the next major feature cycle.** The offline checklist exists today. A hosted dashboard, synchronized results, screenshot storage and authenticated assistant access remain proposals. The mixer must work independently of these services.

| Stage | Scope | Acceptance check |
|---|---|---|
| 1 · Private checklist | Start with one owner. Import per-build sheets and the cumulative master. Use a build selector, separate Windows and Mint results, per-test and overall comments, filters, timestamps, progress and automatic saving. | Change one result on Mint and see it on Windows. An edit on one platform preserves the other platform’s answer. |
| 2 · History and evidence | Retain older results, mark added or changed tests, carry failures into a retest queue and keep fixed items pending verification. Add backups, export and private screenshots with paste, drop, captions, zoom, compression and deletion. | A new build preserves previous records. A screenshot remains private until explicitly shared. |
| 3 · Reports and access | Group related failures into internal reports. Link builds, GitHub issues and evidence. Let an authorized assistant retrieve results on request. Prepare for additional testers and separate permissions. | A tester can review a duplicate, revise a draft and decide whether to publish a redacted report. |
| 4 · Comparison | Compare performance across builds and platforms. Show untested, partial, failed and fixed-awaiting-retest results separately. Link each build to this roadmap. | The owner can find outstanding failures and identify exactly what needs retesting. |

**Proposed infrastructure.** Evaluate Cloudflare Workers, D1 and Access with a separate private deployment. Verify screenshot storage limits and billing requirements first. No spending or paid dependencies are approved. Keep the existing crash relay independent. Prototype both light and dark themes. The dashboard does not need access to microphone audio.

## Beyond 1.0

These are sequencing proposals, subject to demand and performance testing. The everyday mixer stays simple even if advanced features are added.

| Horizon | Candidate work |
|---|---|
| 1.1 | Portable mode with documented settings and device dependencies. Expand headphone routing if a fully independent listening mix was deferred. Improve installation and cleanup based on real support reports. |
| 1.2 | Explore an optional advanced routing matrix. Use sources as rows and destinations as columns. Preview routing changes before applying them. Keep the familiar mixer available. |
| 1.2.x | Evaluate multiple destination mixes, per-output control, richer monitoring, native Stream Deck support and wider input-device bindings. Measure CPU, latency and support cost before expanding. |
| Later | Consider a soundboard, general recording, advanced processing, controllers and specialized integrations only when there is a clear use case. Keep networked control or remote access out of scope pending a security review. |

The longer-term label “1.25” needs clarification before assigning work. Version 1.2.5 is a patch in the 1.2 series. Version 1.25.0 would be a different minor release.

## Research and deferred ideas

| Question | Current evidence and next decision |
|---|---|
| Can Mint expose the virtual input more consistently to ALSA-only apps? | OBS recognized the virtual input and received ordinary audio. Audacity in ALSA mode did not list it directly. Compare native and sandboxed packages, PulseAudio and PipeWire, the ALSA pulse/default bridge and recorder routing. Document a workable setup before adding system changes. |
| Can individual tabs work without an extension? | Keep core application controls available immediately. Research supported OS and browser capture interfaces. Retain the extension for fine-grained tabs when necessary. Maintain a compatibility history and test older versions before store publication. |
| Why do some tabs transmit silence? | Chrome and Brave passed ordinary YouTube playback on Mint. A Disney+ example produced no signal. Compare normal media, navigation, browser-generated sound and capture restrictions. Present possible causes with troubleshooting. No service-wide diagnosis is established. |
| How broad should browser coverage be? | Preserve Chrome, Brave and Edge compatibility first. Investigate Firefox and local tab playback above 100%. Keep browser-generated audio lower priority. Postpone Chrome, Edge and Mozilla store publication. |
| Which distribution options help? | Research Windows signing without purchasing certificates. Evaluate Debian packages, Flatpak and Mint distribution for easier installation, audio access, extension integration and compatibility with updates. Avoid adding a packaging channel without a maintenance plan. |
| Which integrations should wait? | Signal calls can wait until a suitable test is available. Discord deafen, Teams and Zoom-specific automation are very low priority. Local music libraries and crossfading remain parked. Full recording is separate from the ten-second diagnostic test. |

## Decision log

Keep open questions here until there is a decision. When resolving one, record the build, reason and tests that demonstrate the result. Preserve the previous choice when a decision changes.

| ID | Status | Question or decision | Consequence |
|---|---|---|---|
| D01 | Decided · 0.9.5 | How do we protect stable users? | Opt-in prereleases, separate settings, verified packages and offline recovery. Stable promotion always requires approval. |
| D02 | Decided · dev.1–7 | Why did Developer Mode report no newer build? | The updater reads published prereleases. Test artifacts alone are invisible. Keep build, test, publish and stable promotion as separate decisions. |
| D03 | Decided · dev.7 | How can an older build regain the selector? | Use the cached dev.7 manager while the mixer is closed or update to the latest DEV through the older interface. |
| D04 | Decided · dev.7 | Must every release be tested separately? | Test the cumulative build once per OS. Revisit older releases for regression isolation or actual upgrade and downgrade checks. |
| D05 | Decided · product | Which platforms and services are essential? | Windows and Mint have equal priority. Keep mixing offline, use local profiles and avoid mandatory external accounts. |
| Q01 | Open · next review | Is dev.7 ready for a stable candidate? | Review master results, physical Windows switching, Linux audio compatibility and any outstanding crash reports first. |
| Q02 | Open · dashboard | Should a failed test publish a public GitHub issue automatically? | Recommended default is an internal report with duplicate grouping and review before publication. Decide what qualifies, who can publish and how screenshots are redacted. |
| Q03 | Open · dashboard | Can private cross-device storage, screenshots and on-request read access operate at zero cost? | Confirm hosting, access rules, retention, backup and free limits before deployment. |
| Q04 | Open · before 1.0 | Which advanced monitor, shortcut, theme and browser features are required for release? | Decide from hardware results, usability and maintenance cost. Keep uncertain research out of the critical path. |
| Q05 | Targets agreed · review before 1.0 | Which additional operating systems can we support? | Use the [platform trials](#platform-expansion) to decide individually. Record hardware coverage, maintainers and costs before committing. |

## How to maintain this document

- [ ] Before tagging, include the updated ROADMAP.md in the release branch and review the build entry below against the changes since the previous version.
- [ ] Record new requests, unanswered questions, decisions and changed priorities. Assign each a target or a reason for deferral. Mark untested platforms explicitly. Follow [the environment reporting format](#reporting-automated-tests) for each automated run.
- [ ] Link the build checklist, the living roadmap on develop and a permanent copy at the release commit in every release description.
- [ ] After publication, verify the links, update the current version table and reconcile the release record on develop. Preserve previous entries and add dated corrections when needed.

Update this file with each build. Add the planned entry before implementation, replace estimates with actual results after testing and link the release only when published. Move deferred work to a named milestone or the research list. Keep historical release entries intact. Record user questions that alter scope, risk, test expectations or design in the decision log.

### Reusable build entry

| Field | Record for every build |
|---|---|
| Identity | Version, status, channel, date, branch, commit and release link |
| Goal | The user problem, intended outcome and what is deliberately out of scope |
| Changes | Features, fixes, removed behavior, defaults, setting migrations and platform differences |
| Questions and decisions | Decision IDs, alternatives, rationale, open questions and who must approve |
| Evidence | Automated checks, Windows and Mint hardware results, checklist IDs, performance comparison and known issues |
| Release decision | Hold, revise, publish as prerelease or promote with approval. Include recovery instructions and the next build’s priorities. |

### Sources and scope

The history uses the original 0.1.0 source, archived 0.2.0 releases, the [current release catalog](https://github.com/Zachsquach56/micmixer/releases), [stable commit history](https://github.com/Zachsquach56/micmixer/commits/main/), [development history](https://github.com/Zachsquach56/micmixer/commits/develop/), [Developer Mode contract](https://github.com/Zachsquach56/micmixer/blob/develop/docs/developer-mode.md), [development backlog](https://github.com/Zachsquach56/micmixer/blob/develop/docs/development-backlog.md) and [test records](https://github.com/Zachsquach56/micmixer/tree/develop/docs/testing). Future priorities reflect the product discussions and handoff. Some earlier numbered suggestions survive only as references without their definitions. They remain unassigned until their original wording is available.
