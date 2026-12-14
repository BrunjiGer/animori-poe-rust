use animori_filter::{filter::*, *};
use serde_json::{Value, json};
use std::fs;

const SOURCE: &[u8] = animori_filter::fixtures::AFTER;
#[test]
fn preserves_bytes_and_filters_untouched() {
    for input in [
        SOURCE.to_vec(),
        b"\xef\xbb\xbf# test\r\nShow\r\n\tCustomAlertSoundOptional \"ding.wav\" 200 # end\r\n"
            .to_vec(),
    ] {
        let p = Package::prepare("1.0.1", &input).unwrap();
        assert_eq!(
            p.customize(&Preferences::default())
                .unwrap()
                .text
                .as_bytes(),
            input
        );
        assert_eq!(p.bytes(), input);
        assert_eq!(
            Package::verify(p.manifest_bytes(), p.bytes(), Some("v1.0.1"))
                .unwrap()
                .id(),
            p.id()
        );
    }
}
#[test]
fn review_includes_new_and_old_rules() {
    let diff = review(animori_filter::fixtures::BEFORE, SOURCE).unwrap();
    assert!(diff.contains("-    SetFontSize 32\n+    SetFontSize 36\n"));
    assert!(!diff.contains("PlayAlertSound"));
}
#[test]
fn review_normalizes_windows_line_endings_without_hiding_byte_changes() {
    let old = b"Show\r\n    SetFontSize 32\r\n";
    let new = b"Show\r\n    SetFontSize 36\r\n";
    assert!(
        review(old, new)
            .unwrap()
            .contains("-    SetFontSize 32\n+    SetFontSize 36\n")
    );
    assert!(
        review(old, b"Show\n    SetFontSize 32\n")
            .unwrap()
            .contains("Only line endings changed")
    );
}
#[test]
fn personal_sounds_maintain_optional_and_fallback() {
    let prefs: Preferences =
        serde_json::from_slice(animori_filter::fixtures::PREFS).unwrap();
    let r = render(SOURCE, &prefs).unwrap();
    assert!(r.text.contains("PlayAlertSound 1 150"));
    assert!(
        r.text
            .contains("CustomAlertSoundOptional \"My Pack/Chime.wav\" 85")
    );
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        r.check_local_sounds(dir.path()).unwrap(),
        vec!["My Pack/Chime.wav"]
    );
    assert!(r.summary.unused_overrides.is_empty());
}
#[test]
fn required_sounds_checked_without_copying() {
    let r = render(
        b"Show\nCustomAlertSound \"local.mp3\" 120\n",
        &Preferences::default(),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    assert!(r.check_local_sounds(dir.path()).is_err());
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    fs::write(dir.path().join("local.mp3"), b"synthetic placeholder").unwrap();
    assert!(r.check_local_sounds(dir.path()).unwrap().is_empty());
}
#[test]
fn rejects_unsafe_windows_sound_names() {
    for s in [
        "../evil.wav",
        "a\\..\\b.mp3",
        "\\server\\share.wav",
        "C:foo.mp3",
        "//name/a.mp3",
        "foo:bar.mp3",
        "AUX.wav",
        "com2.mp3",
        "con .mp3",
        "foo/NUL.wav",
        "LPT².mp3",
        "COM0.mp3",
        "a//b.ogg",
        "bad.exe",
        "a.wav.",
        "a.mp3 ",
        "test/#muted.mp3",
        "%TEMP%/x.wav",
        "a\nb.mp3",
        "/x.ogg",
    ] {
        assert!(checked_name(s).is_err(), "accepted {s}");
    }
    assert_eq!(
        checked_name("Мои звуки\\Door (2).MP3").unwrap(),
        "Мои звуки/Door (2).MP3"
    );
}
#[test]
fn rejects_unsafe_filter_inputs() {
    for bad in [
        "Hide",
        "Show\nImport \"x.filter\"",
        "Show\n# x\nIMPORT optional",
        "Show\ncustomalertsound \"../x.wav\"",
        "Show\nCustomAlertSound \"..\\x.mp3\"",
        "Show\nCustomAlertSound \"a.wav\" 301",
        "Show\nCustomAlertSound \"a.mp3\" -3",
        "<html>",
        "Show\n\0",
        "Show\rImport foo",
    ] {
        assert!(
            render(bad.as_bytes(), &Preferences::default()).is_err(),
            "accepted {bad:?}"
        )
    }
}
#[test]
fn binds_exact_tag_size_hash_and_schema() {
    let p = Package::prepare("1.0.2", SOURCE).unwrap();
    assert!(Package::verify(p.manifest_bytes(), p.bytes(), Some("v2.0.0")).is_err());
    let mut tampered = SOURCE.to_vec();
    tampered[1] = b'A';
    assert!(Package::verify(p.manifest_bytes(), &tampered, None).is_err());
    for (k, v) in [
        ("game", json!("poe1")),
        ("filename", json!("../Animori.filter")),
        ("version", json!("1.0.2-alpha")),
        ("size", json!(0)),
        ("schema", json!(2)),
        ("run", json!("command")),
    ] {
        let mut m: Value = serde_json::from_slice(p.manifest_bytes()).unwrap();
        m[k] = v;
        assert!(Package::verify(&serde_json::to_vec(&m).unwrap(), p.bytes(), None).is_err());
    }
}
