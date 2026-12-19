//! Session-only plans. No clicks, time, prices or scans imply a completed remnant.
use super::*;
use chrono::{DateTime, Utc};
use std::time::Instant;
type Stamp = DateTime<Utc>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pick(usize),
    Inspect(usize),
    Done,
    First,
    Second,
    Undo,
    Next,
    Reset,
    Extra(usize),
}
#[derive(Debug, Default, Clone)]
pub struct Strip {
    pub held: String,
    pub forecast: String,
    pub detail: String,
    pub buttons: Vec<(String, Action)>,
    pub selected: Option<usize>,
    pub locked: bool,
    pub inspect: Option<usize>,
    pub status: String,
    pub steps: usize,
}

#[derive(Default)]
pub struct Chain {
    pub off: bool,
    pub observed: Vec<Choice>,
    pub target: Option<Destination>,
    pub league: String,
    pub stamp: Option<Stamp>,
    pub items: Vec<Effect>,
    last: Option<Instant>,
    steps: Vec<Step>,
    inspect: Option<usize>,
    separate: bool,
}
struct Step {
    board: Vec<Choice>,
    row: usize,
    actual: Vec<Effect>, // empty until explicit confirmation
    extra: bool,
}
impl Step {
    fn choice(&self) -> &Choice {
        &self.board[self.row]
    }
    fn locked(&self) -> bool {
        !self.actual.is_empty()
    }
}

pub(super) fn add(v: &mut Vec<Effect>, e: Effect) {
    if !v.contains(&e) {
        v.push(e)
    }
}
pub(super) fn names(v: &[Effect]) -> String {
    if v.is_empty() {
        "none".into()
    } else {
        v.iter().map(|e| e.name()).collect::<Vec<_>>().join(" + ")
    }
}
impl Choice {
    pub fn marked(&self) -> impl Iterator<Item = Option<Effect>> + '_ {
        std::iter::once(self.cursor)
            .chain(self.second)
            .map(|i| self.slots.get(i).copied().flatten())
    }
    fn matches(&self, b: &Self) -> bool {
        self.name == b.name
            && self.qty == b.qty
            && self.cursor == b.cursor
            && self.second == b.second
            && self.slots.len() == b.slots.len()
    }
    pub fn marked_names(&self) -> String {
        self.marked()
            .map(|e| e.map(Effect::name).unwrap_or("unknown"))
            .collect::<Vec<_>>()
            .join(" + ")
    }
    pub(super) fn identifiable(&self) -> bool {
        !self.name.is_empty()
            && self.name != "Unread recipe"
            && (self.qty.is_some() || super::super::gem_label(&self.name).is_some())
    }
}
fn same_board(a: &[Choice], b: &[Choice]) -> bool {
    // No screen coordinates, pixels, quotes or OCR confidence in board identity.
    !a.is_empty() && a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.matches(b))
}
impl Chain {
    fn alive(&self) -> bool {
        self.last.is_some_and(|t| t.elapsed().as_secs() < 900)
    }
    pub fn active(&self, league: &str) -> &[Effect] {
        if !self.off && self.league == league && self.alive() {
            &self.items
        } else {
            &[]
        }
    }
    pub fn observe(&mut self, league: &str, at: Stamp, rows: Vec<Choice>) {
        if self.league != league {
            *self = Self {
                league: league.into(),
                ..Default::default()
            };
        }
        if !self.alive() && !self.steps.is_empty() {
            self.clear_steps()
        }
        if self.stamp != Some(at) {
            self.inspect = None;
            if !same_board(&rows, &self.observed) {
                self.separate = false
            }
        }
        self.stamp = Some(at);
        self.observed = rows;
    }
    fn clear_steps(&mut self) {
        self.steps.clear();
        self.items.clear();
        self.last = None;
        self.separate = false;
        self.inspect = None;
    }
    pub fn clear(&mut self, off: bool) {
        self.clear_steps();
        self.target = None;
        self.off = off;
    }
    fn current(&self) -> Option<usize> {
        if self.separate || !self.alive() {
            return None;
        }
        self.steps
            .iter()
            .rposition(|s| same_board(&s.board, &self.observed))
    }
    pub fn applicable(&self, league: &str, choices: &[Choice]) -> bool {
        self.league == league
            && self
                .stamp
                .is_some_and(|at| (0..900).contains(&(Utc::now() - at).num_seconds()))
            && !choices.is_empty()
            && self.observed == choices
    }
    fn pending(&self) -> Option<usize> {
        if !self.alive() {
            return None;
        }
        if let Some(i) = self.current() {
            return (!self.steps[i].locked()).then_some(i);
        }
        self.steps.iter().rposition(|s| !s.locked())
    }
    pub fn can_extra(&self, c: &Choice) -> bool {
        self.current().is_some_and(|i| {
            let s = &self.steps[i];
            s.locked() && !s.extra && c.second.is_none() && s.choice() == c
        })
    }
    // Predictions never feed active(). A replacement is compared with the
    // other steps only. A pending mark is not evidence of a transfer.
    pub(super) fn predictions(&self, exclude_current: bool) -> (Vec<Effect>, bool) {
        let mut possible = vec![];
        let mut unknown = false;
        if self.alive() {
            let except = if exclude_current {
                self.current()
            } else {
                None
            };
            for (i, s) in self.steps.iter().enumerate() {
                if Some(i) == except || s.locked() {
                    continue;
                }
                for e in s.choice().marked() {
                    match e {
                        Some(e) if !self.items.contains(&e) => add(&mut possible, e),
                        None => unknown = true,
                        _ => {}
                    }
                }
            }
        }
        (possible, unknown)
    }
    fn confirm(&mut self, i: usize, action: Action) -> Result<(), &'static str> {
        let s = self.steps.get_mut(i).ok_or("Choose a reward first.")?;
        if s.locked() {
            return Err("Already confirmed. Undo before changing.");
        }
        let c = s.choice();
        if same_board(&s.board, &self.observed) && c.marked().ne(self.observed[s.row].marked()) {
            return Err("Marks differ. Reselect the row first.");
        }
        let marked = c.marked().collect::<Vec<_>>();
        let picked = match action {
            Action::Done => marked,
            Action::First if c.second.is_some() => vec![marked[0]],
            Action::Second if c.second.is_some() => vec![marked[1]],
            _ => return Err("Not a two-mark choice."),
        };
        let effects = picked
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or("Check the unknown mark.")?;
        if !c.identifiable() || c.second == Some(c.cursor) {
            return Err("Check the reward first.");
        }
        s.actual = effects;
        self.target = None;
        Ok(())
    }
    fn rebuild(&mut self) {
        self.items.clear();
        for s in &self.steps {
            for &e in &s.actual {
                add(&mut self.items, e)
            }
        }
        self.last = Some(Instant::now());
    }
    pub fn act(&mut self, stamp: Stamp, action: Action) -> Result<(), &'static str> {
        use Action::*;
        if self.stamp != Some(stamp) || !self.applicable(&self.league, &self.observed) {
            return Err("Scan a current remnant first.");
        }
        if !self.alive() && !self.steps.is_empty() {
            self.clear_steps()
        }
        if action == Reset {
            self.clear(false);
            return Ok(());
        }
        if let Inspect(row) = action {
            if row >= self.observed.len() {
                return Err("Row is gone.");
            }
            self.inspect = (self.inspect != Some(row)).then_some(row);
            return Ok(());
        }
        if self.off {
            return Err("Transfer disabled. Reset at the next map.");
        }
        let index = self.current();
        match action {
            Pick(row) => {
                if !self.observed.get(row).is_some_and(Choice::identifiable) {
                    return Err("Unread reward.");
                }
                let entry = Step {
                    board: self.observed.clone(),
                    row,
                    actual: vec![],
                    extra: false,
                };
                if let Some(i) = index {
                    if self.steps[i].locked() {
                        return Err("Undo confirmed transfer before editing.");
                    }
                    if self.steps[i].row == row {
                        self.steps.remove(i);
                    } else {
                        self.steps[i] = entry;
                    }
                } else {
                    self.steps.push(entry)
                }
                self.separate = false;
            }
            Next => {
                if index.is_none() {
                    return Err("No previous choice for this list.");
                }
                self.separate = true;
                return Ok(());
            }
            Undo => {
                if self.separate {
                    self.separate = false;
                    return Ok(());
                }
                let i = index
                    .or_else(|| self.steps.len().checked_sub(1))
                    .ok_or("No step to undo.")?;
                self.steps.remove(i);
            }
            Done | First | Second => {
                self.confirm(self.pending().ok_or("No planned transfer.")?, action)?
            }
            Extra(slot) => {
                let i = index.ok_or("No matching remnant.")?;
                let c = self.steps[i].choice();
                if !self.can_extra(c) || c.cursor == slot {
                    return Err("No eligible Atlas extra.");
                }
                let e = c
                    .slots
                    .get(slot)
                    .copied()
                    .flatten()
                    .ok_or("Unverified extra rune.")?;
                self.steps[i].actual.push(e);
                self.steps[i].extra = true;
            }
            _ => unreachable!(),
        }
        self.rebuild();
        self.inspect = None;
        Ok(())
    }
    // The older details sheet goes through the same step store as the HUD.
    pub fn record_row(
        &mut self,
        name: &str,
        qty: Option<u32>,
        at: Stamp,
        both: bool,
    ) -> Result<(), &'static str> {
        if self.stamp != Some(at) || !self.applicable(&self.league, &self.observed) || self.off {
            return Err("No current transfer.");
        }
        let c = self.row_choice(name, qty)?;
        if !c.identifiable()
            || c.second.is_some() != both
            || c.second == Some(c.cursor)
            || c.marked().any(|x| x.is_none())
        {
            return Err("Verify all highlighted runes first.");
        }
        let row = self.observed.iter().position(|x| x == c).unwrap();
        if let Some(i) = self.current() {
            if self.steps[i].locked() || self.steps[i].row != row || self.steps[i].choice() != c {
                return Err("Check the selected step or undo first.");
            }
        } else {
            self.act(at, Action::Pick(row))?;
        }
        self.act(at, Action::Done)
    }
    pub fn extra(&mut self, name: &str, i: usize, at: Stamp) -> Result<Effect, &'static str> {
        let c = self.option(name)?;
        if !self.can_extra(c) {
            return Err("Confirm this transfer first.");
        }
        let e = c
            .slots
            .get(i)
            .copied()
            .flatten()
            .ok_or("Extra rune unverified.")?;
        self.act(at, Action::Extra(i))?;
        Ok(e)
    }
    pub fn strip(&self) -> Strip {
        use Action::*;
        let mut v = Strip::default();
        let held = self.active(&self.league);
        v.held = names(held);
        if held.contains(&Effect::Bloodletting) {
            v.held = format!("NO LIFE LEECH  /  {}", v.held)
        }
        let current = self.current();
        v.inspect = self.inspect;
        v.steps = if self.alive() { self.steps.len() } else { 0 };
        if let Some(i) = current {
            v.selected = Some(self.steps[i].row);
            v.locked = self.steps[i].locked();
        }
        let (p, unknown) = self.predictions(false);
        let mut future = held.to_vec();
        for e in p {
            add(&mut future, e)
        }
        v.forecast = if self.off {
            "Transfer off".into()
        } else if self.separate {
            "New remnant / choose a reward".into()
        } else if unknown && future.is_empty() {
            "Unknown mark".into()
        } else if future.is_empty() {
            "Choose a reward to plan".into()
        } else {
            format!("{}{}", names(&future), if unknown { " + ?" } else { "" })
        };
        if let Some(i) = self.pending() {
            let c = self.steps[i].choice();
            if current == Some(i) && c.marked().ne(self.observed[self.steps[i].row].marked()) {
                v.status = "Marks changed / reselect".into();
                v.forecast = "Unverified / reselect".into();
            } else {
                let label = if current == Some(i) {
                    "Confirm"
                } else {
                    "Prev"
                };
                if let Some(j) = c.second {
                    for (a, k) in [(First, c.cursor), (Second, j)] {
                        if let Some(Some(e)) = c.slots.get(k) {
                            v.buttons.push((format!("{} only", e.name()), a))
                        }
                    }
                    if c.marked().all(|e| e.is_some()) {
                        v.buttons.push((format!("{label} both"), Done))
                    }
                } else if let Some(e) = c.carry() {
                    v.buttons.push((format!("{label} {}", e.name()), Done))
                }
                if current != Some(i) {
                    v.detail = format!(
                        "Confirm previous after completion  /  {}  /  {}",
                        c.name,
                        c.marked_names()
                    );
                } else if c.second.is_some() && !v.buttons.is_empty() {
                    v.status = "Confirm after completion".into()
                }
            }
        }
        if let Some(row) = self.inspect
            && let Some(c) = self.observed.get(row)
        {
            let a = plan::analyze(c, held);
            let slots = c
                .slots
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    format!(
                        "{}{} {}",
                        if i == c.cursor || c.second == Some(i) {
                            ">"
                        } else {
                            ""
                        },
                        i + 1,
                        e.map(Effect::name).unwrap_or("?")
                    )
                })
                .collect::<Vec<_>>()
                .join("   ");
            v.detail = format!("{}\n{}", a.risk, slots);
            if self.can_extra(c) {
                v.status = "Confirm Atlas extra only if received".into();
                for (j, e) in c.slots.iter().enumerate() {
                    if j != c.cursor && e.is_some() {
                        v.buttons.push((format!("Extra {}", j + 1), Extra(j)))
                    }
                }
            }
        }
        if current.is_some() {
            v.buttons.push(("Next remnant".into(), Next))
        }
        if v.steps > 0 {
            v.buttons.push(("Undo".into(), Undo))
        }
        if v.steps > 0 || self.off || self.target.is_some() {
            v.buttons.push(("Reset".into(), Reset));
        }
        v
    }
}
