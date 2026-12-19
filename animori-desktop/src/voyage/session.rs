//! No point or active Saga set is proven by an island tooltip. Keep one
//! temporary, unbound batch until its owner binds or clears it. A frame
//! contributes only canonical names, never inferred ownership or coordinates.
use super::{Chart, Rect};

#[derive(Default)]
pub struct Session {
    league: String,
    draft: Option<Chart>,
}
impl Session {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn snapshot(&mut self, league: &str) -> Option<Chart> {
        if self.league != league {
            self.clear();
        }
        self.draft.clone()
    }
    pub fn observe(&mut self, league: &str, frame: &Chart) -> Option<usize> {
        if self.league != league {
            self.clear();
        }
        if league.trim().is_empty()
            || frame.scope.is_some()
            || frame.visible == 0
            || frame.visible > frame.stops.len()
        {
            return None;
        }
        self.league = league.into();
        let batch = self.draft.get_or_insert_with(|| Chart {
            stops: Vec::new(),
            visible: 0,
            scope: None,
            anchor: (0, 0),
            items: Default::default(),
        });
        let mut added = 0;
        for item in &frame.stops[..frame.visible] {
            if batch.stops.iter().any(|s| s.route.0 == item.route.0) {
                continue;
            }
            batch.stops.insert(
                added,
                super::Stop {
                    route: item.route,
                    seen: false,
                    held: false,
                    update: None,
                    rect: Rect {
                        x: 0,
                        y: 0,
                        w: 0,
                        h: 0,
                    },
                },
            );
            added += 1;
        }
        batch.visible = batch.stops.len();
        Some(added)
    }

    // Reject a delayed click if a newer frame changed the row at this index.
    pub fn mark(&mut self, league: &str, index: usize, name: &str) -> Option<Chart> {
        if self.league != league {
            return None;
        }
        let draft = self.draft.as_mut()?;
        let stop = draft.stops.get_mut(index)?;
        if stop.route.0 != name {
            return None;
        }
        stop.held = !stop.held;
        // Returning to the initial state must not erase an existing saved mark.
        stop.update = stop.held.then_some(true);
        Some(draft.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Line;
    use crate::voyage::{
        detect,
        notebook::{NONE, Scope, choices, history},
    };
    fn page(names: &[&str]) -> Option<Chart> {
        let lines = std::iter::once("Island Rumours")
            .chain(names.iter().copied())
            .enumerate()
            .map(|(i, s)| Line {
                text: s.into(),
                rect: Rect {
                    x: 100,
                    y: 40 + 20 * i as i32,
                    w: 200,
                    h: 20,
                },
            })
            .collect::<Vec<_>>();
        detect(&lines)
    }
    const A: &str = "Fallen Stars";
    const B: &str = "Reflective Waters";
    const C: &str = "Sulphite";
    #[test]
    fn overlapping_pages_partial_unknown_and_manual_owned_are_independent() {
        let mut batch = Session::default();
        let ab = page(&["Owned Fallen Stars", B]).unwrap();
        assert_eq!(ab.held(0), Some(true));
        let bc = page(&[B, C]).unwrap();
        assert_eq!(batch.observe("L", &ab), Some(2));
        let first = batch.snapshot("L").unwrap();
        assert_eq!(first.held(0), Some(false));
        assert!(batch.mark("L", 0, A).unwrap().held(0).unwrap());
        assert_eq!(batch.observe("L", &bc), Some(1));
        assert_eq!(batch.observe("L", &bc), Some(0));
        assert_eq!(
            batch.observe("L", &page(&["Moor of Fallen Skies", "???"]).unwrap()),
            Some(0)
        );
        assert!(batch.mark("L", 0, A).is_none());
        assert!(page(&["???"]).is_none());
        let mut empty = bc.clone();
        empty.visible = 0;
        assert_eq!(batch.observe("L", &empty), None);
        let all = batch.snapshot("L").unwrap();
        assert_eq!(
            all.stops
                .iter()
                .map(|s| (s.route.0, s.held))
                .collect::<Vec<_>>(),
            [(C, false), (A, true), (B, false)]
        );
        assert!(all.scope.is_none());
        assert!(batch.snapshot("Other").is_none());
        assert!(batch.snapshot("L").is_none());
    }
    #[test]
    fn binding_consumes_only_this_draft_and_separates_league_point_and_sagas() {
        let dir = tempfile::tempdir().unwrap();
        let mut batch = Session::default();
        let choices = choices();
        let set = choices
            .iter()
            .find(|s| s.as_str() != NONE && *s != super::super::notebook::PROMPT)
            .unwrap();
        for (league, point, saga, page_names) in [
            ("L", "P1", NONE, vec![A, B]),
            ("L", "P2", NONE, vec![B, C]),
            ("L", "P1", set, vec![C]),
            ("L2", "P1", NONE, vec![B]),
        ] {
            let card = page(&page_names).unwrap();
            assert_eq!(batch.observe(league, &card), Some(page_names.len()));
            let mut draft = batch.snapshot(league).unwrap();
            draft
                .attach(dir.path(), Scope::new(league, point, saga).unwrap(), None)
                .unwrap();
            batch.clear();
            assert_eq!(batch.observe(league, &draft), None);
            assert!(batch.snapshot(league).is_none());
        }
        assert_eq!(history(dir.path(), "L").unwrap().len(), 3);
        assert_eq!(history(dir.path(), "L2").unwrap().len(), 1);
        let mut prior = Chart::reopen(dir.path(), Scope::new("L", "P1", NONE).unwrap()).unwrap();
        assert_eq!(prior.stops.len(), 2);
        let name = prior.stops[0].route.0;
        prior.toggle_ownership(dir.path(), "L", 0).unwrap();
        batch.observe("L", &page(&[name]).unwrap());
        batch.mark("L", 0, name);
        batch.mark("L", 0, name);
        let mut draft = batch.snapshot("L").unwrap();
        draft
            .attach(dir.path(), Scope::new("L", "P1", NONE).unwrap(), None)
            .unwrap();
        assert_eq!(draft.held(0), Some(true));
    }
}
