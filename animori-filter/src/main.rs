use animori_filter::{
    cache::{Store, prepare_export, read_limited},
    filter::FILTER_LIMIT,
    github::Repository,
};
use anyhow::{Result, bail};
use std::{env, path::Path};

const USAGE: &str = "Animori Sound Pack | review-first staging, not a game installer
  prepare VERSION PREVIOUS.filter NEW.filter EMPTY_REVIEW_DIR
  check OWNER/REPO CACHE_DIR
  accept OWNER/REPO CACHE_DIR PACKAGE_ID APPROVAL_ID
  current OWNER/REPO CACHE_DIR
  rollback OWNER/REPO CACHE_DIR

Use - as PREVIOUS.filter for a first release. Specify absolute directories.
Only 'check' uses anonymous GETs. No command publishes or activates a game filter.";

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let store = |s: &str, d: &str| Store::open(Path::new(d), Repository::parse(s)?);
    match args.as_slice() {
        [cmd, version, prev, next, dest] if cmd == "prepare" => {
            let old = if prev == "-" {
                Vec::new()
            } else {
                read_limited(Path::new(prev), FILTER_LIMIT)?
            };
            let new = read_limited(Path::new(next), FILTER_LIMIT)?;
            let id = prepare_export(Path::new(dest), version, &old, &new)?;
            println!(
                "Prepared v{version} ({id}). Inspect review.diff and review-sounds.json. Nothing published."
            );
        }
        [cmd, repo, dir] if cmd == "check" => {
            let repo = Repository::parse(repo)?;
            let s = Store::open(Path::new(dir), repo.clone())?;
            let p = repo.download()?;
            if s.already_current(&p)? {
                let (version, _) = s.current()?;
                println!("Already up to date: v{version}.");
                return Ok(());
            }
            let c = s.stage(&p)?;
            println!(
                "Review v{}: preview-{}.diff and preview-{}.filter\nPackage ID: {}\nApproval ID: {}",
                c.version, c.approval, c.approval, c.id, c.approval
            );
            println!("{}", serde_json::to_string_pretty(&c.rendered.summary)?);
            let missing = c.rendered.check_local_sounds(Path::new(dir))?;
            if !missing.is_empty() {
                println!("Optional sounds not installed: {missing:?}");
            }
            println!(
                "No version selected. Review, independently validate in PoE 2, then accept explicitly."
            );
        }
        [cmd, repo, dir, id, approval] if cmd == "accept" => {
            let v = store(repo, dir)?.accept(id, approval)?;
            println!("Accepted v{v} in the local offline cache. Active game files unchanged.");
        }
        [cmd, repo, dir] if cmd == "current" => {
            let (v, r) = store(repo, dir)?.current()?;
            println!("Verified cached v{v} ({} bytes).", r.text.len());
            println!("{}", serde_json::to_string_pretty(&r.summary)?);
        }
        [cmd, repo, dir] if cmd == "rollback" => {
            println!(
                "Offline cache rolled back to v{}. Game files unchanged.",
                store(repo, dir)?.rollback()?
            );
        }
        [] => println!("{USAGE}"),
        [cmd] if cmd == "-h" || cmd == "--help" => println!("{USAGE}"),
        _ => bail!("{USAGE}"),
    }
    Ok(())
}
