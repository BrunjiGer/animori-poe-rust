//! PoE 2 desktop Ritual stash, separate from the Favours board. No hooks,
//! cursor movement or account reads. Coordinates are layout facts relative
//! to the 70-pixel slot. See numerals for contrast checks.
use crate::{
    ritual_model::{Cell, Rect},
    scan::Shot,
    stash::Stash,
};
const SLOTS: &[(i32, i32, &str)] = &[
    (565, 107, "Call of the Shadows"),
    (296, 242, "Omen of Homogenising Coronation"),
    (490, 242, "Omen of Gambling"),
    (571, 242, "Omen of Bartering"),
    (170, 359, "Omen of Sinistral Exaltation"),
    (251, 359, "Omen of Dextral Exaltation"),
    (332, 359, "Omen of Greater Exaltation"),
    (449, 359, "Omen of Sinistral Erasure"),
    (530, 359, "Omen of Dextral Erasure"),
    (611, 359, "Omen of Whittling"),
    (210, 440, "Omen of Homogenising Exaltation"),
    (291, 440, "Omen of Catalysing Exaltation"),
    (449, 440, "Omen of Chaotic Rarity"),
    (530, 440, "Omen of Chaotic Quantity"),
    (611, 440, "Omen of Chaotic Monsters"),
    (692, 440, "Omen of Chaotic Effectiveness"),
    (192, 557, "Omen of Sinistral Annulment"),
    (273, 557, "Omen of Dextral Annulment"),
    (390, 557, "Omen of Chance"),
    (471, 557, "Omen of the Ancients"),
    (588, 557, "Omen of the Blessed"),
    (669, 557, "Omen of Sanctification"),
    (192, 674, "Omen of Dextral Crystallisation"),
    (273, 674, "Omen of Sinistral Crystallisation"),
    (170, 809, "Omen of Resurgence"),
    (251, 809, "Omen of Amelioration"),
    (332, 809, "Omen of Refreshment"),
    (449, 809, "Omen of the Hunt"),
    (530, 809, "Omen of Answered Prayers"),
    (611, 809, "Omen of Secret Compartments"),
    (692, 809, "Omen of Reinforcements"),
    (296, 107, "An Audience with the King"),
    (431, 108, "Head of the King"),
    (46, 144, "Omen of Sinistral Coronation"),
    (46, 216, "Omen of Dextral Coronation"),
    (46, 288, "Omen of Sinistral Alchemy"),
    (46, 360, "Omen of Dextral Alchemy"),
    (46, 432, "Omen of Corruption"),
    (46, 504, "Omen of Greater Annulment"),
    (171, 107, "Petition Splinter"),
];
pub(crate) fn pixel(s: &Shot, x: i32, y: i32) -> [u8; 3] {
    if x < 0 || y < 0 || x >= s.width as i32 || y >= s.height as i32 {
        return [0; 3];
    }
    let i = 4 * (y as usize * s.width as usize + x as usize);
    [s.bgra[i], s.bgra[i + 1], s.bgra[i + 2]]
}
pub(crate) fn blue([b, g, r]: [u8; 3]) -> bool {
    b > 39 && b as u32 * 100 > 165 * g.max(r) as u32
}
pub fn count(s: &Shot, r: Rect) -> Option<u32> {
    specialist_count(s, r, r.w as f64 / 70.0)
}
pub(crate) use crate::numerals::read as specialist_count;
fn locate(s: &Shot, scale: f64, ox: i32, oy: i32) -> Option<Stash> {
    let px = |p: i32| (p as f64 * scale).round() as i32;
    let mut cells = vec![];
    let mut counts = vec![];
    let mut regular = 0;
    let mut lines = std::collections::HashSet::new();
    let mut tested = 0;
    for &(x, y, name) in SLOTS {
        let (cx, cy) = (ox + px(x), oy + px(y));
        if cx < px(36)
            || cy < px(36)
            || cx + px(36) >= s.width as i32
            || cy + px(36) >= s.height as i32
        {
            continue;
        }
        let mut filled = 0;
        let mut frame = 0;
        let mut inside = 0;
        for k in (-28..=28).step_by(4) {
            for (dx, dy) in [(-34, k), (34, k), (k, -34), (k, 34)] {
                if blue(pixel(s, cx + px(dx), cy + px(dy))) {
                    inside += 1
                }
            }
            for (dx, dy) in [(-37, k), (37, k), (k, -37), (k, 37)] {
                if !blue(pixel(s, cx + px(dx), cy + px(dy))) {
                    frame += 1
                }
            }
            for j in (-28..=28).step_by(4) {
                filled += blue(pixel(s, cx + px(k), cy + px(j))) as i32;
            }
        }
        tested += 1;
        if filled < 36 {
            continue;
        }
        let ok = inside > 24 && frame > 48;
        if ok {
            regular += 1;
            lines.insert(y);
        }
        let rect = Rect {
            x: cx - px(35),
            y: cy - px(35),
            w: px(70),
            h: px(70),
        };
        let qty = ok.then(|| specialist_count(s, rect, scale)).flatten();
        let known = ok
            && (animori_market::reward_name(name).is_some()
                || matches!(
                    name,
                    "Call of the Shadows"
                        | "An Audience with the King"
                        | "Head of the King"
                        | "Petition Splinter"
                ));
        cells.push(Cell {
            rect,
            name: known.then(|| name.to_owned()),
            confidence: if known { 1.0 } else { 0.0 },
        });
        counts.push(qty);
    }
    // Require independent columns/rows and full framing, not a blue inventory.
    if tested < 31 || regular < 5 || lines.len() < 3 || regular * 5 < cells.len() * 4 {
        return None;
    }
    Some(Stash {
        tab: "Ritual".into(),
        names: cells.iter().filter_map(|c| c.name.clone()).collect(),
        cells,
        counts,
    })
}
pub fn detect(s: &Shot) -> Option<Stash> {
    for (scale, crop) in [
        (s.height as f64 / 1440., false),
        (s.width as f64 / 888., true),
    ] {
        if !(0.62..=2.55).contains(&scale) {
            continue;
        }
        if crop && (s.height as f64 / scale - 911.).abs() > 48. {
            continue;
        }
        let (x, y) = if crop {
            (0, 0)
        } else {
            ((13. * scale).round() as i32, (132. * scale).round() as i32)
        };
        if let Some(found) = locate(s, scale, x, y) {
            return Some(found);
        }
    }
    None
}
pub fn rows(tab: &Stash) -> (Vec<crate::toolkit::Entry>, Vec<String>) {
    let mut totals = std::collections::BTreeMap::<String, u32>::new();
    let mut missing = vec![];
    for (i, c) in tab.cells.iter().enumerate() {
        match (c.name.as_deref(), tab.counts.get(i).copied().flatten()) {
            (Some(name), Some(n)) if n > 0 => *totals.entry(name.to_owned()).or_default() += n,
            (Some(name), _) => missing.push(format!("{} · quantity unread", name)),
            (None, Some(n)) if n>0 => missing.push(format!("Unidentified slot at {},{} - {} units excluded", c.rect.x, c.rect.y, n)),
            _ => missing.push(format!("Unidentified slot at {},{}", c.rect.x, c.rect.y)),
        }
    }
    (
        totals
            .into_iter()
            .map(|(name, qty)| crate::toolkit::Entry {
                tab: tab.tab.clone(),
                name,
                qty,
                unit: None,
            })
            .collect(),
        missing,
    )
}
#[test]
fn readable_quantity_in_free_slot_is_visible_but_not_an_estimate(){
    let tab=Stash {
        tab:"Orbs".into(), names:vec![], counts:vec![Some(8)],
        cells:vec![crate::ritual_model::Cell{name:None, confidence:0., rect:crate::ritual_model::Rect{x:120,y:606,w:70,h:70}}],
    };
    let (items,unread)=rows(&tab);
    assert!(items.is_empty());
    assert_eq!(unread,["Unidentified slot at 120,606 - 8 units excluded"]);
}
#[test]
fn merge_duplicate_stacks_and_exclude_missing() {
    let c = |name: Option<&str>| Cell {
        name: name.map(str::to_owned),
        rect: Rect {
            x: 0,
            y: 0,
            w: 70,
            h: 70,
        },
        confidence: 1.,
    };
    let stash = Stash {
        tab: "Ritual".into(),
        names: vec![],
        cells: vec![
            c(Some("Omen")),
            c(Some("Omen")),
            c(None),
            c(Some("Other")),
            c(Some("Empty")),
        ],
        counts: vec![Some(3), Some(3), Some(7), None, Some(0)],
    };
    let (entries, unknown) = rows(&stash);
    assert_eq!((entries.len(), entries[0].qty, unknown.len()), (1, 6, 3));
}
