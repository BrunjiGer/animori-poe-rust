use animori_filter::sha256 as hash;
use anyhow::{Context, Result, ensure};
use reqwest::{Url, blocking::Client, redirect::Policy};
use std::time::Duration;
pub(crate) const REPO: &str = "BrunjiGer/animori-poe-rust";
use flate2::read::GzDecoder;
use reqwest::header::LOCATION;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

pub(crate) const PREFIX: &str = "animori-sound-pack-v";
pub(crate) const ASSET: &str = "Animori-Sound-Pack.json.gz";
pub(crate) const FILE: &str = "Animori Sound Pack - Official.filter";
const SOUND_ROOT: &str = "AnimoriOfficialSounds";
const MARK: &str = "# Animori official release v";
pub(crate) const MAX_DOWNLOAD: usize = 20 * 1024 * 1024;
pub(crate) const MAX_EXPANDED: usize = 72 * 1024 * 1024;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Bundle {
    pub(crate) filter: String,
    pub(crate) sounds: BTreeMap<String, Vec<u8>>,
}
impl Bundle {
    pub(crate) fn from_gzip(bytes: &[u8]) -> Result<Self> {
        ensure!(
            (1..=MAX_DOWNLOAD).contains(&bytes.len()),
            "Invalid compressed pack size."
        );
        Ok(serde_json::from_slice(&bounded(
            GzDecoder::new(bytes),
            MAX_EXPANDED,
        )?)?)
    }

}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    draft: bool,
    immutable: bool,
    #[serde(default)]
    published_at: Option<chrono::DateTime<chrono::Utc>>,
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
pub(crate) fn test_install_public_fixture(root: &Path, version: u32, b: Bundle) -> Result<PathBuf> {
    install(root, version, b)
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
pub(crate) struct PublishedPack {
    pub(crate) version: u32,
    pub(crate) published_at: Option<chrono::DateTime<chrono::Utc>>,
    pub(crate) bytes: Vec<u8>,
    pub(crate) digest: String,
}

pub fn fetch_install(root: &Path) -> Result<(u32, PathBuf)> {
    let pack = current_public_pack()?
        .context("No official filter pack has been published on GitHub yet.")?;
    Ok((
        pack.version,
        install(root, pack.version, Bundle::from_gzip(&pack.bytes)?)?,
    ))
}

pub(crate) fn current_public_pack() -> Result<Option<PublishedPack>> {
    let client = http()?;
    // Keep the same numeric independent release channel used by existing
    // readers. One bounded anonymous list request; no account/session.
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
    let Some((v, release)) = releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| Some((ver(r.tag_name.strip_prefix(PREFIX)?)?, r)))
        .max_by_key(|(v, _)| *v)
    else {
        return Ok(None);
    };
    read_release(&client, v, release).map(Some)
}

fn read_release(client: &Client, v: u32, r: Release) -> Result<PublishedPack> {
    ensure!(
        !r.draft && r.tag_name == format!("{PREFIX}{v}"),
        "Unexpected official filter release."
    );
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
    Ok(PublishedPack {
        version: v,
        published_at: r.published_at,
        bytes,
        digest: digest.into(),
    })
}
/// Same reader as the Download button. Never targets the game's Documents folder.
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
            ensure!(sounds == 13 && before.len() == 27 && ids.contains(&"currency e"), "Unexpected official v1 audio or tier count.");
        }
        for required in ["currency s", "currency a", "currency b", "currency c", "currency d",
            "unique t1", "unique t2", "unique t3", "omens b", "emotions b",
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

pub fn download_check() -> Result<()> {
    let sandbox=tempfile::Builder::new().prefix("animori-pack-proof-").tempdir()?;
    let (version,path)=fetch_install(sandbox.path())?;
    ensure!(path.starts_with(sandbox.path()) && path.is_file(),"Missing filter");
    let content=fs::read_to_string(&path)?;
    let count=fs::read_dir(sandbox.path().join(SOUND_ROOT).join(format!("v{version}")))?.count();
    ensure!(count>0 && content.contains(MARK), "Missing sound files or version marker");
    println!("Official Sound Pack v{version}, installed in temporary sandbox, filter {} bytes, audio directory entries {count}, sha256 {}",content.len(),hash(content.as_bytes()));
    Ok(())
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
        pack.filter.push_str(
            "Show # tier: A\n  BaseType \"Exalted Orb\"\n  CustomAlertSound \"Demo.mp3\" 70\n",
        );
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

fn cdn(s: &str) -> Result<Url> {
    let u = Url::parse(s).context("Invalid GitHub download redirect.")?;
    ensure!(
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none()
            && matches!(
                u.host_str(),
                Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
            ),
        "Untrusted download redirect. Nothing was installed."
    );
    Ok(u)
}
fn http() -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(25))
        .connect_timeout(Duration::from_secs(7))
        .user_agent("AnimoriPoe-Official-Filter/1.9")
        .build()?)
}
fn bounded(mut data: impl std::io::Read, max: usize) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    data.by_ref().take((max + 1) as u64).read_to_end(&mut b)?;
    ensure!(b.len() <= max, "Response exceeds the expected size.");
    Ok(b)
}

#[cfg(test)]
#[test]
#[ignore = "requires the approved v1 and candidate v2 Sound Pack files"]
fn approved_pack_upgrade() -> Result<()> {
    use crate::filter_workspace::Input;
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let read = |var: &str| -> Result<Bundle> {
        let bytes = fs::read(std::env::var_os(var).context("Missing pack fixture")?)?;
        ensure!(bytes.len()<=MAX_DOWNLOAD, "Large archive");
        let data=bounded(GzDecoder::new(bytes.as_slice()), MAX_EXPANDED)?;
        Ok(serde_json::from_slice(&data)?)
    };
    let first = || read("ANIMORI_TEST_PACK_FIRST");
    let next = || read("ANIMORI_TEST_PACK_NEXT");
    let sounds=first()?.sounds;
    ensure!(sounds.len()==13 && sounds==next()?.sounds, "Sound payload differs");
    let old = install(root,1,first()?)?;
    let names = |file:&Path| -> Result<BTreeSet<String>> {
        Ok(Input::local(file)?.tiers().into_iter().map(|t| t.id).collect())
    };
    let original=names(&old)?;
    let profile=tempfile::tempdir()?;
    let sample=profile.path().join("currency-b.wav");
    fs::write(&sample,b"RIFF\x26\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\x02\x00\x00\x00\x00\x00")?;
    let mut work=crate::filter_workspace::Workspace::open(profile.path())?;
    let first_input=Input::local(&old)?;
    work.remember_source(&first_input)?;
    work.select_tier_sound(&first_input,"currency b",&sample)?;
    let chosen=work.tier_sound("currency b").context("v1 choice missing")?.to_owned();
    let managed=work.install(&first_input,root)?;
    let previous_copy=fs::read(&managed)?;
    let path=install(root,2,next()?)?;
    ensure!(fs::read(&managed)?==previous_copy);
    let upgraded=Input::local(&path)?;
    work.remember_source(&upgraded)?;
    ensure!(work.tier_sound("currency b")==Some(chosen.as_str()));
    work.install(&upgraded,root)?;
    ensure!(Input::local(&managed)?.tiers().iter().any(|t|t.id=="currency b" && t.sounds.iter().any(|s|s.ends_with(".wav"))));
    work.reset_tier_sound("currency b")?;
    work.install(&upgraded,root)?;
    ensure!(Input::local(&managed)?.tiers().iter().all(|t|t.sounds.iter().all(|s|!s.ends_with(".wav"))));

    let updated=names(&path)?;
    let filter=fs::read_to_string(&path)?;
    let count=filter.lines().filter(|l| matches!(l.split_whitespace().next(),Some("Show"|"Hide"|"Minimal"))).count();
    ensure!(path==old && count==552 && filter.starts_with(&format!("{MARK}2\n")));
    let refs=filter.matches(&format!("{SOUND_ROOT}/v2/")).count();
    ensure!(refs==15 && !filter.contains(&format!("{SOUND_ROOT}/v1/")));
    println!("v1 {} tiers, v2 {} tiers, {} rules, {} references, {} MP3. Removed: {:?}, added: {:?}",original.len(),updated.len(),count,refs,sounds.len(),original.difference(&updated).collect::<Vec<_>>(),updated.difference(&original).collect::<Vec<_>>());
    // FilterBlade 1.0.1a deliberately hides this group. Never synthesize an editable Show rule.
    ensure!(filter.lines().any(|l|l.starts_with("Hide ") && l.contains("$type->currency $tier->e ")));
    ensure!(original.len()==27 && updated.len()==26 && original.difference(&updated).collect::<Vec<_>>()==["currency e"]);
    for id in ["currency s", "currency a", "currency b", "currency c", "currency d", "unique t1", "unique t2", "unique t3","omens b","emotions b","catalysts b","essences b"] {
        ensure!(updated.contains(id), "Lost {id}");
    }
    for (name,data) in sounds {
        for version in ["v1","v2"] {
            ensure!(fs::read(root.join(SOUND_ROOT).join(version).join(&name))?==data);
        }
    }
    install(root,2,next()?)?;
    ensure!(install(root,1,first()?).is_err());
    ensure!(fs::read_to_string(&path)?==filter);
    fs::write(&path,"# unrelated user file")?;
    ensure!(install(root,2,next()?).is_err());
    ensure!(fs::read_to_string(&path)?=="# unrelated user file");
    Ok(())
}
