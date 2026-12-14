//! Animori Filter. Pure Rust; no active game path or credentials.
pub mod filter;
use anyhow::{Context, Result, ensure};
use filter::{FILTER_LIMIT, Preferences, Rendered, render};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
pub const MANIFEST: &str = "animori-filter.json";
pub const PAYLOAD: &str = "Animori.filter";
pub const META_LIMIT: usize = 16 * 1024;
pub const LINEAGE: &str = "Ckaiba 1.0";
pub const PRODUCT: &str = "Animori Filter";

pub fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn stable(ver: &str) -> Result<Version> {
    let parsed = Version::parse(ver)?;
    ensure!(
        parsed.to_string() == ver && parsed.pre.is_empty() && parsed.build.is_empty(),
        "Only stable major.minor.patch versions"
    );
    Ok(parsed)
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: u16,
    pub product: String,
    pub game: String,
    pub lineage: String,
    pub version: String,
    pub filename: String,
    pub size: usize,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct Package {
    manifest: Manifest,
    meta: Vec<u8>,
    source: Vec<u8>,
}

impl Package {
    pub fn prepare(version: &str, source: &[u8]) -> Result<Self> {
        stable(version)?;
        let manifest = Manifest {
            schema: 1,
            product: PRODUCT.into(),
            game: "poe2".into(),
            lineage: LINEAGE.into(),
            version: version.into(),
            filename: PAYLOAD.into(),
            size: source.len(),
            sha256: sha256(source),
        };
        Self::verify(&serde_json::to_vec_pretty(&manifest)?, source, None)
    }

    pub fn verify(meta: &[u8], source: &[u8], expected_tag: Option<&str>) -> Result<Self> {
        ensure!(
            meta.len() <= META_LIMIT && source.len() <= FILTER_LIMIT,
            "Package over size limit"
        );
        let m: Manifest = serde_json::from_slice(meta)?;
        ensure!(
            m.schema == 1
                && m.product == PRODUCT
                && m.game == "poe2"
                && m.lineage == LINEAGE
                && m.filename == PAYLOAD,
            "Unexpected product, game, lineage, filename or schema"
        );
        stable(&m.version)?;
        ensure!(
            expected_tag.is_none_or(|s| s == format!("v{}", m.version)),
            "Tag does not match manifest"
        );
        ensure!(
            m.size == source.len() && m.sha256 == sha256(source),
            "Filter SHA-256 or size mismatch"
        );
        render(source, &Preferences::default()).context("Filter not self-contained")?;
        Ok(Self {
            manifest: m,
            meta: meta.to_vec(),
            source: source.to_vec(),
        })
    }
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    pub fn manifest_bytes(&self) -> &[u8] {
        &self.meta
    }
    pub fn bytes(&self) -> &[u8] {
        &self.source
    }
    pub fn id(&self) -> String {
        sha256(&self.meta)
    }
    pub fn customize(&self, prefs: &Preferences) -> Result<Rendered> {
        render(&self.source, prefs)
    }
}

/// Exact line count and a single changed range; avoid quadratic diff on large exports.
/// The two files are also available unchanged to a desktop diff viewer.
pub fn review(before: &[u8], after: &[u8]) -> Result<String> {
    for bytes in [before, after] {
        ensure!(
            bytes.len() <= FILTER_LIMIT && bytes.iter().filter(|&&c| c == b'\n').count() <= 300_000,
            "Review input too large"
        );
    }
    let old = std::str::from_utf8(before)?;
    let new = std::str::from_utf8(after)?;
    let mut out = format!(
        "Before SHA-256: {}\nAfter SHA-256: {}\n",
        sha256(before),
        sha256(after)
    );
    if before == after {
        out.push_str("No changes.\n");
        return Ok(out);
    }
    // Normalize only review display. The original source and approval hashes
    // still bind the exact release bytes, including CRLF and any BOM.
    let old = old.replace("\r\n", "\n");
    let new = new.replace("\r\n", "\n");
    if old == new {
        out.push_str("Only line endings changed. Original bytes differ.\n");
        return Ok(out);
    }
    let a = old.split_inclusive('\n').collect::<Vec<_>>();
    let b = new.split_inclusive('\n').collect::<Vec<_>>();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let old_part = &a[prefix..a.len() - suffix];
    let new_part = &b[prefix..b.len() - suffix];
    out.push_str(&format!(
        "--- previous\n+++ proposed\n@@ -{},{} +{},{} @@\n",
        prefix + 1,
        old_part.len(),
        prefix + 1,
        new_part.len()
    ));
    for (prefix, lines) in [('-', old_part), ('+', new_part)] {
        for line in lines {
            out.push(prefix);
            out.push_str(line);
            if !line.ends_with('\n') {
                out.push_str("\n\\ No newline at end of file\n");
            }
        }
    }
    Ok(out)
}

pub mod cache;
pub mod github;

#[doc(hidden)]
pub mod fixtures {
    pub const BEFORE: &[u8] = b"# Synthetic parser input only\nShow\n    Class == \"Currency\"\n    PlayAlertSound 1 150\n    CustomAlertSoundOptional \"Stash/Drop.mp3\" 180\n    SetFontSize 32\nHide\n    Rarity Normal\n";
    pub const AFTER: &[u8] = b"# Synthetic parser input only\nShow\n    Class == \"Currency\"\n    PlayAlertSound 1 150\n    CustomAlertSoundOptional \"Stash/Drop.mp3\" 180\n    SetFontSize 36\nHide\n    Rarity Normal\n";
    pub const PREFS: &[u8] =
        br#"{"sounds":{"Stash/Drop.mp3":{"local":"My Pack/Chime.wav","volume":85}}}"#;
}
