
# Animori Poe public Windows preview

**Windows 10/11, x64.** Download `AnimoriPoe-Setup-win-x64.exe` from [this repository's Releases](https://github.com/BrunjiGer/animori-poe-rust/releases). The separate `AnimoriPoe-App-win-x64.exe` is the payload used by the updater; it is **not** the setup.

- Setup asks before installing for the current user; no administrator access or Windows startup entry is needed. It adds the **Animori Poe** Start menu shortcut, leaves the separate installed private preview alone, and asks before opening the new app. The app opens to the notification area.
- To update, open **Settings → Advanced settings → Check for updates**. The preview channel checks newer `v1.9.0-preview.N` releases under the pinned repository. It will not download a mutable release, an asset without GitHub's SHA-256, or a different filename. It asks again before downloading/installing; it never schedules updates automatically. Quit from the tray and reopen when ready. The last locally verified release can be restored once through **Restore prior version**; releases up through the highest already accepted version are not reapplied after rollback.
- The setup and app are **not Authenticode-signed**. Windows can show an unknown publisher or SmartScreen warning. GitHub HTTPS, immutable release metadata and SHA-256 verification are not a Windows publisher certificate; do not bypass a warning if you cannot verify the source. Direct downloads can be checked against the release's SHA-256 list.
- The public app does not bundle game UI images, game catalogs, item filters or sounds, and does not fetch in-app trade listings. Use Open on PoE Trade to visit the official marketplace. It keeps manual interaction, the item criteria interface and the official-trade link, Farm Journal, tray, and the local Sound Pack editor. Alt+F requires authorized local templates for image recognition, as documented in the README. Do not install it expecting the features of the private build.

Maintainers: build from a clean checkout using the MSVC x64 target and `pwsh -NoProfile -File tools/Build-PublicRelease.ps1 -Tag v1.9.0-preview.34 -Output <new-dir>`. Upload both exact executable names and `SHA256SUMS.txt` to a **draft prerelease** with immutable releases already enabled for the repository, then publish. Confirm the published release has `immutable: true` and its app asset has the expected digest in the [GitHub Releases API](https://docs.github.com/en/rest/releases/releases). Never build or upload a `distribution-fixture` setup feature outside the local proof harness.


After publication maintainers may invoke the asset directly with `--release-channel-health v1.9.0-preview.34` to expect no newer release, or `--release-channel-health v1.9.0-preview.22` to verify the new release's immutable metadata and reported digest. This mode performs a read-only GitHub metadata check; it writes no settings, installs no code, starts no app windows, and never downloads the payload.

## Official Animori Sound Pack

The separate sound-pack channel uses immutable GitHub releases tagged
`animori-sound-pack-v1`, `animori-sound-pack-v2`, and so on, each with exactly one
`Animori-Sound-Pack.json.gz` asset. It is independent of the app release sequence.

From this source checkout, run:
```
cargo run --locked -p animori-desktop -- --build-official-filter-pack Ckaiba.filter ApprovedAudio NOTICE.txt Animori-Sound-Pack.json.gz
```
Use the desired exported PoE 2 filter, a directory of MP3s approved for **public
redistribution**, and a notice containing the filter's required attribution and
any audio notices. Only sounds referenced by the filter are included. Check that
all required third-party notices are present before publication. Do not upload an
entire account cache, a sound library, or the user's credentials. The command
only creates the asset; a GitHub repository maintainer publishes it manually.

In Animori, open **Animori Sound Pack / Download filter + sounds**. The app
checks GitHub release metadata and the asset SHA-256, then installs
**Animori Sound Pack - Official** in the PoE 2 Documents folder. Select it in
**Options / Game / Item Filter** and reload it after a download. The same button
checks for newer pack versions. Downloads leave unrelated filters and personalized
outputs untouched. The existing v1 contains 13 sounds and shows 27 named groups in this client. Nothing runs in the background and no account is needed. The public app has no author sign-in or publishing controls.
