//! One capture, bounded OCR on the same image. Retain only known game names, never the screen,
//! coordinates, chat or arbitrary OCR text. A sighting isn't ownership.
use crate::{ritual_model::Rect, scan::Line};
pub mod notebook;
pub mod session;

struct Entry(&'static str, &'static str, &'static str, u8);
// English game identifiers. Priorities are local farming preferences, not prices.
const ROUTES: &[Entry] = &[
    Entry("Fallen Stars", "Moor of Fallen Skies", "8–10 rune slots", 5),
    Entry("Reflective Waters", "The Fractured Lake", "ring bases", 4),
    Entry("A good fellow", "Moment of Zen", "Seer", 4),
    Entry("Almost Paradise", "Untainted Paradise", "experience", 2),
    Entry("All that Glitters", "Castaway", "gold", 1),
    Entry("Crazed Chieftain", "The Jade Isles", "boss drop chance", 3),
    Entry("Origin of the Fall", "Obscure Island", "Olroth", 3),
    Entry("Stardrinker", "Secluded Temple", "Uhtred", 3),
    Entry("Last to Fall", "Mournful Cliffside", "Vorana", 3),
    Entry("End of the Circle", "Sprawling Jungle", "Medved", 3),
    Entry("Cold as ice", "Frigid Bluffs", "Expedition", 3),
    Entry("Nothing to drink", "Stagnant Basin", "oil", 2),
    Entry("Unknown Ruins", "Exhumed Ruins", "leylines", 2),
    Entry("Endless Cliffs", "Craggy Peninsula", "rogue exiles", 2),
    Entry("Sulphite", "Scorched Cay", "item rarity", 2),
    Entry("Warm but risky", "Grazed Prairie", "Azmeri spirits", 2),
    Entry(
        "It's dry at least",
        "Sloughed Gully",
        "monster effectiveness",
        1,
    ),
    // Two guides swap these destinations. Until a reveal is verified,
    // keep only the literal clue and exclude it from benefit ranking.
    Entry("Something Fishy", "", "", 0),
    Entry("Bleak and Awful", "", "", 0),
    Entry("Wild Roaming Free", "Lush Isle", "hoards", 2),
];
fn key(s: &str) -> String {
    let k: String = s
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    // Older captions and abbreviated, handwritten rumour spellings.
    // Keep persisted keys stable across local upgrades.
    match k.as_str() {
        "somethinfishy" => "somethingfishy".into(),
        "nothintodrink" => "nothingtodrink".into(),
        "thelasttofall" => "lasttofall".into(),
        "lakeofkalandra" => "thefracturedlake".into(),
        "jadeisles" => "thejadeisles".into(),
        "lushisland" => "lushisle".into(),
        _ => k,
    }
}
#[derive(Clone)]
pub struct Stop {
    route: &'static Entry,
    pub rect: Rect,
    seen: bool,
    held: bool,
    update: Option<bool>,
}
#[derive(Clone)]
pub struct Chart {
    pub stops: Vec<Stop>,
    pub anchor: (i32, i32),
    pub visible: usize,
    pub scope: Option<notebook::Scope>,
    pub items: crate::expedition_prices::ChartItems,
}
pub fn detect(lines: &[Line]) -> Option<Chart> {
    let mark = lines
        .iter()
        .find(|l| {
            matches!(
                key(&l.text).as_str(),
                "rumours"
                    | "rumors"
                    | "islandrumours"
                    | "islandrumors"
                    | "unchartedisland"
                    | "unchartedislands"
            )
        })?
        .rect;
    let em = mark.h.max(8);
    let mut stops = Vec::<Stop>::new();
    for l in lines {
        if l.rect.y < mark.y || l.rect.y - mark.y > 24 * em || (l.rect.x - mark.x).abs() > 24 * em {
            continue;
        }
        let k = key(&l.text);
        let (update, name) = if let Some(s) = k
            .strip_prefix("owned")
            .or_else(|| k.strip_prefix("collected"))
        {
            (Some(true), s)
        } else if let Some(s) = k.strip_prefix("unowned") {
            (Some(false), s)
        } else {
            (None, k.as_str())
        };
        let Some(route) = ROUTES
            .iter()
            .find(|r| key(r.0) == name || (!r.1.is_empty() && key(r.1) == name))
        else {
            continue;
        };
        if let Some(prev) = stops.iter_mut().find(|s| s.route.0 == route.0) {
            if update.is_some() {
                prev.update = update;
                prev.held = update == Some(true);
            }
            continue;
        }
        stops.push(Stop {
            route,
            rect: l.rect,
            seen: false,
            held: update == Some(true),
            update,
        });
    }
    if stops.is_empty() {
        return None;
    }
    Some(Chart {
        visible: stops.len(),
        stops,
        anchor: (mark.x, mark.y),
        scope: None,
        items: Default::default(),
    })
}
impl Chart {
    // The list displayed by Animori is sorted by recommendation. Retain the
    // real route index so a change of rank cannot flip another island.
    pub fn display_order(&self) -> Vec<usize> {
        let mut indices: Vec<_> = (0..self.stops.len()).collect();
        indices.sort_by_key(|&i| {
            (
                i >= self.visible,
                self.stops[i].held,
                std::cmp::Reverse(self.stops[i].route.3),
            )
        });
        indices
    }
    pub fn held(&self, i: usize) -> Option<bool> {
        self.stops.get(i).map(|s| s.held)
    }
    pub fn rows(&self) -> Vec<(Rect, String, String)> {
        let best = self
            .stops
            .iter()
            .take(self.visible)
            .filter(|s| !s.held && s.route.3 > 0)
            .map(|s| s.route.3)
            .max();
        self.stops
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let past = i >= self.visible;
                let state = if past {
                    if s.held {
                        "History · owned"
                    } else {
                        "History only"
                    }
                } else if s.held {
                    "Owned"
                } else if best == Some(s.route.3) {
                    "Pick"
                } else if s.route.3 == 0 {
                    "Unverified"
                } else {
                    "Option"
                };
                let seen = if s.seen && !s.held && !past {
                    " · seen"
                } else {
                    ""
                };
                if s.route.3 == 0 {
                    let hint = if !past && !s.held {
                        "Island unverified"
                    } else {
                        state
                    };
                    return (
                        s.rect,
                        format!("{hint}{seen}"),
                        format!(
                            "{} · {state}{seen} · Barren Atoll / Bleached Shoals unresolved",
                            s.route.0
                        ),
                    );
                }
                let tag = format!("{state} · {}{seen}", s.route.2);
                (
                    s.rect,
                    tag.clone(),
                    format!("{} / {} · {tag}", s.route.0, s.route.1),
                )
            })
            .collect()
    }
    pub fn overlay_rows(&self) -> impl Iterator<Item = (Rect, String, String)> {
        self.rows().into_iter().take(self.visible)
    }
}
#[test]
fn names_ownership_and_leagues_are_separate() {
    let folder = tempfile::tempdir().unwrap();
    let make = |text: &str| Line {
        text: text.to_owned(),
        rect: Rect {
            x: 10,
            y: 12,
            w: 40,
            h: 12,
        },
    };
    let mut chart = detect(&[
        make("Rumors"),
        make("Owned: Fallen Stars..."),
        make("Reflective Waters"),
        make("Lake of Kalandra"),
    ])
    .unwrap();
    chart
        .save_at(
            folder.path(),
            notebook::Scope::new("league", "Cape", notebook::NONE).unwrap(),
        )
        .unwrap();
    assert_eq!(chart.rows().len(), 2);
    assert!(chart.rows()[1].1.starts_with("Pick"));
    for league in ["league", "other"] {
        let mut chart = detect(&[
            make("Rumours"),
            make("Fallen Stars"),
            make("Reflective Waters"),
        ])
        .unwrap();
        chart
            .save_at(
                folder.path(),
                notebook::Scope::new(league, "Cape", notebook::NONE).unwrap(),
            )
            .unwrap();
        assert_eq!(chart.rows()[0].1.starts_with("Owned"), league == "league");
        assert_eq!(chart.rows()[1].1.contains("seen"), league == "league");
    }
    assert!(detect(&[make("Fallen Stars")]).is_none());
    assert!(detect(&[make("Rumours"), make("Fallen Star")]).is_none());
}

pub(crate) fn paper(
    shot: &crate::scan::Shot,
    area: Rect,
    scale: usize,
    skew: f64,
    ceiling: f64,
) -> crate::scan::Shot {
    let w = area.w as usize * scale;
    let h = area.h as usize * scale;
    let sample = |x: usize, y: usize| -> f64 {
        let i = ((y + area.y as usize) * shot.width as usize + x + area.x as usize) * 4;
        shot.bgra[i + 1] as f64
    };
    let mut pixels = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let v = y as f64 / scale as f64;
        let top = v as usize;
        let bottom = (top + 1).min(area.h as usize - 1);
        let dy = v.fract();
        let mut row: Vec<f64> = Vec::with_capacity(w);
        for x in 0..w {
            let u = (x as f64 / scale as f64 - (v - area.h as f64 / 2.) * skew)
                .clamp(0., area.w as f64 - 1.);
            let left = u as usize;
            let right = (left + 1).min(area.w as usize - 1);
            let dx = u.fract();
            let l = sample(left, top) * (1. - dy) + sample(left, bottom) * dy;
            let r = sample(right, top) * (1. - dy) + sample(right, bottom) * dy;
            row.push(l * (1. - dx) + r * dx);
        }
        let mut sort = row.clone();
        sort.sort_unstable_by(f64::total_cmp);
        let bg = sort[sort.len() * 2 / 3];
        for value in row {
            let c = ((value - bg + ceiling) * 12. + 128.).clamp(0., 255.) as u8;
            pixels.extend_from_slice(&[c, c, c, 255])
        }
    }
    crate::scan::Shot {
        width: w as u32,
        height: h as u32,
        origin: (0, 0),
        bgra: pixels,
    }
}

// Handwritten rumour labels are only interpreted inside a titled,
// geometrically bounded Uncharted Waters tooltip on the same frame.
fn distance(a: &str, b: &str) -> usize {
    let mut prev = (0..=b.len()).collect::<Vec<_>>();
    for (i, ca) in a.bytes().enumerate() {
        let mut diagonal = prev[0];
        prev[0] = i + 1;
        for (j, cb) in b.bytes().enumerate() {
            let next = prev[j + 1];
            prev[j + 1] = (prev[j] + 1)
                .min(next + 1)
                .min(diagonal + usize::from(ca != cb));
            diagonal = next;
        }
    }
    prev[b.len()]
}
fn vote(text: &str) -> Option<(usize, usize)> {
    let mut query = key(text);
    if query.len() < 6 || query.len() > 23 {
        return None;
    }
    // Narrowly bounded edits for handwritten script. Suffixes like "fall" and
    // "drink" on their own never suffice; a second observation must agree.
    query = query
        .replace("driwk", "drink")
        .replace("ruiws", "ruins")
        .replace("ruiwg", "ruins");
    if query.contains("nothinto") {
        query = query.replace("nothinto", "nothingto");
    }
    if query.contains("somethinfi") {
        query = query.replace("somethinfi", "somethingfi");
    }
    let mut ranked = ROUTES
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let name = key(r.0);
            let mut error = written_distance(&query, &name);
            if name == "nothingtodrink" && query.starts_with("no") && query.ends_with("todrink") {
                error = error.min(distance(&query, "nothintodrink"));
            }
            (error, i, name.len())
        })
        .collect::<Vec<_>>();
    ranked.sort_unstable();
    let (error, i, n) = ranked[0];
    (error * 10 <= n * 5 && error + 2 <= ranked[1].0 && query.len() * 3 >= n * 2)
        .then_some((i, error))
}
pub fn tooltip(shot: &crate::scan::Shot, lines: &[Line]) -> Option<Chart> {
    let title = lines
        .iter()
        .find(|l| key(&l.text) == "unchartedwaters")?
        .rect;
    let unit = title.w;
    if !(120..=750).contains(&unit) || title.h < unit / 25 || title.h > unit / 6 {
        return None;
    }
    let center = title.x + unit / 2;
    let end = lines
        .iter()
        .find(|l| {
            matches!(key(&l.text).as_str(), "consumes" | "requires")
                && (l.rect.x + l.rect.w / 2 - center).abs() < unit / 5
                && (unit / 2..=unit).contains(&(l.rect.y - title.y))
        })?
        .rect;
    let left = (center - unit * 55 / 100 - shot.origin.0).max(0);
    let top = title.y + unit * 41 / 100 - shot.origin.1;
    let w = (shot.width as i32 - left).min(unit * 11 / 10);
    let h = end.y - top - shot.origin.1 - unit / 40;
    if w < unit * 2 / 3 || top < 0 || h < unit / 12 || top + h > shot.height as i32 {
        return None;
    }
    let area = Rect {
        x: left,
        y: top,
        w,
        h,
    };
    let mut votes: Vec<Vec<(usize, usize, Rect, usize)>> = vec![vec![]; 3];
    let mut add = |l: &Line, pass: usize| {
        let r = l.rect;
        let row = (r.y + r.h / 2 - title.y) * 100 / unit;
        if !(43..=86).contains(&row)
            || (r.x + r.w / 2 - center).abs() > unit / 6
            || r.w < unit / 5
            || r.w > unit
            || r.y >= end.y
        {
            return;
        }
        let slot = ((row - 43) / 15).min(2) as usize;
        if let Some((index, err)) = vote(&l.text) {
            votes[slot].push((index, err, r, pass))
        }
    };
    for l in lines {
        add(l, 0);
    }
    let up = (540 / unit).clamp(1, 4) as usize;
    for (index, (skew, ceiling)) in [
        (0., 65.),
        (-0.09, 64.),
        (0., 39.),
        (-0.16, 68.),
        (0.05, 54.),
        (0., 86.),
    ]
    .into_iter()
    .enumerate()
    {
        let pass = paper(shot, area, up, skew, ceiling);
        for mut l in crate::scan::recognize(pass).ok()? {
            let r = &mut l.rect;
            r.x = r.x / up as i32 + left + shot.origin.0;
            r.y = r.y / up as i32 + top + shot.origin.1;
            r.w /= up as i32;
            r.h /= up as i32;
            add(&l, index + 1);
        }
    }
    let mut output = vec![Line {
        text: "Island Rumours".into(),
        rect: title,
    }];
    for list in votes {
        let Some((i, rect)) = accepted(&list) else {
            continue;
        };
        output.push(Line {
            text: ROUTES[i].0.into(),
            rect,
        });
    }
    let mut chart = detect(&output)?;
    chart.items = crate::expedition_prices::ChartItems::read(shot, lines, center, unit, end);
    Some(chart)
}
#[test]
fn bounded_names() {
    assert!(vote("Realm of the unknown").is_none());
    assert!(vote("Some fish").is_none());
    assert_eq!(
        ROUTES[vote("Nothin' to drink...").unwrap().0].0,
        "Nothing to drink"
    );
    assert_eq!(
        ROUTES[vote("Somethin' fishy...").unwrap().0].0,
        "Something Fishy"
    );
}

// The parchment text uses a handwritten n that OCR sometimes reads as w.
// Allow that confusion only where the reference expects n and require
// another visual pass for corrected (non-literal) words.
fn written_distance(query: &str, name: &str) -> usize {
    let regular = distance(query, name);
    if query.len() != name.len() || !query.contains('w') {
        return regular;
    }
    let mut fixes = 0;
    let mut other = 0;
    for (a, b) in query.bytes().zip(name.bytes()) {
        if a == b {
            continue;
        }
        if a == b'w' && b == b'n' {
            fixes += 1
        } else {
            other += 1
        }
    }
    if fixes >= 2 && other <= 2 {
        regular.min(other + 2)
    } else {
        regular
    }
}
fn accepted(list: &[(usize, usize, Rect, usize)]) -> Option<(usize, Rect)> {
    let &(i, best, rect, _) = list.iter().min_by_key(|v| v.1)?;
    let observers = list
        .iter()
        .map(|v| v.3)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    if list.iter().any(|v| v.0 != i)
        || best > 1 && observers < 2
        || best > 4
        || best * 3 > key(ROUTES[i].0).len() && observers < 3
    {
        return None;
    }
    Some((i, rect))
}
#[test]
fn repeated_or_conflicting_labels_are_not_votes() {
    let r = Rect {
        x: 4,
        y: 4,
        w: 90,
        h: 20,
    };
    let a = vote("Uwkwoww rurws...").unwrap();
    assert_eq!(ROUTES[a.0].0, "Unknown Ruins");
    assert!(a.1 >= 2);
    assert!(accepted(&[(a.0, a.1, r, 0), (a.0, a.1, r, 0)]).is_none());
    assert!(accepted(&[(a.0, 0, r, 0), (0, 1, r, 1)]).is_none());
    assert!(accepted(&[(a.0, a.1, r, 1), (a.0, a.1, r, 2)]).is_some());
    assert!(vote("to drink").is_none());
    assert!(vote("ruins").is_none());
}

#[test]
fn conflicting_island_guides_cannot_assign_a_reward_or_ownership() {
    let line = |text: &str| Line {
        text: text.into(),
        rect: Rect {
            x: 10,
            y: 12,
            w: 40,
            h: 12,
        },
    };
    let c = detect(&[
        line("Island Rumours"),
        line("Somethin' fishy..."),
        line("Owned: Barren Atoll"),
        line("Bleak and awful..."),
        line("Bleached Shoals"),
    ])
    .unwrap();
    assert_eq!(c.visible, 2);
    for (_, hint, row) in c.rows() {
        assert_eq!(hint, "Island unverified");
        assert!(
            row.contains("unresolved") && !row.contains("gold") && !row.contains("strongboxes")
        );
    }
    assert!(detect(&[line("Rumours"), line("Bleached Shoals")]).is_none());
    assert_eq!(key("The last to fall..."), key("Last to Fall"));
    assert_eq!(key("Lush Island"), key("Lush Isle"));
}

pub const GOALS: [&str; 4]=["Loot","Bosses","XP","Gold"];
impl Chart {
    // Local preferences. None of these ratings are monetary values.
    pub fn clue(&self,i:usize,goal:usize)->(&'static str,String,&'static str){
        let r=self.stops[i].route;
        if r.3==0{return (r.0,"Destination disputed".into(),"Unverified")}
        let yes=match goal {
            0=>r.3>=4 || matches!(r.2,"hoards"|"oil"|"Expedition"|"item rarity"),
            1=>matches!(r.2,"Olroth"|"Uhtred"|"Vorana"|"Medved"|"boss drop chance"),
            2=>r.2=="experience",
            3=>r.2=="gold",
            _=>false
        };
        (r.0,format!("{}  /  {}",r.1,r.2),if yes {"Useful"}else{"Situational"})
    }
}

#[cfg(test)]
#[test]
fn goals_are_preferences_and_disputed_destinations_have_no_benefit(){
    let mut c=Chart{stops:vec![],anchor:(0,0),visible:ROUTES.len(),scope:None,items:Default::default()};
    for route in ROUTES {
        let i=c.stops.len();
        c.stops.push(Stop{route,rect:Rect{x:1,y:1,w:20,h:20},held:false,seen:false,update:None});
        if route.3==0{for g in 0..4 {assert_eq!(c.clue(i,g).2,"Unverified");}}
        for (g,tag) in [(2,"experience"),(3,"gold")] {
            if route.2==tag {
                assert_eq!(c.clue(i,g).2,"Useful");
                assert_eq!(c.clue(i,0).2,"Situational");
            }
        }
    }
}
