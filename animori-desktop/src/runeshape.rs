//! The crown, not the prefilled blue slot, marks the propagated rune.
//! Inputs are pixels of the current manual scan only. A reward identifies
//! neither the modifiers already active nor the variant of an inscription.
use crate::{
    prices::reward_parts,
    ritual_model::Rect,
    scan::{Line, Shot, recognize},
};

#[path = "runeshape_tips.rs"]
mod tips;
pub use tips::{Action, Chain, Choice, Hint, advice};
#[derive(Debug, Clone)]
pub struct Mark {
    pub rune: Rect,
    pub slot: i32,
    // A second visible marker is not proof of a completed transfer.
    pub paired: Option<(i32, Rect)>,
    pub count: i32,
    pub band: Rect,
    pub wrapped: bool,
    pub effects: Vec<Option<tips::Effect>>,
}
fn rgb(s: &Shot, x: i32, y: i32) -> (i32, i32, i32) {
    if x < 0 || y < 0 || x >= s.width as i32 || y >= s.height as i32 {
        return (0, 0, 0);
    }
    let i = ((y as usize * s.width as usize) + x as usize) * 4;
    (s.bgra[i + 2] as i32, s.bgra[i + 1] as i32, s.bgra[i] as i32)
}
fn white(s: &Shot, x: i32, y: i32) -> bool {
    let (r, g, b) = rgb(s, x, y);
    r >= 239 && g >= 233 && b >= 222
}
fn edge(s: &Shot, x: i32, y: i32, step: i32) -> i32 {
    let r = step / 3;
    let delta = (step / 32).max(2);
    (-delta..=delta)
        .map(|dx| {
            (-r..=r)
                .filter(|dy| {
                    let (r, g, b) = rgb(s, x + dx, y + dy);
                    (r - b > 54 && g < 221 && r > 110) || (b - r > 28 && g > 78 && r < 181)
                })
                .count() as i32
                * 100
                / (2 * r + 1)
        })
        .max()
        .unwrap_or_default()
}
fn score(s: &Shot, x: i32, y: i32, p: i32) -> i32 {
    let diff = (22 * p + 27) / 54;
    let a = edge(s, x - diff, y, p);
    let b = edge(s, x + diff, y, p);
    if a.min(b) < 42 { 0 } else { a + b }
}
fn row(s: &Shot, x: i32, top: i32, gap: i32) -> Option<(i32, Mark)> {
    let mut best = None;
    let approx = (gap * 54 + 6) / 13;
    for step2 in (approx * 166 / 100).max(56)..=(approx * 234 / 100).min(232) {
        let p = (step2 + 1) / 2;
        let y = top + p / 2;
        if y + p / 2 >= s.height as i32 || x < p / 2 {
            continue;
        }
        let center = score(s, x, y, p);
        if center < 100 {
            continue;
        }
        let outside = (p * 51 + 54) / 108;
        let side = edge(s, x - outside, y, p) + edge(s, x + outside, y, p);
        if side < 80 {
            continue;
        }
        let mut total = center + side;
        let mut left = 0;
        let mut right = 0;
        for sign in [-1, 1] {
            for k in 1..=10 {
                let a = score(s, x + sign * (k * step2 + 1) / 2, y, p);
                if a == 0 {
                    break;
                }
                if sign < 0 {
                    left += 1
                } else {
                    right += 1
                }
                total += a;
            }
        }
        let count = left + right + 1;
        if !(2..=10).contains(&count) {
            continue;
        }
        let start = x - left * step2 / 2;
        let end = x + right * step2 / 2;
        // The parchment continues to the right of all the inscriptions.
        let mut end_paper = end + p / 2;
        for u in end + p / 2..(start + p * 13).min(s.width as i32) {
            if [-3, -2, -1, 0, 1, 2, 3]
                .iter()
                .any(|j| white(s, u, y + j * p / 10))
            {
                end_paper = u;
            }
            if u - end_paper > p / 4 {
                break;
            }
        }
        let l = start - p / 2;
        // Peaks grow out of a narrow dark separator. Reject similar strokes
        // inside a rune or near the bottom of another parchment strip.
        let light = (l..end_paper)
            .step_by(3)
            .filter(|&u| white(s, u, top - 1))
            .count() as i32;
        if light * 12 > end_paper - l {
            continue;
        }
        if ((end_paper - l) - step2 * 6).abs() > p / 2 {
            continue;
        }
        let below = (1..22)
            .filter(|j| white(s, l + j * p / 2, y + p * 58 / 100))
            .count();
        let wrapped = below >= 13;
        let h = if wrapped { p * 18 / 10 } else { p * 9 / 10 };
        let band = Rect {
            x: l,
            y: y - p * 45 / 100,
            w: end_paper - l,
            h,
        };
        if band.x < 0 || band.y < 0 || band.y + h > s.height as i32 {
            continue;
        }
        let mark = Mark {
            rune: Rect {
                x: x - outside,
                y: y - outside,
                w: outside * 2,
                h: outside * 2,
            },
            slot: left + 1,
            paired: None,
            count,
            band,
            wrapped,
            effects: vec![],
        };
        total -= ((end_paper - l) - step2 * 6).abs() * 2;
        if best.as_ref().is_none_or(|(v, _)| total > *v) {
            best = Some((total, mark))
        }
    }
    best
}
// The three small white points must be separated from the paper, on a
// dark strip and followed by both a gold edge and adjacent rune squares.
fn marks(s: &Shot) -> Vec<Mark> {
    let w = s.width as i32;
    let h = s.height as i32;
    let mut found: Vec<(i32, Mark)> = vec![];
    // A full frame can contain hundreds of tiny three-dot groups in
    // world art. Spend the geometry budget on actual parchment candidates.
    let mut remaining = 384;
    let mut peaks = Vec::<i32>::new();
    for y in 6..h - 27 {
        peaks.clear();
        let mut run = 0;
        for x in 0..w {
            if white(s, x, y) {
                run += 1;
                continue;
            }
            if (2..=15).contains(&run) {
                peaks.push(x - (run + 1) / 2)
            }
            run = 0;
        }
        for triple in peaks.windows(3) {
            let [a, x, c] = [triple[0], triple[1], triple[2]];
            let g = (c - a + 1) / 2;
            if !(7..=28).contains(&g) || (x - a - c + x).abs() > 2 {
                continue;
            }
            if [a, x, c].iter().any(|&u| white(s, u, y - g / 2))
                || [x - g / 2, x + g / 2].iter().any(|&u| white(s, u, y))
            {
                continue;
            }
            if [-1, 0, 1]
                .iter()
                .filter(|&&dx| white(s, x + g * dx, y + g))
                .count()
                < 2
            {
                continue;
            }
            // A real crown has an uninterrupted dark separator immediately
            // before the white ribbon. Screen out unrelated bright texture.
            if (-4..=4)
                .filter(|dx| white(s, x + dx * g / 2, y - g / 3))
                .count()
                > 5
            {
                continue;
            }
            if (-4..=4)
                .filter(|dx| white(s, x + dx * g / 2, y + g))
                .count()
                < 2
            {
                continue;
            }
            if remaining == 0 {
                return vec![];
            }
            remaining -= 1;
            let Some((q, m)) = row(s, x, y, g) else {
                continue;
            };
            if let Some((s0, old)) = found.iter_mut().find(|(_, a)| {
                (a.rune.y - m.rune.y).abs() < m.rune.h / 2
                    && (a.rune.x - m.rune.x).abs() < m.rune.w / 2
            }) {
                if q > *s0 {
                    *s0 = q;
                    *old = m;
                }
            } else {
                found.push((q, m))
            }
        }
    }
    let candidates = found.clone();
    found.retain(|(score, m)| {
        !candidates.iter().any(|(q, b)| {
            *q * 2 > *score * 3
                && (m.rune.y - b.rune.y).abs() * 3 < 2 * m.rune.h
                && (m.rune.x - b.rune.x).abs() < m.rune.w / 3
        })
    });
    let mut candidates: Vec<_> = found.into_iter().map(|(_, m)| m).collect();
    // Full scenes can contain an isolated three-peak texture away from the
    // scroll. Require a unique column spanning three rows before rejecting
    // one non-overlapping outlier. Never select between two credible panels.
    if candidates.len() >= 4 {
        let trusted = candidates
            .iter()
            .find(|a| {
                let mut ys: Vec<i32> = Vec::new();
                for b in &candidates {
                    if (a.band.x - b.band.x).abs() <= a.rune.w / 5
                        && (a.band.w - b.band.w).abs() <= a.band.w / 12
                        && ys.iter().all(|&y| (b.band.y - y).abs() > a.rune.h / 2)
                    {
                        ys.push(b.band.y)
                    }
                }
                ys.len() >= 3
            })
            .map(|m| m.band);
        if let Some(column) = trusted {
            let away =
                |m: &Mark| m.band.x >= column.x + column.w || m.band.x + m.band.w <= column.x;
            if candidates.iter().filter(|m| away(m)).count() == 1 {
                candidates.retain(|m| !away(m));
            }
        }
    }
    // At low resolution two strokes of the crown can rasterize as a single
    // pixel. A repeated pair can nominate a region for a second, local shape
    // check, but can never establish the missing marker by position.
    if let Some(first) = candidates.first() {
        let (l, pitch) = (first.band.x, (first.band.w + 6) / 12);
        let mut slots = std::collections::BTreeMap::new();
        for m in &candidates {
            if (m.band.x - l).abs() <= pitch / 5 {
                *slots.entry(m.slot).or_insert(0) += 1;
            }
        }
        if slots.len() == 2 && slots.values().all(|&n| n >= 2) {
            let mut more = Vec::new();
            for m in &candidates {
                let p = (m.band.w + 6) / 12;
                if p > 48 || (m.band.x - l).abs() > p / 5 {
                    continue;
                }
                for &slot in slots.keys() {
                    if slot > m.count
                        || candidates
                            .iter()
                            .any(|b| b.slot == slot && (b.band.y - m.band.y).abs() <= p / 5)
                    {
                        continue;
                    }
                    let x = m.rune.x + m.rune.w / 2 + (slot - m.slot) * p;
                    let g = (13 * p + 27) / 54;
                    let top = m.rune.y;
                    let mut best: Option<(i32, Mark)> = None;
                    for y in top - 3..=top + 1 {
                        for cx in x - 1..=x + 1 {
                            if !(-1..=1).all(|j| {
                                (-1..=1).any(|dx| white(s, cx + j * g + dx, y))
                                    && !white(s, cx + j * g, y - g / 2)
                            }) || [-1, 1].iter().any(|&j| white(s, cx + j * g / 2, y))
                            {
                                continue;
                            }
                            if let Some((q, r)) = row(s, cx, y, g)
                                && r.count == m.count
                                && r.slot == slot
                                && (r.band.x - m.band.x).abs() <= p / 5
                                && (r.band.y - m.band.y).abs() <= p / 5
                                && best.as_ref().is_none_or(|(old, _)| q > *old)
                            {
                                best = Some((q, r))
                            }
                        }
                    }
                    if let Some((_, r)) = best {
                        more.push(r)
                    }
                }
            }
            candidates.extend(more);
        }
    }
    let combined=combine_rows(candidates);
    combined.unwrap_or_default()
}

// Identify a strip by its complete geometry, never by its reward (the same
// currency can occur in several different choices). The two crowns can be
// offset by a few pixels in Y. Keep both borders but OCR and quote just once.
fn combine_rows(mut candidates: Vec<Mark>) -> Option<Vec<Mark>> {
    candidates.sort_by_key(|m| m.band.y);
    let mut rows: Vec<Mark> = Vec::new();
    for mut m in candidates {
        if let Some(last) = rows.last_mut()
            && (last.band.y - m.band.y).abs() <= last.rune.h / 5
        {
            let pitch = (last.band.w + 6) / 12;
            let delta = (m.slot - last.slot).abs();
            if last.paired.is_some()
                || m.slot == last.slot
                || last.count != m.count
                || last.wrapped != m.wrapped
                || (last.band.x - m.band.x).abs() > pitch / 5
                || (last.band.w - m.band.w).abs() > pitch / 4
                || (last.band.h - m.band.h).abs() > pitch / 5
                || ((last.rune.x - m.rune.x).abs() - delta * pitch).abs() > pitch / 5
            {
                return None;
            }
            if m.slot < last.slot {
                std::mem::swap(last, &mut m);
            }
            last.paired = Some((m.slot, m.rune));
            continue;
        }
        rows.push(m);
    }
    // A marked column may be outside shorter choices. Only accept its
    // absence where the slot itself does not exist. Never fill in crowns.
    let second = rows.iter().find_map(|r|r.paired.map(|p|p.0));
    if rows.len() > 14 || rows.windows(2).any(|p| !same_panel(&p[0], &p[1]))
        || rows.iter().any(|r| r.paired.map(|p|p.0) != second.filter(|&slot|slot<=r.count)) {
        return None;
    }
    Some(rows)
}
// The crown column, horizontal origin and scale belong to the panel.
// A recipe's slot count and line height belong to that row alone.
fn same_panel(a: &Mark, b: &Mark) -> bool {
    a.slot == b.slot
        && (a.band.w - b.band.w).abs() <= a.band.w / 12
        && (a.rune.x - b.rune.x).abs() <= a.rune.w / 8
        && (a.band.x - b.band.x).abs() <= a.rune.w / 5
        && b.band.y >= a.band.y + a.band.h - 3
}
// The level belongs to the gem identity. Never interpret it as a stack,
// infer it from adjacent choices or discard it when checking availability.
pub(crate) fn gem_label(raw:&str)->Option<String>{
    let (prefix,body)=raw.trim().split_once(':')?;
    let kind=match prefix.trim(){
        "Skill"=>"Skill".to_owned(),
        "Support"=>"Support".to_owned(),
        other=>{
            let level=other.strip_prefix("Skill Level ")?.trim();
            let n=level.parse::<u8>().ok()?;
            if !(1..=20).contains(&n)||n.to_string()!=level{return None}
            format!("Skill Level {n}")
        }
    };
    let name=body.split_whitespace().collect::<Vec<_>>().join(" ");
    let hit=animori_market::expedition_name(&name)?;
    if animori_market::reward_name(hit).is_some() || !hit.eq_ignore_ascii_case(&name){return None}
    Some(format!("{kind}: {hit}"))
}

fn words(s: &Shot, m: &Mark) -> Option<Line> {
    let mut a = m.band;
    let p = (a.w + 6) / 12;
    if m.wrapped {
        a.y += p;
        a.h -= p;
        a.x += p / 5;
        a.w -= p / 5;
    } else {
        let dx = m.count * p;
        a.x += dx;
        a.w -= dx;
    }
    if a.w < 2 * p
        || a.h < 12
        || a.x < 0
        || a.y < 0
        || a.x + a.w > s.width as i32
        || a.y + a.h > s.height as i32
    {
        return None;
    }
    let mut chosen = None;
    let mut gem_matches=0usize;
    let mut first = a.w;
    // Fallback reads resample the same cropped pixels, never the game.
    // Smaller labels need contrast variants. No edit-distance price lookup.
    for (factor, gain, level) in [
        (1, 2, 130),
        (2, 2, 130),
        (3, 1, 0),
        (3, 3, 260),
        (4, 4, 504),
    ] {
        if factor > 2 && chosen.is_some() && gem_matches!=1 {
            break;
        }
        if a.w * factor > 3600 {
            break;
        }
        let mut data = Vec::new();
        for y in 0..a.h * factor {
            for x in 0..a.w * factor {
                let (r, g, b) = rgb(s, a.x + x / factor, a.y + y / factor);
                let v = ((r + g + b) / 3 * gain - level).clamp(0, 255) as u8;
                data.extend([v, v, v, 255]);
            }
        }
        let lines = recognize(Shot {
            width: (a.w * factor) as u32,
            height: (a.h * factor) as u32,
            bgra: data,
            origin: (0, 0),
        })
        .map_err(|err| {
            err
        }).ok()?;
        let raw = lines
            .iter()
            .map(|l| l.text.trim())
            .collect::<Vec<_>>()
            .join(" ")
            .replace(['’', '‘', '´'], "'");
        let text = if let Some(gem)=gem_label(&raw) {
            gem_matches+=1;
            gem
        } else {
            let (name, q) = reward_parts(&raw);
            let Some(n) = animori_market::expedition_name(name).or_else(|| {
                name.eq_ignore_ascii_case("Random Currency")
                    .then_some("Random Currency")
            }) else {
                continue;
            };
            let Some(q) = q else { continue };
            format!("{q}x {n}")
        };
        if chosen.as_ref().is_some_and(|t| *t != text) {
            return None;
        }
        first = first.min(lines.iter().map(|l| l.rect.x / factor).min().unwrap_or(0));
        chosen = Some(text);
    }
    // Avoid trusting a single noisy level reading.
    if gem_matches==1{
        return None;
    }
    Some(Line {
        text: chosen?,
        rect: Rect {
            x: a.x + first + s.origin.0,
            w: a.w - first,
            y: a.y + s.origin.1,
            ..a
        },
    })
}
// Estimate a clipped or dim paper white without using the game position.
// Require a population of near-neutral highlights, not one bright particle.
// Only a failed geometry pass uses the derived buffer. Geometry, OCR,
// quantity agreement and glyph margins all still have to match.
fn paper_exposure(s: &Shot) -> Option<Shot> {
    let mut hist = [0usize; 256];
    for p in s.bgra.chunks_exact(4).step_by(3) {
        let lo = p[0].min(p[1]).min(p[2]);
        let hi = p[0].max(p[1]).max(p[2]);
        if lo >= 135 && hi - lo <= 24 {
            hist[hi as usize] += 1;
        }
    }
    let white = (135..=255).max_by_key(|&i| hist[i])?;
    let count = hist[white];
    if white >= 247 || count < 400 || count < hist[white + 1..].iter().sum::<usize>() / 2 {
        return None;
    }
    let mut out = s.clone();
    let lut: [u8; 256] = std::array::from_fn(|v| ((v * 255 + white / 2) / white).min(255) as u8);
    for pixel in out.bgra.chunks_exact_mut(4) {
        for v in &mut pixel[..3] {
            *v = lut[*v as usize];
        }
    }
    Some(out)
}

pub fn read(s: &Shot) -> Result<Option<(Vec<Line>, Vec<Mark>)>, String> {
    let mut found = marks(s);
    let adjusted;
    let s = if found.is_empty()
        && let Some(buf) = paper_exposure(s)
    {
        adjusted = buf;
        found = marks(&adjusted);
        &adjusted
    } else {
        s
    };
    let mut marks = found;
    if marks.is_empty() {
        return Ok(None);
    }
    let mut n = 0;
    let lines = marks
        .iter_mut()
        .map(|m| {
            let line = words(s, m);
            m.effects = tips::effects(s, m, line.as_ref().map(|l| l.text.as_str()).unwrap_or(""));
            for r in [&mut m.band, &mut m.rune] {
                r.x += s.origin.0;
                r.y += s.origin.1
            }
            if let Some((_, r)) = &mut m.paired {
                r.x += s.origin.0;
                r.y += s.origin.1;
            }
            if let Some(line) = line {
                n += 1;
                line
            } else {
                Line {
                    text: "Unread recipe".into(),
                    rect: m.band,
                }
            }
        })
        .collect();
    if n == 0 {
        Err("Unclear recipes".into())
    } else {
        Ok(Some((lines, marks)))
    }
}

#[cfg(test)]
mod dense_tests {
    use super::*;
    #[test]
    fn exposure_recovers_a_neutral_ceiling_and_ignores_isolated_sparkles() {
        let mut s = Shot {
            width: 120,
            height: 80,
            origin: (17, 33),
            bgra: [40, 35, 15, 0].repeat(120 * 80),
        };
        for v in s.bgra.chunks_exact_mut(4).take(30) {
            v[..3].fill(221);
        }
        assert!(paper_exposure(&s).is_none());
        for v in s.bgra.chunks_exact_mut(4).skip(30).take(3000) {
            v[..3].fill(192);
        }
        let copy = paper_exposure(&s).unwrap();
        assert_eq!(copy.origin, s.origin);
        assert_eq!(&copy.bgra[480..484], &[255, 255, 255, 0]);
        assert_eq!(&s.bgra[480..484], &[192, 192, 192, 0]);
        assert!(marks(&copy).is_empty());
        assert!(paper_exposure(&copy).is_none());
    }
    fn at(y: i32, count: i32, wrapped: bool) -> Mark {
        let r = Rect {
            x: 61,
            y,
            w: 50,
            h: 50,
        };
        Mark {
            rune: r,
            slot: 1,
            paired: None,
            count,
            band: Rect {
                x: 60,
                y,
                w: 648,
                h: if wrapped { 97 } else { 48 },
            },
            wrapped,
            effects: vec![],
        }
    }
    #[test]
    fn any_crown_column_may_have_mixed_lengths_and_wrapping() {
        let a = at(162, 6, true);
        let b = at(270, 5, false);
        let c = at(333, 4, false);
        assert!(same_panel(&a, &b) && same_panel(&b, &c));
        let mut x = c.clone();
        x.slot = 2;
        assert!(!same_panel(&b, &x));
        x = c.clone();
        x.rune.x += 20;
        assert!(!same_panel(&b, &x));
        x = c.clone();
        x.band.w += 90;
        assert!(!same_panel(&b, &x));
        assert!(!same_panel(&b, &at(289, 6, true)))
    }
    #[test]
    fn matched_crowns_share_one_quote_only_within_the_same_strip() {
        let pair = |y, count| {
            let a = at(y, count, false);
            let mut b = a.clone();
            b.slot = 2;
            b.rune.x += 54;
            b.rune.y -= 1;
            b.band.y -= 1;
            [a, b]
        };
        let mut candidates = pair(60, 3).to_vec();
        candidates.extend(pair(120, 2));
        let rows = combine_rows(candidates.clone()).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].count, 2);
        assert_eq!(rows[0].paired.unwrap().0, 2);
        assert_eq!(rows[0].slot, 1);
        let mut extra = rows[0].clone();
        extra.slot = 3;
        extra.rune.x += 108;
        extra.paired = None;
        candidates.push(extra);
        assert!(combine_rows(candidates).is_none());
        let [a, mut b] = pair(60, 2);
        b.count = 3;
        assert!(combine_rows(vec![a, b]).is_none());
        let [a, mut b] = pair(60, 3);
        b.rune.x += 18;
        assert!(combine_rows(vec![a, b]).is_none());
        let [a, b] = pair(60, 2);
        assert!(combine_rows(vec![a, b, at(120, 2, false)]).is_none());
    }
    #[test]
    fn secondary_column_ends_only_where_the_slot_itself_ends(){
        let pair=|y|{
            let mut a=at(y,6,true);a.slot=4;a.rune.x+=162;
            let mut b=a.clone();b.slot=5;b.rune.x+=54;
            [a,b]
        };
        let [a,b]=pair(20);
        let mut short=at(130,4,false);
        short.slot=4;short.rune.x+=162;
        let rows=combine_rows(vec![a.clone(),b.clone(),short.clone()]).unwrap();
        assert_eq!(rows[0].paired.unwrap().0,5);
        assert!(rows[1].paired.is_none());
        short.count=5;
        assert!(combine_rows(vec![a,b,short]).is_none());
    }
    #[test]
    fn gems_keep_level_and_kind_without_price_or_quantity_fallback(){
        let now=chrono::Utc::now();
        let mut b=crate::prices::Book {league:"L".into(),..Default::default()};
        let feed=serde_json::json!({"core":{"primary":"divine","rates":{"chaos":2.0,"exalted":30.0}},"items":[{"id":"skyfall","name":"Skyfall"},{"id":"low","name":"Skill Level 1: Skyfall"},{"id":"bad","name":"Skill Level 20: Skyfall"}],"lines":[{"id":"skyfall","primaryValue":3.0},{"id":"low","primaryValue":0.4},{"id":"bad","primaryValue":55.0}]});
        crate::prices::apply_feed(&mut b,"Currency",200,None,Some(&feed),now).unwrap();
        for name in ["Skyfall","Triskelion Cascade","Runic Reprieve","Leylines","Animus Exchange"]{
            for label in [format!("Skill Level 20: {name}"),format!("Skill: {name}")]{
                assert_eq!(gem_label(&label),Some(label.clone()));
                assert_eq!(reward_parts(&label).1,None);
                assert!(crate::expedition_prices::quote(&b,&label,now).is_none());
            }
        }
        assert_eq!(gem_label("Support: Healing Runes").as_deref(),Some("Support: Healing Runes"));
        for bad in ["Skill: Chaos Orb","Skill Level 2O: Skyfall","Skill Level 0: Skyfall","Skill Level 21: Skyfall","Skill Level 20: Unknown Gem","20x Skyfall","Skyfall","Healing Runes"]{
            assert!(gem_label(bad).is_none(),"{bad}");
        }
    }
    #[test]
    fn random_reward_is_never_a_listed_stack() {
        let t = chrono::Utc::now();
        let mut b = crate::prices::Book {
            league: "L".into(),
            ..Default::default()
        };
        let raw = serde_json::json!({"core":{"primary":"divine","rates":{"chaos":2.0,"exalted":30.0}},"items":[{"id":"random-currency","name":"Random Currency"},{"id":"chaos-orb","name":"Chaos Orb"}],"lines":[{"id":"random-currency","primaryValue":55.0},{"id":"chaos-orb","primaryValue":0.5}]});
        crate::prices::apply_feed(&mut b, "Currency", 200, None, Some(&raw), t).unwrap();
        assert!(crate::expedition_prices::quote(&b, "Random Currency", t).is_none());
        let marks = [at(162, 6, true), at(270, 5, false)];
        let lines = [
            Line {
                text: "3x Chaos Orb".into(),
                rect: marks[0].band,
            },
            Line {
                text: "5x Random Currency".into(),
                rect: marks[1].band,
            },
        ];
        let hints = advice(&lines, &marks, &b, "L", "chaos", true, &Chain::default());
        assert!(hints[0].priced && !hints[1].priced && hints[1].caption.starts_with("No quote"));
        assert!(!hints.iter().any(|r| r.best));
    }
}
