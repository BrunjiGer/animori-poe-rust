#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod counts;
mod numerals;
mod fixed_tabs;
#[cfg(feature="review-search")]
mod stack_icons;
#[cfg(feature="review-search")]
mod stack_grid;
#[cfg(feature="review-search")]
mod batch_check;
mod desk_ink;
mod diagnostics;
mod compact_price;
mod filter_workspace;
mod official_filter;
mod hideout;
mod install;
mod public_release;
mod public_session;
mod market;
mod overlay;
mod parsed_card;
mod price_flow;
mod price_ui;
mod prices;
mod unique_reference;
mod unique_log;
mod runeshape;
mod ritual;
mod board_names;
#[cfg(feature="review-search")]
mod fingerprints;
#[cfg(feature="review-search")]
mod loose_orbs;
#[cfg(feature="review-search")]
mod cropped_board;
mod voyage;
mod expedition;
mod expedition_prices;
mod ritual_model;
mod ritual_proof;
mod scan;
mod scan_events;
mod stash;
mod store;
mod tray;
#[cfg(windows)]
mod toolkit;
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
    let result = match args.first().map(String::as_str) {
        #[cfg(windows)]
        Some("--official-trade-window" | "--trade-smoke" | "--query-stdin" | "--review-item") => Err("Manual price checking is disabled.".into()),
        Some("--review-rumours") if (3..=34).contains(&args.len())=>{
            let a=std::path::PathBuf::from(&args[1]);let o=std::path::PathBuf::from(&args[2]);
            let more=args[3..].iter().map(std::path::PathBuf::from).collect::<Vec<_>>();
            visible_probe::isolated(move|| win::review_rumours(&a,&o,&more))
        },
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
        Some("--public-run") if args.len()==1 => public_session::run().map_err(|e| {
            let detail = format!("{e:#}");
            win::report_error(&detail);
            detail
        }),
        Some("--public-window") if args.len()==1 => public_session::window().map_err(|e| format!("{e:#}")),
        Some("--sound-pack-public-health") if args.len()==1 => official_filter::public_health(),
        Some("--sound-pack-uber-public-health") if args.len()==1 => official_filter::public_health_pack(official_filter::Pack::Uber),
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
        #[cfg(feature="review-search")]
        Some("--review-png-batch") if (4..=32).contains(&args.len())=>batch_check::check(&args[1..]),
        #[cfg(feature="review-search")]
        Some("--wealth-icon-proof") if args.len()==2 => (|| -> Result<(),String>{
            let frame=scan::png(std::path::Path::new(&args[1]))?;
            let scan::Read::Stash(tab)=scan::read(frame.clone())? else {return Err("No supported stash tab".into())};
            let cells=tab.cells.iter().zip(tab.counts.iter()).map(|(c,n)|{
                let r=c.rect;
                let icon=if tab.tab=="Tablets (visible page)"{stack_icons::tablet(&frame,r)}else{stack_icons::read(&frame,r)};
                json!({"rect":[r.x,r.y,r.w,r.h],"item":c.name,"icon":icon,"qty":n})
            }).collect::<Vec<_>>();
            let (stacks,missing)=counts::rows(&tab);
            let totals=stacks.iter().map(|e|(&e.name,e.qty)).collect::<std::collections::BTreeMap<_,_>>();
            println!("{}",json!({"tab":tab.tab,"cells":cells,"totals":totals,"excluded":missing}));Ok(())
        })(),
        Some("--wealth-image-proof") if args.len()>=2 => (|| -> Result<(),String>{
            let t=std::time::Instant::now();
            let read=scan::read(scan::png(std::path::Path::new(&args[1]))?)?;let scan::Read::Stash(tab)=&read else{return Err("No known stash layout".into())};
            let (rows,unknown)=counts::rows(&tab);
            println!("{} · {} slots · {} units · {} excluded · {:?}",tab.tab,tab.cells.len(),rows.iter().map(|r|r.qty).sum::<u32>(),unknown.len(),t.elapsed());
            for (cell,qty) in tab.cells.iter().zip(&tab.counts){println!("{:?} {:?} {:?}",cell.name,qty,cell.rect);}
            if let Some(league)=args.get(2){
                let timer=std::time::Instant::now();
                let feeds=price_flow::demand(&read);
                let result=prices::refresh(league,&prices::Book::default(),&feeds);
                println!("poe.ninja · {league} · cold {:?} · failures {:?}",timer.elapsed(),result.failures);
                let warm=std::time::Instant::now();
                let mut snap=toolkit::Snapshot::calculate(league,&rows,&[tab.tab.clone()].into(),&result.book,chrono::Utc::now())?;snap.unread=unknown;
                println!("Warm {:?}\n{}",warm.elapsed(),snap.report(&Default::default()));
                println!("Rates (c/div,ex/c): {} {}",result.book.chaos_per_divine,result.book.ex_per_chaos);
            }
            Ok(())
        })(),
        Some("--wealth-currency-proof") if args.len()==2 => (|| -> Result<(),String>{
            let league=args[1].as_str();
            let tick=std::time::Instant::now();
            let feed=prices::refresh(league,&prices::Book::default(),&["Currency"]);
            let elapsed=tick.elapsed();
            let rows=toolkit::parse("Manual test | Divine Orb | 2\nManual test | Exalted Orb | 3\nManual test | No matching item | 1")?;
            let start=std::time::Instant::now();
            let s=toolkit::Snapshot::calculate(league,&rows,&["Manual test".to_string()].into(),&feed.book,chrono::Utc::now())?;
            println!("Manual quantities. No account. Currency feed refresh {elapsed:?}, local valuation {:?}.\n{}",start.elapsed(),s.report(&Default::default()));
            if s.excluded!=1 || s.rows[2].price.is_some(){return Err(format!("Missing expected currency quote. {} feed failures.",feed.failures.len()))}
            Ok(())
        })(),
        Some("--labels-selftest") => overlay::smoke(),
        Some("--ritual-proof") if args.len() == 4 => {
            let paths: Vec<_> = args[1..].iter().map(PathBuf::from).collect();
            visible_probe::isolated(move || ritual_proof::run(&paths[0], &paths[1], &paths[2]))
        }
        Some("--ritual-current-proof") if args.len()==3 =>
            ritual_proof::current_board(std::path::Path::new(&args[1]), std::path::Path::new(&args[2])),
        Some("--ritual-economy-proof") if args.len()==3 => (|| -> Result<(),String> {
            let scan::Read::Ritual(board) = scan::read(scan::png(std::path::Path::new(&args[1]))?)? else {
                return Err("Not an open Ritual board.".into());
            };
            let feeds=crate::price_flow::ritual_categories(&board.found);
            let start=std::time::Instant::now();
            let r=prices::refresh(&args[2], &prices::Book::default(), &feeds);
            let cold=start.elapsed();
            let start=std::time::Instant::now();
            let missing=r.book.missing(&args[2],&feeds,chrono::Utc::now());
            let warm=start.elapsed();
            println!("Feeds {feeds:?}; cold price refresh {cold:?}; warm lookup {warm:?}; pending after refresh {missing:?}; UTC {}",chrono::Utc::now().to_rfc3339());
            let now = chrono::Utc::now();
            let matches: Vec<_> = board.found.iter().filter_map(|name| {
                let (q, baseline) = r.book.ritual_quote(name, now)?;
                Some(format!("{name}: {}{} c", if baseline {"~"}else{""},q.value))
            }).collect();
            println!("Recognized: {}; quoted: {}; failures: {:?}",board.found.len(), matches.len(),r.failures);
            println!("{}", matches.join("\n"));
            if matches.len() < 2 { return Err("Not enough live quotes for this observed board.".into()); }
            Ok(())
        })(),
        Some("--review-hotkeys")=>visible_probe::test_hotkeys(),
        Some("--window-selftest") => visible_probe::isolated(win::verify_window_surface),
        Some("--bench-fixtures") => args
            .get(1)
            .ok_or("Expected fixture directory".into())
            .and_then(|p| bench_fixtures(std::path::Path::new(p))),
        Some("--check-fixtures") => args
            .get(1)
            .ok_or("Expected path to fixtures".into())
            .and_then(|p| check_fixtures(std::path::Path::new(p))),
        #[cfg(feature="review-search")]
        Some("--ritual-layout-proof") if args.len()==2 => (|| -> Result<(),String> {
            let scan::Read::Ritual(board) = scan::read(scan::png(std::path::Path::new(&args[1]))?)? else {
                return Err("Expected open Ritual board".into());
            };
            let pane=board.placement.ok_or("Missing grid")?;
            let cells=board.cells.iter().map(|c|serde_json::json!([c.rect.x,c.rect.y,c.rect.w,c.rect.h,c.name,c.confidence])).collect::<Vec<_>>();
            let families=board.families.iter().map(|(r,label)|serde_json::json!([r.x,r.y,r.w,r.h,label])).collect::<Vec<_>>();
            println!("{}",serde_json::json!({"grid":[pane.x,pane.y,pane.w,pane.h],"cells":cells,"families":families,"max_win":board.prize.as_ref().map(|p|p.name)}));
            Ok(())
        })(),
        Some("--scan-fixture") => args
            .get(1)
            .ok_or("PNG fixture needed".into())
            .and_then(|p| scan::png(std::path::Path::new(p)))
            .and_then(scan::read)
            .map(|s| match s {
                scan::Read::Ritual(s) if s.found.is_empty() => println!("Favours panel confirmed. No estimates: no verified identities."),
                scan::Read::Ritual(s) => println!("Ritual\n{}", s.found.join("\n")),
                scan::Read::Chart(c) => println!("Expedition chart\n{}",c.rows().iter().map(|r|r.2.as_str()).collect::<Vec<_>>().join("\n")),
                scan::Read::Recipes(l,marks) => {for (line,m) in l.iter().zip(marks){println!("{} | slot {}/{} | {},{} {}x{} | wrapped {}",line.text,m.slot,m.count,m.rune.x,m.rune.y,m.rune.w,m.rune.h,m.wrapped); if let Some((n,r))=m.paired {println!("Second mark {n} | {},{} {}x{}",r.x,r.y,r.w,r.h)} }},
                scan::Read::Text(l) => println!(
                    "{}",
                    l.into_iter().map(|r| r.text).collect::<Vec<_>>().join("\n")
                ),
                scan::Read::Stash(s) => {println!("{}",s.tab);for(c,n)in s.cells.iter().zip(s.counts.iter()){println!("{} x {}",n.map_or("?".into(),|n|n.to_string()),c.name.as_deref().unwrap_or("Unknown"))}},
            }),
        Some("--version") => {println!("Animori Poe {}",option_env!("ANIMORI_RELEASE_TAG").unwrap_or("1.9.0-review.51"));Ok(())},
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
        Some("--ui-selftest-isolated") if args.len()==1 => visible_probe::isolated(|| win::run(
            Some("Item Class: Rings\nRarity: Rare\nStorm Loop\nGold Ring\n--------\n+45% to Fire Resistance\n+45% to Cold Resistance\n+32% to Chaos Resistance\n+126 to maximum Life"), true, false, None)),
        Some("--ui-fixture" | "--ui-selftest" | "--render-price") => {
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
        None => Err("Run Animori Poe from the installed launcher or use --developer-run for a source build.".into()),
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
        .starts_with("https://pathofexile2.com/trade/search/poe2/")
    {
        return Err("link test failed".into());
    }
    println!("Animori native: item parse, total resistance filter and trade link smoke test OK");
    Ok(())
}
