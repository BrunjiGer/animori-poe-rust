#![allow(unsafe_op_in_unsafe_fn)]
// Public distribution. No API tokens; trust the pinned GitHub repository's
// immutable release metadata delivered under TLS. No game files are installed.
use anyhow::{Context, Result, ensure};
use reqwest::{Url, blocking::Client, header::LOCATION, redirect::Policy};
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
pub const TAG_PREFIX: &str = "v1.9.0-preview.";
pub const REPO: &str = "BrunjiGer/animori-poe-rust";
pub const APP_ASSET: &str = "AnimoriPoe-App-win-x64.exe";
pub const LAUNCHER: &str = "AnimoriPoe.exe";
const MAX_APP: usize = 24 * 1024 * 1024;
const MAX_META: usize = 512 * 1024;
const CREATE_NO_WINDOW: u32 = 0x08000000;
const REPARSE_POINT: u32 = 0x400;
const STATE: &str = "release-state.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Payload {
    pub tag: String,
    pub size: usize,
    pub sha256: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    active: Payload,
    previous: Option<Payload>,
    highest: u32,
}
#[derive(Deserialize)]
struct ListedRelease {
    tag_name: String,
    html_url: String,
    draft: bool,
    prerelease: bool,
    immutable: bool,
    assets: Vec<ListedAsset>,
}
#[derive(Deserialize)]
struct ListedAsset {
    name: String,
    state: String,
    browser_download_url: String,
    size: usize,
    digest: Option<String>,
}
#[derive(Debug)]
pub struct Update {
    pub payload: Payload,
    url: String,
}

pub fn revision(tag: &str) -> Option<u32> {
    let n = tag.strip_prefix(TAG_PREFIX)?;
    let v = n.parse::<u32>().ok()?;
    (v > 0 && v.to_string() == n).then_some(v)
}
pub(crate) fn hash(b: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(64);
    for &x in digest(&SHA256, b).as_ref() {
        let _ = write!(s, "{x:02x}");
    }
    s
}
fn valid(p: &Payload) -> bool {
    revision(&p.tag).is_some()
        && (1..=MAX_APP).contains(&p.size)
        && p.sha256.len() == 64
        && p.sha256
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
}
fn valid_state(s: &State) -> bool {
    valid(&s.active)
        && revision(&s.active.tag).is_some_and(|n| n <= s.highest)
        && s.previous.as_ref().is_none_or(|p| {
            valid(p)
                && p != &s.active
                && revision(&p.tag).is_some_and(|n| n < revision(&s.active.tag).unwrap())
        })
}
fn update_url(tag: &str) -> String {
    format!("https://github.com/{REPO}/releases/download/{tag}/{APP_ASSET}")
}
fn hash_matches(p: &Payload, bytes: &[u8]) -> bool {
    valid(p) && bytes.len() == p.size && hash(bytes) == p.sha256
}
fn executable(bytes: &[u8]) -> bool {
    let Some(offset) = bytes.get(60..64) else {
        return false;
    };
    let offset = u32::from_le_bytes(offset.try_into().unwrap()) as usize;
    bytes.starts_with(b"MZ")
        && bytes.get(offset..offset.saturating_add(6)) == Some(b"PE\0\0\x64\x86")
}
pub fn revision_available(meta: &[u8], highest: u32) -> Result<Option<Update>> {
    ensure!(meta.len() <= MAX_META, "GitHub metadata too large.");
    let releases: Vec<ListedRelease> =
        serde_json::from_slice(meta).context("Invalid GitHub release metadata.")?;
    let Some(r) = releases
        .into_iter()
        .filter(|r| !r.draft && r.prerelease)
        .filter_map(|r| revision(&r.tag_name).map(|n| (n, r)))
        .filter(|(n, _)| *n > highest)
        .max_by_key(|(n, _)| *n)
        .map(|(_, r)| r)
    else {
        return Ok(None);
    };
    ensure!(
        r.immutable,
        "This release is not immutable on GitHub. Nothing was downloaded."
    );
    ensure!(
        r.html_url == format!("https://github.com/{REPO}/releases/tag/{}", r.tag_name),
        "The release points to the wrong GitHub repository."
    );
    let mut candidates = r
        .assets
        .iter()
        .filter(|a| a.name.eq_ignore_ascii_case(APP_ASSET));
    let a = candidates
        .next()
        .context("Release does not carry the update asset.")?;
    let url = update_url(&r.tag_name);
    ensure!(
        candidates.next().is_none()
            && a.name == APP_ASSET
            && a.state == "uploaded"
            && a.browser_download_url == url,
        "Release asset does not match the pinned filename and URL."
    );
    let hash = a
        .digest
        .as_deref()
        .and_then(|v| v.strip_prefix("sha256:"))
        .context("GitHub published no SHA-256. Nothing was downloaded.")?;
    let p = Payload {
        tag: r.tag_name,
        size: a.size,
        sha256: hash.into(),
    };
    ensure!(valid(&p), "Invalid release size or digest.");
    Ok(Some(Update { payload: p, url }))
}
pub(crate) fn cdn(s: &str) -> Result<Url> {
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
pub(crate) fn http() -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(25))
        .connect_timeout(Duration::from_secs(7))
        .user_agent("AnimoriPoe-Public-Updater/1.9")
        .build()?)
}
pub(crate) fn bounded(mut data: impl Read, max: usize) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    data.by_ref().take((max + 1) as u64).read_to_end(&mut b)?;
    ensure!(b.len() <= max, "Response exceeds the expected size.");
    Ok(b)
}
pub fn check(root: &Path) -> Result<Option<Update>> {
    let state = load(root)?.context("App is not installed.")?;
    check_after(state.highest)
}
/// Explicit read-only channel check, without any installation path or download.
pub fn check_after(highest: u32) -> Result<Option<Update>> {
    let r = http()?
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases?per_page=25"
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
    revision_available(&bounded(r, MAX_META)?, highest)
}
pub fn download(u: &Update) -> Result<Vec<u8>> {
    let client = http()?;
    let mut r = client.get(&u.url).send().map_err(|e| e.without_url())?;
    if r.status().is_redirection() {
        let loc = r
            .headers()
            .get(LOCATION)
            .context("GitHub did not return a download target.")?
            .to_str()?;
        r = client.get(cdn(loc)?).send().map_err(|e| e.without_url())?;
    }
    ensure!(
        r.status().is_success(),
        "GitHub download failed (HTTP {}).",
        r.status().as_u16()
    );
    if let Some(size) = r.content_length() {
        ensure!(
            size == u.payload.size as u64,
            "GitHub reported the wrong asset size."
        );
    }
    let b = bounded(r, u.payload.size)?;
    ensure!(
        hash_matches(&u.payload, &b),
        "Download failed SHA-256 or size verification."
    );
    Ok(b)
}
pub fn home() -> Result<PathBuf> {
    let root = PathBuf::from(
        std::env::var_os("LOCALAPPDATA").context("Windows LOCALAPPDATA was not found.")?,
    );
    ensure!(root.is_absolute(), "Invalid user application path.");
    Ok(root.join("Programs").join("AnimoriPoe"))
}
fn plain(path: &Path, dir: bool) -> Result<()> {
    let m = fs::symlink_metadata(path).context("Missing installation file or folder.")?;
    ensure!(
        m.file_attributes() & REPARSE_POINT == 0 && if dir { m.is_dir() } else { m.is_file() },
        "Installation path is not a regular file or folder."
    );
    Ok(())
}
fn ensure_dir(path: &Path) -> Result<()> {
    if let Err(e) = fs::create_dir(path) {
        if e.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(e.into());
        }
    }
    plain(path, true)
}
fn prepare(root: &Path) -> Result<()> {
    let p = root
        .parent()
        .context("Missing application parent directory.")?;
    plain(p.parent().context("Missing user data directory.")?, true)?;
    ensure_dir(p)?;
    ensure_dir(root)
}
fn read_bounded(path: &Path, max: usize) -> Result<Vec<u8>> {
    plain(path, false)?;
    bounded(fs::File::open(path)?, max)
}
fn load(root: &Path) -> Result<Option<State>> {
    plain(root, true)?;
    let path = root.join(STATE);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
        Ok(_) => {
            let s: State = serde_json::from_slice(&read_bounded(&path, 4096)?)?;
            ensure!(valid_state(&s), "Install state was not recognized.");
            Ok(Some(s))
        }
    }
}
fn acquire(root: &Path) -> Result<fs::File> {
    plain(root, true)?;
    let path = root.join("update.lock");
    match fs::symlink_metadata(&path) {
        Ok(_) => plain(&path, false)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(path)
        .context("Another copy is checking or installing an update.")
}
fn persist(root: &Path, s: &State) -> Result<()> {
    ensure!(valid_state(s), "Invalid release state.");
    let mut f = tempfile::NamedTempFile::new_in(root)?;
    f.write_all(&serde_json::to_vec(s)?)?;
    f.as_file().sync_all()?;
    let dest = root.join(STATE);
    if fs::symlink_metadata(&dest).is_ok() {
        plain(&dest, false)?;
    }
    f.persist(dest).map_err(|e| e.error)?;
    Ok(())
}
fn path(root: &Path, p: &Payload) -> Result<PathBuf> {
    ensure!(valid(p), "Invalid app metadata.");
    let versions = root.join("versions");
    plain(&versions, true)?;
    let folder = versions.join(&p.tag);
    plain(&folder, true)?;
    let exe = folder.join(APP_ASSET);
    ensure!(
        hash_matches(p, &read_bounded(&exe, p.size)?),
        "The installed app no longer matches its recorded digest."
    );
    Ok(exe)
}
fn verify_exe(exe: &Path, tag: &str) -> Result<()> {
    let status = Command::new(exe)
        .arg("--distribution-health")
        .arg(tag)
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    ensure!(
        status.success(),
        "The verified update does not match its release tag or could not start."
    );
    Ok(())
}
fn stage(root: &Path, p: &Payload, bytes: &[u8]) -> Result<()> {
    ensure!(
        hash_matches(p, bytes) && executable(bytes),
        "Release file is not the exact expected Windows x64 application."
    );
    let versions = root.join("versions");
    ensure_dir(&versions)?;
    let folder = versions.join(&p.tag);
    ensure_dir(&folder)?;
    let dest = folder.join(APP_ASSET);
    match fs::symlink_metadata(&dest) {
        Ok(_) => {
            verify_exe(&path(root, p)?, &p.tag)?;
            return Ok(());
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    let mut f = tempfile::Builder::new()
        .suffix(".exe")
        .tempfile_in(&folder)?;
    f.write_all(bytes)?;
    f.as_file().sync_all()?;
    f.persist_noclobber(&dest).map_err(|e| e.error)?;
    verify_exe(&path(root, p)?, &p.tag)?;
    Ok(())
}
pub fn install(root: &Path, p: &Payload, bytes: &[u8], installer: &Path) -> Result<String> {
    prepare(root)?;
    let _guard = acquire(root)?;
    if let Some(s) = load(root)? {
        path(root, &s.active)?;
        return Ok(s.active.tag);
    }
    let installer = read_bounded(installer, MAX_APP * 2)?;
    let exe = root.join(LAUNCHER);
    stage(root, p, bytes)?;
    if !exe.exists() {
        let mut f = tempfile::Builder::new().suffix(".exe").tempfile_in(root)?;
        f.write_all(&installer)?;
        f.as_file().sync_all()?;
        f.persist_noclobber(&exe).map_err(|e| e.error)?;
    } else {
        ensure!(
            read_bounded(&exe, MAX_APP * 2)? == installer,
            "An unknown launcher already uses the install path."
        );
    }
    persist(
        root,
        &State {
            active: p.clone(),
            previous: None,
            highest: revision(&p.tag).unwrap(),
        },
    )?;
    Ok(p.tag.clone())
}
pub fn apply(root: &Path, u: &Update, bytes: &[u8]) -> Result<String> {
    let _guard = acquire(root)?;
    let old = load(root)?.context("App is not installed.")?;
    let n = revision(&u.payload.tag).context("Invalid release tag.")?;
    ensure!(
        n > old.highest,
        "This release is not newer than the installed release history."
    );
    path(root, &old.active)?;
    stage(root, &u.payload, bytes)?;
    persist(
        root,
        &State {
            active: u.payload.clone(),
            previous: Some(old.active),
            highest: n,
        },
    )?;
    Ok(u.payload.tag.clone())
}
pub fn rollback(root: &Path) -> Result<String> {
    let _guard = acquire(root)?;
    let s = load(root)?.context("App is not installed.")?;
    let old = s
        .previous
        .context("No previous verified installation is available.")?;
    verify_exe(&path(root, &old)?, &old.tag)?;
    persist(
        root,
        &State {
            active: old.clone(),
            previous: None,
            highest: s.highest,
        },
    )?;
    Ok(old.tag)
}
pub fn verify_running(root: &Path, p: &Path, tag: &str) -> bool {
    load(root).is_ok_and(|s| {
        s.is_some_and(|s| s.active.tag == tag && path(root, &s.active).is_ok_and(|x| same(&x, p)))
    })
}
pub fn same(a: &Path, b: &Path) -> bool {
    a.canonicalize()
        .ok()
        .zip(b.canonicalize().ok())
        .is_some_and(|(a, b)| a == b)
}
pub fn installed_launcher() -> Option<PathBuf> {
    let p = home().ok()?;
    if !verify_running(
        &p,
        &std::env::current_exe().ok()?,
        option_env!("ANIMORI_RELEASE_TAG")?,
    ) {
        return None;
    }
    let launcher = p.join(LAUNCHER);
    plain(&launcher, false).is_ok().then_some(launcher)
}
pub fn previous_tag(root: &Path) -> Result<Option<String>> {
    let state = load(root)?.context("App is not installed.")?;
    if let Some(old) = state.previous {
        path(root, &old)?;
        return Ok(Some(old.tag));
    }
    Ok(None)
}
pub fn highest(root: &Path) -> Result<u32> {
    Ok(load(root)?.context("App is not installed.")?.highest)
}
pub fn active(root: &Path) -> Result<String> {
    let state = load(root)?.context("App is not installed.")?;
    verify_exe(&path(root, &state.active)?, &state.active.tag)?;
    Ok(state.active.tag)
}
pub fn launch(root: &Path) -> Result<()> {
    let state = load(root)?.context("App is not installed.")?;
    Command::new(path(root, &state.active)?)
        .arg("--public-run")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    fn release(tag: &str, immutable: bool, bytes: &[u8]) -> Value {
        json!({"tag_name":tag,"html_url":format!("https://github.com/{REPO}/releases/tag/{tag}"),
          "draft":false,"prerelease":true,"immutable":immutable,"assets":[{"name":APP_ASSET,"state":"uploaded",
          "browser_download_url":update_url(tag),"size":bytes.len(),"digest":format!("sha256:{}",hash(bytes))}]})
    }
    fn parse(j: Value, n: u32) -> Result<Option<Update>> {
        revision_available(&serde_json::to_vec(&j)?, n)
    }
    #[test]
    fn update_metadata_is_fail_closed_and_newer() {
        let new = release("v1.9.0-preview.23", true, b"fixture");
        let old = release("v1.9.0-preview.22", true, b"fixture old");
        assert_eq!(
            parse(json!([old, new]), 22).unwrap().unwrap().payload.tag,
            "v1.9.0-preview.23"
        );
        assert!(parse(json!([new]), 23).unwrap().is_none());
        assert!(parse(json!([release("v1.9.0-preview.24", false, b"fixture")]), 23).is_err());
        assert!(revision("v1.9.0-preview.024").is_none());
        assert!(revision("v1.9.0-preview.22/../../").is_none());
        assert!(revision("v1.9.0").is_none());
        for (field, value) in [
            ("name", "animoripoe-app-win-x64.exe"),
            ("state", "processing"),
            ("browser_download_url", "https://evil.invalid/foo"),
            ("digest", "sha256:wrong"),
        ] {
            let mut r = new.clone();
            r["assets"][0][field] = json!(value);
            assert!(parse(json!([r]), 22).is_err());
        }
        let mut r = new.clone();
        r["assets"]
            .as_array_mut()
            .unwrap()
            .push(new["assets"][0].clone());
        assert!(parse(json!([r]), 22).is_err());
        let u = parse(json!([new]), 22).unwrap().unwrap();
        assert!(!hash_matches(&u.payload, b"tamper!"));
        assert!(hash_matches(&u.payload, b"fixture"));
        for addr in [
            "http://release-assets.githubusercontent.com/",
            "https://foo@release-assets.githubusercontent.com/",
            "https://release-assets.githubusercontent.com.evil.invalid/foo",
            "https://release-assets.githubusercontent.com:444/foo",
            "https://127.0.0.1/foo",
        ] {
            assert!(cdn(addr).is_err());
        }
        assert!(cdn("https://release-assets.githubusercontent.com/foo?x=1").is_ok());
    }
}
