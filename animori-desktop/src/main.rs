#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod desk_ink;
mod diagnostics;
mod compact_price;
mod filter_workspace;
mod hideout;
mod install;
mod market;
mod overlay;
mod parsed_card;
mod price_flow;
mod price_ui;
mod prices;
mod public_release;
mod official_filter;
mod ritual;
mod ritual_model;
mod ritual_proof;
mod scan;
mod scan_events;
mod stash;
mod store;
mod tray;
#[cfg(windows)]
mod tray_icon;
mod tooltip_ui;
#[cfg(windows)]
mod evaluate;
mod visible_probe;
mod window_surface;
mod win;
use serde_json::json;
use std::{io::Read, path::PathBuf};

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.is_empty()
        && let Ok(root) = install::root_of_launcher()
    {
        if let Err(e) = install::launch(&root, false, true) {
            win::report_error(&e.to_string());
            std::process::exit(1);
        }
        return;
    }
    let result = match args.first().map(String::as_str) {
        Some("--selftest") => selftest(),
        Some("--release-channel-health") if args.len()==2 => (|| -> Result<(),String>{
            let baseline=public_release::revision(&args[1]).ok_or("Invalid preview tag.")?;
            if let Some(x)=public_release::check_after(baseline).map_err(|e|e.to_string())? {
                println!("Newer immutable preview: {}; bytes {}; sha256:{}",
                    x.payload.tag,x.payload.size,x.payload.sha256);
            } else {
                println!("No newer compatible public preview after {}.",args[1]);
            }
            Ok(())
        })(),
        Some("--distribution-health") if args.len()==2 => {
            if option_env!("ANIMORI_RELEASE_TAG")==Some(args[1].as_str()) && public_release::revision(&args[1]).is_some() {
                Ok(())
            } else {
                Err("This executable does not match that public release version.".into())
            }
        },
        Some("--public-run") if args.len()==1 => {
            let enrolled=public_release::home().ok().zip(std::env::current_exe().ok())
                .zip(option_env!("ANIMORI_RELEASE_TAG"))
                .is_some_and(|((root,exe),tag)| public_release::verify_running(&root,&exe,tag));
            if enrolled {win::run(None,false,true,None)}
            else {Err("Start the public preview from its verified installed launcher.".into())}
        },
        Some("--package-health") => install::package_health().map_err(|e| e.to_string()),
        Some("--apply-package") if args.len() == 4 => install::apply(
            std::path::Path::new(&args[1]),
            std::path::Path::new(&args[2]),
            &args[3],
        )
        .map(|s| println!("{s}"))
        .map_err(|e| e.to_string()),
        Some("--rollback-package") if args.len() == 2 => {
            install::rollback(std::path::Path::new(&args[1]))
                .map(|s| println!("{s}"))
                .map_err(|e| e.to_string())
        }
        Some("--launch-minimized" | "--launch-health") if args.len() == 1 => {
            install::root_of_launcher()
                .and_then(|r| install::launch(&r, args[0] == "--launch-health", true))
                .map(|s| println!("{s}"))
                .map_err(|e| e.to_string())
        }
        Some("--startup-on" | "--startup-off") if args.len() == 1 => {
            install::set_startup(args[0] == "--startup-on").map_err(|e| e.to_string())
        }
        Some("--filter-folder-health") if args.len() == 2 => (|| -> Result<(), String> {
            use std::sync::atomic::AtomicBool;
            let scan = filter_workspace::list_source_filters(std::path::Path::new(&args[1]), &AtomicBool::new(false))
                .map_err(|_| "The selected filter directory could not be read safely".to_owned())?;
            let account = scan.files.iter().filter(|entry| entry.account_name.is_some()).count();
            let loadable = scan.files.iter().filter(|entry| filter_workspace::Input::local(&entry.path).is_ok()).count();
            println!("Filter discovery: {} candidates, {account} recognized account caches, {loadable} parseable sources, {} inaccessible entries, {} linked entries skipped, {} rejected cache files, bounded={}",
                scan.files.len(), scan.inaccessible, scan.links, scan.rejected_cache, scan.limited);
            Ok(())
        })(),
        Some("--sound-pack-public-health") if args.len()==1 => official_filter::public_health(),
        Some("--build-official-filter-pack") if args.len()==5 => {
            let p=args[1..].iter().map(PathBuf::from).collect::<Vec<_>>();
            official_filter::build_pack(&p[0], &p[1], &p[2], &p[3])
                .map(|sounds| println!("Validated pack with {sounds} sounds. Nothing was uploaded."))
                .map_err(|e| format!("{e:#}"))
        }
        Some("--labels-selftest") => overlay::smoke(),
        Some("--ritual-proof") if args.len() == 4 => {
            let paths: Vec<_> = args[1..].iter().map(PathBuf::from).collect();
            visible_probe::isolated(move || ritual_proof::run(&paths[0], &paths[1], &paths[2]))
        }
        Some("--window-selftest") => visible_probe::isolated(win::verify_window_surface),
        Some("--bench-fixtures") => args
            .get(1)
            .ok_or("Expected fixture directory".into())
            .and_then(|p| bench_fixtures(std::path::Path::new(p))),
        Some("--check-fixtures") => args
            .get(1)
            .ok_or("Expected path to fixtures".into())
            .and_then(|p| check_fixtures(std::path::Path::new(p))),
        Some("--scan-fixture") => args
            .get(1)
            .ok_or("PNG fixture needed".into())
            .and_then(|p| scan::png(std::path::Path::new(p)))
            .and_then(scan::read)
            .map(|s| match s {
                scan::Read::Ritual(s) => println!("Ritual\n{}", s.found.join("\n")),
                scan::Read::Text(l) => println!(
                    "{}",
                    l.into_iter().map(|r| r.text).collect::<Vec<_>>().join("\n")
                ),
                scan::Read::Stash(s) => println!("{}\n{}", s.tab, s.names.join("\n")),
            }),
        Some("--trade-smoke") => Err("Direct trade is not available in this source build".into()),
        Some("--query-stdin") => {
            let mut text = String::new();
            std::io::stdin()
                .take(64 * 1024)
                .read_to_string(&mut text)
                .map_err(|e| e.to_string())
                .and_then(|_| market::item(&text))
                .and_then(|item| {
                    let filters: Vec<_> = item["Mods"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|m| m["Auto"] == true)
                        .map(|m| json!({"Id":m["Id"],"Min":m["Roll"],"Max":null}))
                        .collect();
                    let query = market::query(&item, &filters, false, false)?;
                    let league = args
                        .get(1)
                        .map(String::as_str)
                        .unwrap_or("Conquerors of Wraeclast");
                    println!(
                        "{}",
                        serde_json::to_string_pretty(
                            &json!({"item":item,"query":query,"link":market::link(league,&query)?})
                        )
                        .unwrap()
                    );
                    Ok(())
                })
        }
        Some("--import-legacy") => args
            .get(1)
            .ok_or("--import-legacy requires a path".into())
            .and_then(|path| {
                store::Store::preview()
                    .and_then(|s| s.import(&PathBuf::from(path)))
                    .map_err(|e| e.to_string())
            }),
        Some("--prove-visible") if args.len() == 4 => match args[2].parse::<u32>() {
            Ok(scale @ (100 | 125 | 150)) => {
                let scene = args[1].clone();
                let out = std::path::PathBuf::from(&args[3]);
                visible_probe::isolated(move || win::render_visible(&scene, scale, &out))
            }
            _ => Err("Visible proof scale must be 100, 125 or 150".into()),
        },
        Some("--render-ink") if args.len() == 4 => match args[2].parse::<u32>() {
            Ok(scale @ (100 | 125 | 150)) => {
                if args[1] == "labels" {
                    overlay::render_fixture(std::path::Path::new(&args[3]), scale)
                } else {
                    win::render_ink(&args[1], scale, std::path::Path::new(&args[3]))
                }
            }
            _ => Err("Fixture scale must be 100 or 125".into()),
        },
        Some("--ui-selftest") => visible_probe::isolated(|| win::run(
            Some("Item Class: Rings\nRarity: Rare\nStorm Loop\nGold Ring\n--------\n+45% to Fire Resistance\n+45% to Cold Resistance\n+32% to Chaos Resistance\n+126 to maximum Life"),
            true, false, None,
        )),
        Some("--ui-fixture" | "--render-price") => {
            let render = args
                .get(1)
                .filter(|_| args[0] == "--render-price")
                .map(std::path::Path::new);
            if args[0] == "--render-price" && render.is_none() {
                Err("Expected image output path".into())
            } else {
                win::run(
                    Some(
                        "Item Class: Rings\nRarity: Rare\nStorm Loop\nGold Ring\n--------\n+45% to Fire Resistance\n+45% to Cold Resistance\n+32% to Chaos Resistance\n+126 to maximum Life",
                    ),
                    args[0] != "--ui-fixture",
                    false,
                    render,
                )
            }
        }
        Some("--minimized" | "--developer-run") => win::run(None, false, true, None),
        Some(other) => Err(format!("Unknown option: {other}")),
        None => Err("Source-only build. Run --developer-run explicitly, or use tools/Verify-Source.ps1.".into()),
    };
    if let Err(err) = result {
        eprintln!("{err}");
        std::process::exit(1);
    }
}

fn bench_fixtures(dir: &std::path::Path) -> Result<(), String> {
    use std::time::Instant;
    for name in [
        "ritual-synthetic-full.png",
        "stash-breach-synthetic.png",
        "expedition-synthetic-full.png",
    ] {
        let frame = scan::png(&dir.join(name))?;
        let mut v = Vec::new();
        for _ in 0..21 {
            let start = Instant::now();
            std::hint::black_box(scan::read(frame.clone())?);
            v.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        let first = v.remove(0);
        v.sort_by(f64::total_cmp);
        println!(
            "{}: first {:.1} ms, warm median {:.1} ms, approximate p95 {:.1} ms (n={})",
            name,
            first,
            v[v.len() / 2],
            v[v.len() * 95 / 100 - 1],
            v.len()
        );
    }
    Ok(())
}
fn check_fixtures(dir: &std::path::Path) -> Result<(), String> {
    let frame = |name: &str| scan::png(&dir.join(name)).and_then(scan::read);
    let scan::Read::Ritual(r) = frame("ritual-synthetic-full.png")? else {
        return Err("Ritual anchor/read".into());
    };
    let want = [
        "Omen of Chaotic Rarity",
        "Omen of Chaotic Rarity",
        "Omen of Chaotic Monsters",
    ];
    if r.found != want {
        println!("Ritual detected: {:?}", r.found);
        return Err("Ritual identities".into());
    }
    if r.cells
        .iter()
        .any(|c| c.name.is_some() && (c.rect.w <= 0 || c.confidence < 0.45))
    {
        return Err("Ritual geometry".into());
    }
    let scan::Read::Stash(s) = frame("stash-breach-synthetic.png")? else {
        return Err("Breach anchor/read".into());
    };
    if s.tab != "Breach" || s.names != ["Flesh Catalyst", "Neural Catalyst", "Adaptive Catalyst"] {
        return Err("Breach slots".into());
    }
    let scan::Read::Stash(s) = frame("stash-expedition-synthetic.png")? else {
        return Err("Expedition stash anchor/read".into());
    };
    if s.tab != "Expedition" || s.names != ["Expedition Logbook", "Verisium"] {
        return Err("Expedition stash slots".into());
    }
    let scan::Read::Text(l) = frame("expedition-synthetic-full.png")? else {
        return Err("Expedition remnant anchor/read".into());
    };
    let mut book = prices::Book::default();
    book.exchange(&json!({"core":{"primary":"chaos","rates":{"divine":0.0125}},"items":[{"id":"c","name":"Chaos Orb"},{"id":"r","name":"Regal Orb"},{"id":"d","name":"Divine Orb"}],"lines":[{"id":"c","primaryValue":1},{"id":"r","primaryValue":0.4},{"id":"d","primaryValue":80}]}))?;
    let list = prices::reward_lines(&l.iter().map(|i| i.text.clone()).collect::<Vec<_>>(), &book);
    if list.len() != 3
        || list[0].count != 2
        || list[0].price != Some(2.0)
        || list[1].price != Some(0.4)
        || list[2].price != Some(80.0)
    {
        return Err("Expedition OCR names, counts and prices".into());
    }
    println!(
        "Fixture tests: 3/3 Ritual names, 3/3 Breach slots, 2/2 Expedition stash slots, 3/3 Expedition OCR names + quantities"
    );
    Ok(())
}
fn selftest() -> Result<(), String> {
    let item = market::item(
        "Item Class: Rings\nRarity: Rare\nStorm Loop\nGold Ring\n--------\n+45% to Fire Resistance\n+45% to Cold Resistance",
    )?;
    let mods = item["Mods"].as_array().ok_or("missing mods")?;
    if !mods
        .iter()
        .any(|v| v["Id"] == "pseudo.pseudo_total_elemental_resistance" && v["Roll"] == 90.0)
    {
        return Err("sum test failed".into());
    }
    let query = market::query(
        &item,
        &[json!({"Id":"pseudo.pseudo_total_elemental_resistance","Min":85,"Max":null})],
        false,
        false,
    )?;
    if !market::link("Conquerors of Wraeclast", &query)?
        .starts_with("https://www.pathofexile.com/trade2/search/poe2/")
    {
        return Err("link test failed".into());
    }
    println!("Animori native: item parse, weighted filter and trade link smoke test OK");
    Ok(())
}
