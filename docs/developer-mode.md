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

## Release procedure

Every developer build, stable release and hotfix requires an updated [roadmap](../ROADMAP.md#how-to-maintain-this-document) before tagging. Include the living and version-specific links in the release notes.

Pushes to develop build test artifacts using packaging/test/VERSION without publishing. Advance that file for the next development build. Use the Release workflow on develop
with channel developer and a version such as 0.9.6-dev.1, with a base higher than stable.
Only the disposable build checkout is versioned. The prerelease supplies a Windows executable
and Linux AppImage for the stable supervisor. An experimental installer would overwrite
the stable launcher and is intentionally omitted. GitHub provides the SHA-256 digests
used by the updater. SHA256SUMS is also attached for manual verification.

For an approved stable release, merge the tested commit to main and dispatch Release on main
with channel stable and the exact Cargo version. Check the published tag, asset digests and
latest release before announcing it. Do not publish if recovery checks fail.

## Recovery diagnostics

Look in the developer subdirectory of the settings folder for supervisor.log, log.txt,
log-previous.txt and failed (quarantined version and digest). The active file selects a
verified local build. The enabled flag alone never authorizes a download. The session lock
belongs to the installed launcher. DEV reports readiness after the first mixer frame with
the audio thread running. A disconnected audio server alone does not mean startup failed.
