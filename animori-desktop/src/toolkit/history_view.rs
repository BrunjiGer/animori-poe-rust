//! Read-only tab projections of the original saved prices. No current
//! quotation or exchange rate may change a historical amount.
use super::{History, Snapshot};
use std::collections::BTreeSet;

impl History {
    pub fn tab_names(&self, league: &str) -> Vec<&str> {
        self.snapshots
            .iter()
            .filter(|s| s.league == league)
            .flat_map(|s| s.tabs.iter().map(String::as_str))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
    pub fn for_tab(&self, league: &str, tab: &str) -> Self {
        let snapshots = self
            .snapshots
            .iter()
            .filter(|s| s.league == league && s.tabs.contains(tab))
            .filter_map(|s| s.only_tab(tab))
            .collect();
        Self { snapshots }
    }
}
impl Snapshot {
    fn only_tab(&self, tab: &str) -> Option<Self> {
        let rows = self
            .rows
            .iter()
            .filter(|r| r.item.tab == tab)
            .cloned()
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return None;
        }
        let excluded = rows.iter().filter(|r| r.price.is_none()).count();
        let total = rows
            .iter()
            .filter_map(|r| Some(r.price? * r.item.qty as f64))
            .sum();
        // Older scans store unread regions at snapshot level. Carry them
        // forward conservatively, so a partial scan never produces a delta.
        Some(Self {
            league: self.league.clone(),
            at: self.at,
            tabs: BTreeSet::from([tab.to_owned()]),
            rows,
            excluded,
            total,
            exchange: self.exchange,
            unread: self.unread.clone(),
        })
    }
    pub fn history_label(&self, tab_chosen: bool) -> String {
        let when = self.at.format("%d %b %H:%M");
        let amount = if self.excluded == self.rows.len() {
            "?".into()
        } else {
            let partial = if self.excluded > 0 || !self.unread.is_empty() {
                "*"
            } else {
                ""
            };
            format!("{:.1}c{partial}", self.total)
        };
        if tab_chosen {
            return format!("{when}  {amount}");
        }
        if self.tabs.len() == 1 {
            format!("{when}  {amount}  {}", self.tabs.first().unwrap())
        } else {
            format!("{when}  {amount}  {} tabs", self.tabs.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{prices::Book, toolkit::parse};
    use chrono::{Duration, Utc};
    #[test]
    fn nested_tab_projection_preserves_values_and_suppresses_partial_deltas() {
        let now = Utc::now();
        let entries =
            parse("Ritual | Omen | 3 | 2\nBreach | Stone | 2\nRitual | Omen | 2 | 2").unwrap();
        let mut old = Snapshot::calculate(
            "A",
            &entries,
            &BTreeSet::from(["Ritual".into(), "Breach".into()]),
            &Book::default(),
            now,
        )
        .unwrap();
        old.exchange = Some((10., 20.));
        let mut h = History::default();
        h.add(old.clone());
        let mut other = old.clone();
        other.league = "B".into();
        other.at += Duration::minutes(1);
        h.add(other);
        let updated = parse("Ritual | Omen | 8 | 2").unwrap();
        let new = Snapshot::calculate(
            "A",
            &updated,
            &BTreeSet::from(["Ritual".into()]),
            &Book::default(),
            now + Duration::minutes(2),
        )
        .unwrap();
        h.add(new.clone());
        assert_eq!(h.tab_names("A"), vec!["Breach", "Ritual"]);
        let vs = h.for_tab("A", "Ritual");
        assert_eq!(vs.snapshots.len(), 2);
        assert_eq!(vs.snapshots[1].exchange, old.exchange);
        assert!(vs.snapshots[1].report(&vs).contains("1.00 div / 200.00 ex"));
        assert!(vs.snapshots[0].report(&vs).contains("+6.00c vs previous"));
        let unknown = h.for_tab("A", "Breach");
        assert!(unknown.snapshots[0].report(&unknown).starts_with("Unknown"));
        assert!(!new.report(&h).contains("vs previous"));
        assert_eq!(h.snapshots[2].rows.len(), 3);
        h.snapshots[2].unread.push("slot".into());
        let partial = h.for_tab("A", "Ritual");
        assert!(
            !partial.snapshots[0]
                .report(&partial)
                .contains("vs previous")
        );
        assert!(h.for_tab("Other", "Ritual").snapshots.is_empty());
    }
}
