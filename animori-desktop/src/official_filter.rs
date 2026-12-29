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
pub(crate) const UBER_FILE: &str = "Animori Uber - Official.filter";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pack {
    Base,
    Uber,
}
impl Pack {
    pub(crate) fn name(self) -> &'static str {
        match self { Self::Base => "Base", Self::Uber => "Uber" }
    }
    fn prefix(self) -> &'static str {
        match self { Self::Base => PREFIX, Self::Uber => "animori-uber-filter-v" }
    }
    fn asset(self) -> &'static str {
        match self { Self::Base => ASSET, Self::Uber => "Animori-Uber-Sound-Pack.json.gz" }
    }
    pub(crate) fn file(self) -> &'static str {
        match self { Self::Base => FILE, Self::Uber => UBER_FILE }
    }
    fn sound_root(self) -> &'static str {
        match self { Self::Base => SOUND_ROOT, Self::Uber => "AnimoriUberOfficialSounds" }
    }
    fn mark(self) -> &'static str {
        match self { Self::Base => MARK, Self::Uber => "# Animori Uber official release v" }
    }
}
const MAX_DOWNLOAD: usize = 20 * 1024 * 1024;
const MAX_EXPANDED: usize = 72 * 1024 * 1024;

#[derive(Deserialize, Serialize, Clone)]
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
fn prepare(b: Bundle, version: u32, pack: Pack) -> Result<(String, BTreeMap<String, Vec<u8>>)> {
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
    let mut filter = format!("{}{version}\n", pack.mark());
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
                    "{}{command} \"{}/v{version}/{name}\"{tail}",
                    &line[..indent], pack.sound_root()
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
fn install(root: &Path, version: u32, b: Bundle, pack: Pack) -> Result<PathBuf> {
    let (filter, sounds) = prepare(b, version, pack)?;
    plain(root, true)?;
    let target = root.join(pack.file());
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
                let v=std::str::from_utf8(&old)?.lines().next().and_then(|s|s.strip_prefix(pack.mark())).and_then(ver)
                    .with_context(|| format!("An unrelated filter already uses the name {}. Nothing was overwritten.", pack.file()))?;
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
        let base = root.join(pack.sound_root());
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
pub fn fetch_install(root: &Path, pack: Pack) -> Result<(u32, PathBuf)> {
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
        .filter_map(|r| Some((ver(r.tag_name.strip_prefix(pack.prefix())?)?, r)))
        .max_by_key(|(v, _)| *v)
        .context("No official filter pack has been published on GitHub yet.")?;
    let url = format!(
        "https://github.com/{REPO}/releases/download/{}/{}",
        r.tag_name, pack.asset()
    );
    ensure!(
        r.immutable
            && r.html_url == format!("https://github.com/{REPO}/releases/tag/{}", r.tag_name),
        "The official pack isn't verified on GitHub."
    );
    let mut assets = r
        .assets
        .iter()
        .filter(|a| a.name.eq_ignore_ascii_case(pack.asset()));
    let a = assets
        .next()
        .context("Official filter pack is missing from GitHub.")?;
    ensure!(
        assets.next().is_none()
            && a.name == pack.asset()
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
    Ok((v, install(root, v, b, pack)?))
}
/// Exercise the same anonymous download and installer used by the button.
pub fn public_health() -> Result<(), String> { public_health_pack(Pack::Base) }
pub fn public_health_pack(pack: Pack) -> Result<(), String> {
    (|| -> Result<()> {
        let target = tempfile::tempdir()?;
        let unrelated = target.path().join("Animori Base.filter");
        fs::write(&unrelated, b"Show\n")?;
        let (version, installed) = fetch_install(target.path(), pack)?;
        let before = fs::read(&installed)?;
        let input = crate::filter_workspace::Input::local(&installed)?;
        let tiers = input.tiers();
        ensure!(!tiers.is_empty(), "Installed filter has no recognized tier groups.");
        let audio = target.path().join(pack.sound_root()).join(format!("v{version}"));
        let count = fs::read_dir(audio)?.collect::<std::io::Result<Vec<_>>>()?.len();
        ensure!(count > 0, "No downloaded audio.");
        let (again, path) = fetch_install(target.path(), pack)?;
        ensure!(again == version && path == installed && fs::read(&path)? == before,
            "Repeat update did not preserve identical installed bytes.");
        ensure!(fs::read(&unrelated)? == b"Show\n", "A local filter was changed.");
        println!("Official {} filter v{version}: {count} MP3, {} named tiers; repeated update and unrelated filter verified.", pack.name(), tiers.len());
        Ok(())
    })().map_err(|e|e.to_string())
}

// Used only by the native fixture button test; never downloads or touches the live profile.
pub(crate) fn fixture_install(root: &Path, pack: Pack) -> Result<(u32, PathBuf)> {
    let bundle = Bundle {
        filter: "Show # tier: S\n  BaseType \"Divine Orb\"\n  CustomAlertSound \"Demo.mp3\" 80\n".into(),
        sounds: BTreeMap::from([("Demo.mp3".into(), b"ID3synthetic".to_vec())]),
    };
    Ok((1, install(root, 1, bundle, pack)?))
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
        let p = install(d.path(), 1, pack("DivineOrb.mp3"), Pack::Base).unwrap();
        assert!(
            fs::read_to_string(&p)
                .unwrap()
                .contains("AnimoriOfficialSounds/v1/divineorb.mp3")
        );
        assert_eq!(install(d.path(), 2, pack("divineorb.MP3"), Pack::Base).unwrap(), p);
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
        assert!(install(d.path(), 1, pack("DivineOrb.mp3"), Pack::Base).is_err());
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
            assert!(install(d.path(), 1, pack(name), Pack::Base).is_err());
        }
        let mut b = pack("DivineOrb.mp3");
        b.filter.push_str("Import \"outside.filter\"\n");
        assert!(install(d.path(), 1, b, Pack::Base).is_err());
        fs::write(d.path().join(FILE), "Show\n").unwrap();
        assert!(install(d.path(), 1, pack("DivineOrb.mp3"), Pack::Base).is_err());
        assert_eq!(fs::read_to_string(d.path().join(FILE)).unwrap(), "Show\n");
    }
    #[test]
    fn variants_are_isolated_and_cannot_overwrite_each_other() {
        let d = tempfile::tempdir().unwrap();
        let base = install(d.path(), 3, pack("DivineOrb.mp3"), Pack::Base).unwrap();
        let before = fs::read(&base).unwrap();
        fs::write(d.path().join("Animori Uber.filter"), b"Show\n").unwrap();
        let mut uber = pack("DivineOrb.mp3");
        uber.sounds.insert("DivineOrb.mp3".into(), b"ID3different".to_vec());
        let path = install(d.path(), 1, uber.clone(), Pack::Uber).unwrap();
        assert_ne!(path, base);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# Animori Uber official release v1\n"));
        assert!(text.contains("AnimoriUberOfficialSounds/v1/divineorb.mp3"));
        assert_eq!(fs::read(d.path().join("AnimoriOfficialSounds/v3/divineorb.mp3")).unwrap(), b"ID3synthetic");
        assert_eq!(fs::read(d.path().join("AnimoriUberOfficialSounds/v1/divineorb.mp3")).unwrap(), b"ID3different");
        assert_eq!(fs::read(&base).unwrap(), before);
        assert_eq!(fs::read(d.path().join("Animori Uber.filter")).unwrap(), b"Show\n");
        assert_eq!(install(d.path(), 1, uber, Pack::Uber).unwrap(), path);
        fs::write(&path, b"Show\n").unwrap();
        assert!(install(d.path(), 2, pack("DivineOrb.mp3"), Pack::Uber).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"Show\n");
        assert_eq!(fs::read(&base).unwrap(), before);
    }

}
