use animori_filter::{META_LIMIT, Package, cache::Store, cache::read_limited, github::Repository};
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

const REPO: &str = "fixture-owner/offline-only";
const BIN: &str = env!("CARGO_BIN_EXE_animori-filter");
const A: &[u8] = animori_filter::fixtures::BEFORE;
const B: &[u8] = animori_filter::fixtures::AFTER;

#[test]
fn actual_cli_prepares_and_reviews_an_export_without_a_network_call() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("review");
    let before = dir.path().join("before.txt");
    let after = dir.path().join("after.txt");
    fs::create_dir(&out).unwrap();
    fs::write(&before, A).unwrap();
    fs::write(&after, B).unwrap();
    let status = Command::new(BIN)
        .args(["prepare", "1.0.1"])
        .arg(&before)
        .arg(&after)
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    let bytes = read_limited(&out.join("assets/animori-filter.json"), META_LIMIT).unwrap();
    let raw = fs::read(out.join("assets/Animori.filter")).unwrap();
    assert_eq!(raw, B);
    assert!(Package::verify(&bytes, &raw, Some("v1.0.1")).is_ok());
    let diff = fs::read_to_string(out.join("review.diff")).unwrap();
    assert!(diff.contains("SetFontSize 36"));
    assert_eq!(fs::read_dir(out.join("assets")).unwrap().count(), 2);
}

fn store(path: &Path) -> Store {
    Store::open(path, Repository::parse(REPO).unwrap()).unwrap()
}

#[test]
fn actual_cli_accept_current_and_offline_rollback() {
    let dir = tempdir().unwrap();
    let run = |cmd: &str, extra: &[&str]| {
        let request = Command::new(BIN)
            .args([cmd, REPO])
            .arg(dir.path())
            .args(extra)
            .output()
            .unwrap();
        assert!(
            request.status.success(),
            "{}",
            String::from_utf8_lossy(&request.stderr)
        );
        String::from_utf8(request.stdout).unwrap()
    };
    for (version, source) in [("1.0.0", A), ("1.0.1", B)] {
        let p = Package::prepare(version, source).unwrap();
        let c = store(dir.path()).stage(&p).unwrap();
        assert!(run("accept", &[&c.id, &c.approval]).contains(version));
        assert!(run("current", &[]).contains(version));
        assert!(store(dir.path()).already_current(&p).unwrap());
        let replacement = Package::prepare(version, if source == A { B } else { A }).unwrap();
        assert!(store(dir.path()).already_current(&replacement).is_err());
    }
    assert!(run("rollback", &[]).contains("1.0.0"));
    assert_eq!(store(dir.path()).current().unwrap().1.text.as_bytes(), A);
}
