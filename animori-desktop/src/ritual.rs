use crate::{
    scan::{Shot, png},
    stash::root,
};
#[path = "ritual_geometry.rs"]
pub(crate) mod geometry;
use serde::Deserialize;
use std::sync::OnceLock;
static TEMPLATES: OnceLock<Option<Templates>> = OnceLock::new();
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Spec {
    name_en: String,
    file: String,
}
struct Icon {
    name: String,
    size: (u32, u32),
    ref_data: Vec<(f64, f64, [f64; 3])>,
}
struct Templates {
    anchor: Shot,
    icons: Vec<Icon>,
}
#[derive(Debug)]
pub struct Ritual {
    pub prize: Option<std::sync::Arc<Prize>>,
    pub found: Vec<String>,
    /// Verified silhouettes without a safe variant. Never a pricing key.
    pub families: Vec<(crate::ritual_model::Rect, &'static str)>,
    pub cells: Vec<crate::ritual_model::Cell>,
    pub placement: Option<crate::ritual_model::Rect>,
    pub corroborated: bool,
}
impl Ritual {
    fn unconfirmed() -> Self {
        Self { prize:None, families: vec![], found: Vec::new(), cells: Vec::new(), placement: None, corroborated: false }
    }
}

fn px(s: &Shot, x: f64, y: f64) -> Option<[f64; 4]> {
    let (x, y) = (x.round() as i64, y.round() as i64);
    if x < 0 || y < 0 || x >= s.width as i64 || y >= s.height as i64 {
        return None;
    }
    let i = (x as usize + y as usize * s.width as usize) * 4;
    Some(std::array::from_fn(|j| s.bgra[i + j] as f64 / 255.0))
}
fn load() -> Option<Templates> {
    let r = root();
    let anchor = png(&r.join("favours-tribute-bar.png")).ok()?;
    let specs: Vec<Spec> =
        serde_json::from_slice(&std::fs::read(r.join("ritual-items.json")).ok()?).ok()?;
    let icons = specs
        .into_iter()
        .filter_map(|sp| {
            let key=std::path::Path::new(&sp.file);
            if key.file_name()!=Some(key.as_os_str()) || sp.file.contains(['/', '\\', ':']) {return None;}
            let i = png(&r.join("ritual").join(key)).ok()?;
            let mut ref_data = Vec::new();
            for y in (2..i.height.saturating_sub(2)).step_by(4) {
                for x in (2..i.width.saturating_sub(2)).step_by(4) {
                    let p = px(&i, x as f64, y as f64)?;
                    if p[3] >= 0.93 {
                        ref_data.push((
                            (x as f64 + 0.5) / (i.width as f64) - 0.5,
                            (y as f64 + 0.5) / (i.height as f64) - 0.5,
                            [p[0], p[1], p[2]],
                        ));
                    }
                }
            }
            (ref_data.len() > 15).then_some(Icon {
                name: sp.name_en,
                size: (i.width, i.height),
                ref_data,
            })
        })
        .collect();
    Some(Templates { anchor, icons })
}
pub(crate) fn anchor_error(
    screen: &Shot,
    a: &Shot,
    x: i32,
    y: i32,
    scale: f64,
    step: usize,
) -> f64 {
    let mut err = 0.0;
    let mut n = 0;
    for j in (0..a.height).step_by(step) {
        for i in (0..a.width).step_by(step) {
            let Some(b) = px(
                screen,
                (x + i as i32) as f64 * scale,
                (y + j as i32) as f64 * scale,
            ) else {
                return f64::INFINITY;
            };
            let Some(r) = px(a, i as f64, j as f64) else {
                continue;
            };
            if r[3] < 0.93 {
                continue;
            }
            n += 3;
            for k in 0..3 {
                err += (r[k] - b[k]).abs();
            }
        }
    }
    if n > 0 { err / n as f64 } else { f64::INFINITY }
}
fn name(screen: &Shot, icons: &[Icon], cx: f64, cy: f64, scale: f64) -> Option<String> {
    let color = px(screen, cx - 25.0 * scale, cy + 25.0 * scale)?;
    if color[0] <= color[2] * 1.20 + 0.006 && color[1] <= color[2] * 1.2 + 0.006 {
        return None;
    }
    let mut ranking = Vec::with_capacity(icons.len());
    for r in icons {
        let ratio = r.size.0 as f64 / r.size.1 as f64;
        let mut best = 1.0_f64;
        for size in [70.18, 69.0, 68.0, 67.0, 65.0, 54.7] {
            for shift_x in [0.0, -1.0, 1.0] {
                for shift_y in [0.0, -1.0, 1.0] {
                    let (w, h) = (size * ratio.min(1.0), size / ratio.max(1.0));
                    let mut error = 0.0;
                    let mut n = 0;
                    for (x, y, rgb) in &r.ref_data {
                        let Some(p) = px(
                            screen,
                            cx + (*x * w + shift_x) * scale,
                            cy + (*y * h + shift_y) * scale,
                        ) else {
                            continue;
                        };
                        for j in 0..3 {
                            error += (rgb[j] - p[j]).abs();
                        }
                        n += 3;
                    }
                    if n > 0 {
                        best = best.min(error / (n as f64));
                    }
                }
            }
        }
        ranking.push((best, &r.name));
    }
    ranking.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (error, name) = ranking.first()?;
    if *error > 0.15
        || ranking
            .iter()
            .find(|(_, n)| n != name)
            .is_some_and(|(other, _)| *other - *error < 0.012)
    {
        return None;
    }
    Some((*name).clone())
}
pub fn identify(s: &Shot) -> Option<Ritual> {
    identify_with(s, true)
}

pub(crate) fn identify_with(s: &Shot, model: bool) -> Option<Ritual> {
    let t = TEMPLATES.get_or_init(load).as_ref()?;
    let grid = match geometry::locate(s, &t.anchor) {
        geometry::Locate::NotRitual => return None,
        geometry::Locate::Unconfirmed => return Some(Ritual::unconfirmed()),
        geometry::Locate::One(grid) => grid,
    };
    // Both classifiers consume the exact same checked capture-pixel geometry.
    let cells = if model {
        crate::ritual_model::classify(s, grid)
    } else {
        None
    }
    .unwrap_or_else(|| {
        let mut cells = Vec::new();
        for row in 0..geometry::ROWS {
            for col in 0..geometry::COLS {
                let Some(rect) = grid.cell(col, row, 1, 1) else { continue; };
                let cx = rect.x as f64 + rect.w as f64 / 2.0;
                let cy = rect.y as f64 + rect.h as f64 / 2.0;
                if let Some(name) = name(s, &t.icons, cx, cy, s.height as f64 / 1440.0) {
                    cells.push(crate::ritual_model::Cell {
                        name: Some(name),
                        rect,
                        confidence: 0.0,
                    });
                }
            }
        }
        cells
    });
    let found = cells.iter().filter_map(|cell| cell.name.clone()).collect();
    Some(Ritual { prize:None, families: vec![], found, cells, placement: grid.placement(), corroborated: true })
}

/// The graphic comes only from the user's single accepted frame. It is never
/// persisted, bundled, sent to a service or reused for another scan.
#[derive(Debug)]
pub struct Prize {
    pub name: &'static str,
    pub pixels: Vec<u8>,
    pub width: i32,
    pub height: i32,
}
pub fn prize_name(s: &str) -> Option<&'static str> {
    match s { "Headhunter"=>Some("Headhunter"), "Mageblood"=>Some("Mageblood"), _=>None }
}
#[cfg(feature="review-search")]
pub(crate) fn confirm_belts(s: &Shot, b: &mut Ritual) {
    let Some(grid) = b.placement.filter(|_| b.corroborated) else { return };
    for c in &mut b.cells {
        let Some(name) = c.name.as_deref().and_then(prize_name) else { continue };
        let r = c.rect;
        let proven = grid.contains(r) && r.x >= 0 && r.y >= 0 &&
            r.x+r.w <= s.width as i32 && r.y+r.h <= s.height as i32 &&
            (6*r.w-grid.w).abs()<=12 && (10*r.h-grid.h).abs()<=12 &&
            r.w>=48 && r.h>=24 && r.w<=400 && r.h<=200 &&
            !b.families.iter().any(|(area,_)|*area==r) &&
            crate::fingerprints::strong_belt(s, r, name);
        if !proven {
            c.name=None;
            b.families.retain(|(area,_)|*area!=r);
            b.families.push((r,"Belt: check tooltip (Mageblood / Headhunter / other)"));
            continue;
        }
        if b.prize.is_some(){continue}
        let mut pixels=Vec::with_capacity((r.w*r.h*4) as usize);
        for y in r.y..r.y+r.h {
            let start=((y as usize*s.width as usize)+r.x as usize)*4;
            pixels.extend_from_slice(&s.bgra[start..start+r.w as usize*4]);
        }
        b.prize=Some(std::sync::Arc::new(Prize{name,pixels,width:r.w,height:r.h}));
    }
    b.found=b.cells.iter().filter_map(|v|v.name.clone()).collect();
}
