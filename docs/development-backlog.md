# Development backlog

Stable 0.9.5 is reserved for developer-channel infrastructure described in developer-mode.md. Do not promote or publish experimental features without owner approval.

## Audio improvements
- Independent per-application and per-tab send gain, separate from local playback.
- Preserve transmission when local playback is muted.
- Master virtual microphone output gain and independent physical microphone gain.
- Proposed UI: reveal send slider when sharing is enabled; confirm before implementation.
- Proposed enhancement: outgoing audio meters.

## Validation
- Windows and Linux audio routing, local mute versus transmitted audio, gain and clipping.
- Verify recent releases on Linux, including taskbar icon, updates and crash reporting.
- Verify relay duplicate detection and consent preview.
- Verify developer diagnostics, offline rollback and separate settings before stable promotion.

All items are pending implementation or validation unless explicitly marked complete.
