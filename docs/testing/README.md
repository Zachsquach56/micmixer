# MicMixer 0.9.6 · Hardware test builds

Start with the first build you have yet to test. Each build includes the earlier changes. Testing in order makes it easier to find the first version with a problem.

| Build and checklist | Test focus | Windows x64 | Linux Mint x64 | Build log |
|---|---|---|---|---|
| [0.9.6-dev.1](0.9.6-dev.1.md) | Diagnostics and baseline | [Windows ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49772226057/artifacts/16985383281) | [Mint ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49772226057/artifacts/16986271939) | [Run](https://github.com/Zachsquach56/micmixer/actions/runs/49772226057) |
| [0.9.6-dev.2](0.9.6-dev.2.md) | 10-second WAV test, tone and tab focus | [Windows ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49860787224/artifacts/17030198363) | [Mint ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49860787224/artifacts/17028359399) | [Run](https://github.com/Zachsquach56/micmixer/actions/runs/49860787224) |
| [0.9.6-dev.3](0.9.6-dev.3.md) | Separate app playback and send levels | [Windows ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49861533062/artifacts/17029984064) | [Mint ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49861533062/artifacts/17029013489) | [Run](https://github.com/Zachsquach56/micmixer/actions/runs/49861533062) |
| [0.9.6-dev.4](0.9.6-dev.4.md) | Tab sends and extension compatibility | [Windows ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49861705816/artifacts/17029084070) | [Mint ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49861705816/artifacts/17030432902) | [Run](https://github.com/Zachsquach56/micmixer/actions/runs/49861705816) |
| [0.9.6-dev.5](0.9.6-dev.5.md) | Master output, boost, limiter and headphones | [Windows ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49862272817/artifacts/17030641581) | [Mint ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49862272817/artifacts/17031180515) | [Run](https://github.com/Zachsquach56/micmixer/actions/runs/49862272817) |
| [0.9.6-dev.6](0.9.6-dev.6.md) | Recovery, capture sessions and performance | [Windows ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49862788760/artifacts/17031305550) | [Mint ZIP](https://github.com/Zachsquach56/micmixer/actions/runs/49862788760/artifacts/17031195537) | [Run](https://github.com/Zachsquach56/micmixer/actions/runs/49862788760) |

## Run one build at a time

1. Sign into GitHub and download the ZIP for your machine. Actions artifacts expire. Save a local copy if you plan to test later.
2. Close other MicMixer copies and leave calls. Extract the entire ZIP into a new writable folder. Keep each build separate.
3. On Windows, right-click **start.ps1** and select **Run with PowerShell**. On Mint, run `bash start.sh` in the extracted folder. The 0.9.5 launcher starts the candidate with its own test settings. Check the orange DEV version.
4. Open **CHECKLIST.md** in the folder. For dev.1 use the checklist link above. Mark Pass, Fail or Partial separately for Windows and Mint. Leave untested rows blank. Use each platform’s comments to record the test ID, what happened and how often.
5. Close DEV before starting another build. A completed rollback leaves that folder on stable. Extract a fresh copy for another test.

## Audio setup

Use headphones at low volume. Select CABLE Output on Windows or MicMixer Virtual Mic on Mint in OBS. Leave OBS monitoring off. A meter confirms a signal. Play back a short test to check audio quality.

- **Mint** uses PulseAudio or PipeWire’s PulseAudio service. The built-in recording and replay test needs `parec` and `paplay` from `pulseaudio-utils`. An ALSA-only application may need the PulseAudio bridge and manual source selection. Use OBS as the reference.
- **Windows** uses VB-CABLE for the virtual microphone. Whole-browser capture stays disabled. Select individual tabs with the extension.
- **Browsers** can use the unpacked extension bundled with dev.2 onward in a separate test browser profile. Close other profiles to avoid duplicate connections. Start with ordinary YouTube audio. Silence on one site does not establish why capture failed.
- **Dev.3 and later** use separate Send controls for shared apps. On Mint the upper system volume feeds both routes. Use Hear and Send to compare them independently.
- **Dev.5 and later** include live monitoring. Keep speakers off and check the default playback device first. The virtual mic carries test tones to any connected recorder or call.
- **Dev.6** can change the Mint default input on request. Restore the previous device before closing the test session. Windows opens system recording settings for manual selection.

Review copied diagnostics and any saved recordings before sharing them. A public issue is optional.
