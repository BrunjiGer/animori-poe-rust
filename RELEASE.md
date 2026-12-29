
# Animori Poe public Windows preview

**Windows 10/11, x64.** Download `AnimoriPoe-Setup-win-x64.exe` from [this repository's Releases](https://github.com/BrunjiGer/animori-poe-rust/releases). The separate `AnimoriPoe-App-win-x64.exe` is the payload used by the updater; it is **not** the setup.

- Setup asks before installing for the current user; no administrator access or Windows startup entry is needed. It adds the **Animori Poe** Start menu shortcut, leaves the separate installed private preview alone, and asks before opening the new app. The app opens to the notification area.
- In **Settings → Advanced settings**, select **Check for updates**. In preview .50 the window stays open during the check. If a new preview is available, save your edits and select **Update & restart**. For a local rollback, select **Restore prior version**, then **Restore & restart**. The launcher asks for confirmation after the window closes successfully. Cancelling returns to the current preview. On a successful change the launcher opens the selected preview in the notification area. You may see two app processes while the window is running.
- When upgrading **from .34**, follow that launcher's prompt to exit and reopen manually. The two-step controls above take effect once .50 is running. The launcher checks newer immutable `v1.9.0-preview.N` releases in this repository, the exact filename and GitHub's SHA-256. Updates require a user request. After a rollback, the updater skips releases up to and including the highest version already accepted.
- The setup and app are **not Authenticode-signed**. Windows can show an unknown publisher or SmartScreen warning. GitHub HTTPS, immutable release metadata and SHA-256 verification are not a Windows publisher certificate; do not bypass a warning if you cannot verify the source. Direct downloads can be checked against SHA256SUMS.txt.

## Animori Poe .54 — filter update

Open **Animori Sound Pack → Update filter** to download the latest published Animori Base and sounds without sign-in. On first use in PoE 2 select **Animori Sound Pack - Official** and reload. Later updates use the same filename; reload it in the game. The separate local/managed copies and other settings are preserved. The application verifies immutable GitHub release metadata and SHA-256 before installation. No author login or publishing control is included.

## Animori Poe .51 • Windows x64 Friend preview

**Updating from .50** — Open the tray icon, then **Settings → Advanced settings → Check for updates → Update & restart**. Confirm the launcher download. New users should run **AnimoriPoe-Setup-win-x64.exe**. The App EXE is the updater payload.

- **Alt+F** takes one manual scan. Ritual Favours now checks the complete footprint of tall rewards such as staves and swords, including items beside smaller rewards. Shared appearances can show only a family or a tooltip request. MAX WIN requires a recognized prize.
- Scan supported stash layouts and Expedition panels, including visible Runeshape recipes. Estimates use available league prices from poe.ninja. Only recognized quantities with usable prices contribute to the estimated subtotal. Missing quotes stay unknown.
- **Alt+R** opens Rumours. **Alt+V** opens the unique journal. Seeing a reward does not establish that you obtained it.
- Standalone Alt+E item pricing is disabled. There is no in-app filter publishing or FilterBlade synchronization. Loot filters are separate manual downloads.

**Limits**— Recognition varies with layout, scale, occlusion and similar icons. Some low-resolution multi-cell items may still split or remain unread. Unique estimates may describe a base without identifying its roll. No claim of complete live Ritual coverage. Quotes are estimates and do not represent live offers.

**Verification** — The Friend build matched 78 saved and transformed Ritual checks. Four saved Expedition screens yielded 8, 6, 6 and 9 rows. Clean Windows setup, a simulated update from the .50 client, rollback and preservation of test settings and Farm Journal passed before publication.

**Security** — The installer and payload have no Windows Authenticode signature. The updater checks this repository's immutable release metadata and SHA-256 over HTTPS. Compare manual downloads with SHA256SUMS.txt. Do not bypass an unfamiliar security warning.

Animori Poe is based on [poe2pricer](https://github.com/saxe78/poe2pricer) (MIT). [Sidekick v2026.12.6](https://github.com/Sidekick-Poe/Sidekick/tree/v2026.12.6/src) was a technical and workflow reference for the independent Rust implementation. Unofficial and unaffiliated with Grinding Gear Games.


### Base and Uber (Friend preview .55)

The **Animori Sound Pack** page now has separate **Base** and **Uber** download buttons.
Base keeps the existing immutable `animori-sound-pack-vN` channel and installs
`Animori Sound Pack - Official.filter`. Uber uses immutable `animori-uber-filter-vN`
releases with `Animori-Uber-Sound-Pack.json.gz`, installs
`Animori Uber - Official.filter` and keeps its versioned audio under
`AnimoriUberOfficialSounds/`. Selecting or updating either pack does not overwrite
the other pack, local filters, or the active in-game filter selection. In PoE 2,
choose the desired official filter after download.

Uber uses the same anonymous GitHub checksum verification as Base. Maintainers can
verify it through the public app's `--sound-pack-uber-public-health` command.
