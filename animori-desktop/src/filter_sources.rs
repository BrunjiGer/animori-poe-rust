//! On-demand, bounded discovery under a user-selected Windows filter folder.
use super::*;
use std::{
    fs::{File, OpenOptions},
    io::Read,
    os::windows::fs::OpenOptionsExt,
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ,
    FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
};

const ENTRY_LIMIT: usize = 30_000;
const FILTER_LIMIT_COUNT: usize = 2048;
const DEPTH_LIMIT: usize = 64;
const CACHE_PROBE_LIMIT: usize = 64;
const HEADER_LIMIT: usize = 16 * 1024;
const REPARSE_POINT: u32 = 0x400;

#[derive(Debug, Clone)]
pub struct SourceEntry {
    pub path: PathBuf,
    pub relative: PathBuf,
    pub account_name: Option<String>,
}
impl SourceEntry {
    pub fn label(&self) -> String {
        let rel = self.relative.to_string_lossy();
        match &self.account_name {
            Some(name) => format!("{name} · {rel}"),
            None => rel.into_owned(),
        }
    }
}
#[derive(Debug, Default)]
pub struct SourceScan {
    pub root: PathBuf,
    pub files: Vec<SourceEntry>,
    pub inaccessible: usize,
    pub links: usize,
    pub limited: bool,
    pub rejected_cache: usize,
    visited: usize,
    checked_cache: usize,
}

fn open_real(path: &Path, directory: bool) -> Result<File> {
    let mut opts = OpenOptions::new();
    opts.access_mode(FILE_READ_ATTRIBUTES)
        // Deny rename/deletion while walking a verified branch.
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(
            FILE_FLAG_OPEN_REPARSE_POINT
                | if directory {
                    FILE_FLAG_BACKUP_SEMANTICS
                } else {
                    0
                },
        );
    if !directory {
        // FILE_GENERIC_READ supplies the actual contents for bounded cache
        // probes and opens. Ordinary path discovery doesn't open these files.
        opts.access_mode(FILE_GENERIC_READ);
    }
    let file = opts.open(path)?;
    let m = file.metadata()?;
    ensure!(
        m.file_attributes() & REPARSE_POINT == 0
            && if directory { m.is_dir() } else { m.is_file() },
        "Choose a regular local file or folder, not a link."
    );
    Ok(file)
}
fn pin_parents(path: &Path) -> Result<Vec<File>> {
    win_local_path(path)?;
    let mut parents: Vec<_> = path.ancestors().filter(|p| p.is_absolute()).collect();
    parents.reverse();
    parents.into_iter().map(|p| open_real(p, true)).collect()
}
pub(super) fn in_account_cache(path: &Path) -> bool {
    path.components()
        .any(|p| matches!(p, Component::Normal(p) if p.eq_ignore_ascii_case("OnlineFilters")))
}
fn cache_candidate(path: &Path) -> bool {
    path.parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n.eq_ignore_ascii_case("OnlineFilters"))
        && path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.len() == 8 && n.bytes().all(|b| b.is_ascii_alphanumeric()))
}
fn standalone(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("filter"))
}
fn cache_title(bytes: &[u8]) -> Option<String> {
    let bytes = &bytes[..bytes.len().min(HEADER_LIMIT)];
    if bytes.contains(&0) {
        return None;
    }
    let utf8 = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) if bytes.len() == HEADER_LIMIT && e.error_len().is_none() => {
            std::str::from_utf8(&bytes[..e.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    let mut lines = utf8.trim_start_matches('\u{feff}').lines();
    // The actual Windows cache starts with a format comment, then the three
    // fields in this order; never treat ordinary extensionless text as a filter.
    let preamble = lines.next()?;
    if !preamble.starts_with('#') || preamble.len() > 120 {
        return None;
    }
    let label = lines.next()?.strip_prefix("#name:")?.trim();
    let version = lines.next()?.strip_prefix("#version:")?.trim();
    if version.is_empty()
        || version.len() > 32
        || !version
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b"_./+:=-".contains(&ch))
        || lines.next()?.strip_prefix("#realm:")?.trim() != "poe2"
    {
        return None;
    }
    if label.is_empty()
        || label.chars().count() > 96
        || label.chars().any(|c| {
            c.is_control()
                || ('\u{202a}'..='\u{202e}').contains(&c)
                || ('\u{2066}'..='\u{2069}').contains(&c)
        })
    {
        return None;
    }
    let body = lines.any(|line| {
        let command = line.split('#').next().unwrap_or_default().trim_end();
        matches!(command, "Show" | "Hide" | "Minimal")
    });
    body.then(|| label.to_owned())
}

pub(super) fn read_source(path: &Path) -> Result<(Vec<u8>, Option<String>, PathBuf)> {
    win_local_path(path)?;
    let _pins = pin_parents(path.parent().context("Choose a file in a local folder")?)?;
    ensure!(
        standalone(path) || cache_candidate(path),
        "Choose a .filter file or a recognized account cache."
    );
    let input = open_real(path, false)?;
    let mut bytes = Vec::new();
    let canonical = fs::canonicalize(path)?;
    (&input)
        .take((FILTER_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= FILTER_LIMIT,
        "The filter exceeds the 8 MiB source limit."
    );
    let cache = if standalone(path) {
        None
    } else {
        Some(cache_title(&bytes).context("The account cache is not a recognized PoE 2 filter.")?)
    };
    Ok((bytes, cache, canonical))
}

pub fn list_source_filters(directory: &Path, stopped: &AtomicBool) -> Result<SourceScan> {
    let _pins = pin_parents(directory)?;
    let root = fs::canonicalize(directory)?;
    let mut scan = SourceScan {
        root: root.clone(),
        ..SourceScan::default()
    };
    walk(&root, &root, 0, stopped, &mut scan);
    scan.files.sort_by_cached_key(|entry| {
        (
            entry.relative.to_string_lossy().to_lowercase(),
            entry.relative.clone(),
        )
    });
    Ok(scan)
}

fn walk(root: &Path, path: &Path, depth: usize, stopped: &AtomicBool, result: &mut SourceScan) {
    if stopped.load(Ordering::Relaxed) {
        return;
    }
    if depth > DEPTH_LIMIT {
        result.limited = true;
        return;
    }
    let Ok(dir) = fs::read_dir(path) else {
        result.inaccessible += 1;
        return;
    };
    for entry in dir {
        if stopped.load(Ordering::Relaxed) {
            return;
        }
        if result.visited >= ENTRY_LIMIT || result.files.len() >= FILTER_LIMIT_COUNT {
            result.limited = true;
            return;
        }
        result.visited += 1;
        let Ok(entry) = entry else {
            result.inaccessible += 1;
            continue;
        };
        let p = entry.path();
        let Ok(relative) = p.strip_prefix(root) else {
            result.inaccessible += 1;
            continue;
        };
        let candidate = standalone(&p);
        let cached = cache_candidate(&p);
        let Ok(kind) = entry.file_type() else {
            result.inaccessible += 1;
            continue;
        };
        if kind.is_symlink() {
            result.links += 1;
            continue;
        }
        if !kind.is_dir() && !candidate && !cached {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&p) else {
            result.inaccessible += 1;
            continue;
        };
        if meta.file_attributes() & REPARSE_POINT != 0 {
            result.links += 1;
            continue;
        }
        if meta.is_dir() {
            // Keep this exact non-reparse branch alive while descending, and
            // never open a junction as an ordinary directory.
            if let Ok(_pin) = open_real(&p, true) {
                walk(root, &p, depth + 1, stopped, result);
            } else {
                result.inaccessible += 1;
            }
            continue;
        }
        if !meta.is_file() || entry.file_name().eq_ignore_ascii_case(MANAGED_FILE) {
            continue;
        }
        let account_name = if candidate {
            None
        } else if cached {
            if result.checked_cache >= CACHE_PROBE_LIMIT {
                result.limited = true;
                continue;
            }
            result.checked_cache += 1;
            let mut prefix = Vec::new();
            let read = open_real(&p, false).and_then(|file| {
                file.take(HEADER_LIMIT as u64).read_to_end(&mut prefix)?;
                Ok(())
            });
            if read.is_err() {
                result.inaccessible += 1;
                continue;
            }
            let Some(name) = cache_title(&prefix) else {
                result.rejected_cache += 1;
                continue;
            };
            Some(name)
        } else {
            continue;
        };
        result.files.push(SourceEntry {
            path: p.clone(),
            relative: relative.to_path_buf(),
            account_name,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_known_cache_envelope_with_a_rule_is_recognized() {
        let good =
            b"# File cache\r\n#name:Named release\r\n#version:1.0.0\r\n#realm:poe2\r\nShow # tag";
        assert_eq!(cache_title(good).as_deref(), Some("Named release"));
        assert!(cache_title(b"#name:Named release\nShow\n").is_none());
        assert!(
            cache_title(b"# File cache\n#name:Named release\n#version:1.0.0\n#realm:poe1\nShow\n")
                .is_none()
        );
        assert!(
            cache_title(
                b"# File cache\n#name:Named release\n#version:1.0.0\n#realm:poe2\n# Show\n"
            )
            .is_none()
        );
        assert!(
            cache_title(
                b"# File cache\n#name:Named release\n#version:1.0.0\n#realm:poe2\nShow\0\n"
            )
            .is_none()
        );
    }

    #[test]
    fn bounded_depth_reports_partial_and_keeps_ordinary_discoveries() {
        let dir = tempfile::tempdir().unwrap();
        let mut level = dir.path().to_path_buf();
        fs::write(level.join("Included.filter"), b"Show\n").unwrap();
        for _ in 0..=DEPTH_LIMIT {
            level.push("d");
            fs::create_dir(&level).unwrap();
        }
        fs::write(level.join("Deeper.filter"), b"Show\n").unwrap();
        let scan = list_source_filters(dir.path(), &AtomicBool::new(false)).unwrap();
        assert!(scan.limited);
        assert_eq!(scan.files.len(), 1);
        assert_eq!(scan.files[0].relative, PathBuf::from("Included.filter"));
        assert!(list_source_filters(&dir.path().join(".."), &AtomicBool::new(false)).is_err());
    }
}
