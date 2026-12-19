//! Locate the counter on the rendered panel, not at a fraction of desktop
//! height. All positions here are in pixels of the supplied shot. Windows OCR
//! boxes alone are screen relative and must be translated exactly once.
use crate::{
    ritual::Ritual,
    ritual_model::Rect,
    scan::{Line, Shot},
};

#[derive(Clone, Copy, Debug)]
struct Bar {
    x: f32,
    y: f32,
    unit: f32,
    hits: u32,
}

fn g(s: &Shot, x: usize, y: usize) -> i32 {
    s.bgra[(y * s.width as usize + x) * 4 + 1] as i32
}

// Two black gutters delimit the Tribute counter. Their distance estimates the
// scale even if the digits are obscured, grouped with the icon, or very short.
// Require the light title above it, both frame controls, dark margins and ink.
// A lone word, a currency figure or a stash grid cannot start a board read.
fn bars(s: &Shot) -> Option<Vec<Bar>> {
    let w = s.width as usize;
    let h = s.height as usize;
    let mut out: Vec<Bar> = Vec::new();
    let mut runs = Vec::<(usize, usize)>::new();
    if w < 300 || h < 310 {
        return None;
    }
    let min = (h / 70).clamp(23, 56);
    let max = (h / 12).min(210);
    let mut budget = 45000;
    for y in (min * 13 / 10..h / 2).step_by((min / 9).max(2)) {
        runs.clear();
        let mut x = 0;
        while x < w {
            if g(s, x, y) > 21 {
                x += 1;
                continue;
            }
            let first = x;
            while x < w && g(s, x, y) <= 21 {
                x += 1
            }
            if x - first >= min * 4 / 5 && first > 0 && x < w {
                runs.push((first, x));
            }
        }
        for (i, &(a, e)) in runs.iter().enumerate() {
            for &(b, d) in &runs[i + 1..] {
                let unit = (d - a) as f32 / 6.59;
                if unit > max as f32 {
                    break;
                }
                if unit < min as f32
                    || ((e - a) as f32) < 0.91 * unit
                    || ((d - b) as f32) < 0.82 * unit
                    || ((b - e) as f32) < 1.6 * unit
                    || ((b - e) as f32) > 4.65 * unit
                {
                    continue;
                }
                budget -= 1;
                if budget == 0 {
                    return None;
                }
                let cx = (a + d) as f32 * 0.5;
                let cy = y as f32;
                if cx < 5.9 * unit
                    || cx + 5.9 * unit > w as f32
                    || cy < 1.55 * unit
                    || cy + 10.42 * unit > h as f32
                {
                    continue;
                }
                let sample = |dx: f32, dy: f32| {
                    g(
                        s,
                        (cx + dx * unit).round() as usize,
                        (cy + dy * unit).round() as usize,
                    )
                };
                let average = |dx: f32, dy: f32| {
                    let mut sum = 0;
                    for v in -1..=1 {
                        for u in -1..=1 {
                            sum += sample(dx + u as f32 * 0.105, dy + v as f32 * 0.08)
                        }
                    }
                    sum / 9
                };
                if average(-2.77, 0.) > 22
                    || average(2.77, 0.) > 22
                    || average(-4.49, 0.) < 41
                    || average(4.49, 0.) < 41
                {
                    continue;
                }
                if [-1.28, -0.64, 0., 0.64, 1.28]
                    .iter()
                    .filter(|&&dx| average(dx, -1.38) > 100)
                    .count()
                    < 4
                {
                    continue;
                }
                if (-12..=12)
                    .filter(|&n| sample(n as f32 * 0.125, 0.) >= 70)
                    .count()
                    < 2
                {
                    continue;
                }
                if let Some(bar) = out.iter_mut().find(|r| {
                    (r.x - cx).abs() < unit * 0.16
                        && (r.y - cy).abs() < unit * 0.45
                        && (r.unit - unit).abs() < unit * 0.04
                }) {
                    bar.hits += 1;
                    let n = bar.hits as f32;
                    bar.y += (cy - bar.y) / n;
                    bar.x += (cx - bar.x) / n;
                    bar.unit += (unit - bar.unit) / n;
                } else {
                    if out.len() >= 10 {
                        return None;
                    }
                    out.push(Bar {
                        x: cx,
                        y: cy,
                        unit,
                        hits: 1,
                    });
                }
            }
        }
    }
    out.retain(|b| b.hits >= 2);
    Some(out)
}

// Average clipped local seam contrast instead of raw row brightness. Bright
// labels, item art and wide armour must not pull an entire axis out of place.
fn axis(s: &Shot, bar: Bar, vertical: bool) -> Option<(i32, i32)> {
    let u = bar.unit;
    let y = bar.y + u * 0.76;
    let (n, start, from, to, limit) = if vertical {
        (
            12,
            bar.x - 6. * u,
            y + 0.20 * u,
            y + 9.80 * u,
            s.width as i32,
        )
    } else {
        (10, y, bar.x - 5.78 * u, bar.x + 5.78 * u, s.height as i32)
    };
    let jump = (u * 0.08).round().max(2.) as i32;
    let mut profile = vec![0f32; limit as usize];
    let other = if vertical { s.height } else { s.width } as usize;
    let sample =
        (from.max(0.) as usize..(to as usize).min(other)).step_by((u / 35.).max(1.) as usize);
    let count = sample.clone().count() as f32;
    if count < 60. {
        return None;
    }
    for at in (start - u * 0.35).floor().max(jump as f32) as usize
        ..((start + u * (n as f32 + 0.35)).ceil() as usize).min((limit - jump) as usize)
    {
        let mut score = 0;
        for across in sample.clone() {
            let px = |delta: i32| {
                let t = (at as i32 + delta) as usize;
                if vertical {
                    g(s, t, across)
                } else {
                    g(s, across, t)
                }
            };
            score += (2 * px(0) - px(-jump) - px(jump)).clamp(-28, 72);
        }
        profile[at] = score as f32 / (2. * count);
    }
    let center = start.round() as i32;
    let dr = (u * if vertical { 0.16 } else { 0.24 }).ceil() as i32;
    let mut best = None;
    for left in (center - dr).max(0)..=center + dr {
        for len in (u * n as f32 * 0.966) as i32..=(u * n as f32 * 1.034).ceil() as i32 {
            if left + len > limit {
                continue;
            }
            let mut good = 0;
            let mut score = 0.;
            for k in 1..n {
                let pos = left + (k * len + n / 2) / n;
                let v = profile[pos as usize];
                good += i32::from(v >= 7.);
                score += v.clamp(-8., 32.);
            }
            if good < (n - 1) * 2 / 3 || score < 9. * (n - 1) as f32 {
                continue;
            }
            if best.is_none_or(|(v, _, _)| score > v) {
                best = Some((score, left, len))
            }
        }
    }
    best.map(|(_, a, b)| (a, b))
}

fn header(s: &Shot, grid: Rect, lines: &[Line]) -> bool {
    let pitch = grid.w as f32 / 12.;
    let center = grid.x + grid.w / 2;
    let unit = |n: f32| (n * pitch).round() as i32;
    let aligned = |l: &Line, dy: f32| {
        (l.rect.x - s.origin.0 + l.rect.w / 2 - center).abs() < unit(0.99)
            && (l.rect.y - s.origin.1 + l.rect.h / 2 - grid.y + unit(dy)).abs() < unit(0.34)
    };
    let title = |s: &str| matches!(s.trim().to_ascii_lowercase().as_str(), "favours" | "favors");
    let tribute = |s: &str| {
        let t = s.trim().to_ascii_lowercase();
        let Some(n) = t.strip_suffix("tribute") else {
            return false;
        };
        n.bytes().any(|c| c.is_ascii_digit())
            && n.bytes()
                .all(|c| c.is_ascii_digit() || matches!(c, b' ' | b',' | b'.'))
    };
    // The heading and balance use opposite polarities. Re-read only a
    // missing field, from this same memory buffer. Never issue a second grab.
    let field = |heading: bool| -> Option<bool> {
        let (height, dx, width) = if heading {
            (2.14, 1.25, 2.50)
        } else {
            (0.75, 1.10, 3.56)
        };
        let x = center - unit(dx);
        let y = grid.y - unit(height + 0.30);
        let (w, h) = (unit(width), unit(0.6));
        if x < 0 || y < 0 || x + w > s.width as i32 || y + h > s.height as i32 {
            return None;
        }
        let scale = (80. / pitch).ceil().clamp(1., 4.) as i32;
        let mut bgra = Vec::with_capacity((w * h * scale * scale * 4) as usize);
        for j in 0..h * scale {
            for i in 0..w * scale {
                let c = g(s, (x + i / scale) as usize, (y + j / scale) as usize) as u8;
                let ink = if heading {
                    c.saturating_sub(50).saturating_mul(2)
                } else {
                    255 - c.saturating_sub(36).saturating_mul(2)
                };
                bgra.extend_from_slice(&[ink, ink, ink, 255]);
            }
        }
        let words = crate::scan::recognize(Shot {
            width: (w * scale) as u32,
            height: (h * scale) as u32,
            bgra,
            origin: (0, 0),
        })
        .ok()?;
        Some(words.iter().any(|l| {
            if heading {
                title(&l.text)
            } else {
                tribute(&l.text)
            }
        }))
    };
    let names = lines
        .iter()
        .filter(|l| aligned(l, 2.14) && title(&l.text))
        .count();
    let amounts = lines
        .iter()
        .filter(|l| aligned(l, 0.75) && tribute(&l.text))
        .count();
    names <= 1
        && amounts <= 1
        && (names == 1 || field(true) == Some(true))
        && (amounts == 1 || field(false) == Some(true))
}

pub(crate) fn detect(s: &Shot, lines: &[Line]) -> Result<Option<Ritual>, String> {
    let mut grid: Option<Rect> = None;
    for b in bars(s).unwrap_or_default() {
        let Some((x, w)) = axis(s, b, true) else {
            continue;
        };
        let Some((y, h)) = axis(s, b, false) else {
            continue;
        };
        let rect = Rect { x, y, w, h };
        if (w * 10 - h * 12).abs() > w * 10 / 60 || !header(s, rect, lines) {
            continue;
        }
        if let Some(other) = grid {
            if (other.x - x).abs() > 3 || (other.y - y).abs() > 3 {
                return Err("Ritual board ambiguous. Show a single Favours panel.".into());
            }
        } else {
            grid = Some(rect)
        }
    }
    let Some(grid) = grid else { return Ok(None) };
    let mut board = Ritual {
        prize: None,
        placement: Some(grid),
        cells: vec![],
        found: vec![],
        families: vec![],
        corroborated: false,
    };
    crate::fingerprints::read_grid(s, &mut board, true);
    if board.cells.is_empty() {
        return Err("Ritual board has no reliable occupied cells.".into());
    }
    board.corroborated = true;
    Ok(Some(board))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn position_and_monitor_offset_do_not_choose_the_pitch() {
        for (u, x, y) in [(29, 310, 118), (40, 38, 164), (73, 810, 227)] {
            let (w, h) = (2010, 1090);
            let mut s = Shot {
                width: w,
                height: h,
                bgra: [12, 12, 12, 255].repeat(w as usize * h as usize),
                origin: (-2711, 211),
            };
            let bar = Bar {
                x: (x + 6 * u) as f32,
                y: y as f32 - 0.74 * u as f32,
                unit: u as f32,
                hits: 4,
            };
            assert_eq!(axis(&s, bar, true), None);
            for j in y..y + 10 * u {
                for i in x..x + 12 * u {
                    if (i - x) % u == 0 {
                        s.bgra[((j * w as i32 + i) * 4 + 1) as usize] = 64;
                    }
                }
            }
            assert_eq!(axis(&s, bar, true), Some((x, 12 * u)));
            assert_eq!(axis(&s, bar, false), None);
            for j in (y..y + 10 * u).step_by(u as usize) {
                for i in x..x + 12 * u {
                    s.bgra[((j * w as i32 + i) * 4 + 1) as usize] = 64;
                }
            }
            assert_eq!(axis(&s, bar, false), Some((y, 10 * u)));
            // Both axes without the independent balance, title and controls
            // are insufficient. In particular this must not classify stash.
            assert!(detect(&s, &[]).unwrap().is_none());
        }
    }
}
