# Animori Poe

Animori Poe is an unofficial native Windows/Rust companion for Path of Exile 2. This **source-only preview** carries the compact Alt+E redesign and the core implementation from the local `1.9.0-native.22` preview.

- **Price Check:** compact item card, selectable bounds and composite stats, explicit matching presets, a scrollable offer ledger and a detail view that leaves scroll in place. The request builder and ledger are tested with synthetic results. Third-party marketplace data is not bundled or accessed directly by this source build; the optional **Official trade** link in Advanced goes to the public website.
- **Manual scans:** Alt+F recognition, local price-cache logic and placement, with no background screen scanning. Image-template recognition is not enabled without locally supplied recognition data (see below). Windows OCR and price estimates are separate from actual trade offers.
- **Loot Ledger / Farm Journal:** estimate-versus-sale tracking and a local report.
- **Animori Sound Pack:** select your authorized local filter and adjust supported alert groups without writing the source; application to an output remains explicit. No live filter, account, sound pack, or update feed is included.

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

See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The compact checklist and query behavior were independently adapted from [Exiled Exchange 2](https://github.com/Kvan7/Exiled-Exchange-2) v1.0.101; no EE2 code, catalog, or artwork copied. This is not a claim of full parity with EE2. This product is not affiliated with or endorsed by Grinding Gear Games. Grinding Gear Games retains rights to Path of Exile and its art and data.

Public Windows installation and update instructions: [RELEASE.md](RELEASE.md)
