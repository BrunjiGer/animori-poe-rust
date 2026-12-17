//! Ritual geometry is separate from icon recognition. A small exact image match
//! is evidence of the Tribute artwork, never permission to read a screen grid.
use super::anchor_error;
use crate::{ritual_model::Rect, scan::Shot};

pub(super) const CELL: f64 = 70.18;
pub(super) const COLS: usize = 12;
pub(super) const ROWS: usize = 10;

// Captures are physical client pixels, not a desktop screenshot with an HWND
// offset baked in. All landmark coordinates below are UI-reference units.
#[derive(serde::Deserialize)]
struct Pattern {
    size: (f64, f64),
    samples: Vec<u8>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Patterns {
    empty_tile: Pattern,
    top_close: Pattern,
    top_info: Pattern,
    inv_left: Pattern,
    inv_right: Pattern,
    inv_bottom_left: Pattern,
    inv_bottom_right: Pattern,
    current_info: Option<Pattern>,
    current_close: Option<Pattern>,
    current_favours: Option<Pattern>,
    current_empty: Option<Pattern>,
}

fn patterns() -> Option<std::sync::Arc<Patterns>> {
    static DATA: std::sync::OnceLock<Option<std::sync::Arc<Patterns>>>=std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        let f=crate::stash::root().join("ritual-geometry.json");
        if std::fs::metadata(&f).ok()?.len()>32768 {return None;}
        let input: Patterns=serde_json::from_slice(&std::fs::read(f).ok()?).ok()?;
        let legacy = [&input.empty_tile, &input.top_close, &input.top_info, &input.inv_left,
            &input.inv_right, &input.inv_bottom_left, &input.inv_bottom_right];
        let current = [&input.current_info, &input.current_close,
            &input.current_favours, &input.current_empty];
        let valid = legacy.into_iter().chain(current.into_iter().filter_map(Option::as_ref))
            .all(|p| p.samples.len() == 100 && (10.0..=300.0).contains(&p.size.0)
                && (10.0..=300.0).contains(&p.size.1));
        valid.then(|| std::sync::Arc::new(input))
    }).clone()
}

pub(crate) fn templates_present() -> bool { patterns().is_some() }
pub(super) fn current_present()->bool{
    patterns().is_some_and(|p|p.current_info.is_some()&&p.current_close.is_some()
        &&p.current_favours.is_some()&&p.current_empty.is_some())
}

fn grey(s: &Shot, x: f64, y: f64) -> Option<f64> {
    let (x, y) = (x.round() as i64, y.round() as i64);
    if !(0..s.width as i64).contains(&x) || !(0..s.height as i64).contains(&y) {
        return None;
    }
    let i = (y as usize * s.width as usize + x as usize) * 4;
    Some(s.bgra[i] as f64 * 0.114 + s.bgra[i + 1] as f64 * 0.587 + s.bgra[i + 2] as f64 * 0.299)
}

fn pattern_score(s: &Shot, p: &Pattern, x: f64, y: f64, sx: f64, sy: f64, dark: bool) -> f64 {
    let (mut a, mut b, mut aa, mut bb, mut ab) = (0., 0., 0., 0., 0.);
    for j in 0..10 {
        for i in 0..10 {
            let u = p.samples[i + j * 10] as f64;
            let Some(v) = grey(
                s,
                (x + ((i as f64 + 0.5) * p.size.0 / 10.0).floor()) * sx,
                (y + ((j as f64 + 0.5) * p.size.1 / 10.0).floor()) * sy,
            ) else {
                return -1.;
            };
            a += u;
            b += v;
            aa += u * u;
            bb += v * v;
            ab += u * v;
        }
    }
    let vb = (bb - b * b / 100.0).max(0.);
    if vb < if dark { 90. } else { 900. } || (dark && b > 4500.) {
        return -1.;
    }
    (ab - a * b / 100.0) / (vb * (aa - a * a / 100.0)).max(1.).sqrt()
}

fn scale_box(left: f64, top: f64, right: f64, bottom: f64, scale: f64) -> Rect {
    let pt = |n: f64| (n * scale).round() as i32;
    let (x, y) = (pt(left), pt(top));
    Rect {
        x,
        y,
        w: pt(right) - x,
        h: pt(bottom) - y,
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Grid {
    origin: (i32, i32),
    scale: f64,
    usable: Rect,
    trusted: bool,
}

impl Grid {
    pub(crate) fn cell(self, col: usize, row: usize, width: usize, height: usize) -> Option<Rect> {
        if width == 0 || height == 0 || col + width > COLS || row + height > ROWS {
            return None;
        }
        let x = |c: usize| self.origin.0 as f64 + c as f64 * CELL;
        let y = |r: usize| self.origin.1 as f64 + r as f64 * CELL;
        let r = scale_box(x(col), y(row), x(col + width), y(row + height), self.scale);
        self.usable.contains(r).then_some(r)
    }

    pub(super) fn placement(self) -> Option<Rect> {
        self.trusted.then_some(self.usable)
    }
}

#[derive(Debug)]
pub(super) enum Locate {
    NotRitual,
    Unconfirmed,
    One(Grid),
}

fn inventory_edge(s: &Shot, scale: f64, patterns: &Patterns) -> Option<i32> {
    let width = (s.width as f64 / scale).round() as i32;
    let samples = [
        (&patterns.inv_left, 0, 470),
        (&patterns.inv_right, 790, 420),
        (&patterns.inv_bottom_left, 60, 620),
        (&patterns.inv_bottom_right, 760, 640),
    ];
    let mut best: Option<(f64, i32)> = None;
    let mut strong: Option<(f64, i32)> = None;
    for (mx, my) in [(0.90, 0.90), (0.935, 0.965)] {
        let x0 = (width - 1100).max((width as f64 * 0.40) as i32);
        let x1 = width - 650;
        let mut matches: Vec<(f64, i32, i32)> = Vec::new();
        for (pattern, ox, oy) in &samples {
            let (dx, dy) = (*ox as f64 * mx, *oy as f64 * my);
            let mut coarse = (0.50, 0, 0);
            for y in (60..=192).step_by(7) {
                for x in (x0..=x1).step_by(7) {
                    // Template can have a different x/y scale from the window;
                    // fix the projected screen origin while stretching its own art.
                    let q = |x: i32, y: i32| {
                        pattern_score(
                            s,
                            pattern,
                            (x as f64 + dx) / mx,
                            (y as f64 + dy) / my,
                            mx * scale,
                            my * scale,
                            false,
                        )
                    };
                    let v = q(x, y);
                    if v > coarse.0 {
                        coarse = (v, x, y);
                    }
                }
            }
            if coarse.0 <= 0.50 {
                continue;
            }
            let mut fine = (0.68, 0, 0);
            for y in coarse.2 - 6..=coarse.2 + 6 {
                for x in coarse.1 - 6..=coarse.1 + 6 {
                    let v = pattern_score(
                        s,
                        pattern,
                        (x as f64 + dx) / mx,
                        (y as f64 + dy) / my,
                        mx * scale,
                        my * scale,
                        false,
                    );
                    if v > fine.0 {
                        fine = (v, x, y);
                    }
                }
            }
            if fine.0 > 0.68 {
                matches.push(fine);
                // A very strong, right-edge-aligned match can exclude labels
                // even if the tooltip hides every second inventory landmark.
                // It is never used to positively identify Ritual.
                if fine.0 >= 0.89
                    && (fine.1 as f64 + 970.0 * mx - width as f64).abs() <= 95.0
                    && strong.is_none_or(|(q, _)| fine.0 > q)
                {
                    strong = Some((fine.0, ((fine.1 - 12) as f64 * scale).floor() as i32));
                }
            }
        }
        for (i, &(a, x, y)) in matches.iter().enumerate() {
            for &(b, u, v) in &matches[i + 1..] {
                if (x - u).abs() <= 24
                    && (y - v).abs() <= 22
                    && best.is_none_or(|(existing, _)| a.min(b) > existing)
                {
                    // A few art pixels of tolerance are on the unsafe side.
                    best = Some((a.min(b), ((x.min(u) - 8) as f64 * scale).floor() as i32));
                }
            }
        }
    }
    best.or(strong).map(|(_, x)| x)
}

fn decorate(s: &Shot, grid: Grid, left: i32, dx: f64, dy: f64, p: &Pattern) -> bool {
    // The upstream guide image displays a 59.6px slot; restore the
    // geometry of the 70.18 px reference art before comparing it.
    let k = 70.18 / 59.6;
    let x = grid.origin.0 as f64 + dx * k;
    let y = grid.origin.1 as f64 + dy * k;
    if ((x + p.size.0 * k + 8.) * grid.scale).ceil() as i32 >= left {
        return false;
    }
    for yy in [-7., -3., 0., 3., 7.] {
        for xx in [-7., -3., 0., 3., 7.] {
            let score = pattern_score(
                s,
                p,
                (x + xx) / k,
                (y + yy) / k,
                grid.scale * k,
                grid.scale * k,
                false,
            );
            if score >= 0.79 {
                return true;
            }
        }
    }
    false
}

fn current_corners(s: &Shot, grid: Grid, patterns: &Patterns) -> bool {
    let (Some(title), Some(info), Some(close)) = (
        patterns.current_favours.as_ref(), patterns.current_info.as_ref(),
        patterns.current_close.as_ref(),
    ) else { return false; };
    let best = |dx: f64, dy: f64, p: &Pattern| {
        let mut v: f64 = -1.0;
        for y in [-4., -2., 0., 2., 4.] {
            for x in [-4., -2., 0., 2., 4.] {
                v = v.max(pattern_score(
                    s,
                    p,
                    grid.origin.0 as f64 + dx + x,
                    grid.origin.1 as f64 + dy + y,
                    grid.scale,
                    grid.scale,
                    false,
                ));
            }
        }
        v
    };
    // The shared lower Tribute art alone can also be present out in the world.
    // Require two independently spaced marks on the actual Favours frame.
    let title = best(284., -173., title);
    let info = best(-29., -168., info);
    let close = best(830., -168., close);
    (title >= 0.86 && (info >= 0.86 || close >= 0.86)) || (info >= 0.93 && close >= 0.93)
}

fn grid_texture(s: &Shot, grid: Grid, patterns: &Patterns) -> Vec<(usize, usize)> {
    let mut evidence = Vec::new();
    for y in 0..ROWS {
        for x in 0..COLS {
            if grid.cell(x, y, 1, 1).is_none() {
                continue;
            }
            let bx = grid.origin.0 as f64 + x as f64 * CELL + 3.0;
            let by = grid.origin.1 as f64 + y as f64 * CELL + 3.0;
            if pattern_score(s, &patterns.empty_tile, bx, by, grid.scale, grid.scale, true) >= 0.71
                || patterns.current_empty.as_ref().is_some_and(|p|
                    pattern_score(s, p, bx, by, grid.scale, grid.scale, true) >= 0.85)
            {
                evidence.push((x, y));
            }
        }
    }
    evidence
}

fn supported_grid(
    s: &Shot,
    origin: (i32, i32),
    scale: f64,
    inventory: Option<i32>,
    patterns: &Patterns,
) -> Option<Grid> {
    let full = scale_box(
        origin.0 as f64,
        origin.1 as f64,
        origin.0 as f64 + COLS as f64 * CELL,
        origin.1 as f64 + ROWS as f64 * CELL,
        scale,
    );
    let frame = Rect {
        x: 0,
        y: 0,
        w: s.width as i32,
        h: s.height as i32,
    };
    if !frame.contains(full) {
        return None;
    }
    let right = inventory.unwrap_or(frame.w).min(full.x + full.w);
    if right - full.x < (CELL * scale * 2.0).ceil() as i32 {
        return None;
    }
    let usable = Rect {
        w: right - full.x,
        ..full
    };
    let mut grid = Grid {
        origin,
        scale,
        usable,
        trusted: false,
    };
    let cells = grid_texture(s, grid, patterns);
    let x_min = cells.iter().map(|(x, _)| *x).min();
    let x_max = cells.iter().map(|(x, _)| *x).max();
    let y_min = cells.iter().map(|(_, y)| *y).min();
    let y_max = cells.iter().map(|(_, y)| *y).max();
    let last_safe = (0..COLS).rev().find(|&x| grid.cell(x, 0, 1, 1).is_some())?;
    let spans_rows = y_min.zip(y_max).is_some_and(|(a, b)| b >= a + 2);
    let spans_width = x_min
        .zip(x_max)
        .is_some_and(|(a, b)| a <= 3 && b + 3 >= last_safe && b >= a + 3);
    // Both distant UI corners (the distinctive info medallion and close seal)
    // corroborate the same coordinate offsets on a fully filled board.
    let corners = decorate(
        s,
        grid,
        inventory.unwrap_or(frame.w),
        -25.,
        -140.,
        &patterns.top_info,
    ) && decorate(
        s,
        grid,
        inventory.unwrap_or(frame.w),
        705.,
        -142.,
        &patterns.top_close,
    );
    grid.trusted = corners || current_corners(s, grid, patterns) || (cells.len() >= 6 && spans_rows && spans_width);
    if grid.trusted {
        return Some(grid);
    }
    // Partial evidence can support a small, witnessed region for the Ledger.
    // Never extrapolate world / inventory icons across the missing grid.
    if cells.len() >= 4 && spans_rows {
        let (x0, x1, y0, y1) = (x_min?, x_max?, y_min?, y_max?);
        if x1 < x0 + 2 {
            return None;
        }
        let a = grid.cell(x0, y0, 1, 1)?;
        let b = grid.cell(x1, y1, 1, 1)?;
        grid.usable = Rect {
            x: a.x,
            y: a.y,
            w: b.x + b.w - a.x,
            h: b.y + b.h - a.y,
        };
        return Some(grid);
    }
    None
}

pub(super) fn locate(s: &Shot, anchor: &Shot) -> Locate {
    let Some(patterns) = patterns() else { return Locate::NotRitual; };
    let scale = s.height as f64 / 1440.;
    if !(0.47..=3.0).contains(&scale) {
        return Locate::NotRitual;
    }
    let width = (s.width as f64 / scale).round() as i32;
    // Group multiple score samples for one landmark into a single origin.
    // Distinct positions must independently corroborate their grid.
    let layouts = [(356, 30, 705), (411, 31, 706)];
    let mut candidates: Vec<(f64, i32, i32)> = Vec::new();
    for (top, dx, dy) in layouts {
        let mut coarse = Vec::new();
        for y in (top + dy - 14..=top + dy + 14).step_by(3) {
            for x in (dx..=(width - 842 + dx)).step_by(4) {
                let v = anchor_error(s, anchor, x, y, scale, 5);
                if v <= 0.16 {
                    coarse.push((v, x, y));
                }
            }
        }
        coarse.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut attempts: Vec<(i32, i32)> = Vec::new();
        for (_, x, y) in coarse {
            if attempts
                .iter()
                .any(|&(u, v)| (x - u).abs() <= 25 && (y - v).abs() <= 10)
            {
                continue;
            }
            if attempts.len() == 10 {
                break;
            }
            attempts.push((x, y));
            let mut fine = (0.110, 0, 0);
            for j in y - 3..=y + 3 {
                for i in x - 4..=x + 4 {
                    let v = anchor_error(s, anchor, i, j, scale, 2);
                    if v < fine.0 {
                        fine = (v, i - dx, j - dy);
                    }
                }
            }
            if fine.0 < 0.110 {
                candidates.push(fine);
            }
        }
    }
    if candidates.is_empty() {
        return Locate::NotRitual;
    }
    candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut distinct: Vec<(i32, i32)> = Vec::new();
    let mut best: Option<Grid> = None;
    let inventory = inventory_edge(s, scale, &patterns);
    for (_, x, y) in candidates {
        if distinct
            .iter()
            .any(|&(u, v)| (x - u).abs() <= 22 && (y - v).abs() <= 15)
        {
            continue;
        }
        distinct.push((x, y));
        let Some(grid) = supported_grid(s, (x, y), scale, inventory, &patterns) else {
            continue;
        };
        if best.is_some() {
            return Locate::Unconfirmed;
        }
        best = Some(grid);
    }
    best.map(Locate::One).unwrap_or(Locate::Unconfirmed)
}
