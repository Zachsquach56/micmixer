# Developer Mode — approved requirements

- Settings page, orange DEV indicator and version.
- Developer updates notify and require explicit installation approval.
- Developer releases are manually requested, never automatically published from pushes.
- Stable promotion requires owner approval.
- Separate stable and developer settings.
- Confirm manual return to stable.
- Automatic recovery on failed startup or repeated crashes; proposed threshold three unexpected crashes in five minutes.
- Preserve diagnostics and show editable consent preview before sending a public crash report.
- Windows and Linux support.
- More detailed local developer logs; force test crash, test relay, restore stable controls.

## Implementation contract

Use GitHub prereleases with distinct tags and assets, and exclude them from stable update discovery. Keep the stable executable and configuration independent of developer artifacts. A stable supervisor must launch the developer process, detect failed startup via a readiness handshake, track unexpected exits, and restore stable operation offline. Normal exits must not count as crashes. Recovery must disable developer selection and prevent reinstall loops. Verify downloaded artifacts against release digests before launching. Never embed relay credentials. Keep diagnostics local until consent.

## Acceptance tests before stable promotion

- Windows and Linux packaged builds compile and launch.
- Stable update discovery ignores developer prereleases.
- Developer install requires confirmation and preserves stable executable and settings.
- Failed startup and repeated unexpected exits restore stable offline.
- Normal exit does not trigger rollback.
- Recovery report identifies failed build and requires consent.
- Manual restore requires confirmation.
- Test crash and test relay controls behave as labeled.
- No automatic stable publication from develop.

This document specifies intended behavior, not completed implementation.
