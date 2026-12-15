use crate::public_release::{REPO, bounded, cdn, hash, http};
use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use reqwest::header::LOCATION;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const PREFIX: &str = "animori-sound-pack-v";
const ASSET: &str = "Animori-Sound-Pack.json.gz";
pub(crate) const FILE: &str = "Animori Sound Pack - Official.filter";
const SOUND_ROOT: &str = "AnimoriOfficialSounds";
const MARK: &str = "# Animori official release v";
const MAX_DOWNLOAD: usize = 20 * 1024 * 1024;
const MAX_EXPANDED: usize = 72 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    filter: String,
    sounds: BTreeMap<String, Vec<u8>>,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    draft: bool,
    immutable: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    browser_download_url: String,
    size: usize,
    digest: Option<String>,
}

fn ver(s: &str) -> Option<u32> {
    let n = s.parse::<u32>().ok()?;
    (n > 0 && n.to_string() == s).then_some(n)
}
fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with([' ', '.'])
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b" _-.".contains(&c))
        && s.to_ascii_lowercase().ends_with(".mp3")
        && !matches!(
            s.split('.')
                .next()
                .unwrap_or("")
                .to_ascii_uppercase()
                .trim_end(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
}
fn prepare(b: Bundle, version: u32) -> Result<(String, BTreeMap<String, Vec<u8>>)> {
    ensure!(
        b.filter.len() <= 2 * 1024 * 1024 && !b.filter.contains('\0') && b.sounds.len() <= 96,
        "Invalid filter pack."
    );
    let mut sounds = BTreeMap::new();
    for (n, bytes) in b.sounds {
        ensure!(
            safe_name(&n)
                && (3..=4 * 1024 * 1024).contains(&bytes.len())
                && (bytes.starts_with(b"ID3") || (bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0)),
            "Invalid MP3 in the official pack."
        );
        ensure!(
            sounds.insert(n.to_ascii_lowercase(), bytes).is_none(),
            "Duplicate sound name."
        );
    }
    let mut used = BTreeSet::new();
    let mut directives = 0;
    let mut filter = format!("{MARK}{version}\n");
    for line in b.filter.trim_start_matches('\u{feff}').lines() {
        if line.starts_with("#Online Item Filter")
            || [
                "#name:",
                "#version:",
                "#realm:",
                "#errors:",
                "#hash:",
                "#filterVersion:",
                "#filterType:",
                "#lastUpdate:",
                "#monthTimeStamp:",
            ]
            .iter()
            .any(|p| line.starts_with(p))
        {
            continue;
        }
        let trimmed = line.trim_start();
        let command = trimmed.split_whitespace().next().unwrap_or("");
        if matches!(command, "Show" | "Hide" | "Minimal") {
            directives += 1;
        }
        ensure!(
            !command.eq_ignore_ascii_case("Import"),
            "The official filter cannot reference another filter."
        );
        if command.eq_ignore_ascii_case("CustomAlertSound")
            || command.eq_ignore_ascii_case("CustomAlertSoundOptional")
        {
            let rest = trimmed[command.len()..].trim_start();
            if rest
                .split_whitespace()
                .next()
                .is_some_and(|x| x.eq_ignore_ascii_case("None"))
            {
                filter.push_str(line);
            } else {
                let (path, tail) = rest
                    .strip_prefix('"')
                    .and_then(|r| r.split_once('"'))
                    .context("Expected a quoted MP3 name.")?;
                ensure!(
                    safe_name(path),
                    "Unsupported sound path in the official filter."
                );
                let name = path.to_ascii_lowercase();
                ensure!(sounds.contains_key(&name), "Missing sound: {path}");
                used.insert(name.clone());
                let indent = line.len() - trimmed.len();
                filter.push_str(&format!(
                    "{}{command} \"{SOUND_ROOT}/v{version}/{name}\"{tail}",
                    &line[..indent]
                ));
            }
        } else {
            filter.push_str(line);
        }
        filter.push('\n');
    }
    ensure!(
        directives > 0 && !used.is_empty() && used.len() == sounds.len(),
        "Filter and included sounds do not match."
    );
    Ok((filter, sounds))
}
fn install(root: &Path, version: u32, b: Bundle) -> Result<PathBuf> {
    let (filter, sounds) = prepare(b, version)?;
    plain(root, true)?;
    let target = root.join(FILE);
    // Serializes updates even if two installed versions are open.
    let lock = root.join(".animori-official-filter.lock");
    match fs::symlink_metadata(&lock) {
        Ok(_) => plain(&lock, false)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let _lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(lock)
        .context("Another copy is installing the official filter.")?;
    let result = (|| {
        let old = match fs::symlink_metadata(&target) {
            Ok(meta) => {
                ensure!(
                    meta.is_file() && meta.file_attributes() & 0x400 == 0,
                    "The filter path is not a regular file."
                );
                let old = bounded(fs::File::open(&target)?, 3 * 1024 * 1024)?;
                let v=std::str::from_utf8(&old)?.lines().next().and_then(|s|s.strip_prefix(MARK)).and_then(ver)
                    .context("An unrelated filter already uses the name Animori Sound Pack - Official.filter. Nothing was overwritten.")?;
                ensure!(
                    v <= version,
                    "The installed filter is newer. Nothing was changed."
                );
                ensure!(
                    v != version || old == filter.as_bytes(),
                    "This release conflicts with the installed version."
                );
                true
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };
        let base = root.join(SOUND_ROOT);
        let dir = base.join(format!("v{version}"));
        for folder in [&base, &dir] {
            match fs::create_dir(folder) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(e.into()),
            }
            plain(folder, true)?;
        }
        for (name, bytes) in sounds {
            let p = dir.join(name);
            if p.exists() {
                plain(&p, false)?;
                ensure!(
                    bounded(fs::File::open(&p)?, bytes.len())? == bytes,
                    "Existing sound differs; nothing was replaced."
                );
            } else {
                let mut t = tempfile::NamedTempFile::new_in(&dir)?;
                t.write_all(&bytes)?;
                t.as_file().sync_all()?;
                t.persist_noclobber(p)?;
            }
        }
        let mut t = tempfile::NamedTempFile::new_in(root)?;
        t.write_all(filter.as_bytes())?;
        t.as_file().sync_all()?;
        if old {
            t.persist(&target)?;
        } else {
            t.persist_noclobber(&target)?;
        }
        Ok(target)
    })();
    result
}
fn plain(p: &Path, dir: bool) -> Result<()> {
    let m = fs::symlink_metadata(p)?;
    ensure!(
        m.file_attributes() & 0x400 == 0 && if dir { m.is_dir() } else { m.is_file() },
        "Filter location is not a regular local file or folder."
    );
    Ok(())
}
pub fn fetch_install(root: &Path) -> Result<(u32, PathBuf)> {
    let client = http()?;
    let r = client
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases?per_page=50"
        ))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .map_err(|e| e.without_url())?;
    ensure!(
        r.status().is_success(),
        "GitHub release check failed (HTTP {}).",
        r.status().as_u16()
    );
    let releases: Vec<Release> = serde_json::from_slice(&bounded(r, 2 * 1024 * 1024)?)?;
    let (v, r) = releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| Some((ver(r.tag_name.strip_prefix(PREFIX)?)?, r)))
        .max_by_key(|(v, _)| *v)
        .context("No official filter pack has been published on GitHub yet.")?;
    let url = format!(
        "https://github.com/{REPO}/releases/download/{}/{ASSET}",
        r.tag_name
    );
    ensure!(
        r.immutable
            && r.html_url == format!("https://github.com/{REPO}/releases/tag/{}", r.tag_name),
        "The official pack isn't verified on GitHub."
    );
    let mut assets = r
        .assets
        .iter()
        .filter(|a| a.name.eq_ignore_ascii_case(ASSET));
    let a = assets
        .next()
        .context("Official filter pack is missing from GitHub.")?;
    ensure!(
        assets.next().is_none()
            && a.name == ASSET
            && a.state == "uploaded"
            && a.browser_download_url == url
            && (1..=MAX_DOWNLOAD).contains(&a.size),
        "Invalid official filter asset."
    );
    let digest = a
        .digest
        .as_deref()
        .and_then(|h| h.strip_prefix("sha256:"))
        .context("Missing GitHub checksum.")?;
    let mut res = client.get(url).send().map_err(|e| e.without_url())?;
    if res.status().is_redirection() {
        let loc = res
            .headers()
            .get(LOCATION)
            .context("Missing GitHub download target.")?
            .to_str()?;
        res = client.get(cdn(loc)?).send().map_err(|e| e.without_url())?;
    }
    ensure!(
        res.status().is_success(),
        "GitHub download failed (HTTP {}).",
        res.status().as_u16()
    );
    let bytes = bounded(res, a.size)?;
    ensure!(
        bytes.len() == a.size && hash(&bytes) == digest,
        "Official pack checksum did not match."
    );
    let b: Bundle =
        serde_json::from_slice(&bounded(GzDecoder::new(bytes.as_slice()), MAX_EXPANDED)?)?;
    Ok((v, install(root, v, b)?))
}
/// Verifies the ordinary, unauthenticated GUI's exact download and local edit paths.
pub fn public_health() -> Result<(), String> {
    (|| -> Result<()> {
        let target = tempfile::tempdir()?;
        let (version, installed) = fetch_install(target.path())?;
        let audio_dir = target.path().join(SOUND_ROOT).join(format!("v{version}"));
        let sounds = fs::read_dir(audio_dir)?
            .filter_map(std::result::Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("mp3")))
            .count();
        use crate::filter_workspace::{Input, Workspace};
        let input = Input::local(&installed)?;
        let before = input.tiers();
        let ids = before.iter().map(|t| t.id.as_str()).collect::<Vec<_>>();
        if version == 1 {
            ensure!(sounds == 13 && before.len() == 27, "Unexpected official v1 audio or tier count.");
        }
        for required in ["currency s", "currency a", "currency b", "currency c", "currency d",
            "currency e", "unique t1", "unique t2", "unique t3", "omens b", "emotions b",
            "catalysts b", "essences b"] {
            ensure!(ids.contains(&required), "Public pack did not yield {required}.");
        }
        println!("Anonymous immutable Sound Pack v{version}: {sounds} MP3, {} named tier groups.", before.len());
        // Exercise the same sound override and managed-copy paths as the UI,
        // with a disposable Workspace and sound. Its original stays unchanged.
        let official_text=std::fs::read(&installed)?;
        let profile=target.path().join("preview-profile");
        std::fs::create_dir(&profile)?;
        let sample=profile.join("Currency-B-proof.wav");
        let wav=b"RIFF\x26\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\x02\x00\x00\x00\x00\x00";
        std::fs::write(&sample,wav)?;
        let mut work=Workspace::open(&profile)?;
        work.remember_source(&input)?;
        work.select_tier_sound(&input,"currency b",&sample)?;
        let managed=work.install(&input,target.path())?;
        ensure!(managed!=installed && std::fs::read(&installed)?==official_text,"Source file changed.");
        let edited=Input::local(&managed)?.tiers();
        ensure!(edited.len()==before.len(),"The copied filter lost a tier.");
        for row in &before {
            let seen=edited.iter().find(|t|t.id==row.id).context("Named tier not found in edited copy.")?;
            ensure!(seen.silent_blocks==row.silent_blocks && seen.editable==row.editable,"Tier settings changed for {}",row.id);
            if row.id=="currency b" {
                ensure!(seen.sounds.iter().any(|s|s.starts_with("AnimoriSounds/")&&s.ends_with(".wav")),"Targeted override missing.");
            } else {
                ensure!(seen.sounds==row.sounds,"Unrelated tier {} changed.",row.id);
            }
        }
        work.reset_tier_sound("currency b")?;
        work.install(&input,target.path())?;
        let reverted=Input::local(&managed)?.tiers();
        ensure!(before.iter().all(|old|reverted.iter().any(|new|new.id==old.id&&new.sounds==old.sounds)),"Tier reset did not restore the original alerts.");
        ensure!(std::fs::read(&installed)?==official_text,"Official filter was replaced.");
        println!("Public original preserved; Currency B override, unrelated tiers and reset verified in disposable profile.");
        Ok(())
    })().map_err(|e|e.to_string())
}

pub fn build_pack(
    filter: &Path,
    approved_sounds: &Path,
    notice: &Path,
    output: &Path,
) -> Result<usize> {
    let raw = String::from_utf8(bounded(fs::File::open(filter)?, 2 * 1024 * 1024)?)?;
    let notice = String::from_utf8(bounded(fs::File::open(notice)?, 64 * 1024)?)?;
    ensure!(
        !notice.trim().is_empty(),
        "Supply the filter and audio attribution/notice."
    );
    let mut sounds = BTreeMap::new();
    for line in raw.lines() {
        let trim = line.trim_start();
        let Some((cmd, rest)) = trim.split_once(char::is_whitespace) else {
            continue;
        };
        if !matches!(cmd, "CustomAlertSound" | "CustomAlertSoundOptional") {
            continue;
        }
        let rest = rest.trim_start();
        if rest
            .split_whitespace()
            .next()
            .is_some_and(|x| x.eq_ignore_ascii_case("None"))
        {
            continue;
        }
        let name = rest
            .strip_prefix('"')
            .and_then(|s| s.split_once('"'))
            .map(|(n, _)| n)
            .context("Expected a quoted MP3 name.")?;
        ensure!(safe_name(name), "Unsupported sound path.");
        let canonical = name.to_ascii_lowercase();
        if !sounds.contains_key(&canonical) {
            let p = approved_sounds.join(name);
            plain(&p, false).with_context(|| format!("Missing approved MP3: {name}"))?;
            sounds.insert(canonical, bounded(fs::File::open(&p)?, 4 * 1024 * 1024)?);
        }
    }
    let comments = notice
        .lines()
        .map(|l| format!("# {l}\n"))
        .collect::<String>();
    let b = Bundle {
        filter: format!("{comments}\n{}", raw.trim_start_matches('\u{feff}')),
        sounds,
    };
    // Validate the same payload the desktop uses. Avoid writing any partially packaged file.
    let encoded = serde_json::to_vec(&b)?;
    ensure!(encoded.len() <= MAX_EXPANDED, "Bundle too large.");
    let count = b.sounds.len();
    prepare(b, 1)?;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&encoded)?;
    let bytes = encoder.finish()?;
    ensure!(bytes.len() <= MAX_DOWNLOAD, "Compressed bundle too large.");
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut t = tempfile::NamedTempFile::new_in(parent)?;
    t.write_all(&bytes)?;
    t.as_file().sync_all()?;
    t.persist_noclobber(output)?;
    Ok(count)
}

pub fn fixture_install(root: &Path) -> Result<(u32, PathBuf)> {
    fixture_version(root, 1)
}
pub fn fixture_version(root: &Path, version: u32) -> Result<(u32, PathBuf)> {
    let mut pack = Bundle {
        filter: "Show # tier: S\n  BaseType \"Divine Orb\"\n  CustomAlertSound \"Demo.mp3\" 80\n"
            .into(),
        sounds: BTreeMap::from([("Demo.mp3".into(), b"ID3synthetic".to_vec())]),
    };
    if version == 2 {
        pack.filter.push_str("Show # tier: A\n  BaseType \"Exalted Orb\"\n  CustomAlertSound \"Demo.mp3\" 70\n");
    }
    Ok((version, install(root, version, pack)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pack(line: &str) -> Bundle {
        Bundle {
            filter: format!("Show\n  BaseType \"Divine Orb\"\n  CustomAlertSound \"{line}\" 200\n"),
            sounds: BTreeMap::from([("DivineOrb.mp3".into(), b"ID3synthetic".to_vec())]),
        }
    }
    #[test]
    fn keeps_name_and_sound_paths_when_updating() {
        let d = tempfile::tempdir().unwrap();
        let p = install(d.path(), 1, pack("DivineOrb.mp3")).unwrap();
        assert!(
            fs::read_to_string(&p)
                .unwrap()
                .contains("AnimoriOfficialSounds/v1/divineorb.mp3")
        );
        assert_eq!(install(d.path(), 2, pack("divineorb.MP3")).unwrap(), p);
        assert!(
            fs::read_to_string(&p)
                .unwrap()
                .contains("AnimoriOfficialSounds/v2/divineorb.mp3")
        );
        assert!(
            d.path()
                .join("AnimoriOfficialSounds/v2/divineorb.mp3")
                .is_file()
        );
        assert!(install(d.path(), 1, pack("DivineOrb.mp3")).is_err());
    }
    #[test]
    fn refuses_path_escape_missing_asset_import_and_unmanaged_filter() {
        let d = tempfile::tempdir().unwrap();
        for name in [
            "../../DivineOrb.mp3",
            "C:\\divine.mp3",
            "absent.mp3",
            "NUL.mp3",
        ] {
            assert!(install(d.path(), 1, pack(name)).is_err());
        }
        let mut b = pack("DivineOrb.mp3");
        b.filter.push_str("Import \"outside.filter\"\n");
        assert!(install(d.path(), 1, b).is_err());
        fs::write(d.path().join(FILE), "Show\n").unwrap();
        assert!(install(d.path(), 1, pack("DivineOrb.mp3")).is_err());
        assert_eq!(fs::read_to_string(d.path().join(FILE)).unwrap(), "Show\n");
    }
}
