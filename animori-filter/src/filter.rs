//! Inspect the subset with external-file implications. This is not GGG's parser.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

pub const FILTER_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    /// Keys are the custom sound names in the author's original file.
    /// Missing files with mandatory directives prevent staging for use.
    #[serde(default)]
    pub sounds: BTreeMap<String, Override>,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Override {
    pub local: Option<String>,
    pub volume: Option<u16>,
}

#[derive(Default, Debug, Serialize, PartialEq, Eq)]
pub struct Summary {
    pub show: usize,
    pub hide: usize,
    pub minimal: usize,
    pub required: BTreeSet<String>,
    pub optional: BTreeSet<String>,
    pub unused_overrides: BTreeSet<String>,
}

#[derive(Debug)]
pub struct Rendered {
    pub text: String,
    pub summary: Summary,
}

pub(crate) fn local_component(path: &Path) -> Result<()> {
    let m = fs::symlink_metadata(path)?;
    ensure!(
        !m.file_type().is_symlink(),
        "Link not allowed: {}",
        path.display()
    );
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            m.file_attributes() & 0x400 == 0,
            "Reparse point not allowed: {}",
            path.display()
        );
    }
    Ok(())
}

pub(crate) fn real_dir(path: &Path) -> Result<()> {
    ensure!(path.is_absolute(), "Expected absolute directory");
    for component in path.ancestors() {
        local_component(component)?;
    }
    ensure!(path.is_dir(), "Expected directory");
    Ok(())
}

/// Accept only a conservative, portable subset of Windows sound paths.
/// No drive prefixes, UNC, ADS streams, device names, empty names, or traversal.
pub fn checked_name(s: &str) -> Result<String> {
    let s = s.replace('\\', "/");
    ensure!(
        s.len() <= 190 && s.split('/').count() <= 5,
        "Sound path too long"
    );
    for name in s.split('/') {
        ensure!(
            !name.is_empty()
                && name.len() <= 120
                && name.trim() == name
                && !name.starts_with('.')
                && !name.ends_with('.')
                && name
                    .chars()
                    .all(|ch| ch.is_alphanumeric() || " ._()-".contains(ch)),
            "Non-portable sound path: {s:?}"
        );
        let stem = name
            .split('.')
            .next()
            .unwrap()
            .trim_end()
            .to_ascii_uppercase();
        ensure!(
            !matches!(stem.as_str(), "CON" | "AUX" | "NUL" | "PRN" | "CLOCK$")
                && !["COM", "LPT"].iter().any(|p| {
                    stem.strip_prefix(p)
                        .is_some_and(|v| v.chars().count() == 1 && v.chars().all(char::is_numeric))
                }),
            "Reserved Windows device: {s:?}"
        );
    }
    let ext = s.rsplit('.').next().unwrap().to_ascii_lowercase();
    ensure!(
        s.contains('.') && matches!(ext.as_str(), "mp3" | "wav" | "ogg"),
        "Unsupported sound file: {s:?}"
    );
    Ok(s)
}

/// Never unpack, download or overwrite a sound file. Even missing optional
/// references must first be checked against unsafe directories.
pub fn sound_path(root: &Path, name: &str) -> Result<PathBuf> {
    let name = checked_name(name)?;
    real_dir(root)?;
    let mut p = root.to_path_buf();
    for segment in name.split('/') {
        p = p.join(segment);
        match fs::symlink_metadata(&p) {
            Ok(_) => local_component(&p)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        }
    }
    ensure!(
        !p.try_exists()? || p.is_file(),
        "Sound is not a normal file: {name}"
    );
    Ok(p)
}

impl Rendered {
    pub fn check_local_sounds(&self, root: &Path) -> Result<Vec<String>> {
        real_dir(root)?;
        let mut missing = Vec::new();
        for (required, names) in [
            (true, &self.summary.required),
            (false, &self.summary.optional),
        ] {
            for name in names {
                let p = sound_path(root, name)?;
                if !p.try_exists()? || p.metadata()?.len() == 0 {
                    ensure!(!required, "Required local sound missing or empty: {name}");
                    missing.push(name.clone());
                }
            }
        }
        Ok(missing)
    }
}

fn validate_text(bytes: &[u8]) -> Result<&str> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= FILTER_LIMIT,
        "Filter size out of bounds"
    );
    let text = std::str::from_utf8(bytes).context("Expected UTF-8 FilterBlade export")?;
    ensure!(
        !text
            .strip_prefix('\u{feff}')
            .unwrap_or(text)
            .contains('\u{feff}'),
        "Embedded BOM"
    );
    for line in text.split_inclusive('\n') {
        let body = line
            .strip_suffix("\r\n")
            .or_else(|| line.strip_suffix('\n'))
            .unwrap_or(line);
        ensure!(
            body.len() <= 65536
                && body.chars().all(|c| (c == '\t' || !c.is_control())
                    && !matches!(c, '\u{2028}' | '\u{2029}' | '\u{0085}')),
            "Unsupported line ending, control character or long line"
        );
    }
    Ok(text)
}

fn parse_sound(args: &str) -> Result<(&str, Option<u16>)> {
    let args = args.trim();
    let (path, rest) = if let Some(tail) = args.strip_prefix('"') {
        let (path, rest) = tail.split_once('"').context("Unclosed sound name")?;
        ensure!(
            rest.is_empty() || rest.starts_with(char::is_whitespace),
            "Unexpected content after sound name"
        );
        (path, rest)
    } else {
        args.split_once(char::is_whitespace).unwrap_or((args, ""))
    };
    let volume = if rest.trim().is_empty() {
        None
    } else {
        ensure!(
            rest.trim().bytes().all(|x| x.is_ascii_digit()),
            "Bad volume"
        );
        let v: u16 = rest.trim().parse()?;
        ensure!(v <= 300, "Volume exceeds 300");
        Some(v)
    };
    Ok((path, volume))
}

pub fn render(bytes: &[u8], prefs: &Preferences) -> Result<Rendered> {
    let input = validate_text(bytes)?;
    let mut out = String::with_capacity(input.len());
    let mut summary = Summary::default();
    for (k, v) in &prefs.sounds {
        ensure!(checked_name(k)? == *k, "Use / in sound-map keys");
        if let Some(name) = &v.local {
            checked_name(name)?;
        }
        ensure!(v.volume.is_none_or(|n| n <= 300), "Volume exceeds 300");
        summary.unused_overrides.insert(k.clone());
    }
    ensure!(prefs.sounds.len() <= 1024, "Too many sound overrides");
    let mut seen = false;
    for (i, line) in input.split_inclusive('\n').enumerate() {
        let body = line
            .strip_suffix("\r\n")
            .or_else(|| line.strip_suffix('\n'))
            .unwrap_or(line);
        let body_no_bom = body.trim_start_matches('\u{feff}');
        let rule = body_no_bom
            .split_once('#')
            .map(|(r, _)| r)
            .unwrap_or(body_no_bom)
            .trim();
        if rule.is_empty() {
            out.push_str(line);
            continue;
        }
        let (cmd, args) = rule.split_once(char::is_whitespace).unwrap_or((rule, ""));
        ensure!(
            !cmd.to_ascii_lowercase().starts_with("import"),
            "Imports are not self-contained, line {}",
            i + 1
        );
        if matches!(cmd, "Show" | "Hide" | "Minimal") {
            ensure!(
                args.is_empty(),
                "Unexpected block header arguments on line {}",
                i + 1
            );
            seen = true;
            match cmd {
                "Show" => summary.show += 1,
                "Hide" => summary.hide += 1,
                _ => summary.minimal += 1,
            };
        }
        ensure!(
            seen,
            "Expected a Show, Hide or Minimal header at line {}",
            i + 1
        );
        if !cmd.to_ascii_lowercase().starts_with("customalertsound") {
            out.push_str(line);
            continue;
        }
        ensure!(
            matches!(cmd, "CustomAlertSound" | "CustomAlertSoundOptional"),
            "Unknown sound directive at line {}",
            i + 1
        );
        let (raw, original_volume) =
            parse_sound(args).with_context(|| format!("Bad sound at line {}", i + 1))?;
        if raw.eq_ignore_ascii_case("None") {
            out.push_str(line);
            continue;
        }
        let name = checked_name(raw).with_context(|| format!("Unsafe sound at line {}", i + 1))?;
        ensure!(
            summary.required.len() + summary.optional.len() < 1024,
            "Too many unique sounds"
        );
        let mapped = prefs.sounds.get(&name);
        let dest = checked_name(mapped.and_then(|o| o.local.as_deref()).unwrap_or(&name))?;
        summary.unused_overrides.remove(&name);
        if cmd == "CustomAlertSound" {
            summary.required.insert(dest.clone());
        } else {
            summary.optional.insert(dest.clone());
        }
        if let Some(v) = mapped {
            let start = body.find(rule).context("Missing sound rule")?;
            out.push_str(&line[..start]);
            out.push_str(cmd);
            out.push_str(" \"");
            out.push_str(&dest);
            out.push('"');
            if let Some(n) = v.volume.or(original_volume) {
                out.push_str(&format!(" {n}"))
            }
            out.push_str(&line[start + rule.len()..]);
        } else {
            out.push_str(line);
        }
        if out.len() > FILTER_LIMIT {
            bail!("Customized filter too large");
        }
    }
    ensure!(
        seen && summary.show > 0,
        "Refusing empty or hide-only filter"
    );
    ensure!(out.len() <= FILTER_LIMIT, "Customized filter too large");
    summary.optional.retain(|n| !summary.required.contains(n));
    Ok(Rendered { text: out, summary })
}
