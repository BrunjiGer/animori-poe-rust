//! Named, local Atlas point history. A hover can show a Saga which isn't
//! active. A rumour, cursor position and screenshot hash are not point IDs.
use super::{Chart, ROUTES, Stop};
use crate::{ritual_model::Rect, store};
use std::{collections::BTreeMap, io, path::Path};

const FILE: &str = "rumour-bookmarks-v1.json";
// Stable names from the Expedition item types. The UI records the set the
// user confirms, not a claim that any particular combination is playable.
const SAGAS: [&str; 5] = ["Aldur", "Medved", "Olroth", "Uhtred", "Vorana"];
pub const PROMPT: &str = "Choose active Sagas";
pub const NONE: &str = "No active Saga";
type Observed = BTreeMap<String, bool>;
type Points = BTreeMap<String, BTreeMap<String, Observed>>;
type Notebook = BTreeMap<String, Points>;

#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub league: String,
    pub point: String,
    pub sagas: String,
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidInput.into()
}

pub fn choices() -> Vec<String> {
    let mut values = vec![PROMPT.to_owned(), NONE.to_owned()];
    let mut masks: Vec<u32> = (1..1 << SAGAS.len()).collect();
    masks.sort_by_key(|m| m.count_ones());
    for mask in masks {
        values.push(
            SAGAS
                .iter()
                .enumerate()
                .filter_map(|(i, s)| (mask & (1 << i) != 0).then_some(*s))
                .collect::<Vec<_>>()
                .join(" + "),
        );
    }
    values
}
impl Scope {
    pub fn new(league: &str, point: &str, sagas: &str) -> io::Result<Self> {
        let point = point.trim();
        if league.trim().is_empty()
            || point.is_empty()
            || point.chars().count() > 36
            || point.chars().any(char::is_control)
            || sagas.trim().is_empty()
        {
            return Err(invalid());
        }
        let key = if sagas == NONE {
            NONE.into()
        } else {
            let mut set = Vec::new();
            for input in sagas.split('+') {
                let name = SAGAS
                    .iter()
                    .find(|n| n.eq_ignore_ascii_case(input.trim()))
                    .ok_or_else(invalid)?;
                if !set.contains(name) {
                    set.push(*name)
                }
            }
            set.sort_unstable();
            set.join(" + ")
        };
        Ok(Self {
            league: league.to_owned(),
            point: point.to_owned(),
            sagas: key,
        })
    }
    fn group<'a>(&self, all: &'a Notebook) -> Option<&'a Observed> {
        all.get(&self.league)?.get(&self.point)?.get(&self.sagas)
    }
}
pub fn points(root: &Path, league: &str) -> io::Result<Vec<String>> {
    let all: Notebook = store::read(&root.join(FILE))?;
    Ok(all
        .get(league)
        .into_iter()
        .flat_map(|b| b.keys().cloned())
        .collect())
}
pub fn unused(points: &[String]) -> String {
    (1..=points.len() + 1)
        .map(|i| format!("Point {i}"))
        .find(|s| !points.contains(s))
        .unwrap()
}

impl Chart {
    pub fn save_at(&mut self, root: &Path, scope: Scope) -> io::Result<()> {
        // One attachment per manual scan. Never carry earlier merged rows to
        // another point, even if a stale control sends the same click twice.
        if self.scope.is_some() || self.visible == 0 || self.visible != self.stops.len() {
            return Err(invalid());
        }
        let path = root.join(FILE);
        let mut all: Notebook = store::read(&path)?;
        let rows = all
            .entry(scope.league.clone())
            .or_default()
            .entry(scope.point.clone())
            .or_default()
            .entry(scope.sagas.clone())
            .or_default();
        let mut merged = self.clone();
        for stop in &mut merged.stops {
            let old = rows.get(stop.route.0).copied();
            stop.seen = old.is_some();
            stop.held = stop.update.or(old).unwrap_or(false);
            stop.update = None;
            rows.insert(stop.route.0.into(), stop.held);
        }
        merged.add_history(rows);
        merged.scope = Some(scope);
        store::write(&path, &all)?;
        *self = merged;
        Ok(())
    }
    fn add_history(&mut self, rows: &Observed) {
        for route in ROUTES {
            if let Some(&held) = rows.get(route.0)
                && !self.stops.iter().any(|s| s.route.0 == route.0)
            {
                self.stops.push(Stop {
                    route,
                    rect: Rect {
                        x: 0,
                        y: 0,
                        w: 0,
                        h: 0,
                    },
                    seen: true,
                    held,
                    update: None,
                });
            }
        }
    }
    pub fn reopen(root: &Path, scope: Scope) -> io::Result<Self> {
        let all: Notebook = store::read(&root.join(FILE))?;
        let rows = scope.group(&all).ok_or(io::ErrorKind::NotFound)?;
        let mut c = Self {
            stops: vec![],
            anchor: (0, 0),
            visible: 0,
            scope: Some(scope),
            items: Default::default(),
        };
        c.add_history(rows);
        if c.stops.is_empty() {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(c)
    }
    pub fn toggle_ownership(&mut self, root: &Path, league: &str, i: usize) -> io::Result<()> {
        let stop = self.stops.get_mut(i).ok_or_else(invalid)?;
        if let Some(scope) = self.scope.as_ref() {
            if scope.league != league {
                return Err(invalid());
            }
            let path = root.join(FILE);
            let mut all: Notebook = store::read(&path)?;
            let value = all
                .get_mut(league)
                .and_then(|b| b.get_mut(&scope.point))
                .and_then(|m| m.get_mut(&scope.sagas))
                .and_then(|r| r.get_mut(stop.route.0))
                .ok_or(io::ErrorKind::NotFound)?;
            if *value != stop.held {
                return Err(io::ErrorKind::InvalidData.into());
            }
            *value = !*value;
            store::write(&path, &all)?;
        } else {
            stop.update = Some(!stop.held);
        }
        stop.held = !stop.held;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Line;
    fn scope(point: &str, set: &str) -> Scope {
        Scope::new("Current", point, set).unwrap()
    }
    fn card(names: &[&str]) -> Chart {
        let lines = std::iter::once("Island Rumours")
            .chain(names.iter().copied())
            .enumerate()
            .map(|(i, name)| Line {
                text: name.into(),
                rect: Rect {
                    x: 100,
                    y: 100 + i as i32 * 20,
                    w: 150,
                    h: 20,
                },
            })
            .collect::<Vec<_>>();
        super::super::detect(&lines).unwrap()
    }
    #[test]
    fn same_point_and_set_only_including_reordered_sagas_and_repeat_frames() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let same = scope("Harbour", "Olroth + Medved");
        let mut first = card(&["Fallen Stars", "Cold as ice", "Fallen Stars"]);
        first.save_at(root, same.clone()).unwrap();
        first.toggle_ownership(root, "Current", 0).unwrap();
        for _ in 0..3 {
            let mut c = card(&["Cold as ice", "Wild roaming free"]);
            c.save_at(root, scope("Harbour", "medved+Olroth+Medved"))
                .unwrap();
            assert_eq!(c.scope.as_ref(), Some(&same));
            assert_eq!(
                (c.stops.len(), c.visible, c.overlay_rows().count()),
                (3, 2, 2)
            );
            assert!(c.rows()[0].1.contains("seen"));
            assert!(c.rows()[2].1.contains("History") && c.held(2) == Some(true));
            assert!(c.save_at(root, scope("Other", NONE)).is_err());
            assert!(c.toggle_ownership(root, "Standard", 0).is_err());
        }
        for other in [
            scope("South", "Olroth+Medved"),
            scope("Harbour", "Olroth"),
            scope("Harbour", NONE),
            Scope::new("Other", "Harbour", "Olroth+Medved").unwrap(),
        ] {
            let mut c = card(&["Fallen Stars"]);
            c.save_at(root, other).unwrap();
            assert_eq!(c.stops.len(), 1);
            assert_eq!(c.held(0), Some(false));
            assert!(!c.rows()[0].1.contains("seen"));
        }
        let restored = Chart::reopen(root, same).unwrap();
        assert_eq!(restored.stops.len(), 3);
        assert!(restored.rows().iter().all(|r| !r.1.contains("Pick")));
        assert_eq!(restored.overlay_rows().count(), 0);
        let raw = std::fs::read_to_string(root.join(FILE)).unwrap();
        assert!(!raw.contains("rect") && !raw.contains("anchor"));
    }
    #[test]
    fn unbound_scans_and_legacy_league_state_are_never_merged() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let path = root.join("islands.json");
        let legacy = br#"{"Current":{"Fallen Stars":true}}"#;
        std::fs::write(&path, legacy).unwrap();
        let mut c = card(&["Fallen Stars"]);
        assert_eq!(c.held(0), Some(false));
        c.toggle_ownership(root, "Current", 0).unwrap();
        assert_eq!(c.held(0), Some(true));
        assert!(!root.join(FILE).exists());
        let mut newer = card(&["Fallen Stars"]);
        newer.save_at(root, scope("New", NONE)).unwrap();
        assert_eq!(newer.held(0), Some(false));
        assert_eq!(std::fs::read(&path).unwrap(), legacy);
        for s in [PROMPT, "unknown", "Olroth++Medved", "", "Random Saga"] {
            assert!(Scope::new("Current", "New", s).is_err());
        }
        assert!(Scope::new("Current", "   ", NONE).is_err());
        assert!(Scope::new("Current", "ab\nc", NONE).is_err());
        assert_eq!(choices().len(), 33);
        for set in &choices()[1..] {
            assert_eq!(scope("New", set).sagas, *set)
        }
    }
    #[test]
    fn stale_view_or_unreadable_notes_cannot_overwrite_ownership() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut c = card(&["Fallen Stars"]);
        c.save_at(root, scope("North", "Aldur")).unwrap();
        let mut stale = c.clone();
        c.toggle_ownership(root, "Current", 0).unwrap();
        assert!(stale.toggle_ownership(root, "Current", 0).is_err());
        assert_eq!(stale.held(0), Some(false));
        std::fs::write(root.join(FILE), b"partial").unwrap();
        let mut c = card(&["Sulphite"]);
        assert!(c.save_at(root, scope("North", NONE)).is_err());
        assert!(c.scope.is_none());
        assert_eq!(std::fs::read(root.join(FILE)).unwrap(), b"partial");
    }
    #[test]
    fn restart_reads_only_its_saved_point() {
        const KEY: &str = "ANIMORI_TEST_RUMOUR_CHILD_ROOT";
        let s = scope("One", "Medved+Uhtred");
        if let Some(root) = std::env::var_os(KEY) {
            let c = Chart::reopen(Path::new(&root), s).unwrap();
            assert_eq!(c.stops.len(), 3);
            assert!(
                c.stops
                    .iter()
                    .any(|s| s.route.0 == "Fallen Stars" && s.held)
            );
            assert_eq!(c.overlay_rows().count(), 0);
            assert!(Chart::reopen(Path::new(&root), scope("Two", "Medved+Uhtred")).is_err());
            println!("Bookmark verified after process boundary");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        card(&["Owned: Fallen Stars", "Cold as ice"])
            .save_at(root, s.clone())
            .unwrap();
        card(&["Cold as ice", "Sulphite"]).save_at(root, s).unwrap();
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let child = command
            .args([
                "--exact",
                "voyage::notebook::tests::restart_reads_only_its_saved_point",
                "--nocapture",
            ])
            .env(KEY, root)
            .output()
            .unwrap();
        assert!(
            child.status.success()
                && String::from_utf8_lossy(&child.stdout)
                    .contains("Bookmark verified after process boundary"),
            "{child:?}"
        );
    }
}

/// Read the current league only, with no writes or implicit selection.
pub fn history(root: &Path, league: &str) -> io::Result<Vec<Chart>> {
    let all: Notebook = store::read(&root.join(FILE))?;
    let mut out = Vec::new();
    if let Some(points) = all.get(league) {
        for (point, sets) in points {
            for (set, rows) in sets {
                let mut chart = Chart {
                    stops: vec![],
                    anchor: (0, 0),
                    visible: 0,
                    scope: Some(Scope::new(league, point, set)?),
                    items: Default::default(),
                };
                chart.add_history(rows);
                if !chart.stops.is_empty() {
                    out.push(chart)
                }
            }
        }
    }
    Ok(out)
}

impl Chart {
    /// Bind the next click to this exact observation, even if this clue
    /// was marked owned in an older session. Commit all changes atomically.
    pub fn attach(&mut self, root: &Path, scope: Scope, clicked: Option<usize>) -> io::Result<()> {
        let mut fresh = self.clone();
        if let Some(i) = clicked {
            let stop = fresh.stops.get_mut(i).ok_or_else(invalid)?;
            let all: Notebook = store::read(&root.join(FILE))?;
            let old = scope
                .group(&all)
                .and_then(|m| m.get(stop.route.0))
                .copied()
                .unwrap_or(stop.held);
            stop.update = Some(!old);
        }
        fresh.save_at(root, scope)?;
        *self = fresh;
        Ok(())
    }
}

impl Chart {
    pub fn refreshed(&self, root: &Path) -> io::Result<Chart> {
        let sc = self.scope.clone().ok_or_else(invalid)?;
        let saved = Self::reopen(root, sc)?;
        let mut current = self.clone();
        for s in &mut current.stops {
            if let Some(found) = saved.stops.iter().find(|a| a.route.0 == s.route.0) {
                s.held = found.held;
            }
        }
        Ok(current)
    }
}
