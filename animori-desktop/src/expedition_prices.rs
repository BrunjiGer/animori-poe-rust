//! Only price objects actually named on the scanned panel. An island name
//! or a boss hint is never evidence of a drop, a Saga or a guaranteed return.
use crate::{
    prices::{Book, Quote},
    ritual_model::Rect,
    scan::{Line, Shot},
};
use chrono::{DateTime, Utc};

const LOGBOOK: &str = "Expedition Logbook";
const SAGAS: [&str; 4] = [
    "Medved's Saga",
    "Uhtred's Saga",
    "Olroth's Saga",
    "Vorana's Saga",
];
pub const REWARD_FEEDS: &[&str] = &["Expedition", "Verisium", "Currency", "Runes"];

pub fn is_saga(name: &str) -> bool {
    SAGAS.iter().any(|s| s.eq_ignore_ascii_case(name))
}
pub fn quote<'a>(book: &'a Book, name: &str, now: DateTime<Utc>) -> Option<Quote<'a>> {
    // An unspecified roll has no market identity, even if a feed gains
    // a similarly named row. Its on-screen count is still meaningful.
    // Current feeds do not establish gem type, level and variant. A
    // bare name match or lower-level listing is never a quote here.
    if name.trim().eq_ignore_ascii_case("Random Currency") || crate::runeshape::gem_label(name).is_some() {
        return None;
    }
    let allowed: &[&str] = if is_saga(name) {
        &["Ritual"]
    } else if name.eq_ignore_ascii_case(LOGBOOK) {
        &["Expedition"]
    } else {
        REWARD_FEEDS
    };
    let key = name.trim().to_lowercase();
    let mut matches = allowed
        .iter()
        .filter_map(|f| book.feeds.get(*f))
        .filter_map(|feed| {
            let (label, value) = feed.index.get(&key)?;
            Some((label, *value, feed.checked_at))
        });
    let (label, value, at) = matches.next()?;
    if matches.next().is_some()
        || !label.eq_ignore_ascii_case(name.trim())
        || !value.is_finite()
        || value <= 0.
    {
        return None;
    }
    let age_minutes = crate::prices::age(now, at?)?;
    (age_minutes <= 360).then_some(Quote {
        name: label,
        value,
        age_minutes,
        fresh: age_minutes < 90,
    })
}

#[derive(Clone, Default)]
pub struct ChartItems {
    logbook: bool,
    saga: Option<&'static str>,
}
fn centered(rect: Rect, center: i32, unit: i32) -> bool {
    (rect.x + rect.w / 2 - center).abs() < unit / 5
}
fn logbook_text(s: &str) -> bool {
    s.trim().eq_ignore_ascii_case(LOGBOOK)
}
// The red (unavailable) requirement is sometimes missed at small UI scales.
// Enlarge just the footer from the original PNG / single manual capture.
fn small_footer(shot: &Shot, center: i32, unit: i32, end: Rect) -> bool {
    // The icon is left of the name. Keep the whole caption but exclude
    // the icon and the decorative line below it, relative to the title.
    let x = center - unit * 31 / 100 - shot.origin.0;
    let w = unit * 82 / 100;
    let y = end.y + end.h - shot.origin.1;
    let h = unit * 14 / 100;
    if unit > 330
        || unit < 120
        || x < 0
        || y < 0
        || x + w > shot.width as i32
        || y + h > shot.height as i32
    {
        return false;
    }
    let recognize = |scale: i32| {
        let mut bgra = Vec::with_capacity((w * h * 4 * scale * scale) as usize);
        for row in 0..h * scale {
            for col in 0..w * scale {
                let i = (((y + row / scale) as usize) * shot.width as usize
                    + (x + col / scale) as usize)
                    * 4;
                let red = shot.bgra[i + 2];
                let v = 255 - red.saturating_sub(96).saturating_mul(3);
                bgra.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let footer = Shot {
            width: (w * scale) as u32,
            height: (h * scale) as u32,
            origin: (0, 0),
            bgra,
        };
        crate::scan::recognize(footer)
            .is_ok_and(|lines| matches!(lines.as_slice(),[l] if logbook_text(&l.text)))
    };
    recognize(2) && recognize(3)
}
fn visible_saga(lines: &[Line]) -> Option<&'static str> {
    let mut titles = lines.iter().filter_map(|l| {
        let text = l.text.trim().replace('’', "'");
        let name = *SAGAS.iter().find(|s| s.eq_ignore_ascii_case(&text))?;
        Some((name, l.rect))
    });
    let (name, r) = titles.next()?;
    if titles.next().is_some() {
        return None;
    }
    let boss = name.split_once('\'')?.0;
    let wanted = format!("Guarantees a {boss} encounter in the revealed biome");
    let same_panel = |l: &Line| {
        (l.rect.x + l.rect.w / 2 - (r.x + r.w / 2)).abs() < r.w / 2
            && (r.h..=r.h * 8).contains(&(l.rect.y - r.y))
    };
    // Do not infer ownership or activation. Only the named tooltip is valued.
    lines
        .iter()
        .any(|l| same_panel(l) && l.text.trim().eq_ignore_ascii_case(&wanted))
        .then_some(name)
}
impl ChartItems {
    pub fn read(shot: &Shot, lines: &[Line], center: i32, unit: i32, end: Rect) -> Self {
        let mut footer = lines.iter().filter(|l| {
            centered(l.rect, center, unit) && (end.h..=unit / 5).contains(&(l.rect.y - end.y))
        });
        let logbook = match footer.next() {
            Some(l) => logbook_text(&l.text) && footer.next().is_none(),
            None => small_footer(shot, center, unit, end),
        };
        Self {
            logbook,
            saga: visible_saga(lines),
        }
    }
    pub fn feeds(&self) -> &'static [&'static str] {
        match (self.logbook, self.saga.is_some()) {
            (true, true) => &["Expedition", "Ritual"],
            (true, false) => &["Expedition"],
            (false, true) => &["Ritual"],
            _ => &[],
        }
    }
    pub fn notes(
        &self,
        book: &Book,
        league: &str,
        unit: &str,
        now: DateTime<Utc>,
        loading: bool,
    ) -> (String, String) {
        let cost = |name| {
            let found = (book.league == league && !league.trim().is_empty())
                .then(|| quote(book, name, now))
                .flatten();
            match found {
                Some(q) if q.fresh => format!(
                    "~{} · poe.ninja {}m",
                    book.format(q.value, unit),
                    q.age_minutes
                ),
                Some(q) => format!("stale ({}m)", q.age_minutes),
                None if loading => "Loading prices".into(),
                None => "No quote".into(),
            }
        };
        let entry = if self.logbook {
            format!("Entry · 1 Logbook · {}", cost(LOGBOOK))
        } else {
            "Entry cost unknown".into()
        };
        let detail = match self.saga {
            Some(name) => format!("Shown {name} ea · {}. Island returns unknown.", cost(name)),
            None => "Island returns unknown.".into(),
        };
        (entry, detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prices::{apply_feed, reward_parts, top_stack};
    use serde_json::json;
    fn line(text: &str, x: i32, y: i32) -> Line {
        Line {
            text: text.to_owned(),
            rect: Rect {
                x,
                y,
                w: 190,
                h: 24,
            },
        }
    }
    fn sample(league: &str, now: DateTime<Utc>) -> Book {
        // Excerpts of distinct public poe.ninja observations, 18 Dec 2026 UTC.
        let mut b = Book {
            league: league.into(),
            ..Default::default()
        };
        for (feed, id, name, primary) in [
            ("Expedition", "expedition-logbook", LOGBOOK, 0.1832),
            ("Ritual", "medveds-saga", "Medved's Saga", 0.0614),
        ] {
            let v = json!({"core":{"primary":"divine","rates":{"chaos":21.82,"exalted":249.6}},
                "items":[{"id":id,"name":name}],"lines":[{"id":id,"primaryValue":primary}]});
            apply_feed(&mut b, feed, 200, None, Some(&v), now).unwrap();
        }
        b
    }
    #[test]
    fn entry_and_visible_consumable_are_not_island_income() {
        let now = Utc::now();
        let league = "Conquerors of Wraeclast";
        let mut b = sample(league, now);
        let c = ChartItems {
            logbook: true,
            saga: Some("Medved's Saga"),
        };
        let (entry, detail) = c.notes(&b, league, "ex", now, false);
        assert!(entry.contains("45.73 ex") && !entry.contains("15.33"));
        assert!(detail.contains("15.33 ex") && detail.contains("returns unknown"));
        assert!(
            !c.notes(&b, "Standard", "ex", now, false)
                .0
                .contains("45.73")
        );
        assert!(
            c.notes(&b, league, "ex", now + chrono::Duration::minutes(90), false)
                .0
                .contains("stale")
        );
        assert!(
            c.notes(
                &b,
                league,
                "ex",
                now + chrono::Duration::minutes(361),
                false
            )
            .0
            .contains("No quote")
        );
        assert_eq!(
            ChartItems::default().notes(&b, league, "ex", now, false).0,
            "Entry cost unknown"
        );
        let source = b.feeds.remove("Expedition").unwrap();
        b.feeds.insert("Currency".to_string(), source);
        assert!(quote(&b, LOGBOOK, now).is_none());
        assert!(
            c.notes(&b, league, "ex", now, true)
                .0
                .contains("Loading prices")
        );
        let feed = b.feeds.get_mut("Ritual").unwrap();
        feed.index.get_mut("medved's saga").unwrap().1 = 0.;
        assert!(quote(&b, "Medved's Saga", now).is_none());
    }
    #[test]
    fn require_named_footer_and_matching_saga_tooltip() {
        let shot = Shot {
            width: 0,
            height: 0,
            bgra: vec![],
            origin: (0, 0),
        };
        let end = line("CONSUMES:", 205, 363).rect;
        let read = |ls: &[Line]| ChartItems::read(&shot, ls, 300, 360, end);
        let title = || line("MEDVED'S SAGA", 563, 679);
        let effect = || {
            line(
                "GUARANTEES A MEDVED ENCOUNTER IN THE REVEALED BIOME",
                560,
                796,
            )
        };
        assert_eq!(
            read(&[line("Expedition Logbook", 205, 410), title(), effect()]).feeds(),
            &["Expedition", "Ritual"]
        );
        assert!(
            read(&[line("Expedition Logbook", 864, 411), title()])
                .feeds()
                .is_empty()
        );
        assert!(
            read(&[line("2x Expedition Logbook", 205, 410), effect()])
                .feeds()
                .is_empty()
        );
        assert!(
            read(&[line("Olroth's Saga", 563, 679), effect()])
                .feeds()
                .is_empty()
        );
        assert!(
            read(&[line("End of the Circle", 200, 211), effect()])
                .feeds()
                .is_empty()
        );
    }
    #[test]
    fn no_price_substitution_or_ranking_on_missing_counts() {
        let now = Utc::now();
        let mut book = sample("league", now);
        let data = json!({"core":{"primary":"chaos","rates":{}},
            "items":[{"id":"a","name":"Aldur's Legacy"},{"id":"r","name":"Ancient Rune of Prowess"}],
            "lines":[{"id":"a","primaryValue":1.0},{"id":"r","primaryValue":1.0}]});
        apply_feed(&mut book, "Runes", 200, None, Some(&data), now).unwrap();
        for name in ["Aldur's Saga", "Archaic Rune of Prowess"] {
            assert!(quote(&book, name, now).is_none());
        }
        assert!(quote(&book, "Ancient Rune of Prowess", now).is_some());
        assert_eq!(reward_parts("Medved's Saga").1, None);
        let lines = vec![
            line("1x Aldur's Saga", 0, 0),
            line("3x Medved's Saga", 0, 35),
            line("Expedition Logbook", 0, 70),
        ];
        assert_eq!(top_stack(&lines, &book, now), None);
        assert!(crate::price_flow::demand(&crate::scan::Read::Text(lines)).contains(&"Ritual"));
        let mut dup = book.feeds["Runes"].clone();
        dup.index.get_mut("aldur's legacy").unwrap().1 = 99.;
        book.feeds.insert("Verisium".into(), dup);
        assert!(quote(&book, "Aldur's Legacy", now).is_none());
    }
}
