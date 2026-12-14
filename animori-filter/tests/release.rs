use animori_filter::{cache::*, github::Repository, *};
use serde_json::{Value, json};
use std::fs;
use tempfile::tempdir;

const A: &[u8] = animori_filter::fixtures::BEFORE;
const B: &[u8] = animori_filter::fixtures::AFTER;
const LOCAL: &[u8] = animori_filter::fixtures::PREFS;
const REPO: &str = "fixture-owner/offline-only";
fn repo() -> Repository {
    Repository::parse(REPO).unwrap()
}
fn a() -> Package {
    Package::prepare("1.0.0", A).unwrap()
}
fn b() -> Package {
    Package::prepare("1.0.1", B).unwrap()
}

fn release(p: &Package) -> Value {
    let tag = format!("v{}", p.manifest().version);
    let assets=[(MANIFEST,p.manifest_bytes()),(PAYLOAD,p.bytes())].map(|(name,bytes)|json!({
        "name":name,"state":"uploaded","size":bytes.len(),"digest":format!("sha256:{}",sha256(bytes)),
        "browser_download_url":format!("https://github.com/{REPO}/releases/download/{tag}/{name}")}));
    json!({"tag_name":tag,"draft":false,"prerelease":false,"assets":assets})
}

fn received(p: &Package, r: Value) -> anyhow::Result<Package> {
    repo().from_release(&serde_json::to_vec(&r)?, |url, limit| {
        let bytes = if url.ends_with(MANIFEST) {
            p.manifest_bytes()
        } else {
            p.bytes()
        };
        assert_eq!(bytes.len(), limit);
        Ok(bytes.to_owned())
    })
}

fn apply(store: &Store, p: &Package) -> String {
    let c = store.stage(p).unwrap();
    store.accept(&c.id, &c.approval).unwrap()
}

#[test]
fn check_author_workflow_and_release_digest() {
    let folder = tempdir().unwrap();
    let id = prepare_export(folder.path(), "1.0.1", A, B).unwrap();
    let source = fs::read(folder.path().join("assets").join(PAYLOAD)).unwrap();
    let manifest = fs::read(folder.path().join("assets").join(MANIFEST)).unwrap();
    assert_eq!(source, B);
    let p = Package::verify(&manifest, &source, Some("v1.0.1")).unwrap();
    assert_eq!(id, p.id());
    assert_eq!(
        fs::read_dir(folder.path().join("assets")).unwrap().count(),
        2
    );
    assert_eq!(received(&p, release(&p)).unwrap().id(), p.id());
    assert!(prepare_export(folder.path(), "1.2.0", A, B).is_err());
}

#[test]
fn refuses_invalid_repo_and_nonstable_release() {
    assert_eq!(
        repo().latest_url(),
        "https://api.github.com/repos/fixture-owner/offline-only/releases/latest"
    );
    for bad in [
        "/abc",
        "abc/",
        "../test",
        "a/b/c",
        "owner/../repo",
        "git:foo/bar",
        "a///evil",
        "a/b%0a",
        "a/..",
        "x/y#tag",
        "x/y?token",
        "x/y\\z",
        "-evil/name",
    ] {
        assert!(Repository::parse(bad).is_err());
    }
    let p = b();
    for (key, value) in [
        ("draft", json!(true)),
        ("prerelease", json!(true)),
        ("tag_name", json!("v1.0.1-alpha")),
        ("tag_name", json!("v1.0.2")),
    ] {
        let mut r = release(&p);
        r[key] = value;
        assert!(received(&p, r).is_err());
    }
}
#[test]
fn rejects_untrusted_or_corrupt_release_assets() {
    let p = b();
    for (key, value) in [
        ("state", json!("pending")),
        ("digest", Value::Null),
        ("digest", json!(format!("sha256:{}", "0".repeat(64)))),
        ("size", json!(usize::MAX)),
        (
            "browser_download_url",
            json!("https://untrusted.invalid/Animori.filter"),
        ),
        ("name", json!("../Animori.filter")),
    ] {
        let mut r = release(&p);
        r["assets"][1][key] = value;
        assert!(received(&p, r).is_err());
    }
    let mut r = release(&p);
    let copy = r["assets"][1].clone();
    r["assets"].as_array_mut().unwrap().push(copy);
    assert!(received(&p, r).is_err());
    let r = serde_json::to_vec(&release(&p)).unwrap();
    assert!(
        repo()
            .from_release(&r, |_, size| Ok(vec![0; size]))
            .is_err()
    );
    assert!(
        repo()
            .from_release(&r, |_, size| Ok(vec![0; size + 1]))
            .is_err()
    );
}
#[test]
fn downloads_do_not_select_until_explicit_review() {
    let dir = tempdir().unwrap();
    let s = Store::open(dir.path(), repo()).unwrap();
    assert_eq!(apply(&s, &a()), "1.0.0");
    let candidate = s.stage(&received(&b(), release(&b())).unwrap()).unwrap();
    assert!(candidate.diff.contains("+    SetFontSize 36"));
    assert_eq!(s.current().unwrap().0, "1.0.0");
    assert!(s.accept(&candidate.id, "wrong-confirmation").is_err());
    assert_eq!(s.current().unwrap().0, "1.0.0");
    assert_eq!(
        s.accept(&candidate.id, &candidate.approval).unwrap(),
        "1.0.1"
    );
    drop(s);
    let reopened = Store::open(dir.path(), repo()).unwrap();
    assert_eq!(reopened.current().unwrap().1.text.as_bytes(), B);
    assert_eq!(reopened.rollback().unwrap(), "1.0.0");
    assert_eq!(reopened.current().unwrap().1.text.as_bytes(), A);
    assert!(reopened.stage(&b()).is_err());
    assert!(reopened.stage(&a()).is_err());
    assert_eq!(reopened.rollback().unwrap(), "1.0.1");
}
#[test]
fn offline_last_good_survives_failure_and_tampering() {
    let dir = tempdir().unwrap();
    let s = Store::open(dir.path(), repo()).unwrap();
    apply(&s, &a());
    assert!(
        repo()
            .from_release(
                &serde_json::to_vec(&release(&b())).unwrap(),
                |_, _| anyhow::bail!("offline")
            )
            .is_err()
    );
    assert_eq!(s.current().unwrap().0, "1.0.0");
    let c = s.stage(&b()).unwrap();
    fs::write(dir.path().join(format!("rules-{}.bin", c.id)), A).unwrap();
    assert!(s.accept(&c.id, &c.approval).is_err());
    assert_eq!(s.current().unwrap().0, "1.0.0");
    assert!(s.stage(&b()).is_err());
}
#[test]
fn damaged_current_can_recover_previous_without_network() {
    let dir = tempdir().unwrap();
    let s = Store::open(dir.path(), repo()).unwrap();
    apply(&s, &a());
    apply(&s, &b());
    fs::write(
        dir.path().join(format!("manifest-{}.json", b().id())),
        b"{}",
    )
    .unwrap();
    assert!(s.current().is_err());
    assert_eq!(s.rollback().unwrap(), "1.0.0");
    assert_eq!(s.current().unwrap().1.text.as_bytes(), A);
    assert!(s.rollback().is_err());
    assert_eq!(s.current().unwrap().0, "1.0.0");
}
#[test]
fn local_sound_preferences_are_neither_copied_nor_overwritten() {
    let dir = tempdir().unwrap();
    let s = Store::open(dir.path(), repo()).unwrap();
    apply(&s, &a());
    let c = s.stage(&b()).unwrap();
    let preferences = dir.path().join("sounds.json");
    fs::write(&preferences, LOCAL).unwrap();
    assert!(s.accept(&c.id, &c.approval).is_err());
    apply(&s, &b());
    assert!(
        s.current()
            .unwrap()
            .1
            .text
            .contains("\"My Pack/Chime.wav\" 85")
    );
    s.rollback().unwrap();
    assert!(
        s.current()
            .unwrap()
            .1
            .text
            .contains("\"My Pack/Chime.wav\" 85")
    );
    assert_eq!(fs::read(preferences).unwrap(), LOCAL);
    assert!(!dir.path().join("My Pack").exists());
}
#[test]
fn review_output_changes_cannot_be_accepted() {
    for ext in ["filter", "diff"] {
        let dir = tempdir().unwrap();
        let s = Store::open(dir.path(), repo()).unwrap();
        let c = s.stage(&a()).unwrap();
        fs::write(
            dir.path().join(format!("preview-{}.{ext}", c.approval)),
            b"changed",
        )
        .unwrap();
        assert!(s.accept(&c.id, &c.approval).is_err());
        assert!(s.current().is_err());
    }
}
#[test]
fn missing_required_sound_fails_closed_and_channel_is_pinned() {
    let dir = tempdir().unwrap();
    let s = Store::open(dir.path(), repo()).unwrap();
    apply(&s, &a());
    let p = Package::prepare("1.1.0", b"Show\n CustomAlertSound \"local.wav\" 100").unwrap();
    let c = s.stage(&p).unwrap();
    assert!(s.accept(&c.id, &c.approval).is_err());
    assert_eq!(s.current().unwrap().0, "1.0.0");
    assert!(Store::open(dir.path(), repo()).is_err());
    drop(s);
    assert!(
        Store::open(
            dir.path(),
            Repository::parse("fixture-owner/new-channel").unwrap()
        )
        .is_err()
    );
}
