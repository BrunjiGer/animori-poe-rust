//! The paged Tablets inventory is different from the fixed Fragments wells.
//! Identify the active orange section, all six page controls and the 12 x 8
//! separators. Page numbers and the top category counts are never items.
use super::{Axis, Cell, Rect, Shot, Stash, pixel, stack_icons};

const COLS: usize = 12;
const ROWS: usize = 8;

fn rulers(profile: &[u32], count: usize, cross: usize) -> Vec<Axis> {
    let peaks: Vec<i32> = (1..profile.len() - 1)
        .filter(|&x| {
            profile[x] >= 80 && profile[x] > profile[x - 1] && profile[x] >= profile[x + 1]
        })
        .map(|x| x as i32)
        .collect();
    if peaks.len() > 250 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, &first) in peaks.iter().enumerate() {
        for &last in peaks.iter().skip(i + count - 1) {
            let step = (last - first) as f64 / (count - 1) as f64;
            if step < 41.0 {
                continue;
            }
            if step > 150.0 {
                break;
            }
            let start = first as f64 - step;
            if start < 0.0 || last >= profile.len() as i32 {
                continue;
            }
            let a = Axis { start, step };
            let minimum = (cross as f64 * step * 0.33) as u32;
            let tol = (step * 0.016).ceil() as i32;
            if (1..=count).all(|j| {
                let pos = a.line(j);
                (-tol..=tol).any(|p| {
                    profile
                        .get((pos + p) as usize)
                        .is_some_and(|&v| v >= minimum)
                })
            }) {
                out.push(a);
                if out.len() > 32 {
                    return Vec::new();
                }
            }
        }
    }
    out
}

fn panel(s: &Shot, x: Axis, y: Axis) -> bool {
    if (x.step - y.step).abs() > 1.1 || y.start < 3.25 * y.step {
        return false;
    }
    let at = |i: f64, j: f64| {
        pixel(
            s,
            (x.start + i * x.step).round() as i32,
            (y.start + j * y.step).round() as i32,
        )
    };
    // The active tab has a horizontal gold edge. Refuse inactive sub-tabs,
    // even when they have a similar grid and the same green frame.
    let stripe = |center: f64| {
        (0..14)
            .filter(|&j| {
                (0..18)
                    .filter(|&i| {
                        let [b, g, r] = at(center - 1.1 + i as f64 * 0.13, -3.15 + j as f64 * 0.02)
                            .map(i32::from);
                        r > 125 && r - g > 34 && g - b > 29
                    })
                    .count()
                    >= 14
            })
            .count()
    };
    if stripe(6.0) < 2 || stripe(2.5) > 1 || stripe(9.5) > 1 {
        return false;
    }
    (0..6).all(|i| {
        let center = 3.0 + 1.2 * i as f64;
        [-0.31, 0.31]
            .iter()
            .filter(|&&dx| {
                (0..6)
                    .filter(|&j| {
                        let [b, g, r] = at(center + dx, -0.55 + j as f64 * 0.05).map(i32::from);
                        g > 45 && g > r + 4 && g > b + 30
                    })
                    .count()
                    >= 4
            })
            .count()
            == 2
    })
}

fn occupied(s: &Shot, r: Rect) -> bool {
    // Inside a vacant cell only the dark socket motif is visible. Do not
    // count the border or the lower-right remaining-uses badge.
    let mut paint = 0;
    for y in 3..17 {
        for x in 3..17 {
            if y >= 13 && x >= 11 {
                continue;
            }
            let p = pixel(s, r.x + x * r.w / 20, r.y + y * r.h / 20);
            paint += usize::from(*p.iter().max().unwrap() >= 46);
        }
    }
    paint >= 12
}
pub(super) fn detect(s: &Shot, xs: &[u32], ys: &[u32]) -> Option<Stash> {
    let horiz = rulers(xs, COLS, ROWS);
    if horiz.is_empty() {
        return None;
    }
    let vert = rulers(ys, ROWS, COLS);
    let mut pose: Option<(Axis, Axis)> = None;
    for x in horiz {
        for &y in &vert {
            if !panel(s, x, y) {
                continue;
            }
            if let Some((a, b)) = pose {
                if (x.start - a.start).abs() > 2. || (y.start - b.start).abs() > 2. {
                    return None;
                }
                continue;
            }
            pose = Some((x, y));
        }
    }
    let (x, y) = pose?;
    let side = ((x.step + y.step) / 2.).round() as i32;
    let mut cells = Vec::new();
    for j in 0..ROWS {
        for i in 0..COLS {
            let rect = Rect {
                x: x.line(i),
                y: y.line(j),
                w: side,
                h: side,
            };
            if rect.x + side > s.width as i32 || rect.y + side > s.height as i32 {
                return None;
            }
            if !occupied(s, rect) {
                continue;
            }
            let name = stack_icons::tablet(s, rect).map(str::to_owned);
            cells.push(Cell {
                rect,
                confidence: if name.is_some() { 1. } else { 0. },
                name,
            });
        }
    }
    let names = cells.iter().filter_map(|c| c.name.clone()).collect();
    // One tablet per slot. The lower-right numeral is not stack quantity.
    Some(Stash {
        tab: "Tablets (visible page)".into(),
        names,
        counts: vec![Some(1); cells.len()],
        cells,
    })
}

#[test]
fn active_tab_and_six_controls_are_required() {
    let s = Shot {
        width: 900,
        height: 1080,
        origin: (0, 0),
        bgra: vec![0; 900 * 1080 * 4],
    };
    let x = Axis {
        start: 40.,
        step: 64.,
    };
    let y = Axis {
        start: 420.,
        step: 64.,
    };
    assert!(!panel(&s, x, y));
    assert!(!occupied(
        &s,
        Rect {
            x: 40,
            y: 420,
            w: 64,
            h: 64
        }
    ));
}
