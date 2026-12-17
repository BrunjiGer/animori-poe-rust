#[path = "filter_sources.rs"]
mod sources;
#[path = "filter_tiers.rs"]
mod tiers;

/// Retain only annotations the shipped editor recognizes. These IDs carry
/// forward personal overrides without exposing any online cache comments.
pub(crate) fn validated_tier_comment(comment: &str) -> Option<String> {
    tiers::tier_id(comment).map(|label| format!("tier: {label}"))
}
pub use sources::{SourceEntry, SourceScan, list_source_filters};
#[allow(unused_imports)]
pub use tiers::TierRow;
// Native Filters workspace. No game path discovery or reload; all writes
// to a separately selected directory use one managed filename and verified bytes.
use animori_filter::{
    Package,
    cache::read_limited,
    filter::{FILTER_LIMIT, Override, Preferences, Rendered, checked_name, render, sound_path},
    github::Repository,
    review, sha256, stable,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::os::windows::fs::MetadataExt;
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf, Prefix},
    time::{SystemTime, UNIX_EPOCH},
};

pub const SOUND_PACK: &str = "Animori Sound Pack";
pub const MANAGED_FILE: &str = "Animori Sound Pack.filter";
const LEGACY_MANAGED_FILE: &str = "Animori Filter.filter";
const SOURCE_FOLDER_RECORD: &str = "source-folder.json";

const PROFILE_LIMIT: usize = 2 * 1024 * 1024;
const SOUND_LIMIT: usize = 16 * 1024 * 1024;
pub const FIXTURE_OLD: &[u8] = animori_filter::fixtures::BEFORE;
pub const FIXTURE_NEW: &[u8] = animori_filter::fixtures::AFTER;

fn win_local_path(path: &Path) -> Result<()> {
    ensure!(
        matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_) | Prefix::VerbatimDisk(_))),
        "Choose an absolute local Windows path, not a network or device path."
    );
    ensure!(
        path.is_absolute()
            && path.components().all(|x| match x {
                Component::CurDir | Component::ParentDir => false,
                Component::Normal(name) => !name.to_string_lossy().contains(':'),
                _ => true,
            }),
        "Relative paths, streams and traversal are not allowed."
    );
    Ok(())
}

fn no_link(path: &Path) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(path)?;
    ensure!(
        !m.file_type().is_symlink() && m.file_attributes() & 0x400 == 0,
        "Links and redirected folders are not allowed: {}",
        path.display()
    );
    Ok(m)
}

fn folder(path: &Path) -> Result<PathBuf> {
    win_local_path(path)?;
    // Reject links in any component before resolving the drive spelling.
    for p in path.ancestors() {
        if p.parent().is_none() && !p.is_absolute() {
            continue;
        }
        ensure!(no_link(p)?.is_dir(), "Not a folder: {}", p.display());
    }
    Ok(fs::canonicalize(path)?)
}

fn optional_file(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => {
            ensure!(
                no_link(path)?.is_file(),
                "Not a regular file: {}",
                path.display()
            );
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn saved_path(root: &Path, name: &str) -> PathBuf {
    root.join(name)
}
fn atomic_file(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let parent = path.parent().context("Invalid destination")?;
    folder(parent)?;
    if optional_file(path)? && !replace {
        bail!("A file already exists: {}", path.display())
    }
    let mut f = tempfile::NamedTempFile::new_in(parent)?;
    f.write_all(bytes)?;
    f.as_file().sync_all()?;
    if replace {
        f.persist(path)?;
    } else {
        f.persist_noclobber(path)?;
    }
    Ok(())
}
fn read_record<T: Default + DeserializeOwned>(path: &Path) -> Result<T> {
    if optional_file(path)? {
        Ok(serde_json::from_slice(&read_limited(path, PROFILE_LIMIT)?)
            .context("Filter settings/history could not be read")?)
    } else {
        Ok(T::default())
    }
}
fn safe_key(id: &str) -> Result<()> {
    ensure!(
        id.len() == 64
            && id
                .bytes()
                .all(|v| v.is_ascii_hexdigit() && !v.is_ascii_uppercase()),
        "Invalid SHA-256 key"
    );
    Ok(())
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub repository: String,
    pub check_when_open: bool,
    pub last_attempt: u64,
    pub destination: Option<PathBuf>,
    pub sounds: Preferences,
    sound_history: Vec<Preferences>,
    selected_source: Option<PathBuf>,
    tier_sounds: std::collections::BTreeMap<String, tiers::TierSound>,
    publications: Vec<Installed>,
    highest: BTreeMapVersion,
}
type BTreeMapVersion = std::collections::BTreeMap<String, PinnedRelease>;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PinnedRelease {
    version: String,
    source_sha256: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    pub folder: PathBuf,
    pub hash: String,
    pub label: String,
    pub at: u64,
}

#[derive(Clone)]
pub struct Input {
    bytes: Vec<u8>,
    pub label: String,
    pub version: Option<(Repository, String)>,
    pub source_path: Option<PathBuf>,
}
impl Input {
    pub fn local(path: &Path) -> Result<Self> {
        let (bytes, account_name, canonical) = sources::read_source(path)?;
        render(&bytes, &Preferences::default())?;
        let name = path
            .file_name()
            .context("Invalid filter name")?
            .to_string_lossy();
        Ok(Self {
            label: account_name.map_or_else(
                || format!("{name} (local)"),
                |n| format!("{n} (account cache)"),
            ),
            bytes,
            version: None,
            source_path: Some(canonical),
        })
    }

    pub fn downloaded(repo: Repository, p: Package) -> Self {
        let version = p.manifest().version.clone();
        Self {
            label: format!("v{version}"),
            bytes: p.bytes().to_vec(),
            version: Some((repo, version)),
            source_path: None,
        }
    }

    pub fn sample() -> Self {
        Self {
            bytes: FIXTURE_NEW.to_vec(),
            source_path: None,
            version: None,
            label: "Review fixture (local)".into(),
        }
    }

    /// Labels are taken from the actual rule blocks where feasible, not
    /// claimed market tiers. The original path is shown alongside the label.
    pub fn sound_meanings(&self) -> std::collections::BTreeMap<String, &'static str> {
        let mut meanings = std::collections::BTreeMap::new();
        let Ok(raw) = std::str::from_utf8(&self.bytes) else {
            return meanings;
        };
        let mut context = String::new();
        let mut sounds = Vec::<String>::new();
        fn finish(
            acc: &mut std::collections::BTreeMap<String, &'static str>,
            context: &mut String,
            sounds: &mut Vec<String>,
        ) {
            let hint = meaning(context);
            for sound in sounds.drain(..) {
                let label = if hint == "Other alert" {
                    meaning(&sound)
                } else {
                    hint
                };
                acc.entry(sound)
                    .and_modify(|old| {
                        if *old != label && label != "Other alert" {
                            *old = if *old == "Other alert" {
                                label
                            } else {
                                "Mixed alerts"
                            };
                        }
                    })
                    .or_insert(label);
            }
            context.clear();
        }
        for line in raw.lines() {
            let rule = line
                .trim_start_matches('\u{feff}')
                .split('#')
                .next()
                .unwrap_or("")
                .trim();
            let (cmd, rest) = rule.split_once(char::is_whitespace).unwrap_or((rule, ""));
            match cmd {
                "Show" | "Hide" | "Minimal" => finish(&mut meanings, &mut context, &mut sounds),
                "Class" | "BaseType" if context.len() < 4096 => {
                    context.push(' ');
                    context.extend(rest.chars().take(150));
                }
                "CustomAlertSound" | "CustomAlertSoundOptional" => {
                    let rest = rest.trim_start();
                    let path = rest
                        .strip_prefix('"')
                        .and_then(|r| r.split_once('"').map(|(x, _)| x))
                        .unwrap_or_else(|| rest.split_whitespace().next().unwrap_or(""));
                    if let Ok(name) = checked_name(path) {
                        sounds.push(name);
                    }
                }
                _ => {}
            }
        }
        finish(&mut meanings, &mut context, &mut sounds);
        meanings
    }

    pub fn original(&self) -> Result<Rendered> {
        render(&self.bytes, &Preferences::default())
    }
    pub fn styled(&self, prefs: &Preferences) -> Result<Rendered> {
        render(&self.bytes, prefs)
    }
    pub fn hash(&self) -> String {
        sha256(&self.bytes)
    }
}

pub struct Workspace {
    dir: PathBuf,
    pub profile: Profile,
}

impl Workspace {
    pub fn open(app_dir: &Path) -> Result<Self> {
        let parent = folder(app_dir)?;
        let dir = parent.join("Filters");
        match fs::create_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
        let dir = folder(&dir)?;
        let profile = read_record::<Profile>(&dir.join("profile.json"))?;
        ensure!(
            profile.publications.len() <= 32 && profile.sound_history.len() <= 16,
            "Filter history is over its limit"
        );
        Ok(Self { dir, profile })
    }

    pub fn source_folder(&self) -> Result<Option<PathBuf>> {
        // Separate record preserves on-disk compatibility with preview .9.
        read_record(&self.dir.join(SOURCE_FOLDER_RECORD))
    }

    pub fn set_source_folder(&self, path: Option<&Path>) -> Result<()> {
        let valid = path.map(folder).transpose()?;
        let bytes = serde_json::to_vec_pretty(&valid)?;
        atomic_file(&self.dir.join(SOURCE_FOLDER_RECORD), &bytes, true)
    }

    fn update(&mut self, p: Profile) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(&p)?;
        ensure!(bytes.len() <= PROFILE_LIMIT, "Filter profile is too large");
        atomic_file(&self.dir.join("profile.json"), &bytes, true)?;
        self.profile = p;
        Ok(())
    }

    pub fn configure(&mut self, name: &str, automatic: bool) -> Result<()> {
        let name = name.trim();
        if !name.is_empty() {
            Repository::parse(name)?;
        }
        ensure!(!automatic || !name.is_empty(), "Choose a repository first.");
        let mut p = self.profile.clone();
        if p.repository != name {
            p.last_attempt = 0;
        }
        p.repository = name.into();
        p.check_when_open = automatic;
        self.update(p)
    }

    pub fn mark_check(&mut self) -> Result<Repository> {
        let repo = Repository::parse(&self.profile.repository)?;
        ensure!(
            now().saturating_sub(self.profile.last_attempt) >= 30,
            "Wait 30 seconds before checking again."
        );
        let mut p = self.profile.clone();
        p.last_attempt = now();
        self.update(p)?;
        Ok(repo)
    }

    pub fn due_on_open(&self) -> bool {
        self.profile.check_when_open
            && !self.profile.repository.is_empty()
            && now().saturating_sub(self.profile.last_attempt) >= 86400
    }

    pub fn current(&self) -> Option<&Installed> {
        let dir = self.profile.destination.as_ref()?;
        self.profile
            .publications
            .iter()
            .rev()
            .find(|r| &r.folder == dir)
    }

    fn current_in(&self, dir: &Path) -> Option<&Installed> {
        self.profile
            .publications
            .iter()
            .rev()
            .find(|r| r.folder == dir)
    }

    fn save_blob(&self, kind: &str, hash: &str, bytes: &[u8]) -> Result<()> {
        safe_key(hash)?;
        ensure!(sha256(bytes) == hash, "Invalid local archive bytes");
        let f = saved_path(&self.dir, &format!("{kind}-{hash}.bin"));
        if optional_file(&f)? {
            ensure!(
                read_limited(&f, SOUND_LIMIT)? == bytes,
                "Archived copy failed verification"
            );
            Ok(())
        } else {
            atomic_file(&f, bytes, false)
        }
    }

    fn blob(&self, kind: &str, hash: &str, limit: usize) -> Result<Vec<u8>> {
        safe_key(hash)?;
        let v = read_limited(&saved_path(&self.dir, &format!("{kind}-{hash}.bin")), limit)?;
        ensure!(sha256(&v) == hash, "Archived copy failed verification");
        Ok(v)
    }

    pub fn current_bytes(&self) -> Result<Option<Vec<u8>>> {
        let Some(r) = self.current() else {
            return Ok(None);
        };
        Ok(Some(self.blob("rules", &r.hash, FILTER_LIMIT)?))
    }

    pub fn diff(&self, input: &Input) -> Result<String> {
        let base = self.current_bytes()?.unwrap_or_default();
        let next = self.render_with_tiers(input)?;
        review(&base, next.text.as_bytes())
    }

    pub fn check_version(&self, input: &Input) -> Result<()> {
        if let Some((repo, version)) = &input.version {
            ensure!(
                repo.as_str() == self.profile.repository,
                "Feed changed after download. Check again."
            );
            if let Some(old) = self.profile.highest.get(repo.as_str()) {
                if stable(version)? < stable(&old.version)? {
                    bail!(
                        "Downloaded version is older than previously installed v{}",
                        old.version
                    );
                }
                if version == &old.version {
                    ensure!(
                        input.hash() == old.source_sha256,
                        "Release contents changed without a version bump"
                    );
                }
            }
        }
        Ok(())
    }

    pub fn select_sound(&mut self, input: &Input, key: &str, path: &Path) -> Result<String> {
        let orig = input.original()?;
        ensure!(
            orig.summary.required.contains(key) || orig.summary.optional.contains(key),
            "Select a sound event in this filter"
        );
        let pack = self.prepare_sound(path)?;
        let mut p = self.profile.clone();
        remember_sound(&mut p);
        let old = p.sounds.sounds.get(key).and_then(|x| x.volume);
        p.sounds.sounds.insert(
            key.into(),
            Override {
                local: Some(pack),
                volume: old,
            },
        );
        self.update(p)?;
        Ok(path
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("Local sound")
            .into())
    }

    fn prepare_sound(&self, path: &Path) -> Result<String> {
        win_local_path(path)?;
        folder(path.parent().context("Choose a local audio file")?)?;
        let bytes = read_limited(path, SOUND_LIMIT)?;
        let ext = path
            .extension()
            .and_then(|v| v.to_str())
            .context("Choose MP3, WAV or OGG")?
            .to_ascii_lowercase();
        let valid = match ext.as_str() {
            "wav" => bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE",
            "mp3" => {
                bytes.len() > 4
                    && (bytes.starts_with(b"ID3") || (bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0))
            }
            "ogg" => bytes.len() > 27 && bytes.starts_with(b"OggS"),
            _ => false,
        };
        ensure!(
            valid,
            "The selected file does not have a matching MP3, WAV or OGG header"
        );
        let hash = sha256(&bytes);
        self.save_blob("sound", &hash, &bytes)?;
        let pack = format!("AnimoriSounds/{hash}.{ext}");
        checked_name(&pack)?;
        Ok(pack)
    }

    pub fn original_sound(&mut self, key: &str) -> Result<()> {
        let mut p = self.profile.clone();
        if p.sounds.sounds.contains_key(key) {
            remember_sound(&mut p);
            p.sounds.sounds.remove(key);
            self.update(p)?;
        }
        Ok(())
    }

    pub fn undo_sound(&mut self) -> Result<()> {
        let mut p = self.profile.clone();
        p.sounds = p.sound_history.pop().context("No sound change to undo")?;
        self.update(p)
    }

    fn assert_destination(&self, desired: &Path) -> Result<PathBuf> {
        let d = folder(desired)?;
        ensure!(
            !sources::in_account_cache(&d),
            "The game's OnlineFilters cache is read-only. Choose a separate output folder."
        );
        ensure!(
            d.parent().is_some() && d != self.dir && !d.starts_with(&self.dir),
            "Choose a separate destination folder, not a drive root or app storage."
        );
        Ok(d)
    }

    pub fn install_target(&self, desired: &Path) -> Result<PathBuf> {
        let dir = self.assert_destination(desired)?;
        self.existing(&dir).map(|(path, _)| path)
    }

    fn existing(&self, dir: &Path) -> Result<(PathBuf, bool)> {
        let output = dir.join(MANAGED_FILE);
        let Some(record) = self.current_in(dir) else {
            ensure!(
                !optional_file(&output)?,
                "This Animori Sound Pack filename is already in use. Nothing was overwritten."
            );
            return Ok((output, false));
        };
        // Branding is not file migration. Recognize the old name only when it
        // matches the previously verified bytes, and continue using that exact
        // path so Windows/game selection and older versions stay compatible.
        let mut matched = None;
        for path in [output, dir.join(LEGACY_MANAGED_FILE)] {
            if optional_file(&path)? && sha256(&read_limited(&path, FILTER_LIMIT)?) == record.hash {
                ensure!(
                    matched.is_none(),
                    "Two copies match the managed filter. No file was changed."
                );
                matched = Some(path);
            }
        }
        Ok((matched.context(
            "The saved managed copy is missing or changed outside Animori. No file was changed."
        )?,true))
    }

    fn sounds_for(&self, r: &Rendered, dir: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>> {
        let mut files = Vec::new();
        let custom: std::collections::BTreeSet<_> = self
            .profile
            .sounds
            .sounds
            .values()
            .filter_map(|v| v.local.as_ref())
            .chain(self.profile.tier_sounds.values().map(|v| &v.package))
            .collect();
        for (required, list) in [(true, &r.summary.required), (false, &r.summary.optional)] {
            for name in list {
                let path = sound_path(dir, name)?;
                if custom.contains(name) {
                    let filename = name
                        .strip_prefix("AnimoriSounds/")
                        .context("Untrusted packaged sound path")?;
                    let (digest, _) = filename
                        .rsplit_once('.')
                        .context("Missing packaged sound extension")?;
                    if optional_file(&path)? {
                        ensure!(
                            sha256(&read_limited(&path, SOUND_LIMIT)?) == digest,
                            "Existing audio has different bytes; it was not overwritten"
                        );
                    } else {
                        files.push((path, self.blob("sound", digest, SOUND_LIMIT)?));
                    }
                } else if required {
                    ensure!(
                        optional_file(&path)? && fs::metadata(&path)?.len() > 0,
                        "Required audio missing from destination: {name}"
                    );
                }
            }
        }
        Ok(files)
    }

    pub fn install(&mut self, input: &Input, desired: &Path) -> Result<PathBuf> {
        self.check_version(input)?;
        let dir = self.assert_destination(desired)?;
        let (file, exists) = self.existing(&dir)?;
        if let Some(src) = &input.source_path {
            if exists {
                ensure!(
                    *src != fs::canonicalize(&file)?,
                    "Installing would overwrite the selected original .filter"
                );
            }
        }
        let r = self.render_with_tiers(input)?;
        let sound_files = self.sounds_for(&r, &dir)?;
        self.write_installed(
            dir,
            file,
            exists,
            r.text.as_bytes(),
            &input.label,
            sound_files,
            input
                .version
                .as_ref()
                .map(|(repo, version)| (repo, version, input.hash())),
        )
    }

    fn write_installed(
        &mut self,
        dir: PathBuf,
        file: PathBuf,
        exists: bool,
        bytes: &[u8],
        label: &str,
        sound_files: Vec<(PathBuf, Vec<u8>)>,
        rel: Option<(&Repository, &String, String)>,
    ) -> Result<PathBuf> {
        let hash = sha256(bytes);
        let mut p = self.profile.clone();
        if let Some((repo, v, hash)) = rel {
            p.highest.insert(
                repo.as_str().into(),
                PinnedRelease {
                    version: v.clone(),
                    source_sha256: hash,
                },
            );
        }
        p.destination = Some(dir.clone());
        self.save_blob("rules", &hash, bytes)?;
        if p.publications
            .last()
            .is_none_or(|r| r.folder != dir || r.hash != hash)
        {
            p.publications.push(Installed {
                folder: dir,
                hash: hash.clone(),
                label: label.into(),
                at: now(),
            });
            while p.publications.len() > 32 {
                p.publications.remove(0);
            }
        }
        // Save the proposed metadata separately before any user destination write.
        // No unsafe recovery after external file edits; a failed post-write save is explicit.
        let intent = serde_json::to_vec_pretty(&p)?;
        ensure!(intent.len() <= PROFILE_LIMIT, "Filter profile is too large");
        atomic_file(&self.dir.join("pending-profile.json"), &intent, true)?;
        for (path, content) in sound_files {
            let parent = path.parent().context("Missing audio destination")?;
            match fs::create_dir(parent) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
            folder(parent)?;
            atomic_file(&path, &content, false)?;
        }
        atomic_file(&file, bytes, exists)?;
        self.update(p).context("The output was written but the profile could not be committed; no later automatic overwrite will occur")?;
        Ok(file)
    }

    pub fn rollback(&mut self) -> Result<PathBuf> {
        let current = self
            .current()
            .cloned()
            .context("No managed filter is installed")?;
        let dir = self.assert_destination(&current.folder)?;
        let (file, exists) = self.existing(&dir)?;
        let prior = self
            .profile
            .publications
            .iter()
            .rev()
            .find(|r| r.folder == dir && r.hash != current.hash)
            .cloned()
            .context("No earlier installation in this folder")?;
        let bytes = self.blob("rules", &prior.hash, FILTER_LIMIT)?;
        let r = render(&bytes, &Preferences::default())?;
        r.check_local_sounds(&dir)?;
        self.write_installed(dir, file, exists, &bytes, &prior.label, Vec::new(), None)
    }

    pub fn history(&self) -> String {
        let local = self
            .profile
            .publications
            .iter()
            .rev()
            .take(8)
            .map(|r| {
                let stamp = chrono::DateTime::from_timestamp(r.at as i64, 0)
                    .map(|t| t.format("%Y-%m-%d %H:%M UTC").to_string())
                    .unwrap_or_default();
                format!(
                    "{stamp}  |  {}  |  {}",
                    r.label,
                    &r.hash[..r.hash.len().min(8)]
                )
            })
            .collect::<Vec<_>>()
            .join("\r\n");
        let sounds = &self.profile.sounds.sounds;
        let mut log = format!(
            "INSTALLED FILTERS\n{}\n\nSOUND PROFILE\n{} active local overrides",
            if local.is_empty() {
                "No managed installation."
            } else {
                &local
            },
            sounds.len()
        );
        for (event, choice) in sounds.iter().take(12) {
            log.push_str(&format!(
                "\n{} — {}: {}",
                meaning(event),
                event,
                if choice.local.is_some() {
                    "local audio"
                } else {
                    "original audio"
                }
            ));
        }
        for (idx, before) in self.profile.sound_history.iter().rev().take(8).enumerate() {
            let after = if idx == 0 {
                &self.profile.sounds
            } else {
                &self.profile.sound_history[self.profile.sound_history.len() - idx]
            };
            let events: std::collections::BTreeSet<_> =
                before.sounds.keys().chain(after.sounds.keys()).collect();
            let changed = events
                .into_iter()
                .filter(|k| before.sounds.get(*k) != after.sounds.get(*k))
                .collect::<Vec<_>>();
            if !changed.is_empty() {
                log.push_str(&format!(
                    "\nChange {} back: {}",
                    idx + 1,
                    changed
                        .iter()
                        .map(|n| n.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        }
        log
    }
}

fn remember_sound(p: &mut Profile) {
    p.sound_history.push(p.sounds.clone());
    if p.sound_history.len() > 16 {
        p.sound_history.remove(0);
    }
}

pub fn meaning(path: &str) -> &'static str {
    let name = path.to_ascii_lowercase();
    if ["mirror", "divine", "t0", "top tier", "exceptional"]
        .iter()
        .any(|s| name.contains(s))
    {
        "High-value alert"
    } else if ["currency", "chaos", "exalt", "orb", "gold"]
        .iter()
        .any(|s| name.contains(s))
    {
        "Currency"
    } else if ["unique", "gear", "weapon", "armor", "armour"]
        .iter()
        .any(|s| name.contains(s))
    {
        "Equipment"
    } else if ["map", "waystone", "tablet", "boss"]
        .iter()
        .any(|s| name.contains(s))
    {
        "Endgame / access"
    } else if ["gem", "quality", "craft", "essence", "rune"]
        .iter()
        .any(|s| name.contains(s))
    {
        "Crafting / upgrades"
    } else {
        "Other alert"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, PathBuf, Workspace) {
        let root = tempfile::tempdir().unwrap();
        let dest = root.path().join("FixtureDestination");
        fs::create_dir(&dest).unwrap();
        let ws = Workspace::open(root.path()).unwrap();
        (root, dest, ws)
    }

    #[test]
    fn installed_old_name_updates_in_place_and_new_uses_sound_pack_name() {
        let profile = tempfile::tempdir().unwrap();
        let legacy = tempfile::tempdir().unwrap();
        let fresh = tempfile::tempdir().unwrap();
        let source_dir = tempfile::tempdir().unwrap();
        let source = source_dir.path().join("My Original.filter");
        fs::write(&source, b"Show\n    Rarity Rare\n").unwrap();
        let selected = Input::local(&source).unwrap();
        let mut w = Workspace::open(profile.path()).unwrap();
        w.remember_source(&selected).unwrap();
        let output = w.install(&selected, legacy.path()).unwrap();
        assert_eq!(output.file_name().unwrap(), MANAGED_FILE);
        let legacy_file = output.parent().unwrap().join(LEGACY_MANAGED_FILE);
        fs::rename(&output, &legacy_file).unwrap();
        fs::write(&source, b"Show\n    Rarity Unique\n").unwrap();
        let refreshed = Input::local(&source).unwrap();
        let mut w = Workspace::open(profile.path()).unwrap();
        assert_eq!(w.source_path(), selected.source_path.as_deref());
        assert_eq!(w.install_target(legacy.path()).unwrap(), legacy_file);
        assert_eq!(w.install(&refreshed, legacy.path()).unwrap(), legacy_file);
        assert!(!output.exists());
        assert_eq!(fs::read(&source).unwrap(), b"Show\n    Rarity Unique\n");
        assert_eq!(w.rollback().unwrap(), legacy_file);
        assert!(!output.exists());
        assert!(
            w.install(&refreshed, fresh.path())
                .unwrap()
                .ends_with(MANAGED_FILE)
        );
    }
    #[test]
    fn unmanaged_and_modified_filters_are_not_overwritten() {
        let (_root, dest, mut ws) = fixture();
        let foreign = dest.join(MANAGED_FILE);
        fs::write(&foreign, b"Existing active filter").unwrap();
        assert!(ws.install(&Input::sample(), &dest).is_err());
        assert_eq!(fs::read(&foreign).unwrap(), b"Existing active filter");
        let clean = dest.join("Clean");
        fs::create_dir(&clean).unwrap();
        let installed = ws.install(&Input::sample(), &clean).unwrap();
        assert_eq!(fs::read(&installed).unwrap(), FIXTURE_NEW);
        assert!(
            ws.install(&Input::local(&installed).unwrap(), &clean)
                .is_err()
        );
        fs::write(&installed, b"Externally modified").unwrap();
        assert!(ws.install(&Input::sample(), &clean).is_err());
        assert!(ws.rollback().is_err());
        assert_eq!(fs::read(installed).unwrap(), b"Externally modified");
    }

    #[test]
    fn mandatory_sound_and_invalid_selected_audio_cannot_activate_filter() {
        let (root, dest, mut ws) = fixture();
        let src = root.path().join("needs.filter");
        fs::write(&src, b"Show\n    CustomAlertSound \"Required.wav\" 100\n").unwrap();
        let input = Input::local(&src).unwrap();
        assert!(ws.install(&input, &dest).is_err());
        assert!(!dest.join(MANAGED_FILE).exists());
        let audio = root.path().join("wrong.wav");
        fs::write(&audio, b"MZ fake file").unwrap();
        assert!(ws.select_sound(&input, "Required.wav", &audio).is_err());
        assert!(ws.profile.sounds.sounds.is_empty());
        assert!(ws.install(&input, &dest).is_err());
        assert!(!dest.join("AnimoriSounds").exists());
    }

    #[test]
    fn update_channel_is_optional_and_downgrade_refused() {
        let (root, dest, mut ws) = fixture();
        assert!(!ws.due_on_open());
        assert!(ws.mark_check().is_err());
        assert!(ws.configure("https://untrusted.example/a", true).is_err());
        let repo = Repository::parse("fixture-owner/dedicated-filters").unwrap();
        ws.configure(repo.as_str(), false).unwrap();
        let new = Input::downloaded(
            repo.clone(),
            Package::prepare("1.1.0", FIXTURE_NEW).unwrap(),
        );
        let old = Input::downloaded(
            repo.clone(),
            Package::prepare("1.0.0", FIXTURE_OLD).unwrap(),
        );
        let source = ws.install(&new, &dest).unwrap();
        drop(ws);
        let mut reopened = Workspace::open(root.path()).unwrap();
        assert!(reopened.install(&old, &dest).is_err());
        let replacement = Input::downloaded(repo, Package::prepare("1.1.0", FIXTURE_OLD).unwrap());
        assert!(reopened.install(&replacement, &dest).is_err());
        assert_eq!(fs::read(source).unwrap(), FIXTURE_NEW);
    }
}
