use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub league: Option<String>,
    pub trade_in_person: bool,
    #[serde(default = "default_key")]
    pub item_check_key: String,
    pub toggle_key: String,
    pub rumour_key: String,
    pub price_unit: String,
    pub anonymous_listings: bool,
    pub hideout_shortcut: bool,
    /// Scan display floor; no-quote rows are never treated as zero.
    pub overlay_floor: f64,
    pub overlay_floor_unit: String,
}
fn default_key() -> String {
    "Alt+E".into()
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            league: None,
            trade_in_person: false,
            item_check_key: default_key(),
            toggle_key: "Alt+F".into(),
            rumour_key: "Alt+R".into(),
            price_unit: "chaos".into(),
            anonymous_listings: false,
            hideout_shortcut: false,
            overlay_floor: 0.0,
            overlay_floor_unit: "ex".into(),
        }
    }
}
impl Settings {
    pub fn league(&self) -> &str {
        self.league.as_deref().unwrap_or("Conquerors of Wraeclast")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Ledger {
    pub runs: Vec<Run>,
    pub active: Option<OpenRun>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct OpenRun {
    pub league: String,
    pub mechanic: String,
    pub cost: f64,
    pub start: DateTime<Utc>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Run {
    #[serde(flatten)]
    pub entry: OpenRun,
    pub loot: f64,
    pub sold: Option<f64>,
    pub end: DateTime<Utc>,
}
impl Run {
    pub fn profit(&self) -> f64 {
        self.loot - self.entry.cost
    }
    pub fn cash(&self) -> Option<f64> {
        self.sold.map(|v| v - self.entry.cost)
    }
}
#[derive(Default, Debug)]
pub struct Metrics {
    pub count: usize,
    pub estimate: f64,
    pub median: Option<f64>,
    pub chaos_hour: Option<f64>,
    pub sold_net: f64,
    pub sold_count: usize,
}
impl Ledger {
    pub fn metrics(&self, league: &str, mechanic: &str) -> Metrics {
        let mut p = vec![];
        let (mut seconds, mut sold_net, mut sold_count) = (0.0, 0.0, 0);
        for r in self
            .runs
            .iter()
            .filter(|r| r.entry.league == league && r.entry.mechanic.eq_ignore_ascii_case(mechanic))
        {
            p.push(r.profit());
            seconds += (r.end - r.entry.start).num_milliseconds().max(0) as f64 / 1000.0;
            if let Some(net) = r.cash() {
                sold_net += net;
                sold_count += 1;
            }
        }
        p.sort_by(f64::total_cmp);
        let count = p.len();
        let estimate = p.iter().sum();
        let median = (count > 0).then(|| (p[count / 2] + p[(count - 1) / 2]) / 2.0);
        Metrics {
            count,
            estimate,
            median,
            chaos_hour: (seconds > 0.0).then_some(estimate * 3600.0 / seconds),
            sold_net,
            sold_count,
        }
    }
}
pub fn checked_number(input: &str) -> Option<f64> {
    input
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && *x >= 0.0 && *x <= 1e9)
}
pub(crate) fn read<T: DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    match fs::read(path) {
        Ok(b) => serde_json::from_slice(b.strip_prefix(&[239, 187, 191]).unwrap_or(&b))
            .map_err(io::Error::other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e),
    }
}
pub(crate) fn write<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("part");
    let mut file = File::create(&tmp)?;
    serde_json::to_writer_pretty(&mut file, value).map_err(io::Error::other)?;
    file.flush()?;
    file.sync_all()?;
    drop(file);
    #[cfg(windows)]
    {
        let from: Vec<u16> = tmp.as_os_str().encode_wide().chain([0]).collect();
        let to: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        if unsafe {
            MoveFileExW(
                from.as_ptr(),
                to.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    #[cfg(not(windows))]
    fs::rename(tmp, path)?;
    Ok(())
}
pub struct Store {
    dir: PathBuf,
}
impl Store {
    pub fn test_window() -> Self {
        Self {
            dir: std::env::temp_dir().join(format!(
                "animori-ui-dryrun-{}-{}",
                std::process::id(),
                Utc::now().timestamp_nanos_opt().unwrap_or_default()
            )),
        }
    }
    pub fn clean_test_window(&self) {
        // The fixture caller created this randomly named private temp profile.
        if self
            .dir
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("animori-ui-dryrun-"))
        {
            for name in ["settings.json", "farm-ledger.json", "economy-preview.json", "tools.json", "wealth.json", "islands.json", "rumour-bookmarks-v1.json", crate::unique_log::FILE] {
                let _ = fs::remove_file(self.dir.join(name));
            }
            let _ = fs::remove_dir(&self.dir);
        }
    }
    pub fn preview() -> io::Result<Self> {
        let local = std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| io::Error::other("LOCALAPPDATA not set"))?;
        Ok(Self {
            dir: PathBuf::from(local).join(if option_env!("ANIMORI_RELEASE_TAG").is_some() {"AnimoriPoe"} else {"AnimoriPoe-Review-51"}),
        })
    }
    pub fn data_dir(&self) -> &Path {
        &self.dir
    }
    pub fn filters_directory(&self) -> anyhow::Result<PathBuf> {
        fs::create_dir_all(&self.dir)?;
        Ok(self.dir.clone())
    }
    pub fn settings(&self) -> io::Result<Settings> {
        read(&self.dir.join("settings.json"))
    }
    pub fn ledger(&self) -> io::Result<Ledger> {
        read(&self.dir.join("farm-ledger.json"))
    }
    pub fn book(&self) -> io::Result<crate::prices::Book> {
        read(&self.dir.join("economy-preview.json"))
    }
    pub fn write_book(&self, value: &crate::prices::Book) -> io::Result<()> {
        write(&self.dir.join("economy-preview.json"), value)
    }
    pub fn write_settings(&self, value: &Settings) -> io::Result<()> {
        write(&self.dir.join("settings.json"), value)
    }
    pub fn write_ledger(&self, value: &Ledger) -> io::Result<()> {
        write(&self.dir.join("farm-ledger.json"), value)
    }
    /// The installed app's data is read only and never targeted by the preview's writer.
    pub fn import(&self, source: &Path) -> io::Result<()> {
        if self.dir.exists() {
            return Err(io::Error::other(
                "Preview already has data. Import never overwrites.",
            ));
        }
        let old_settings = source.join("settings.json");
        let old_ledger = source.join("farm-ledger.json");
        if !old_settings.is_file() && !old_ledger.is_file() {
            return Err(io::Error::other(
                "No legacy settings.json or farm-ledger.json found",
            ));
        }
        let mut s: Settings = read(&old_settings)?;
        let l: Ledger = read(&old_ledger)?;
        s.anonymous_listings = false;
        s.hideout_shortcut = false;
        if s.price_unit != "ex" && s.price_unit != "chaos" {
            s.price_unit = "chaos".into();
        }
        let stage = self.dir.with_extension(format!(
            "import-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        fs::create_dir(&stage)?;
        let candidate = Self { dir: stage.clone() };
        let result = (|| {
            candidate.write_settings(&s)?;
            candidate.write_ledger(&l)?;
            if self.dir.exists() {
                return Err(io::Error::other(
                    "Preview created concurrently; not replaced",
                ));
            }
            #[cfg(windows)]
            {
                let from: Vec<u16> = stage.as_os_str().encode_wide().chain([0]).collect();
                let to: Vec<u16> = self.dir.as_os_str().encode_wide().chain([0]).collect();
                if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            #[cfg(not(windows))]
            fs::rename(&stage, &self.dir)?;
            Ok(())
        })();
        if result.is_err() {
            for n in [
                "settings.json",
                "farm-ledger.json",
                "settings.part",
                "farm-ledger.part",
            ] {
                let _ = fs::remove_file(stage.join(n));
            }
            let _ = fs::remove_dir(stage);
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_json_and_metrics() {
        let legacy = r#"{"Runs":[{"League":"CoW","Mechanic":"Ritual","Cost":60,"Loot":90,"Sold":40,"Start":"2026-12-12T03:00:00+00:00","End":"2026-12-12T03:20:00+00:00","Profit":30}], "Active":null}"#;
        let led: Ledger = serde_json::from_str(legacy).unwrap();
        let m = led.metrics("CoW", "ritual");
        assert_eq!(m.estimate, 30.0);
        assert_eq!(m.sold_net, -20.0);
        assert_eq!(m.chaos_hour, Some(90.0));
        assert_eq!(m.median, Some(30.0));
        assert_eq!(led.metrics("HC CoW", "ritual").count, 0);
        let restored: Ledger = serde_json::from_slice(&serde_json::to_vec(&led).unwrap()).unwrap();
        assert_eq!(restored.runs[0].cash(), Some(-20.0));
    }
    #[test]
    fn legacy_import_is_source_read_only_and_refuses_overwrite() {
        let base = std::env::temp_dir().join(format!(
            "animori-import-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap()
        ));
        let source = base.join("legacy-copy");
        let dest = base.join("native-test");
        fs::create_dir_all(&source).unwrap();
        let data = r#"{"league":"CoW","priceUnit":"ex","itemCheckKey":"Alt+E","toggleKey":"Alt+F","tradeInPerson":true,"anonymousListings":true,"unknownWPF":18}"#;
        let journal = r#"{"Runs":[{"League":"CoW","Mechanic":"Ritual","Cost":100.25,"Loot":160.75,"Sold":42.50,"Start":"2026-12-12T03:00:00+05:00","End":"2026-12-12T03:25:00+05:00"}],"Active":{"League":"CoW","Mechanic":"Expedition","Cost":10.5,"Start":"2026-12-13T23:00:00+00:00"}}"#;
        fs::write(source.join("settings.json"), data).unwrap();
        fs::write(source.join("farm-ledger.json"), journal).unwrap();
        let preview = Store { dir: dest.clone() };
        preview.import(&source).unwrap();
        let s = preview.settings().unwrap();
        assert_eq!(s.league(), "CoW");
        assert_eq!(s.price_unit, "ex");
        assert_eq!(s.item_check_key, "Alt+E");
        assert!(s.trade_in_person);
        assert!(!s.anonymous_listings);
        let l = preview.ledger().unwrap();
        assert_eq!(l.runs[0].profit(), 60.50);
        assert_eq!(l.runs[0].cash(), Some(-57.75));
        assert_eq!(
            l.runs[0].entry.start.to_rfc3339(),
            "2026-12-11T22:00:00+00:00"
        );
        assert_eq!(l.active.unwrap().mechanic, "Expedition");
        assert_eq!(
            fs::read(source.join("settings.json")).unwrap(),
            data.as_bytes()
        );
        assert_eq!(
            fs::read(source.join("farm-ledger.json")).unwrap(),
            journal.as_bytes()
        );
        assert!(preview.import(&source).is_err());
        let broken = Store {
            dir: base.join("malformed"),
        };
        fs::write(source.join("farm-ledger.json"), "{bad").unwrap();
        assert!(broken.import(&source).is_err());
        assert!(!broken.dir.exists());
        for dir in [&source, &dest] {
            for name in ["settings.json", "farm-ledger.json"] {
                fs::remove_file(dir.join(name)).unwrap();
            }
            fs::remove_dir(dir).unwrap();
        }
        fs::remove_dir(base).unwrap();
    }
    #[test]
    fn currency_is_explicit() {
        assert!(checked_number("NaN").is_none());
        assert!(checked_number("-0.1").is_none());
        assert_eq!(checked_number(" 34,5 "), Some(34.5));
    }
}

#[test]
fn legacy_price_key_is_only_retained_data(){
 let old:Settings=serde_json::from_str(r#"{"itemCheckKey":"Alt+E","toggleKey":"Alt+F"}"#).unwrap();
 assert_eq!(old.rumour_key,"Alt+R");
 let mut edited=old;edited.rumour_key="Ctrl+Shift+R".into();
 let out=serde_json::to_string(&edited).unwrap();
 let restored:Settings=serde_json::from_str(&out).unwrap();
 assert_eq!(restored.rumour_key,"Ctrl+Shift+R");
 assert_eq!(restored.item_check_key,"Alt+E");
}
