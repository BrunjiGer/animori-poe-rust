# Animori Poe

Animori Poe is an unofficial native Windows/Rust companion for Path of Exile 2. This public Windows preview includes the compact Black Market Press Price Check, Farm Journal and Animori Sound Pack.

- **Price Check (Alt+E):** review the copied item in a compact rarity-colored card, inspect its properties and adjust supported criteria. **Open on PoE Trade** hands supported searches to the official site. This build does not fetch trade listings and does not pretend to price an item. Catalog-dependent options are limited without optional authorized local data. Listing and comparison layouts are exercised with synthetic test data only.
- **Manual scans (Alt+F):** Windows OCR, local price-cache logic and placement, without continuous scanning. Template-based Ritual, stash and Expedition recognition requires optional authorized local data; none is bundled. Manually requested poe.ninja estimates are separate from actual trade prices.
- **Farm Journal:** track estimates and actual sales locally.
- **Animori Sound Pack:** download the filter and sounds anonymously from the project's separate immutable GitHub release. The published v1 has 13 sounds and 27 named groups. Change sounds in a separate managed copy without overwriting the downloaded pack or your source. No author login or publishing access is included.

## Build and verify

Use Windows with a current Rust MSVC toolchain, Windows SDK and PowerShell 7:

```powershell
cargo build --workspace --locked
pwsh -NoProfile -File tools/Verify-Source.ps1
```

Verification uses a temporary profile, test data, and no trade or game automation. It runs offline once Rust dependencies are cached. Set `CARGO_TARGET_DIR`, `TEMP` and `TMP` before starting to place output somewhere else. The desktop binary can be explicitly started for local development using `target/debug/animori-desktop.exe --developer-run`. It uses its own settings namespace and tray instance. Source checkout does not include a production installer, distributable EXE, private profile, app updater inventory, or any proprietary raster assets. Installation and startup-registration operations are disabled in this source configuration.

## Optional local data

Do not commit local data. Only supply files that you are authorized to use; the project does not discover or extract them from a game installation.

- `ANIMORI_LOCAL_CATALOG_GZ` can point at an explicitly chosen absolute path outside the checkout to a gzip-compressed UTF-8 array of `[id, label]` pairs. The input is bounded. Without it, exact base/affix lookups are limited; no installed catalog is searched. The fake test IDs available in verification do not represent a live market.
- `ANIMORI_LOCAL_RECOGNITION` can point at an explicitly chosen absolute directory outside the checkout containing authorized templates/models and layout metadata. Without it, image-template-based Ritual and special-stash identification and template-based Expedition fallback are unavailable. No extraction or download helper is supplied.
- The normal desktop's manually requested economy estimates use poe.ninja, distinct from official trade. The verification suite uses invented price and listing samples and does not need an account.

See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The query behavior was independently adapted from [Exiled Exchange 2](https://github.com/Kvan7/Exiled-Exchange-2) v1.0.101; no EE2 code, catalog, or artwork copied. This is not a claim of full parity with EE2. This product is not affiliated with or endorsed by Grinding Gear Games. Grinding Gear Games retains rights to Path of Exile and its art and data.

Public Windows installation and update instructions: [RELEASE.md](RELEASE.md)
