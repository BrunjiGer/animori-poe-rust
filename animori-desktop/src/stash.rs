use crate::scan::Shot;
use serde::Deserialize;
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Clone, Deserialize)]
struct Region {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Slot {
    x: f64,
    y: f64,
    w: i32,
    h: i32,
    name: Option<String>,
    #[serde(default)]
    free: bool,
    #[serde(default)]
    hidden_empty: bool,
    #[serde(default)]
    alternatives: Option<Vec<String>>,
}
#[derive(Deserialize)]
struct Tab {
    kind: String,
    template: String,
    slots: Vec<Slot>,
    masks: Option<Vec<Region>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Layout {
    template_area: Region,
    tabs: Vec<Tab>,
}
type Points = Vec<(i32, i32, f64)>;
struct Anchor {
    tab: Tab,
    tiles: Vec<Points>,
}
struct Templates {
    area: Region,
    tabs: Vec<Anchor>,
}
static TEMPLATES: OnceLock<Option<Templates>> = OnceLock::new();
#[derive(Debug)]
pub struct Stash {
    pub tab: String,
    pub names: Vec<String>,
    pub cells: Vec<crate::ritual_model::Cell>,
    pub counts: Vec<Option<u32>>,
}
pub(crate) fn root() -> PathBuf {
    // Never search a caller's current working directory, a game folder, or an author profile.
    std::env::var_os("ANIMORI_LOCAL_RECOGNITION").map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
        .or_else(|| std::env::current_exe().ok().and_then(|p| p.parent().map(|p|p.join("recognition"))))
        .unwrap_or_else(|| PathBuf::from(r"\\.\NUL"))
}
fn initialize(root: &Path) -> Option<Templates> {
    let config = std::fs::read(root.join("stash-tabs.json")).ok()?;
    let l: Layout = serde_json::from_slice(&config).ok()?;
    let a = l.template_area;
    let mut tabs = Vec::new();
    // Match fixed slot layouts of the keyboard/mouse panels. Ambiguous shared art is skipped.
    for tab in l.tabs.into_iter().filter(|t| {
        matches!(
            t.kind.as_str(),
            "Orbs" | "Breach" | "Abyss" | "Delirium" | "Ritual" | "Expedition" | "Essence"
        )
    }) {
        let Some(s) = crate::scan::png(&root.join(&tab.template)).ok() else {
            continue;
        };
        if s.width != a.width as u32 || s.height != a.height as u32 {
            continue;
        }
        let skip = |x: i32, y: i32| {
            tab.slots.iter().any(|v| {
                (x as f64 + a.x as f64 - v.x).abs() < v.w as f64 / 2.0 + 14.0
                    && (y as f64 + a.y as f64 - v.y).abs() < v.h as f64 / 2.0 + 14.0
            }) || tab.masks.iter().flatten().any(|v| {
                x + a.x >= v.x
                    && x + a.x < v.x + v.width
                    && y + a.y >= v.y
                    && y + a.y < v.y + v.height
            })
        };
        let mut tiles = vec![vec![]; 25];
        for y in (8..a.height - 8).step_by(4) {
            for x in (8..a.width - 8).step_by(4) {
                if skip(x, y) {
                    continue;
                }
                let descriptor = hp(&s, x, y, 1.0, 0, 0);
                let i = (x * 5 / a.width + (y * 5 / a.height) * 5) as usize;
                tiles[i].push((x, y, descriptor));
            }
        }
        tiles.retain(|p| p.len() >= 30);
        tabs.push(Anchor { tab, tiles });
    }
    Some(Templates { area: a, tabs })
}
fn lum(s: &Shot, x: i32, y: i32, scale: f64, dx: i32, dy: i32) -> f64 {
    let a = (((x + dx) as f64 * scale).round() as i32).clamp(0, s.width as i32 - 1) as usize;
    let b = (((y + dy) as f64 * scale).round() as i32).clamp(0, s.height as i32 - 1) as usize;
    let i = (a + b * s.width as usize) * 4;
    (s.bgra[i] as f64 * 0.11 + s.bgra[i + 1] as f64 * 0.59 + s.bgra[i + 2] as f64 * 0.3) / 255.0
}
fn hp(s: &Shot, x: i32, y: i32, scale: f64, dx: i32, dy: i32) -> f64 {
    lum(s, x, y, scale, dx, dy)
        - (lum(s, x - 4, y, scale, dx, dy)
            + lum(s, x + 4, y, scale, dx, dy)
            + lum(s, x, y - 4, scale, dx, dy)
            + lum(s, x, y + 4, scale, dx, dy))
            * 0.25
}
fn score(s: &Shot, tab: &Anchor, scale: f64, dx: i32, dy: i32) -> f64 {
    let mut scores = Vec::with_capacity(tab.tiles.len());
    for tile in &tab.tiles {
        let (mut cov, mut aa, mut bb) = (0.0, 0.0, 0.0);
        for &(x, y, t) in tile {
            let v = hp(s, x, y, scale, dx, dy);
            cov += t * v;
            aa += t * t;
            bb += v * v;
        }
        scores.push(if aa > 0.0001 && bb > 0.0001 {
            cov / (aa * bb).sqrt()
        } else {
            0.0
        });
    }
    scores.sort_by(|a, b| b.total_cmp(a));
    let k = (scores.len() * 2 / 5).max(1);
    scores.iter().take(k).sum::<f64>() / k as f64
}
fn present(s: &Shot, slot: &Slot, scale: f64, dy: i32) -> bool {
    let x0 = ((slot.x - slot.w as f64 / 2.0 + 5.0) * scale).round() as i32;
    let y0 = ((slot.y + dy as f64 - slot.h as f64 / 2.0 + 5.0) * scale).round() as i32;
    let w = ((slot.w - 10) as f64 * scale).round() as i32;
    let h = ((slot.h - 10) as f64 * scale).round() as i32;
    if x0 < 0 || y0 < 0 || x0 + w > s.width as i32 || y0 + h > s.height as i32 || w < 12 || h < 12 {
        return false;
    }
    let ring = (6.0 * scale).round().max(1.0) as i32;
    let (mut ground, mut n, mut bright, mut all) = (0, 0, 0, 0);
    for y in 0..h {
        for x in 0..w {
            let i = ((x0 + x) as usize + (y0 + y) as usize * s.width as usize) * 4;
            let (b, g, r) = (s.bgra[i] as f64, s.bgra[i + 1] as f64, s.bgra[i + 2] as f64);
            all += 1;
            if b.max(g).max(r) >= 130.0 {
                bright += 1;
            }
            if x >= ring && x < w - ring && y >= ring && y < h - ring {
                continue;
            }
            n += 1;
            let blue = b > r * 1.3 + 4.0 && b > g * 1.15 + 3.0;
            let green = g > b * 1.3 + 4.0 && g > r * 1.3 + 4.0;
            let red = r > b * 1.3 + 4.0 && r > g * 1.3 + 4.0;
            if blue || green || (red && !slot.hidden_empty) {
                ground += 1;
            }
        }
    }
    ground * 20 >= n && bright * 20 > all
}
pub fn identify(s: &Shot) -> Option<Stash> {
    let t = TEMPLATES.get_or_init(|| initialize(&root())).as_ref()?;
    let scale = s.height as f64 / 1440.0;
    let a = &t.area;
    if (a.x + a.width) as f64 * scale > s.width as f64
        || (a.y + a.height + 47) as f64 * scale > s.height as f64
    {
        return None;
    }
    let mut rankings = vec![];
    for (i, tab) in t.tabs.iter().enumerate() {
        let plain = score(s, tab, scale, a.x, a.y);
        let dropped = score(s, tab, scale, a.x, a.y + 47);
        let (rank, offset) = if dropped > plain {
            (dropped, 47)
        } else {
            (plain, 0)
        };
        rankings.push((rank, i, offset));
    }
    rankings.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (confidence, index, dy) = *rankings.first()?;
    if confidence < 0.70 || rankings.get(1).is_some_and(|q| confidence - q.0 < 0.07) {
        return None;
    }
    let tab = &t.tabs[index].tab;
    let cells: Vec<_> = tab
        .slots
        .iter()
        .filter(|slot| {
            !slot.free
                && slot.alternatives.as_ref().is_none_or(|a| a.is_empty())
                && present(s, slot, scale, dy)
        })
        .filter_map(|slot| {
            let name = slot.name.clone()?;
            let x = ((slot.x - slot.w as f64 / 2.0) * scale).round() as i32;
            let y = ((slot.y + dy as f64 - slot.h as f64 / 2.0) * scale).round() as i32;
            let rect = crate::ritual_model::Rect {
                x,
                y,
                w: (slot.w as f64 * scale).round() as i32,
                h: (slot.h as f64 * scale).round() as i32,
            };
            Some(crate::ritual_model::Cell {
                name: Some(name),
                rect,
                confidence,
            })
        })
        .collect();
    Some(Stash {
        counts:cells.iter().map(|c|crate::counts::count(s,c.rect)).collect(),
        tab: tab.kind.clone(),
        names: cells.iter().filter_map(|c| c.name.clone()).collect(),
        cells,
    })
}
