//! Local observations and explicit receipts. Position, art hashes, quotes and
//! scan frequency are deliberately absent from acquisition identity.
use crate::{scan::Read, store};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, path::Path};
pub const FILE: &str = "unique-observations-v1.json";
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    pub events: Vec<Event>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Event {
    pub at: DateTime<Utc>,
    pub league: String,
    pub kind: Kind,
}
#[derive(Debug, Serialize, Deserialize)]
pub enum Kind {
    Scan {
        source: String,
        names: BTreeMap<String, u32>,
        baseline: bool,
    },
    Receipt {
        name: String,
    },
    Undo {
        receipt: usize,
    },
}
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Counts {
    pub seen: u32,
    pub received: u32,
}
pub fn exact(s: &str) -> Option<&'static str> {
    let n = animori_market::exact_unique_label(s.trim())?;
    if crate::unique_reference::category(n).is_none() {
        return None;
    }
    Some(n)
}
pub fn observe(read: &Read) -> (String, BTreeMap<String, u32>) {
    let mut set = BTreeMap::new();
    let mut record = |name: &str, count: u32| {
        if let Some(n) = exact(name) {
            let v = set.entry(n.to_owned()).or_insert(0u32);
            *v = v.saturating_add(count);
        }
    };
    let source = match read {
        Read::Ritual(b) => {
            if b.corroborated {
                for cell in &b.cells {
                    if let Some(n) = &cell.name
                        && !b.families.iter().any(|(area, _)| area == &cell.rect)
                    {
                        record(n, 1)
                    }
                }
            }
            "Ritual Favours".to_string()
        }
        Read::Stash(tab) => {
            for (i, c) in tab.cells.iter().enumerate() {
                if let Some(n) = &c.name {
                    // One distinct visible equipment icon proves one copy.
                    // Never interpret uses on a tablet or a roll as a stack.
                    let qty = if tab.tab == "Tablets (visible page)" {
                        1
                    } else {
                        tab.counts.get(i).copied().flatten().unwrap_or(1).max(1)
                    };
                    record(n, qty);
                }
            }
            format!("Stash / {}", tab.tab)
        }
        Read::Text(lines) | Read::Recipes(lines,_) => {
            for line in lines {
                let (n, q) = crate::prices::reward_parts(&line.text);
                record(n, q.unwrap_or(1).max(1));
            }
            "Expedition".into()
        }
        Read::Chart(_) => "Islands".into(),
    };
    (source, set)
}
impl Journal {
    pub fn load(root: &Path) -> io::Result<Self> {
        store::read(&root.join(FILE))
    }
    pub fn scan(
        &mut self,
        league: &str,
        at: DateTime<Utc>,
        source: String,
        names: BTreeMap<String, u32>,
    ) {
        let baseline = source.starts_with("Stash / ")
            && !self.events.iter().any(|e| {
                e.league == league && matches!(&e.kind,Kind::Scan{source:s,..} if *s==source)
            });
        self.events.push(Event {
            league: league.into(),
            at,
            kind: Kind::Scan {
                source,
                names,
                baseline,
            },
        });
    }
    pub fn save_scan(root: &Path, league: &str, at: DateTime<Utc>, read: &Read) -> io::Result<()> {
        let mut j = Self::load(root)?;
        let (s, m) = observe(read);
        j.scan(league, at, s, m);
        store::write(&root.join(FILE), &j)
    }
    pub fn receipts_undone(&self) -> std::collections::BTreeSet<usize> {
        self.events
            .iter()
            .filter_map(|e| {
                if let Kind::Undo { receipt } = e.kind {
                    Some(receipt)
                } else {
                    None
                }
            })
            .collect()
    }
    pub fn latest_receipt(&self, league: &str) -> Option<(usize, &str)> {
        let cancelled = self.receipts_undone();
        self.events
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, e)| match &e.kind {
                Kind::Receipt { name } if e.league == league && !cancelled.contains(&i) => {
                    Some((i, name.as_str()))
                }
                _ => None,
            })
    }
    // Confirmations are bound to the revision displayed at the first click.
    // A queued duplicate confirmation cannot create a second receipt.
    pub fn confirm(
        root: &Path,
        league: &str,
        at: DateTime<Utc>,
        expected: usize,
        name: &str,
        undo: bool,
    ) -> io::Result<Self> {
        let mut j = Self::load(root)?;
        if j.events.len() != expected {
            return Err(io::Error::other(
                "The log changed. Reopen it before confirming.",
            ));
        }
        let Some(n) = exact(name) else {
            return Err(io::Error::other("Choose a verified unique name."));
        };
        let kind = if undo {
            let Some((receipt, _)) = j.latest_receipt(league).filter(|(_, v)| *v == n) else {
                return Err(io::Error::other("No matching receipt."));
            };
            Kind::Undo { receipt }
        } else {
            Kind::Receipt { name: n.into() }
        };
        j.events.push(Event {
            league: league.into(),
            at,
            kind,
        });
        store::write(&root.join(FILE), &j)?;
        Ok(j)
    }
    pub fn in_scope<'a>(
        &'a self,
        league: &'a str,
        days: i64,
        at: DateTime<Utc>,
    ) -> impl DoubleEndedIterator<Item = (usize, &'a Event)> {
        self.events.iter().enumerate().filter(move |(_, e)| {
            e.league == league && e.at <= at && (days == 0 || e.at >= at - Duration::days(days))
        })
    }
    pub fn summary(&self, league: &str, days: i64, at: DateTime<Utc>) -> BTreeMap<String, Counts> {
        let mut m = BTreeMap::<String, Counts>::new();
        let undo = self.receipts_undone();
        for (i, e) in self.in_scope(league, days, at) {
            match &e.kind {
                Kind::Scan { names, .. } => {
                    for (name, qty) in names {
                        let n = m.entry(name.clone()).or_default();
                        n.seen = n.seen.max(*qty);
                    }
                }
                Kind::Receipt { name } if !undo.contains(&i) => {
                    m.entry(name.clone()).or_default().received += 1
                }
                _ => {}
            }
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_scans_baselines_and_transfers_are_not_receipts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let at = Utc::now();
        let mut j = Journal::default();
        for _ in 0..14 {
            for src in ["Ritual Favours", "Stash / A", "Stash / B"] {
                j.scan(
                    "A",
                    at - Duration::days(1),
                    src.into(),
                    [("Astramentis".into(), 1)].into(),
                );
            }
        }
        assert_eq!(
            j.events
                .iter()
                .filter(|e| matches!(e.kind, Kind::Scan { baseline: true, .. }))
                .count(),
            2
        );
        store::write(&root.join(FILE), &j).unwrap();
        let mut j = Journal::load(root).unwrap();
        assert_eq!(
            j.summary("A", 21, at)["Astramentis"],
            Counts {
                seen: 1,
                received: 0
            }
        );
        for day in (1..=7).rev() {
            let rev = j.events.len();
            j = Journal::confirm(
                root,
                "A",
                at - Duration::days(day * 2),
                rev,
                "Astramentis",
                false,
            )
            .unwrap();
            assert!(Journal::confirm(root, "A", at, rev, "Astramentis", false).is_err());
        }
        let j = Journal::load(root).unwrap();
        assert_eq!(
            j.summary("A", 21, at)["Astramentis"],
            Counts {
                seen: 1,
                received: 7
            }
        );
        assert_eq!(j.summary("A", 7, at)["Astramentis"].received, 3);
        assert_eq!(j.summary("A", 0, at)["Astramentis"].received, 7);
        assert!(j.summary("B", 0, at).is_empty());
        assert!(Journal::confirm(root, "A", at, j.events.len(), "Heavy Belt", false).is_err());
        let j = Journal::confirm(root, "A", at, j.events.len(), "Astramentis", true).unwrap();
        assert_eq!(j.summary("A", 21, at)["Astramentis"].received, 6);
        assert!(Journal::confirm(root, "B", at, j.events.len(), "Astramentis", true).is_err());
    }
    #[test]
    fn no_corrupt_history_overwrite() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        std::fs::write(&p, b"broken").unwrap();
        assert!(Journal::confirm(d.path(), "L", Utc::now(), 0, "Headhunter", false).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), b"broken");
    }
}
