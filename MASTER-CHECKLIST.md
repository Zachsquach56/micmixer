# MicMixer 0.9.6-dev.7 · Master checklist for dev.1–7

**Run A–E once per platform on dev.7. Stop after E7. The 26 checks cover the combined feature set. They do not certify earlier binaries, real version switches or crash rollback. Leave untested results blank and note blockers by ID.**

Leave calls, use headphones at low volume and note your original input, mute and update settings. Keep OBS monitoring off. Select CABLE Output on Windows or MicMixer Virtual Mic on Mint. Mint recording and playback need parec and paplay from pulseaudio-utils. Use ordinary YouTube clips. Silence on a protected site alone is inconclusive.

Mark one result per platform. Pass means the whole row worked. Partial means inconsistent or incomplete behavior. Fail means the feature failed. Use the separate comments below.

## Start and measure

| ID | What to do | Expected result | Windows | Linux Mint |
|---|---|---|---|---|
| A1 | Open dev.7, resize the window and visit all three pages. | The orange DEV 0.9.6-dev.7 badge stays visible. Controls remain reachable. Diagnostics identifies the right build, channel, OS and audio server. Mint may show PulseAudio through PipeWire. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| A2 | With OBS closed and playback stopped, start a performance sample. After 60 seconds copy the summary into a local editor. | CPU updates, memory and peak appear in MiB, peak ≥ current. Note first frame time, uptime and idle readings. Copy confirmation appears. Summary includes date, version, channel, OS, status, counts and performance. It omits device names, server string, titles, paths, logs and audio. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| A3 | Select your physical mic. Toggle virtual mic off and on five times, ending on. Check Diagnostics and the recorder input list. | Off changes to Active each time. Only one virtual input remains. Monitoring stays off. Note errors. Windows needs VB-CABLE. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| A4 | Check capture sessions before opening OBS, then select the virtual input in OBS. Record speech with all media sends off. Mute and unmute the physical mic. | OBS hears only your voice, then silence, then voice. Mic status and Output signal follow. Note session counts or Unknown. OBS can hold a session while idle. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |

## Set up the app mix

| ID | What to do | Expected result | Windows | Linux Mint |
|---|---|---|---|---|
| B1 | Mute your mic. Play a local track and toggle Send, leaving it on. Open a second player. Watch App streams. | Only shared audio reaches OBS. A new send starts at 50% with a moving meter. Saved levels may differ. Each player can open multiple streams. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| B2 | Share both players. Change the first Send from 50% to 15%, mute its send, then unmute. Close the second player. | Only the first changes in OBS. Local playback continues. Its send meter responds. App streams drops when the second closes. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| B3 | Adjust Hear on Mint or playback on Windows. Uncheck Hear and recheck it. | Your headphones change while OBS keeps receiving the player. On Mint the upper Source control feeds both paths. Leave the player at 15% Send, then pause it. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |

## Browser controls

| ID | What to do | Expected result | Windows | Linux Mint |
|---|---|---|---|---|
| C1 | Use a browser with extension 0.8.2. Play ordinary YouTube audio, fully quit the browser and reopen it. Open two videos. | Diagnostics shows connection, disconnection and return with the right version. Check background browser processes if it stays connected. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| C2 | Put the browser behind MicMixer. Use the arrow on one tab, then the other title’s right-click menu. | Each brings the correct tab and window forward without interrupting playback. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| C3 | With mic muted, toggle the first tab’s Send. Share both, change one Tab send and mute then unmute that send. | Only selected tabs reach OBS. New tab sends start at 50% with separate meters. Only the chosen send changes. Local audio continues. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| C4 | Turn off Hear on the first tab, reload and resume it. Stop its Send, then close that tab. | OBS still receives it after reload while locally silent. After stopping, only the second tab remains audible in OBS. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| C5 | On Mint switch to whole-browser Send, then back to individual Send. On Windows inspect the browser control. | Mint avoids doubling and warns about all tabs. Windows disables whole-browser Send. Leave one tab sending. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |

## Voice, media and hearing safety

| ID | What to do | Expected result | Windows | Linux Mint |
|---|---|---|---|---|
| D1 | Unmute your mic, resume the player and speak over the tab. Move Ticked apps in mix to zero and back. Then mute and restore Output. | All three arrive once. Media at zero leaves voice alone. Output mute silences everything going out while local playback continues. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| D2 | Start a fresh performance sample. During 60 seconds of playback change Hear and Send ten times across player and tab. Pause and resume both. Copy readings. | No stuck mute, lost voice, doubling or stale audio. Record sharing CPU and memory. Leave a quiet clip and voice for the recording. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| D3 | In Diagnostics record output once for 10 seconds. Speak over the clip and send one test tone. Play locally twice, save WAV and open it externally. | Meter moves, capture ends automatically, and both replays and the stereo WAV match OBS. Voice, clip and a single beep are clear without gaps. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| D4 | Discard the completed test. Begin another recording and discard mid-capture. Expand silent input help. | Capture stops. Only the explicitly saved file remains. Help is readable. On Mint record any ALSA-only Audacity issue separately from the OBS result. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| D5 | With headphones selected and speakers off, open Monitor output, read the warning, start and stop. | A quieter copy including your mic is audible only while monitoring. Note delay or echo. Stop monitoring before continuing. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| D6 | With quiet inputs and hardware volume low, check boost on app Send, Tab send, Output, source, mic and media where supported. Cancel first. Step one control up to 150%, lower and retry. Reset each before the next. | Each supported increase past 100% requires approval in 10-point steps. Cancel leaves volume unchanged. Lowering re-arms prompts. System or browser playback may cap at 100%. Restore the player send to 15%. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| D7 | Silence inputs. Verify limiter starts on. Open the warning and cancel, then explicitly disable and re-enable it. Clear a peak alert if one appeared. | Disabling requires approval. The limiter ends on. Do not create a loud peak just to test the warning. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |

## Recovery and saved preferences

| ID | What to do | Expected result | Windows | Linux Mint |
|---|---|---|---|---|
| E1 | Under Diagnostics → Audio recovery, check default input controls. On Mint note the current input, optionally set MicMixer, then restore immediately. On Windows open recording devices. | Mint returns to the original device in the same session. Windows opens system settings for manual selection. Leave your original input selected. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| E2 | Sleep and wake the computer. Disconnect and reconnect the headset. Use Reconnect audio and check voice and playback in OBS. | Audio returns, monitoring stays off and no duplicate input appears. Note any manual reselection or unavailable device status. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| E3 | Start a fresh sample during playback. Minimize for 10 minutes. Restore and copy results. Extend this same run to an hour if desired. | First frame time stays fixed, uptime advances and controls respond. Compare CPU and memory with A2 and D2. Note growth, stutter or lost audio. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| E4 | In Settings & About check developer updates. Use Release notes and Checklist on two rows, including dev.7. | Compatible versions appear newest first with dates. Running and latest are identified. Each link opens the right version and dev.7 opens this master sheet. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| E5 | Expand How to return after a downgrade and copy the path. Choose dev.2 and cancel. Also cancel Disable and restore stable and Force test crash. | The path ends in dev.7.AppImage or dev.7.exe. All three cancellations keep dev.7 active. No report is sent. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| E6 | Note current preferences. Toggle notifications. Enable auto-install briefly, then select Stay on this build. Leave it pinned. With the regular installation, open the copied dev.7 file while the mixer runs. | Pinning disables auto-install. The separate manager refuses to change a running session. Close the extra window. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| E7 | Stop sends, close normally and disconnect the network. Reopen with the same launcher. Refresh offline, reconnect and refresh. Reopen and share the player. | Dev.7 starts without rollback or crash warning. Pin and notifications persist. Failed refresh preserves selection. Online list returns. Player Send remembers 15%. Restore your preferences and audio settings. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |

## Optional compatibility and version changes

Optional only. X1 changes extensions. X2–X3 switch builds and may reset developer preferences. X4–X5 return isolated test copies to stable. Close every other copy first. Extract a fresh dev.7 ZIP for each recovery test. Run bash start.sh on Mint or start.ps1 with PowerShell on Windows. Never force a crash in your everyday profile.

[Dev.7 ZIPs and launch instructions](README.md)

| ID | What to do | Expected result | Windows | Linux Mint |
|---|---|---|---|---|
| X1 | If available, connect extension 0.8.0 in a separate profile, then return to 0.8.2. | Legacy controls work with focus disabled. Focus returns on 0.8.2. New connections reset tab levels. Only the extension changes. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| X2 | Only if you want to test actual switching, confirm dev.2. In dev.2 check updates and install dev.7 if it is still newest. | Orange badge changes to dev.2 and returns to dev.7. Older builds have their original controls and may reset newer DEV settings. Skip all audio retests. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| X3 | With the regular installation closed, open the saved dev.7 path, select dev.3, close the manager and launch normally. Use the same manager to return to dev.7. | The manager verifies each selection. The normal shortcut starts the chosen version. No mixer runs inside the manager. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| X4 | In a separate fresh dev.7 test ZIP, confirm Disable and restore stable. Close the test copy. | The bundled 0.9.5 opens without a DEV badge. That extraction stays on stable. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |
| X5 | In another fresh test ZIP only, disconnect the network and confirm Force test crash three times within five minutes. Wait for each restart. | DEV returns twice, then 0.9.5 opens with an editable recovery report naming dev.7. Close without submitting. Relaunch stays stable. Reconnect and verify your everyday profile is intact. | ☐ Pass<br>☐ Fail<br>☐ Partial | ☐ Pass<br>☐ Fail<br>☐ Partial |

## Results and comments

Record the OS, headset, browser and extension, OBS input and original settings. Include test IDs, what happened, frequency and skipped steps. Note idle, playing and minimized CPU and memory. Log any extra Chrome, Brave or Edge results separately. Review private details before sharing.

### Windows comments · 0.9.6-dev.7

Overall A–E · ☐ Pass · ☐ Fail · ☐ Partial

Date and setup __________________________________________

| Test ID | Result | Comments and reproduction steps |
|---|---|---|
| | | |
| | | |
| | | |

Skipped or blocked _________________________________________

General comments _________________________________________

### Linux Mint comments · 0.9.6-dev.7

Overall A–E · ☐ Pass · ☐ Fail · ☐ Partial

Date and setup __________________________________________

| Test ID | Result | Comments and reproduction steps |
|---|---|---|
| | | |
| | | |
| | | |

Skipped or blocked _________________________________________

General comments _________________________________________
