//! Explicit, offline PNG inputs; never captures the desktop. One public
//! refresh per distinct required economy category for the whole review.
use crate::{counts, price_flow, prices, scan, store, toolkit};
use scan::Read;
use std::path::{Path, PathBuf};
type Data = (PathBuf, prices::Book);
pub fn take_fixture() -> Option<Data> {
    let png = PathBuf::from(std::env::var_os("ANIMORI_REVIEW_STASH")?);
    let db = PathBuf::from(std::env::var_os("ANIMORI_REVIEW_BOOK")?);
    if !png.is_absolute() || !db.is_absolute() {
        return None;
    }
    Some((png, store::read(&db).ok()?))
}
pub fn check(args: &[String]) -> Result<(), String> {
    let league = &args[0];
    let mut frames = vec![];
    let mut feeds = vec![];
    for (ix, f) in args[1..].iter().enumerate() {
        let clock = std::time::Instant::now();
        let read = scan::read(scan::png(Path::new(f))?)?;
        println!("PNG {} recognized in {:?}", ix + 1, clock.elapsed());
        for cat in price_flow::demand(&read) {
            if !feeds.contains(&cat) {
                feeds.push(cat)
            }
        }
        frames.push(read);
    }
    let start = std::time::Instant::now();
    let result = prices::refresh(league, &prices::Book::default(), &feeds);
    let book = &result.book;
    let at = chrono::Utc::now();
    println!(
        "{league} poe.ninja overview checked at {}. Feeds {feeds:?}. Time {:?}. Errors {:?}",
        at.to_rfc3339(),
        start.elapsed(),
        result.failures
    );
    crate::fixed_tabs::audit(book, at);
    let mut history = toolkit::History::default();
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("wealth.json");
    let local_book = dir.path().join("estimates.json");
    store::write(&local_book, book).map_err(|e| e.to_string())?;
    for (i, r) in frames.iter_mut().enumerate() {
        println!("FRAME {}", i + 1);
        match r {
            Read::Stash(tab) => {
                let (rows, unread) = counts::rows(tab);
                println!(
                    "{} | recognized {} | unread {} | units {}",
                    tab.tab,
                    rows.len(),
                    unread.len(),
                    rows.iter().map(|e| e.qty).sum::<u32>()
                );
                if rows.is_empty() {
                    println!("No confirmed quantities. No valuation.");
                    continue;
                }
                let mut snap = toolkit::Snapshot::calculate(
                    league,
                    &rows,
                    &[tab.tab.clone()].into(),
                    book,
                    at,
                )?;
                snap.unread = unread;
                println!("{}", snap.report(&history));
                history.add(snap);
                store::write(&path, &history).map_err(|e| e.to_string())?;
                let saved: toolkit::History = store::read(&path).map_err(|e| e.to_string())?;
                let Some(a) = saved.snapshots.first() else {
                    return Err("Snapshot lost".into());
                };
                let b = &history.snapshots[0];
                if saved.snapshots.len() != history.snapshots.len()
                    || a.unread != b.unread
                    || a.excluded != b.excluded
                    || a.tabs != b.tabs
                    || a.league != b.league
                    || a.rows.len() != b.rows.len()
                    || (a.total - b.total).abs() > 1e-7
                    || a.rows.iter().zip(&b.rows).any(|(p, q)| {
                        p.item.name != q.item.name
                            || p.item.qty != q.item.qty
                            || p.price.is_some() != q.price.is_some()
                            || p.price.zip(q.price).is_some_and(|(x,y)| (x-y).abs() > 1e-9)
                            || p.source != q.source
                    })
                {
                    return Err("Snapshot mismatch".into());
                }
                for row in &a.rows {
                    if let Some(feed) = crate::loose_orbs::feed(&row.item.name) {
                        println!("Catalog {} | {} | {} | {} | {:?} c | {}",
                            a.league, feed, row.item.name, row.item.qty, row.price, row.source);
                    }
                }
                println!("Temporary snapshot readback OK");
                if let Some(dir) = std::env::var_os("ANIMORI_REVIEW_TABS")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute() && p.is_dir())
                {
                    let dest = dir.join(format!("wealth-{:02}.png", i + 1));
                    if dest.exists() {
                        return Err("Choose an empty proof directory".into());
                    }
                    // The fixture Win32 harness registers per-process window
                    // classes. Run one isolated child per tab and verify the
                    // persisted report and rendered panel, not just exit 0.
                    use std::os::windows::process::CommandExt;
                    let output = std::process::Command::new(
                        std::env::current_exe().map_err(|e| e.to_string())?,
                    )
                    .args(["--prove-visible", "tools-wealth-tab", "100"])
                    .arg(&dest)
                    .env(
                        "ANIMORI_REVIEW_STASH",
                        Path::new(&args[i + 1])
                            .canonicalize()
                            .map_err(|e| e.to_string())?,
                    )
                    .env("ANIMORI_REVIEW_BOOK", &local_book)
                    .env_remove("ANIMORI_REVIEW_TABS")
                    .creation_flags(0x08000000)
                    .output()
                    .map_err(|e| e.to_string())?;
                    let receipt = String::from_utf8_lossy(&output.stdout);
                    if output.status.success()
                        && receipt.contains("saved and read back")
                        && dest.is_file()
                    {
                        println!("{}GUI proof passed", receipt);
                    } else {
                        eprintln!("{} {}", receipt, String::from_utf8_lossy(&output.stderr));
                        return Err(format!("Wealth UI proof failed for {}", tab.tab));
                    }
                }
            }
            Read::Text(lines) | Read::Recipes(lines,_) => {
                let pick = prices::top_stack(lines, book, at);
                for (j, line) in lines.iter().enumerate() {
                    let (name, n) = prices::reward_parts(&line.text);
                    let price = crate::expedition_prices::quote(book,name,at).filter(|q| q.fresh).map(|q| q.value);
                    println!(
                        "{}{} | each c {:?} | counted c {:?}",
                        if pick == Some(j) { "Pick " } else { "" },
                        line.text,
                        price,
                        price.zip(n).map(|(v, n)| v * n as f64)
                    );
                }
            }
            Read::Ritual(b) => {
                println!(
                    "Board regions {} | labeled {} | unknown regions {}",
                    b.cells.len(),
                    b.found.len(),
                    b.cells.iter().filter(|c| c.name.is_none()).count()
                );
                for name in &b.found {
                    println!(
                        "{} | estimate c {:?}",
                        name,
                        book.ritual_quote(name, at).map(|(q, base)| (q.value, base))
                    )
                }
            }
            Read::Chart(c) => {
                let (entry,detail)=c.items.notes(book,league,"ex",at,false);
                println!("{entry} · {detail}");
                for (_, _, text) in c.rows() {
                    println!("{}", text)
                }
            }
        }
    }
    let t = std::time::Instant::now();
    let pending = book.missing(league, &feeds, at);
    println!(
        "Warm cache selection {:?}, pending {pending:?}",
        t.elapsed()
    );
    Ok(())
}
