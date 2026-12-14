//! Explicit user-triggered, read-only GET. No OAuth, session cookies, arbitrary
//! asset names, background polling, raw branch, hosted mirror or executable.
use crate::{MANIFEST, META_LIMIT, PAYLOAD, Package, filter::FILTER_LIMIT, sha256, stable};
use anyhow::{Context, Result, ensure};
use reqwest::{
    Url,
    blocking::{Client, Response},
    redirect::Policy,
};
use serde::Deserialize;
use std::{io::Read, time::Duration};

const RELEASE_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository(String);

impl Repository {
    pub fn parse(s: &str) -> Result<Self> {
        let (owner, repo) = s
            .split_once('/')
            .context("Configure a dedicated public GitHub OWNER/REPO")?;
        ensure!(
            !owner.is_empty()
                && owner.len() <= 39
                && !owner.starts_with('-')
                && !owner.ends_with('-')
                && owner
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !repo.is_empty()
                && repo.len() <= 100
                && !repo.starts_with('.')
                && !repo.ends_with('.')
                && repo
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)),
            "Invalid repository. Expected OWNER/REPO"
        );
        Ok(Self(s.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn latest_url(&self) -> String {
        format!("https://api.github.com/repos/{}/releases/latest", self.0)
    }
    pub fn download(&self) -> Result<Package> {
        let http = Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(25))
            .user_agent(concat!("Animori-Filter/", env!("CARGO_PKG_VERSION")))
            .build()?;
        let response = http
            .get(self.latest_url())
            .header("Accept", "application/vnd.github+json")
            .send()
            .context("GitHub unreachable. Offline filter remains available.")?;
        let release = read_capped(response, RELEASE_LIMIT)?;
        self.from_release(&release, |url, limit| {
            let mut response = http.get(url).send().map_err(|e| e.without_url())?;
            // GitHub serves release attachments through one signed CDN redirect.
            // Never follow a URL from a filter manifest or send local data.
            if response.status().is_redirection() {
                let location = response
                    .headers()
                    .get("Location")
                    .context("Missing GitHub asset target")?
                    .to_str()?;
                let target = validate_cdn(location)?;
                response = http.get(target).send().map_err(|e| e.without_url())?;
            }
            read_capped(response, limit)
        })
    }

    pub fn from_release<F>(&self, release: &[u8], mut get: F) -> Result<Package>
    where
        F: FnMut(&str, usize) -> Result<Vec<u8>>,
    {
        ensure!(release.len() <= RELEASE_LIMIT, "Oversized release response");
        let r: Release = serde_json::from_slice(release)?;
        ensure!(!r.draft && !r.prerelease, "Only public stable releases");
        stable(
            r.tag_name
                .strip_prefix('v')
                .context("Expected vX.Y.Z release")?,
        )?;
        let asset = |name: &str, limit: usize| -> Result<&Asset> {
            let mut candidates = r
                .assets
                .iter()
                .filter(|a| a.name.eq_ignore_ascii_case(name));
            let a = candidates
                .next()
                .with_context(|| format!("Release missing {name}"))?;
            ensure!(
                candidates.next().is_none() && a.name == name && a.state == "uploaded",
                "Duplicate or incomplete asset: {name}"
            );
            let url = format!(
                "https://github.com/{}/releases/download/{}/{}",
                self.0, r.tag_name, name
            );
            ensure!(
                a.browser_download_url == url,
                "Wrong repository, tag or asset URL"
            );
            ensure!(
                (1..=limit).contains(&a.size),
                "Bad declared length for {name}"
            );
            let digest = a
                .digest
                .as_deref()
                .and_then(|d| d.strip_prefix("sha256:"))
                .context("GitHub asset digest required")?;
            ensure!(
                digest.len() == 64
                    && digest
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
                "Invalid digest"
            );
            Ok(a)
        };
        let meta = asset(MANIFEST, META_LIMIT)?;
        let data = asset(PAYLOAD, FILTER_LIMIT)?;
        let mut checked = |a: &Asset| -> Result<Vec<u8>> {
            let bytes = get(&a.browser_download_url, a.size)?;
            ensure!(
                bytes.len() == a.size
                    && a.digest.as_deref() == Some(&format!("sha256:{}", sha256(&bytes))),
                "GitHub digest or size mismatch: {}",
                a.name
            );
            Ok(bytes)
        };
        let m = checked(meta)?;
        let payload = checked(data)?;
        Package::verify(&m, &payload, Some(&r.tag_name))
    }
}

fn read_capped(response: Response, limit: usize) -> Result<Vec<u8>> {
    ensure!(
        response.status().as_u16() == 200,
        "GitHub returned HTTP {}. Last-good version not changed.",
        response.status().as_u16()
    );
    ensure!(
        response.content_length().is_none_or(|n| n <= limit as u64),
        "Oversized HTTP response"
    );
    let mut data = Vec::new();
    response.take(limit as u64 + 1).read_to_end(&mut data)?;
    ensure!(data.len() <= limit, "Oversized HTTP response");
    Ok(data)
}

fn validate_cdn(s: &str) -> Result<Url> {
    let u = Url::parse(s)?;
    ensure!(
        u.scheme() == "https"
            && u.port_or_known_default() == Some(443)
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none()
            && matches!(
                u.host_str(),
                Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
            ),
        "Unsupported GitHub asset redirect"
    );
    Ok(u)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: usize,
    digest: Option<String>,
    browser_download_url: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lock_down_redirect() {
        assert!(validate_cdn("https://release-assets.githubusercontent.com/x?s=1").is_ok());
        for bad in [
            "file:///C:/Windows",
            "https://objects.githubusercontent.com.evil.example/u",
            "http://objects.githubusercontent.com/file",
            "https://user@release-assets.githubusercontent.com/file",
            "https://objects.githubusercontent.com:9000/file",
            "https://127.0.0.1/test",
        ] {
            assert!(validate_cdn(bad).is_err());
        }
    }
}
