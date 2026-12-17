# Animori Poe

An unofficial Windows x64 companion for Path of Exile 2, written in Rust. Download **AnimoriPoe-Setup-win-x64.exe** from [Releases](https://github.com/BrunjiGer/animori-poe-rust/releases). The app starts in the notification area. See [installation, updates and rollback](RELEASE.md).

## Where the code comes from

- [saxe78/poe2pricer](https://github.com/saxe78/poe2pricer/tree/1cfc78b83e3c87ee1a0c1176853866a1cd39f8bb) is Animori Poe's original project base. Its MIT licence and credits are preserved.
- [Sidekick v2026.12.6](https://github.com/Sidekick-Poe/Sidekick/tree/v2026.12.6/src) informed the workflows for price checks, modifier selection, map warnings, saved searches and wealth snapshots. Animori implements those controls independently in Rust. This preview includes no Sidekick executable, source files, graphics or data.

## Preview features

- **Price Check** — press Alt+E over an item. Review the full copied text, select supported modifiers and edit bounds. Use the Trade button to open the official PoE 2 search in your browser. The site supplies live offers and handles access restrictions. The app does not fetch sellers or buy items. Local poe.ninja estimates carry their own source and age.
- **Settings → Item tools** — tune automatic modifier selection by category and rule, edit ranges, reset defaults or use compact mode. Save Waystone warning presets for different builds and keep reusable stash search patterns. A saved search shortcut copies text. You choose when to paste.
- **Settings → Wealth Tracker** — enter rows such as `Maps | Divine Orb | 2`, select tabs and review estimates by league before saving a local snapshot. Stale and missing quotes are flagged. There is no account stash sync. **Farm Journal** remains a separate record of runs and sales.
- **Manual scan** — Alt+F runs a single scan. Windows OCR can use visible names on supported panels. Image matching depends on separately authorized local templates. Icon-only rewards, ambiguous items and unknown prices can remain unvalued. This build does not promise full Ritual, stash or Expedition coverage.
- **Animori Sound Pack** — choose **Download filter + sounds** to fetch the separate immutable pack, then select **Animori Sound Pack - Official** in the game's Item Filter menu and reload. A managed copy keeps edits separate. You can also choose a local filter or readable account cache. Files on disk may differ from the game's full list. There are no publishing controls or author credentials.

## Build and verify

Use the Windows SDK, Rust MSVC and PowerShell 7. Once dependencies are cached, verification runs offline in a temporary profile.

```powershell
cargo build --workspace --locked
pwsh -NoProfile -File tools/Verify-Source.ps1
```

To run a development build explicitly, use `target/debug/animori-desktop.exe --developer-run`. It has separate settings. The public preview uses `%LOCALAPPDATA%\AnimoriPoe` and its own launcher.

The offline matching index contains public Trade identifiers, hashed EN/RU modifier captions, type names and unique name/base pairs. A separate table maps unique names to price categories. They support clipboard matching and can lag a new patch. The checkout excludes raw Trade snapshots, private profiles and recognition models. Set `ANIMORI_LOCAL_RECOGNITION` only to an absolute directory of templates you are authorized to use. There is no extraction from the game.

See [LICENSE](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.md) for upstream credits and earlier references. This product is not affiliated with or endorsed by Grinding Gear Games. Grinding Gear Games retains rights to Path of Exile and its art and data.
