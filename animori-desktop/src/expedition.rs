//! Read a parchment list from the one snapshot supplied by the hotkey.
//! The page can be cropped or scaled. Repeated bands and aligned right edges
//! are both required. Never infer a missing quantity from the recipe symbols.
use crate::{
    prices::reward_parts,
    ritual_model::Rect,
    scan::{Line, Shot, recognize},
};

fn page(s: &Shot) -> Option<Rect> {
    let (w, h) = (s.width as usize, s.height as usize);
    if h < 320 || w < 300 {
        return None;
    }
    let tile = (h / 56).max(8);
    let end = w.min(h * 4 / 5) / tile;
    let mut spans = Vec::new();
    for y in (0..h * 9 / 10).step_by(2) {
        let mut start = None;
        let mut last = 0;
        for j in 0..end {
            let off = (y * w + j * tile) * 4;
            let paper = s.bgra[off..off + tile * 4]
                .chunks_exact(4)
                .step_by(2)
                .filter(|p| {
                    let (b, g, r) = (p[0] as i16, p[1] as i16, p[2] as i16);
                    g >= 130 && (-3..=45).contains(&(r - g)) && (5..=53).contains(&(g - b))
                })
                .count();
            if paper * 6 >= tile {
                if start.is_none() {
                    if j * tile > h * 17 / 100 {
                        break;
                    }
                    start = Some(j);
                }
                last = j;
            } else if start.is_some() && j > last + 1 {
                if (last + 1 - start.unwrap()) * tile >= h / 4 {
                    break;
                }
                start = None;
            }
        }
        if let Some(j) = start
            && (last + 1 - j) * tile >= h / 4
        {
            spans.push((y, j * tile, (last + 1) * tile));
        }
    }
    // Keep independent rows near the same right edge. Discard a heading,
    // isolated menu bars, adjoining inventory panels and implicit sections.
    let mut bands = Vec::new();
    while !spans.is_empty() {
        let n = spans
            .windows(2)
            .position(|p| p[1].0 - p[0].0 > (h / 225).max(5))
            .map_or(spans.len(), |i| i + 1);
        let mut rows: Vec<_> = spans.drain(..n).collect();
        let y = rows.first()?.0;
        let bottom = rows.last()?.0 + 1;
        rows.sort_unstable_by_key(|r| r.2);
        let (_, l, r) = rows[n / 2];
        if n >= 4 && (r - l) / 28 <= bottom - y && bottom - y <= (r - l) / 5 {
            bands.push((y, bottom, l, r));
        }
    }
    for (i, &(y, mut bottom, l, r)) in bands.iter().enumerate() {
        let width = r - l;
        let mut count = 1;
        for &(a, b, _, z) in bands.iter().skip(i + 1) {
            if a - bottom > width / 16 || z.abs_diff(r) > 2 * tile {
                break;
            }
            count += 1;
            bottom = b;
        }
        if count >= 2 && bottom - y >= width / 7 {
            let left = l + width / 3;
            let top = y.saturating_sub(tile / 2);
            return Some(Rect {
                x: left as i32,
                y: top as i32,
                w: (w.min(r + tile / 3) - left) as i32,
                h: (h.min(bottom + tile / 2) - top) as i32,
            });
        }
    }
    None
}
fn crop(s: &Shot, a: Rect) -> Shot {
    let mut out = Vec::with_capacity(a.w as usize * a.h as usize * 4);
    for y in a.y..a.y + a.h {
        let off = (y as usize * s.width as usize + a.x as usize) * 4;
        out.extend_from_slice(&s.bgra[off..off + a.w as usize * 4]);
    }
    Shot {
        width: a.w as u32,
        height: a.h as u32,
        origin: (a.x + s.origin.0, a.y + s.origin.1),
        bgra: out,
    }
}
pub fn read(s: &Shot) -> Option<Vec<Line>> {
    let a = page(s)?;
    let area = crop(s, a);
    let lines = recognize(area).ok()?;

    let mut out = Vec::new();
    let mut known = 0;
    for mut line in lines {
        if (a.x + s.origin.0 + a.w - line.rect.x - line.rect.w).abs() > (a.w / 9).max(8) {
            continue;
        }
        let text = line.text.replace(['’', '‘'], "'");
        let (name, n) = reward_parts(&text);
        let exact = animori_market::expedition_name(name);
        let old = name.starts_with("Archaic Rune of ")
            && name[16..]
                .chars()
                .all(|c| c.is_ascii_alphabetic() || c == ' ');
        if exact.is_none() && !old {
            continue;
        }
        let label = exact.unwrap_or(name);
        if n.is_some() {
            known += 1;
        }
        line.text = n.map_or_else(|| label.to_string(), |n| format!("{n}x {label}"));
        out.push(line)
    }
    if known < 2 || out.len() > 14 {
        return None;
    }
    if known < out.len() {
        retry(s, a, &mut out);
    }
    Some(out)
}

// If OCR left the quantity off a name it read exactly, require evidence
// from two resamplings of the same row. Never assume the count is one.
fn consensus(label: &str, y: i32, h: i32, passes: &[Vec<Line>]) -> Option<u32> {
    if passes.len() < 2 {
        return None;
    }
    let mut total = None;
    for pass in passes {
        let mut found = None;
        for other in pass {
            if (other.rect.y + other.rect.h / 2 - y).abs() > h.max(8) {
                continue;
            }
            let text = other.text.replace(['’', '‘'], "'");
            let (name, n) = reward_parts(&text);
            if name != label || n.is_none() {
                continue;
            }
            if found.is_some() {
                return None;
            }
            found = n;
        }
        let n = found?;
        if total.is_some_and(|old| old != n) {
            return None;
        }
        total = Some(n);
    }
    total
}

fn retry(s: &Shot, a: Rect, out: &mut [Line]) {
    // Keep tiny or unexpectedly large panels from causing unbounded work.
    if a.w as i64 * a.h as i64 > 240_000 || a.w.max(a.h) > 1300 {
        return;
    }
    let mut passes = Vec::new();
    for (factor, cutoff) in [(2, 65.), (3, 55.)] {
        let img = crate::voyage::paper(s, a, factor, 0., cutoff);
        let Ok(mut lines) = recognize(img) else {
            return;
        };
        for l in &mut lines {
            l.rect.y = l.rect.y / factor as i32 + a.y + s.origin.1;
            l.rect.h /= factor as i32;
        }
        passes.push(lines);
    }
    for row in out {
        let (name, n) = reward_parts(&row.text);
        if n.is_none()
            && let Some(count) = consensus(name, row.rect.y + row.rect.h / 2, row.rect.h, &passes)
        {
            row.text = format!("{count}x {name}");
        }
    }
}

#[cfg(test)]
#[test]
fn quantity_requires_same_name_row_and_two_matching_readings() {
    let line = |s: &str, y| {
        vec![Line {
            text: s.to_owned(),
            rect: Rect {
                x: 2,
                y,
                w: 160,
                h: 13,
            },
        }]
    };
    let name = "Archaic Rune of Prowess";
    let first = || line("lx Archaic Rune of Prowess", 12);
    let read = |s, y| consensus(name, 18, 13, &[first(), line(s, y)]);
    assert_eq!(read("1x Archaic Rune of Prowess", 13), Some(1));
    assert_eq!(read("1x Archaic Rune of Prowess", 55), None);
    assert_eq!(read("1x Ancient Rune of Prowess", 12), None);
    assert_eq!(read("4x Archaic Rune of Prowess", 12), None);
    assert_eq!(read("Archaic Rune of Prowess", 12), None);
    assert_eq!(consensus(name, 18, 13, &[first()]), None);
}

// Cropped Runeshape lists may lose their heading and the left part of
// the parchment. Require individually counted catalogue names, repeated
// paper under the words, a common right edge and regular row spacing.
pub fn cropped_rewards(shot: &Shot, lines: &[Line]) -> Option<Vec<Line>> {
    let (w, h) = (shot.width as i32, shot.height as i32);
    if w < 300 || h < 255 || w * 10 > h * 17 {
        return None;
    }
    let mut right = Vec::new();
    let mut alloys = std::collections::BTreeSet::new();
    for l in lines {
        let r = l.rect;
        let x = r.x - shot.origin.0;
        let y = r.y - shot.origin.1;
        if r.h < 10
            || r.h > h / 7
            || r.w < r.h * 3
            || x < 0
            || y < 0
            || x + r.w > w
            || y + r.h > h
            || x + r.w < w * 7 / 10
        {
            continue;
        }
        let value = l.text.replace(['’', '‘'], "'");
        let (name, Some(q)) = reward_parts(&value) else {
            continue;
        };
        let Some(actual) = animori_market::expedition_name(name) else {
            continue;
        };
        let mut paper = 0;
        for i in 0..20 {
            for j in 0..5 {
                let [b, g, red] = crate::counts::pixel(shot, x + i * r.w / 20, y + j * r.h / 5);
                if g >= 152
                    && red.saturating_add(10) >= g
                    && g.saturating_add(12) >= b
                    && g.saturating_sub(b) < 75
                {
                    paper += 1
                }
            }
        }
        if paper < 52 {
            continue;
        }
        if actual.ends_with(" Alloy") {
            alloys.insert(actual);
        }
        right.push(Line {
            text: format!("{q}x {actual}"),
            rect: r,
        });
    }
    if alloys.len() < 2 || !(3..=14).contains(&right.len()) {
        return None;
    }
    right.sort_unstable_by_key(|v| v.rect.y);
    let a = right[0].rect;
    let dy = right[1].rect.y - a.y;
    if !(a.h * 2..=a.h * 7).contains(&dy)
        || right.iter().enumerate().any(|(i, v)| {
            let r = v.rect;
            (r.h - a.h).abs() > a.h / 2
                || (r.x + r.w - a.x - a.w).abs() > a.h / 2
                || (r.y - a.y - i as i32 * dy).abs() > a.h * 2 / 3
        })
    {
        return None;
    }
    Some(right)
}
#[test]
fn alloy_crop_rejects_non_paper_or_inconsistent_rows() {
    let mut s = Shot {
        origin: (31, 7),
        bgra: vec![235; 600 * 480 * 4],
        width: 600,
        height: 480,
    };
    let line = |v: &str, y| Line {
        text: v.to_string(),
        rect: Rect {
            x: 380,
            y,
            w: 180,
            h: 24,
        },
    };
    let mut lines = vec![
        line("2x Celestial Alloy", 55),
        line("1x Mystic Alloy", 135),
        line("1x Orb of Alchemy", 215),
    ];
    assert_eq!(
        cropped_rewards(&s, &lines).unwrap()[0].text,
        "2x Celestial Alloy"
    );
    lines[2].rect.x -= 20;
    assert!(cropped_rewards(&s, &lines).is_none());
    lines[2].rect.x += 20;
    lines[2].rect.y += 42;
    assert!(cropped_rewards(&s, &lines).is_none());
    lines[2].rect.y -= 42;
    lines[1].text = "1x Missing Alloy".into();
    assert!(cropped_rewards(&s, &lines).is_none());
    lines[1].text = "1x Swift Alloy".into();
    s.bgra.fill(55);
    assert!(cropped_rewards(&s, &lines).is_none());
}
