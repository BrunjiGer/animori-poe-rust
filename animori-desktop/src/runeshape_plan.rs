//! One visible choice, optionally followed by one manually pinned reachable
//! goal. No inferred links or speculative drops. Never infer an Atlas proc.
use super::*;
use Effect::*;
use chrono::{DateTime, Utc};

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub name: String,
    pub qty: Option<u32>,
    pub slots: Vec<Option<Effect>>,
    pub cursor: usize,
    pub second: Option<usize>,
}
impl Choice {
    pub fn from_scan(lines: &[Line], marks: &[Mark]) -> Vec<Self> {
        lines
            .iter()
            .zip(marks)
            .map(|(l, m)| {
                let (n, qty) = reward_parts(&l.text);
                Self {
                    name: n.into(),
                    qty,
                    slots: m.effects.clone(),
                    cursor: (m.slot - 1) as usize,
                    second: m.paired.map(|(n, _)| (n - 1) as usize),
                }
            })
            .collect()
    }
    pub fn carry(&self) -> Option<Effect> {
        if self.second.is_some() {
            return None;
        }
        self.slots.get(self.cursor).copied().flatten()
    }
    pub fn positions(&self) -> String {
        self.slots
            .iter()
            .enumerate()
            .map(|(i, e)| {
                format!(
                    "{}{} {}",
                    if self.cursor == i || self.second == Some(i) {
                        ">"
                    } else {
                        ""
                    },
                    i + 1,
                    e.map(Effect::name).unwrap_or("unknown")
                )
            })
            .collect::<Vec<_>>()
            .join(" / ")
    }
    fn known(&self) -> bool {
        self.marked().all(|e| e.is_some())
            && self.slots.iter().all(Option::is_some)
            && self.second != Some(self.cursor)
    }
}
#[derive(Clone)]
pub struct Destination {
    goal: Choice,
    at: DateTime<Utc>,
    league: String,
}
impl Chain {
    pub fn row_choice(&self, name: &str, qty: Option<u32>) -> Result<&Choice, &'static str> {
        let mut group = self
            .observed
            .iter()
            .filter(|r| r.name == name && r.qty == qty);
        let c = group.next().ok_or("Select an observed recipe first.")?;
        if group.next().is_some() {
            return Err("Multiple variants. Cannot confirm a specific row.");
        }
        Ok(c)
    }
    pub fn option(&self, name: &str) -> Result<&Choice, &'static str> {
        let mut found = self.observed.iter().filter(|r| r.name == name);
        let r = found.next().ok_or("Select an observed recipe first.")?;
        if found.next().is_some() {
            return Err("Multiple variants. Cannot confirm a specific row.");
        }
        Ok(r)
    }
    pub fn pin(&mut self, name: &str, at: DateTime<Utc>) -> Result<(), &'static str> {
        if self.off {
            return Err("Transfer disabled for this expedition. Reset chain first.");
        }
        let goal = self.option(name)?.clone();
        if !goal.known() || goal.qty.is_none() {
            return Err("Cannot pin. Some slots or the quantity are unread.");
        }
        if goal.slots.contains(&Some(Bloodletting)) {
            return Err("No life leech. This goal is excluded for a leech build.");
        }
        self.target = Some(Destination {
            goal,
            at,
            league: self.league.clone(),
        });
        Ok(())
    }
}
pub(super) struct Analysis {
    pub critical: bool,
    pub risk: String,
    pub unknown: bool,
    pub local: bool,
}
pub(super) fn analyze(c: &Choice, held: &[Effect]) -> Analysis {
    let missing = c
        .slots
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.is_none().then(|| (i + 1).to_string()))
        .collect::<Vec<_>>()
        .join(",");
    let unknown = !missing.is_empty();
    let held_bad = held.contains(&Bloodletting);
    let marked = c.marked().any(|e| e == Some(Bloodletting));
    let local = c.slots.contains(&Some(Bloodletting)) && !marked && !held_bad;
    let critical = held_bad || local || marked;
    let mut risk = if held_bad {
        "NO LIFE LEECH / held".into()
    } else if marked {
        "NO LIFE LEECH / marked carry".into()
    } else if local {
        "NO LIFE LEECH / this remnant only".into()
    } else if unknown {
        format!("Risk unknown / slots {missing}")
    } else if let Some(e) = c.slots.iter().flatten().find(|e| {
        matches!(
            e,
            Toxic
                | Celestial
                | Earth
                | Tempest
                | Tidal
                | Electrocuting
                | Arcane
                | Cyclonic
                | Vision
                | Volcanic
                | Sky
                | Stone
                | Rage
                | Moon
        )
    }) {
        let source = if held.contains(e) {
            "held"
        } else if c.marked().any(|v| v == Some(*e)) {
            "marked carry"
        } else {
            "this remnant only"
        };
        format!("{} / {source}", e.danger())
    } else {
        "Check wave mods".into()
    };
    if critical && unknown {
        risk.push_str(&format!(" / unknown {missing}"))
    }
    Analysis {
        critical,
        risk,
        unknown,
        local,
    }
}
// Ranking is a preference among verified new transfers, not a drop estimate.
// The known next goal can already supply a rune locally. Only marginal
// opportunities receive credit. Prices and this choice's local buffs never enter.
fn utility(new: &[Effect], base: &[Effect]) -> (bool, bool, bool, usize) {
    let gain = |e| new.contains(&e) && !base.contains(&e);
    let added_pair = (gain(Power) && (gain(Opulent) || base.contains(&Opulent)))
        || (gain(Opulent) && base.contains(&Power));
    (
        added_pair,
        gain(Opulent),
        gain(Power),
        [Bond, Time, Death, Oath]
            .iter()
            .filter(|&&e| gain(e))
            .count(),
    )
}
pub(super) fn rank(
    choices: &[Choice],
    base: &[Effect],
    goal: Option<&Destination>,
    league: &str,
    now: DateTime<Utc>,
) -> Option<(usize, bool)> {
    if choices.len() < 2 || base.contains(&Bloodletting) {
        return None;
    }
    let goal = goal.filter(|t| {
        t.league == league
            && (0..900).contains(&(now - t.at).num_seconds())
            && t.goal.known()
            && !t.goal.slots.contains(&Some(Bloodletting))
            && !choices.contains(&t.goal)
    });
    let mut present = base.to_vec();
    if let Some(g) = goal {
        for &e in g.goal.slots.iter().flatten() {
            track::add(&mut present, e)
        }
    }
    let scored = choices
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            if c.marked().any(|e| e.is_none()) || c.slots.contains(&Some(Bloodletting)) {
                return None;
            }
            let new = c.marked().flatten().collect::<Vec<_>>();
            Some((i, utility(&new, &present)))
        })
        .collect::<Vec<_>>();
    let (index, best) = *scored.iter().max_by_key(|p| p.1)?;
    (choices[index].known()
        && best != Default::default()
        && scored.iter().filter(|p| p.1 == best).count() == 1)
        .then_some((index, goal.is_some()))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn make(name: &str, slots: &[Effect], cursor: usize) -> Choice {
        Choice {
            name: name.into(),
            qty: Some(1),
            slots: slots.iter().copied().map(Some).collect(),
            cursor,
            second: None,
        }
    }
    fn frame(c: &mut Chain, choices: &[Choice]) -> DateTime<Utc> {
        let t = Utc::now();
        c.observe("L", t, choices.to_vec());
        t
    }
    #[test]
    fn new_carry_over_held_and_local_price_is_not_an_input() {
        let rows = [
            make("A", &[Power, Opulent], 1),
            make("B", &[Fire, Power], 1),
        ];
        let top = |base: &[Effect]| rank(&rows, base, None, "L", Utc::now());
        assert_eq!(top(&[]), Some((0, false)));
        assert_eq!(top(&[Opulent]), Some((1, false)));
        assert_eq!(top(&[Power, Opulent]), None);
        let same = [make("C", &[Power, Fire], 1), make("D", &[Opulent, Fire], 1)];
        assert_eq!(rank(&same, &[], None, "L", Utc::now()), None);
        let now = Utc::now();
        let goal = Destination {
            goal: make("G", &[Opulent, Time], 0),
            at: now,
            league: "L".into(),
        };
        assert_eq!(rank(&rows, &[], Some(&goal), "L", now), Some((1, true)));
        assert_eq!(rank(&rows, &[], Some(&goal), "X", now), Some((0, false)));
        assert_eq!(
            rank(
                &rows,
                &[],
                Some(&goal),
                "L",
                now + chrono::Duration::minutes(16)
            ),
            Some((0, false))
        );
    }
    #[test]
    fn no_auto_carry_or_cross_league() {
        let mut c = Chain::default();
        let rows = [make("A", &[Opulent, Time], 0), make("B", &[Power, Time], 0)];
        let stamp = frame(&mut c, &rows);
        assert!(c.items.is_empty() && c.strip().steps == 0);
        c.act(stamp, Action::Pick(0)).unwrap();
        assert_eq!(c.active("L"), &[]);
        assert_eq!(c.strip().forecast, "Opulent");
        c.act(stamp, Action::Pick(1)).unwrap();
        assert_eq!(c.strip().forecast, "Power");
        assert_eq!(c.strip().steps, 1);
        c.act(stamp, Action::Pick(1)).unwrap();
        assert_eq!(c.strip().steps, 0);
        c.record_row("A", Some(1), stamp, false).unwrap();
        assert!(c.record_row("A", Some(1), stamp, false).is_err());
        assert_eq!(c.active("L"), &[Opulent]);
        assert!(c.active("other").is_empty());
        let later = stamp + chrono::Duration::milliseconds(1);
        c.observe("L", later, rows.to_vec());
        assert_eq!(c.strip().steps, 1);
        assert!(c.strip().locked);
        assert!(c.act(stamp, Action::Reset).is_err());
        assert!(c.act(later, Action::Pick(1)).is_err());
        c.act(later, Action::Next).unwrap();
        c.act(later, Action::Pick(0)).unwrap();
        c.act(later, Action::Done).unwrap();
        assert_eq!(c.strip().steps, 2);
        assert_eq!(c.items, &[Opulent]);
        c.act(later, Action::Undo).unwrap();
        assert_eq!(c.items, &[Opulent]);
        c.act(later, Action::Reset).unwrap();
        assert!(c.items.is_empty() && c.strip().steps == 0);
        c.observe("other", later, rows.to_vec());
        assert!(c.active("other").is_empty());
    }
    #[test]
    fn only_completed_marks_include_no_leech_no_implicit_atlas() {
        let a = make("A", &[Fire, Bloodletting, Opulent], 2);
        let b = make("B", &[Power, Bloodletting], 1);
        assert!(analyze(&a, &[]).risk.contains("this remnant only"));
        assert!(analyze(&b, &[]).risk.contains("marked carry"));
        assert!(analyze(&a, &[Bloodletting]).risk.contains("held"));
        assert!(rank(&[a.clone(), b.clone()], &[], None, "L", Utc::now()).is_none());
        let mut c = Chain::default();
        let t = frame(&mut c, &[a, b]);
        assert!(c.extra("A", 1, t).is_err());
        c.record_row("A", Some(1), t, false).unwrap();
        assert_eq!(c.active("L"), &[Opulent]);
        assert!(c.extra("B", 0, t).is_err());
        assert!(c.extra("A", 2, t).is_err());
        assert_eq!(c.extra("A", 1, t), Ok(Bloodletting));
        assert!(c.extra("A", 0, t).is_err());
        assert_eq!(c.active("L"), &[Opulent, Bloodletting]);
        assert!(c.strip().held.contains("NO LIFE LEECH"));
    }
    #[test]
    fn pair_requires_exact_stack_explicit_completion_unknown_stays_unknown() {
        let mut a = make("Orb", &[Adaptive, Protective], 0);
        a.second = Some(1);
        let mut b = make("Orb", &[Adaptive, Arcane, Tidal], 0);
        b.qty = Some(2);
        b.second = Some(1);
        let mut c = Chain::default();
        let t = frame(&mut c, &[a.clone(), b]);
        assert!(c.option("Orb").is_err());
        assert!(c.record_row("Orb", Some(3), t, true).is_err());
        c.act(t, Action::Pick(1)).unwrap();
        assert!(c.items.is_empty());
        assert_eq!(c.strip().forecast, "Adaptive + Arcane");
        c.record_row("Orb", Some(2), t, true).unwrap();
        assert_eq!(c.items, &[Adaptive, Arcane]);
        assert!(c.record_row("Orb", Some(1), t, true).is_err());
        c.clear(false);
        a.slots[1] = None;
        let t = frame(&mut c, &[a]);
        c.act(t, Action::Pick(0)).unwrap();
        assert!(c.strip().forecast.contains('?'));
        assert!(c.act(t, Action::Done).is_err());
        assert!(c.act(t, Action::Second).is_err());
        c.act(t, Action::First).unwrap();
        assert_eq!(c.items, &[Adaptive]);
    }
    #[test]
    fn reading_is_optional_and_prior_pending_can_be_confirmed_on_next_board() {
        let a = [make("A", &[Opulent, Time], 0)];
        let b = [make("B", &[Power, Time], 0)];
        let mut c = Chain::default();
        let t = frame(&mut c, &a);
        c.act(t, Action::Pick(0)).unwrap();
        let f = frame(&mut c, &b);
        assert!(c.items.is_empty() && c.strip().selected.is_none());
        assert_eq!(c.strip().steps, 1);
        assert_eq!(c.strip().forecast, "Opulent");
        c.act(f, Action::Done).unwrap();
        assert_eq!(c.items, &[Opulent]);
        c.act(f, Action::Pick(0)).unwrap();
        assert_eq!(c.strip().forecast, "Opulent + Power");
        assert_eq!(c.items, &[Opulent]);
        frame(&mut c, &a);
        assert_eq!(c.strip().steps, 2);
        assert!(c.strip().locked);
        assert!(!c.applicable("L", &[]));
        c.observe("Other", Utc::now(), a.to_vec());
        assert!(c.items.is_empty() && c.strip().steps == 0);
    }
}
