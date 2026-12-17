
# Animori Poe public Windows preview

**Windows 10/11, x64.** Download `AnimoriPoe-Setup-win-x64.exe` from [this repository's Releases](https://github.com/BrunjiGer/animori-poe-rust/releases). The separate `AnimoriPoe-App-win-x64.exe` is the payload used by the updater; it is **not** the setup.

- Setup asks before installing for the current user; no administrator access or Windows startup entry is needed. It adds the **Animori Poe** Start menu shortcut, leaves the separate installed private preview alone, and asks before opening the new app. The app opens to the notification area.
- In **Settings → Advanced settings**, select **Check for updates**. In preview .50 the window stays open during the check. If a new preview is available, save your edits and select **Update & restart**. For a local rollback, select **Restore prior version**, then **Restore & restart**. The launcher asks for confirmation after the window closes successfully. Cancelling returns to the current preview. On a successful change the launcher opens the selected preview in the notification area. You may see two app processes while the window is running.
- When upgrading **from .34**, follow that launcher's prompt to exit and reopen manually. The two-step controls above take effect once .50 is running. The launcher checks newer immutable `v1.9.0-preview.N` releases in this repository, the exact filename and GitHub's SHA-256. Updates require a user request. After a rollback, the updater skips releases up to and including the highest version already accepted.
- The setup and app are **not Authenticode-signed**. Windows can show an unknown publisher or SmartScreen warning. GitHub HTTPS, immutable release metadata and SHA-256 verification are not a Windows publisher certificate; do not bypass a warning if you cannot verify the source. Direct downloads can be checked against the release's SHA-256 list.
- Browser searches use the official PoE 2 Trade site. The preview has a compact public identifier index, manual Wealth Tracker snapshots and optional poe.ninja estimates. It has no automatic account stash import, in-app live sellers, bundled game art, private recognition files, filters or audio.

Maintainers: build from a clean checkout using the MSVC x64 target and `pwsh -NoProfile -File tools/Build-PublicRelease.ps1 -Tag v1.9.0-preview.50 -Output <new-dir>`. Upload both exact executable names and `SHA256SUMS.txt` to a **draft prerelease** with immutable releases already enabled for the repository, then publish. Confirm the published release has `immutable: true` and its app asset has the expected digest in the [GitHub Releases API](https://docs.github.com/en/rest/releases/releases). Never build or upload a `distribution-fixture` setup feature outside the local proof harness.


After publication maintainers may invoke the asset directly with `--release-channel-health v1.9.0-preview.50` to expect no newer release, or `--release-channel-health v1.9.0-preview.34` to verify the new release's immutable metadata and reported digest. This mode performs a read-only GitHub metadata check; it writes no settings, installs no code, starts no app windows, and never downloads the payload.

## Official Animori Sound Pack

The separate sound-pack channel uses immutable GitHub releases tagged
`animori-sound-pack-v1`, `animori-sound-pack-v2`, and so on, each with exactly one
`Animori-Sound-Pack.json.gz` asset. It is independent of the app release sequence.

Test a prospective pack with the ignored `approved_pack_upgrade` test. Set `ANIMORI_TEST_PACK_FIRST` and `ANIMORI_TEST_PACK_NEXT` to local, approved archives. Keep both archives out of the app repository and release. Verify export provenance, audio rights, notices and rule changes independently.

In Animori, open **Animori Sound Pack / Download filter + sounds**. The app
checks GitHub release metadata and the asset SHA-256, then installs
**Animori Sound Pack - Official** in the PoE 2 Documents folder. Select it in
**Options / Game / Item Filter** and reload it after a download. The same button
checks for newer pack versions. Downloads leave unrelated filters and personalized
outputs untouched. The existing v1 contains 13 sounds and shows 27 named groups in this client. Nothing runs in the background and no account is needed. The public app has no author sign-in or publishing controls.
