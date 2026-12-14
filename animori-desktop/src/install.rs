//! A per-user, separately installed Native Preview. No networking and no
//! changes to legacy WPF install/journal. Manifest SHA256 comes from a trusted
//! separate release source, never accepted only because it came in the bundle.
use ring::digest::{Context, SHA256};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{ffi::OsStrExt, fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, GetLastError,
        HANDLE,
    },
    Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        MoveFileExW,
    },
    System::{
        Registry::*,
        Threading::{CREATE_NO_WINDOW, CreateMutexW, ReleaseMutex},
    },
};

const LAUNCHER: &str = "AnimoriPoe-NativeLauncher.exe";
const APP: &str = "AnimoriPoe-NativePreview.exe";
const MANIFEST: &str = "package.json";
const STATE: &str = "active.json";
const MAX_FILE: u64 = 75 * 1024 * 1024;
const MAX_MANIFEST: u64 = 32 * 1024;
const STARTUP_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const STARTUP_NAME: &str = "Animori Poe Native Preview";

fn fail(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}
fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}
pub fn default_root() -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or_else(|| fail("LOCALAPPDATA not set"))?;
    Ok(PathBuf::from(local)
        .join("Programs")
        .join("AnimoriPoeNativePreview"))
}
fn hex(value: &[u8]) -> String {
    value.iter().map(|i| format!("{i:02x}")).collect()
}
fn digest(data: &[u8]) -> String {
    hex(ring::digest::digest(&SHA256, data).as_ref())
}
fn nonce() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}
fn sha_format(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn version_format(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_digit())
        && !s.ends_with('.')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.'))
}

fn stat(path: &Path, dir: bool) -> io::Result<fs::Metadata> {
    let m = fs::symlink_metadata(path)?;
    if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (dir && !m.is_dir())
        || (!dir && !m.is_file())
    {
        return Err(fail(format!(
            "Not a normal {}: {}",
            if dir { "directory" } else { "file" },
            path.display()
        )));
    }
    Ok(m)
}
fn bounded(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    if stat(path, false)?.len() > limit {
        return Err(fail("Oversized manifest or state"));
    }
    let mut b = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut b)?;
    if b.len() as u64 > limit {
        return Err(fail("Oversized manifest or state"));
    }
    Ok(b)
}
fn parse<T: DeserializeOwned>(b: &[u8]) -> io::Result<T> {
    serde_json::from_slice(b.strip_prefix(&[239, 187, 191]).unwrap_or(b)).map_err(io::Error::other)
}

#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Version {
    release: String,
    revision: u64,
    sha256: String,
}
impl Version {
    fn check(&self) -> io::Result<()> {
        if !version_format(&self.release) || self.revision == 0 || !sha_format(&self.sha256) {
            return Err(fail("Invalid release or checksum in release selection"));
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    active: Version,
    previous: Option<Version>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    release: String,
    revision: u64,
    files: Vec<Entry>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: String,
    sha256: String,
    bytes: u64,
}

// Fixed inventory only. A manifest cannot add arbitrary paths, ADS, links,
// shell hooks, shortcuts, executables or files outside the staging directory.
const INVENTORY: &str = ""; // no production asset manifest in source preview
fn required() -> impl Iterator<Item = &'static str> {
    INVENTORY.lines().filter(|s| !s.is_empty())
}
fn read_manifest(dir: &Path, expected: &str) -> io::Result<(Manifest, Vec<u8>, Version)> {
    if INVENTORY.is_empty() {
        return Err(fail(
            "Installation is not available from this source-only preview",
        ));
    }
    if !sha_format(expected) {
        return Err(fail("Provide a trusted 64-digit SHA-256 of package.json"));
    }
    stat(dir, true)?;
    let b = bounded(&dir.join(MANIFEST), MAX_MANIFEST)?;
    let got = digest(&b);
    if !got.eq_ignore_ascii_case(expected) {
        return Err(fail("Manifest does not match the approved SHA-256"));
    }
    let manifest: Manifest = parse(&b)?;
    let version = Version {
        release: manifest.release.clone(),
        revision: manifest.revision,
        sha256: got,
    };
    version.check()?;
    let names: std::collections::HashSet<_> =
        manifest.files.iter().map(|f| f.path.as_str()).collect();
    if manifest.format != 1
        || names.len() != manifest.files.len()
        || names != required().collect()
        || manifest
            .files
            .iter()
            .any(|f| f.bytes == 0 || f.bytes > MAX_FILE || !sha_format(&f.sha256))
    {
        return Err(fail(
            "Release does not have the expected exact non-executable resource inventory",
        ));
    }
    Ok((manifest, b, version))
}
fn checked_file(dir: &Path, entry: &Entry, dest: Option<&Path>) -> io::Result<()> {
    let p = dir.join(&entry.path);
    if entry.path.starts_with("recognition/") {
        stat(&dir.join("recognition"), true)?;
        if entry.path.starts_with("recognition/ritual/") {
            stat(&dir.join("recognition/ritual"), true)?;
        }
    }
    if stat(&p, false)?.len() != entry.bytes {
        return Err(fail(format!("Unexpected size for {}", entry.path)));
    }
    let mut file = File::open(&p)?.take(entry.bytes + 1);
    let mut sink = dest
        .map(|d| {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(d.join(&entry.path))
        })
        .transpose()?;
    let mut h = Context::new(&SHA256);
    let mut total = 0u64;
    let mut b = [0; 64 * 1024];
    loop {
        let n = file.read(&mut b)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
        if let Some(out) = sink.as_mut() {
            out.write_all(&b[..n])?;
        }
        total += n as u64;
    }
    if total != entry.bytes || !hex(h.finish().as_ref()).eq_ignore_ascii_case(&entry.sha256) {
        return Err(fail(format!(
            "Content verification failed for {}",
            entry.path
        )));
    }
    if let Some(out) = sink.as_mut() {
        out.sync_all()?;
    }
    Ok(())
}
fn check_release(root: &Path, v: &Version) -> io::Result<PathBuf> {
    v.check()?;
    let versions = root.join("versions");
    stat(&versions, true)?;
    let dir = versions.join(&v.release);
    let (manifest, _, actual) = read_manifest(&dir, &v.sha256)?;
    if actual != *v {
        return Err(fail("Activation pointer does not match package identity"));
    }
    for entry in &manifest.files {
        checked_file(&dir, entry, None)?;
    }
    Ok(dir)
}
fn state(root: &Path) -> io::Result<Option<State>> {
    match bounded(&root.join(STATE), MAX_MANIFEST) {
        Ok(b) => {
            let result: State = parse(&b)?;
            result.active.check()?;
            if let Some(prev) = &result.previous {
                prev.check()?;
            }
            Ok(Some(result))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}
fn move_file(from: &Path, to: &Path, replace: bool) -> io::Result<()> {
    let f = wide(from.as_os_str());
    let t = wide(to.as_os_str());
    let flags = MOVEFILE_WRITE_THROUGH
        | if replace {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
    if unsafe { MoveFileExW(f.as_ptr(), t.as_ptr(), flags) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
fn activate(root: &Path, selection: &State) -> io::Result<()> {
    let to = root.join(STATE);
    if to.try_exists()? {
        stat(&to, false)?;
    }
    let part = root.join(format!("active-{}.part", nonce()));
    let b = serde_json::to_vec_pretty(selection).map_err(io::Error::other)?;
    put(&part, &b)?;
    if let Err(e) = move_file(&part, &to, true) {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    Ok(())
}
struct Lock(HANDLE);
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}
fn lock(root: &Path) -> io::Result<Lock> {
    // Serializes apply/rollback for this user and directory; OS releases on crash.
    let name = format!(
        "Local\\AnimoriPoeInstall.{}",
        digest(
            fs::canonicalize(root)?
                .to_string_lossy()
                .to_lowercase()
                .as_bytes()
        )
    );
    let name = wide(OsStr::new(&name));
    let h = unsafe { CreateMutexW(null(), 1, name.as_ptr()) };
    let err = unsafe { GetLastError() };
    if h.is_null() {
        return Err(io::Error::from_raw_os_error(err as i32));
    }
    if err == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(h) };
        return Err(fail("Another package operation is running"));
    }
    Ok(Lock(h))
}
fn health(dir: &Path) -> io::Result<()> {
    let mut child = Command::new(dir.join(APP))
        .arg("--package-health")
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(fail(format!("Package health failed ({status})")))
            };
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(fail("Package did not pass health within 12 seconds"));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
fn stage(root: &Path, src: &Path, m: &Manifest, raw: &[u8], v: &Version) -> io::Result<()> {
    let versions = root.join("versions");
    let to = versions.join(&v.release);
    if to.try_exists()? {
        // Never replace a staged version. An identical orphan is safe to resume.
        return check_release(root, v).and_then(|d| health(&d));
    }
    let tmp = versions.join(format!(".stage-{}", nonce()));
    fs::create_dir(&tmp)?;
    let result = (|| {
        fs::create_dir(tmp.join("recognition"))?;
        fs::create_dir(tmp.join("recognition/ritual"))?;
        for entry in &m.files {
            checked_file(src, entry, Some(&tmp))?;
        }
        put(&tmp.join(MANIFEST), raw)?;
        for entry in &m.files {
            checked_file(&tmp, entry, None)?;
        }
        health(&tmp)?;
        move_file(&tmp, &to, false)?;
        Ok(())
    })();
    // Remove only named staging files we created. No recursive removal.
    if result.is_err() {
        for p in required().chain([MANIFEST]) {
            let _ = fs::remove_file(tmp.join(p));
        }
        let _ = fs::remove_dir(tmp.join("recognition/ritual"));
        let _ = fs::remove_dir(tmp.join("recognition"));
        let _ = fs::remove_dir(tmp);
    }
    result
}
pub fn apply(root: &Path, source: &Path, expected: &str) -> io::Result<String> {
    let (m, raw, version) = read_manifest(source, expected)?;
    fs::create_dir_all(root)?;
    stat(root, true)?;
    let _lock = lock(root)?;
    let old = state(root)?;
    if let Some(old) = &old {
        if version == old.active {
            check_release(root, &version)?;
            return Ok(format!("{} already active", version.release));
        }
        if version.revision <= old.active.revision || version.release == old.active.release {
            return Err(fail(
                "Install update must be newer. Use explicit rollback to return to previous.",
            ));
        }
    }
    let dir = root.join("versions");
    fs::create_dir_all(&dir)?;
    stat(&dir, true)?;
    stage(root, source, &m, &raw, &version)?;
    let launcher = root.join(LAUNCHER);
    if !launcher.try_exists()? {
        let temp = root.join(format!("launcher-{}.part", nonce()));
        let source_exe = dir.join(&version.release).join(APP);
        if let Err(e) = fs::copy(source_exe, &temp)
            .and_then(|_| File::options().write(true).open(&temp)?.sync_all())
            .and_then(|_| move_file(&temp, &launcher, false))
        {
            let _ = fs::remove_file(&temp);
            return Err(e);
        }
    }
    stat(&launcher, false)?;
    // If active files are corrupt during an upgrade, retain an independently
    // verified previous package rather than recording the damaged one.
    let previous = old.and_then(|s| {
        std::iter::once(s.active)
            .chain(s.previous)
            .find(|v| check_release(root, v).is_ok())
    });
    activate(
        root,
        &State {
            active: version.clone(),
            previous,
        },
    )?;
    Ok(format!(
        "Native Preview {} staged and active for next launch; data unchanged",
        version.release
    ))
}
pub fn rollback(root: &Path) -> io::Result<String> {
    if INVENTORY.is_empty() {
        return Err(fail("Not available in the source-only preview"));
    }
    stat(root, true)?;
    let _lock = lock(root)?;
    let old = state(root)?.ok_or_else(|| fail("No installed native preview"))?;
    let prev = old
        .previous
        .ok_or_else(|| fail("No previous native preview"))?;
    health(&check_release(root, &prev)?)?;
    let old_active = (check_release(root, &old.active).is_ok()).then_some(old.active);
    activate(
        root,
        &State {
            active: prev.clone(),
            previous: old_active,
        },
    )?;
    Ok(format!(
        "Native Preview {} is active for next launch; data unchanged",
        prev.release
    ))
}
pub fn launch(root: &Path, health_only: bool, minimized: bool) -> io::Result<String> {
    if INVENTORY.is_empty() {
        return Err(fail("Not available in the source-only preview"));
    }
    stat(root, true)?;
    let s = state(root)?.ok_or_else(|| fail("No installed native preview"))?;
    // Refuse unchecked content; if the active package is damaged, fall back
    // to the last verified package without silently editing the selection.
    let revision = s.active.release.clone();
    let (dir, used) = match check_release(root, &s.active) {
        Ok(d) => (d, s.active.release),
        Err(first) => {
            let p = s
                .previous
                .ok_or_else(|| fail(format!("Active preview rejected; no rollback: {first}")))?;
            (check_release(root, &p)?, p.release)
        }
    };
    if health_only {
        health(&dir)?;
    } else {
        let mut c = Command::new(dir.join(APP));
        c.current_dir(&dir);
        if minimized {
            c.arg("--minimized");
        }
        c.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
    }
    Ok(if used == revision {
        format!("Native Preview {used}")
    } else {
        format!("Damaged {revision}; using last good {used}")
    })
}
pub fn root_of_launcher() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    if !exe.file_name().is_some_and(|n| n == LAUNCHER) {
        return Err(fail("This is not an installed launcher"));
    }
    Ok(exe
        .parent()
        .ok_or_else(|| fail("Launcher directory not found"))?
        .into())
}
pub fn package_health() -> io::Result<()> {
    // No user state, window, game focus, network, clipboard, hook or registry.
    let exe = std::env::current_exe()?;
    let dir = exe.parent().ok_or_else(|| fail("Package path not found"))?;
    let data = bounded(&dir.join("recognition/ritual-model.amr.gz"), MAX_FILE)?;
    if data.get(..2) != Some(&[0x1f, 0x8b]) {
        return Err(fail("Local recognition model is not GZip"));
    }
    crate::selftest().map_err(fail)
}
fn startup_command(root: &Path) -> io::Result<Vec<u16>> {
    let launcher = root.join(LAUNCHER);
    if !launcher.is_absolute() {
        return Err(fail("Startup needs an absolute launcher path"));
    }
    let s = launcher
        .to_str()
        .ok_or_else(|| fail("Unsupported startup path"))?;
    if s.contains(['"', '\n', '\r', '\0']) {
        return Err(fail("Invalid launcher path"));
    }
    let cmd = format!("\"{s}\" --launch-minimized");
    let w = wide(OsStr::new(&cmd));
    if w.len() > 260 {
        return Err(fail("Startup location exceeds Windows Run limit"));
    }
    Ok(w)
}
pub fn current_is_installed() -> bool {
    let paths = default_root()
        .and_then(|r| fs::canonicalize(r.join("versions")))
        .and_then(|base| fs::canonicalize(std::env::current_exe()?).map(|exe| (base, exe)));
    paths.is_ok_and(|(base, exe)| {
        exe.file_name().is_some_and(|s| s == APP)
            && exe
                .parent()
                .is_some_and(|p| p.parent() == Some(base.as_path()))
    })
}
pub fn startup_configured() -> io::Result<bool> {
    if INVENTORY.is_empty() {
        return Ok(false);
    }
    let path = wide(OsStr::new(STARTUP_KEY));
    let own_value = wide(OsStr::new(STARTUP_NAME));
    let expected = startup_command(&default_root()?)?;
    let mut text = [0u16; 261];
    let mut size = (text.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            own_value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND => Ok(false),
        ERROR_SUCCESS
            if size as usize == expected.len() * 2 && text[..expected.len()] == *expected =>
        {
            Ok(true)
        }
        ERROR_SUCCESS => Err(fail(
            "A different preview startup command is already configured. Review it in Windows settings.",
        )),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}
pub fn set_startup(enable: bool) -> io::Result<()> {
    if INVENTORY.is_empty() {
        return Err(fail("Not available in the source-only preview"));
    }
    // Explicit, opt-in CLI called only for default installed preview path.
    // Do not touch other products, task scheduler, elevation or old WPF value.
    if startup_configured()? == enable {
        return Ok(());
    }
    let root = default_root()?;
    let path = wide(OsStr::new(STARTUP_KEY));
    let own_value = wide(OsStr::new(STARTUP_NAME));
    let mut key: HKEY = null_mut();
    if enable {
        stat(&root, true)?;
        stat(&root.join(LAUNCHER), false)?;
        if state(&root)?.is_none() {
            return Err(fail("Install a native preview before enabling startup"));
        }
    }
    let cmd = enable.then(|| startup_command(&root)).transpose()?;
    let opened =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_SET_VALUE, &mut key) };
    if opened != ERROR_SUCCESS {
        return if !enable && opened == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(opened as i32))
        };
    }
    let result = unsafe {
        let r = if let Some(s) = cmd {
            RegSetValueExW(
                key,
                own_value.as_ptr(),
                0,
                REG_SZ,
                s.as_ptr().cast(),
                (s.len() * 2) as u32,
            )
        } else {
            RegDeleteValueW(key, own_value.as_ptr())
        };
        RegCloseKey(key);
        r
    };
    if result == ERROR_SUCCESS || (!enable && result == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(result as i32))
    }
}

#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn startup_quotes_spaces_and_forbids_untrusted_command() {
        let v = startup_command(Path::new(r"C:\With space\Пример")).unwrap();
        assert_eq!(
            String::from_utf16_lossy(&v[..v.len() - 1]),
            "\"C:\\With space\\Пример\\AnimoriPoe-NativeLauncher.exe\" --launch-minimized"
        );
        assert!(startup_command(Path::new("relative")).is_err());
        assert!(startup_command(Path::new(r#"C:\x" --unexpected"#)).is_err());
        assert!(!version_format("../never"));
        assert!(!version_format("1.2."));
    }
}
