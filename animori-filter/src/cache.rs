//! One cache directory per authorized channel. Only immutable candidate blobs
//! are staged until accept; the sole switch is an atomic last-good pointer.
//! This does not identify, open, or install into a game directory.
use crate::{
    META_LIMIT, Package,
    filter::{FILTER_LIMIT, Preferences, Rendered, local_component, real_dir},
    github::Repository,
    review, sha256, stable,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const PREFS_LIMIT: usize = 128 * 1024;
const INDEX: &str = "last-good.json";
const PREFS: &str = "sounds.json";
const MAX_PREVIEW: usize = FILTER_LIMIT * 4 + 1024;
const CACHE_LOCK: &str = ".animori-filter.lock";

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
struct State {
    schema: u16,
    repo: String,
    current: String,
    previous: Option<String>,
    highest: String,
}

#[derive(Debug)]
pub struct Candidate {
    pub version: String,
    pub id: String,
    pub rendered: Rendered,
    pub diff: String,
    pub approval: String,
}

pub struct Store {
    dir: PathBuf,
    repo: Repository,
    _lock: File,
}

fn optional_local_file(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            local_component(path)?;
            ensure!(metadata.is_file(), "Not a regular file");
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

pub fn read_limited(path: &Path, limit: usize) -> Result<Vec<u8>> {
    ensure!(
        optional_local_file(path)?,
        "Missing file: {}",
        path.display()
    );
    let f = File::open(path)?;
    ensure!(
        f.metadata()?.len() <= limit as u64,
        "File too large: {}",
        path.display()
    );
    let mut buf = Vec::new();
    f.take(limit as u64 + 1).read_to_end(&mut buf)?;
    ensure!(buf.len() <= limit, "File too large");
    Ok(buf)
}

fn allowed_id(id: &str) -> Result<()> {
    ensure!(
        id.len() == 64
            && id
                .as_bytes()
                .iter()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "Invalid cache key"
    );
    Ok(())
}

/// Always write local bytes via a separate, exclusively-created file.
/// Existing immutable blobs or preview files are never repaired or replaced silently.
fn save(path: &Path, data: &[u8], replace: bool) -> Result<()> {
    let dir = path.parent().context("Missing workspace")?;
    real_dir(dir)?;
    if optional_local_file(path)? && !replace {
        ensure!(
            read_limited(path, data.len())? == data,
            "Conflicting existing file: {}",
            path.display()
        );
        return Ok(());
    }
    let mut f = NamedTempFile::new_in(dir)?;
    f.write_all(data)?;
    f.as_file().sync_all()?;
    if replace {
        f.persist(path)?;
    } else {
        f.persist_noclobber(path)?;
    }
    Ok(())
}

impl Store {
    pub fn open(dir: &Path, repo: Repository) -> Result<Self> {
        real_dir(dir)?;
        let lock = dir.join(CACHE_LOCK);
        optional_local_file(&lock)?;
        let handle = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock)?;
        handle.try_lock().context("Filter workspace already open")?;
        let store = Self {
            dir: dir.into(),
            repo,
            _lock: handle,
        };
        store.state()?;
        Ok(store)
    }

    fn state(&self) -> Result<Option<State>> {
        let path = self.dir.join(INDEX);
        if !optional_local_file(&path)? {
            return Ok(None);
        }
        let s: State = serde_json::from_slice(&read_limited(&path, META_LIMIT)?)?;
        ensure!(
            s.schema == 1 && s.repo == self.repo.as_str(),
            "Cache belongs to another channel or schema"
        );
        allowed_id(&s.current)?;
        if let Some(id) = &s.previous {
            allowed_id(id)?;
        }
        stable(&s.highest)?;
        Ok(Some(s))
    }

    fn prefs(&self) -> Result<Preferences> {
        let path = self.dir.join(PREFS);
        if !optional_local_file(&path)? {
            return Ok(Preferences::default());
        }
        Ok(serde_json::from_slice(&read_limited(&path, PREFS_LIMIT)?)?)
    }

    fn load(&self, id: &str) -> Result<Package> {
        allowed_id(id)?;
        let m = read_limited(&self.dir.join(format!("manifest-{id}.json")), META_LIMIT)?;
        ensure!(sha256(&m) == id, "Cached manifest hash mismatch");
        let f = read_limited(&self.dir.join(format!("rules-{id}.bin")), FILTER_LIMIT)?;
        Package::verify(&m, &f, None)
    }

    fn active(&self) -> Result<State> {
        self.state()?.context("No accepted filter is cached")
    }

    /// Used by the UI offline; no automatic recovery that hides a corrupt current version.
    pub fn current(&self) -> Result<(String, Rendered)> {
        let p = self.load(&self.active()?.current)?;
        let r = p.customize(&self.prefs()?)?;
        r.check_local_sounds(&self.dir)?;
        Ok((p.manifest().version.clone(), r))
    }

    /// A repeated check of the same tag is only a no-op if its contents match exactly.
    pub fn already_current(&self, p: &Package) -> Result<bool> {
        let Some(current) = self.state()? else {
            return Ok(false);
        };
        let old = self.load(&current.current)?;
        if p.manifest().version != old.manifest().version {
            return Ok(false);
        }
        ensure!(
            current.current == p.id(),
            "Release was replaced without a version bump"
        );
        Ok(true)
    }

    fn candidate(&self, p: &Package) -> Result<Candidate> {
        let old = self.state()?;
        let prefs = self.prefs()?;
        let mut old_text = String::new();
        if let Some(previous) = &old {
            ensure!(
                stable(&p.manifest().version)? > stable(&previous.highest)?,
                "Already accepted this version or a newer one"
            );
            old_text = self.load(&previous.current)?.customize(&prefs)?.text;
        }
        let rendered = p.customize(&prefs)?;
        let diff = review(old_text.as_bytes(), rendered.text.as_bytes())?;
        ensure!(diff.len() <= MAX_PREVIEW, "Diff over limit");
        let approval = sha256(&serde_json::to_vec(&(
            self.repo.as_str(),
            &old,
            p.id(),
            &prefs,
            sha256(rendered.text.as_bytes()),
        ))?);
        Ok(Candidate {
            version: p.manifest().version.clone(),
            id: p.id(),
            rendered,
            diff,
            approval,
        })
    }

    /// New blob + rendered preview are not accepted, and cannot change the last-good pointer.
    pub fn stage(&self, package: &Package) -> Result<Candidate> {
        let candidate = self.candidate(package)?;
        for sound in candidate
            .rendered
            .summary
            .required
            .iter()
            .chain(&candidate.rendered.summary.optional)
        {
            crate::filter::sound_path(&self.dir, sound)?;
        }
        let id = &candidate.id;
        save(
            &self.dir.join(format!("rules-{id}.bin")),
            package.bytes(),
            false,
        )?;
        save(
            &self.dir.join(format!("manifest-{id}.json")),
            package.manifest_bytes(),
            false,
        )?;
        save(
            &self
                .dir
                .join(format!("preview-{}.filter", candidate.approval)),
            candidate.rendered.text.as_bytes(),
            false,
        )?;
        save(
            &self
                .dir
                .join(format!("preview-{}.diff", candidate.approval)),
            candidate.diff.as_bytes(),
            false,
        )?;
        Ok(candidate)
    }

    pub fn accept(&self, id: &str, approval: &str) -> Result<String> {
        let p = self.load(id)?;
        let c = self.candidate(&p)?;
        ensure!(
            c.approval == approval,
            "Filter, sound preferences or baseline changed; review again"
        );
        ensure!(
            read_limited(
                &self.dir.join(format!("preview-{approval}.filter")),
                FILTER_LIMIT
            )? == c.rendered.text.as_bytes()
                && read_limited(
                    &self.dir.join(format!("preview-{approval}.diff")),
                    MAX_PREVIEW
                )? == c.diff.as_bytes(),
            "Reviewed preview or diff was changed"
        );
        c.rendered.check_local_sounds(&self.dir)?;
        let new = State {
            schema: 1,
            repo: self.repo.as_str().into(),
            current: id.into(),
            previous: self.state()?.map(|s| s.current),
            highest: c.version.clone(),
        };
        save(
            &self.dir.join(INDEX),
            &serde_json::to_vec_pretty(&new)?,
            true,
        )?;
        Ok(c.version)
    }

    /// Explicit rollback swaps the last two authenticated payload references.
    /// It does not lower the version floor or discard user sound preferences.
    pub fn rollback(&self) -> Result<String> {
        let mut s = self.active()?;
        let fallback = s.previous.take().context("No previous accepted version")?;
        let p = self.load(&fallback)?;
        p.customize(&self.prefs()?)?.check_local_sounds(&self.dir)?;
        s.previous = Some(s.current);
        s.current = fallback;
        save(&self.dir.join(INDEX), &serde_json::to_vec_pretty(&s)?, true)?;
        Ok(p.manifest().version.clone())
    }
}

/// The author solely supplies local exports. Only the two named assets in
/// the "assets" subdirectory belong in an independently approved release.
/// No automatic publishing, scraping, sound files or local preference upload.
pub fn prepare_export(dir: &Path, version: &str, old: &[u8], new: &[u8]) -> Result<String> {
    real_dir(dir)?;
    ensure!(
        dir.read_dir()?.next().is_none(),
        "Choose an empty author review directory"
    );
    ensure!(old.len() <= FILTER_LIMIT, "Baseline too large");
    let package = Package::prepare(version, new)?;
    let diff = review(old, new)?;
    ensure!(old != new, "No filter changes");
    let assets = dir.join("assets");
    fs::create_dir(&assets)?;
    save(&assets.join(crate::PAYLOAD), package.bytes(), false)?;
    save(
        &assets.join(crate::MANIFEST),
        package.manifest_bytes(),
        false,
    )?;
    save(&dir.join("review.diff"), diff.as_bytes(), false)?;
    save(
        &dir.join("review-sounds.json"),
        &serde_json::to_vec_pretty(&package.customize(&Preferences::default())?.summary)?,
        false,
    )?;
    Ok(package.id())
}
