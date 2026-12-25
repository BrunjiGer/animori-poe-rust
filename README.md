# Animori Poe

An unofficial Windows x64 companion for Path of Exile 2, written in Rust. Download **AnimoriPoe-Setup-win-x64.exe** from [Releases](https://github.com/BrunjiGer/animori-poe-rust/releases). The app starts in the notification area. See [installation, updates and rollback](RELEASE.md).

## Credits

- [saxe78/poe2pricer](https://github.com/saxe78/poe2pricer/tree/1cfc78b83e3c87ee1a0c1176853866a1cd39f8bb) is Animori Poe's original project base. Its MIT licence and credits are preserved.
- [Sidekick v2026.12.6](https://github.com/Sidekick-Poe/Sidekick/tree/v2026.12.6/src) informed the workflows for price checks, modifier selection, map warnings, saved searches and wealth snapshots. The native workflows were developed independently in Rust. This preview includes no Sidekick executable, source files, graphics or data.

## Animori Poe .54 — filter update

Open **Animori Sound Pack → Update filter** to download the latest published Animori Base and sounds without sign-in. On first use in PoE 2 select **Animori Sound Pack - Official** and reload. Later updates use the same filename; reload it in the game. The separate local/managed copies and other settings are preserved. The application verifies immutable GitHub release metadata and SHA-256 before installation. No author login or publishing control is included.

## Animori Poe .51 • Windows x64 Friend preview

**Updating from .50** — Open the tray icon, then **Settings → Advanced settings → Check for updates → Update & restart**. Confirm the launcher download. New users should run **AnimoriPoe-Setup-win-x64.exe**. The App EXE is the updater payload.

- **Alt+F** takes one manual scan. Ritual Favours now checks the complete footprint of tall rewards such as staves and swords, including items beside smaller rewards. Shared appearances can show only a family or a tooltip request. MAX WIN requires a recognized prize.
- Scan supported stash layouts and Expedition panels, including visible Runeshape recipes. Estimates use available league prices from poe.ninja. Only recognized quantities with usable prices contribute to the estimated subtotal. Missing quotes stay unknown.
- **Alt+R** opens Rumours. **Alt+V** opens the unique journal. Seeing a reward does not establish that you obtained it.
- Standalone Alt+E item pricing is disabled. There is no in-app filter publishing or FilterBlade synchronization. Loot filters are separate manual downloads.

**Limits** — Recognition varies with layout, scale, occlusion and similar icons. Some low-resolution multi-cell items may still split or remain unread. Unique estimates may describe a base without identifying its roll. No claim of complete live Ritual coverage. Quotes are estimates and do not represent live offers.

**Verification** — The Friend build matched 78 saved and transformed Ritual checks. Four saved Expedition screens yielded 8, 6, 6 and 9 rows. Clean Windows setup, a simulated update from the .50 client, rollback and preservation of test settings and Farm Journal passed before publication.

**Security** — The installer and payload have no Windows Authenticode signature. The updater checks this repository's immutable release metadata and SHA-256 over HTTPS. Compare manual downloads with SHA256SUMS.txt. Do not bypass an unfamiliar security warning.

Animori Poe is based on [poe2pricer](https://github.com/saxe78/poe2pricer) (MIT). [Sidekick v2026.12.6](https://github.com/Sidekick-Poe/Sidekick/tree/v2026.12.6/src) was a technical and workflow reference for the independent Rust implementation. Unofficial and unaffiliated with Grinding Gear Games.


## Build

Use Rust MSVC on Windows x64 with the Windows SDK and PowerShell 7. Run from this checkout with a fresh output directory.

```powershell
cargo test -p animori-desktop --locked --features review-search --bin animori-desktop -- --test-threads=1
pwsh -NoProfile -File tools/Build-PublicRelease.ps1 -Tag v1.9.0-preview.51 -ScanCandidate -Output ../preview51
```

The historical feature name `review-search` includes the numerical item matcher. The public build uses the installed launcher and the existing per-user AnimoriPoe profile. No raw screenshots, game sprites, filter exports or MP3s ship with this application. See [LICENSE](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.md).
