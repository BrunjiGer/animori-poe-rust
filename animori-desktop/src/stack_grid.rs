//! A standalone regular stash crop. Require eleven internal separators in
//! both axes plus the outer frame. A blue cell is a stack candidate only.
//! Red equipment regions may span cells and are outside this subtotal.
use crate::{
    counts::{pixel, specialist_count},
    ritual_model::{Cell, Rect},
    scan::Shot,
    stack_icons,
    stash::Stash,
};

#[derive(Clone, Copy, Debug)]
struct Axis {
    start: f64,
    step: f64,
}
impl Axis {
    fn line(&self, i: usize) -> i32 {
        (self.start + self.step * i as f64).round() as i32
    }
}

fn ruler(profile: &[u32], span: u32) -> Option<Axis> {
    let peaks: Vec<_> = (1..profile.len() - 1)
        .filter(|&i| {
            profile[i] * 100 >= span * 32
                && profile[i] > profile[i - 1]
                && profile[i] >= profile[i + 1]
        })
        .map(|i| i as i32)
        .collect();
    if !(13..=40).contains(&peaks.len()) {
        return None;
    }
    let mut found = None;
    for window in peaks.windows(13) {
        let step = (window[11] - window[1]) as f64 / 10.;
        if !(44.0..=155.).contains(&step) {
            continue;
        }
        let axis = Axis {
            start: window[1] as f64 - step,
            step,
        };
        if axis.start < 0. || axis.line(12) > profile.len() as i32 {
            continue;
        }
        if window.iter().enumerate().all(|(i, &p)| {
            let tol = if i == 0 || i == 12 {
                (step * 0.095).ceil() as i32
            } else {
                (step * 0.016).ceil() as i32
            };
            (axis.line(i) - p).abs() <= tol
        }) {
            if found.is_some() {
                return None;
            }
            found = Some(axis);
        }
    }
    found
}
#[path = "tablet_page.rs"]
mod tablet_page;

fn profiles(s: &Shot) -> Option<(Vec<u32>, Vec<u32>)> {
    let w = (s.width as usize).min(s.height as usize * 14 / 10);
    let h = s.height as usize;
    if w < 500 || h < 500 || w * h > 10_000_000 || w * 10 < h * 7 {
        return None;
    }
    let v: Vec<i32> = s
        .bgra
        .chunks_exact(4 * s.width as usize)
        .flat_map(|row| row[..4 * w].chunks_exact(4))
        .map(|p| (p[0] as i32 + p[1] as i32 + p[2] as i32) / 3)
        .collect();
    let (mut xs, mut ys) = (vec![0u32; w], vec![0u32; h]);
    for y in 3..h - 3 {
        for x in 3..w - 3 {
            let i = y * w + x;
            let c = v[i];
            if c < 18 {
                continue;
            }
            if c - v[i - 3].max(v[i + 3]) >= 11 {
                xs[x] += 1
            }
            if c - v[i - 3 * w].max(v[i + 3 * w]) >= 11 {
                ys[y] += 1
            }
        }
    }
    Some((xs, ys))
}
fn geometry(s: &Shot, xs: &[u32], ys: &[u32]) -> Option<(Axis, Axis)> {
    if s.width < 530
        || s.height < 530
        || s.width as u64 * s.height as u64 > 5_000_000
        || s.height * 10 < s.width * 7
    {
        return None;
    }
    let x = ruler(xs, s.height)?;
    let y = ruler(ys, s.width)?;
    ((x.step - y.step).abs() <= 1.).then_some((x, y))
}
fn stack_background(s: &Shot, r: Rect) -> bool {
    let (mut azure, mut red) = (0, 0);
    for i in 1..=18 {
        for j in [1, 18] {
            for (x, y) in [(i, j), (j, i)] {
                let [b, g, c] = pixel(s, r.x + r.w * x / 19, r.y + r.h * y / 19).map(i32::from);
                azure += i32::from(b > 13 && b - g.max(c) >= 10);
                red += i32::from(c > 13 && c - g.max(b) >= 10);
            }
        }
    }
    azure >= 24 && red <= 12
}
// A regular cell includes a wider border than a 70-unit specialist slot.
// Test the two rounding phases on the SAME pixels. No second capture.
fn grid_count(s: &Shot, r: Rect, pitch: f64) -> Option<u32> {
    let width = (pitch * 70. / 76.).round() as i32;
    let mut value = None;
    let mut votes = 0;
    for w in [width - 1, width, width + 1] {
        let box_ = Rect { w, h: w, ..r };
        if let Some(n) = specialist_count(s, box_, w as f64 / 70.) {
            if value.is_some_and(|v| v != n) {
                return None;
            }
            value = Some(n);
            votes += 1;
        }
    }
    value.filter(|_| votes >= 2)
}
pub(super) fn stacks(s: &Shot) -> Option<Stash> {
    let (cols, rows) = profiles(s)?;
    if let Some(tab) = tablet_page::detect(s, &cols, &rows) {
        return Some(tab);
    }
    let (xs, ys) = geometry(s, &cols, &rows)?;
    let side = ((xs.step + ys.step) / 2.).round() as i32 - 1;
    let mut cells = Vec::new();
    let mut counts = Vec::new();
    for j in 0..12 {
        for i in 0..12 {
            let r = Rect {
                x: xs.line(i) + 1,
                y: ys.line(j) + 1,
                w: side,
                h: side,
            };
            if !stack_background(s, r) {
                continue;
            }
            let name = stack_icons::read(s, r);
            let qty = grid_count(s, r, xs.step);
            cells.push(Cell {
                rect: r,
                name: name.map(str::to_owned),
                confidence: if name.is_some() { 1. } else { 0. },
            });
            counts.push(qty);
        }
    }
    if cells
        .iter()
        .zip(&counts)
        .filter(|(c, q)| c.name.is_some() && q.is_some())
        .count()
        < 3
    {
        return None;
    }
    let names = cells.iter().filter_map(|c| c.name.clone()).collect();
    Some(Stash {
        tab: "Stacks only (partial)".into(),
        cells,
        counts,
        names,
    })
}
#[test]
fn ruler_requires_both_frame_edges_and_a_regular_grid() {
    for (origin, side) in [(12, 52), (61, 70), (19, 94)] {
        let mut scores = vec![0; origin + 13 * side];
        for j in 0..=12 {
            scores[origin + j * side] = 720
        }
        let f = ruler(&scores, 940).unwrap();
        assert_eq!(f.line(2), (origin + 2 * side) as i32);
        scores[origin + 7 * side] = 0;
        assert!(ruler(&scores, 940).is_none());
        scores[origin + 7 * side + 6] = 800;
        assert!(ruler(&scores, 940).is_none());
    }
}
