//! Uses similarity over 512 sparse projection signs,
//! then an exact public name lookup. No sprites or private model required.
//! A close second place, shared art, or unknown ID always abstains.
use crate::{
    ritual::Ritual,
    ritual_model::{Cell, Rect},
    scan::Shot,
};

#[path = "ritual_shapes.rs"]
mod shapes;
#[path = "ritual_weapons.rs"]
mod weapons;

fn fingerprint(s: &Shot, r: Rect) -> [u64; 8] {
    projection(s, r, Mask::Object).0
}

/// Only the free stash slots need a wider mask for stack digits.
pub(super) fn masked_stack(s: &Shot, r: Rect) -> [u64; 8] {
    projection(s, r, Mask::Stack).0
}

#[derive(Copy, Clone, PartialEq)]
enum Mask {
    Object,
    Stack,
    Badge,
}

fn projection(s: &Shot, r: Rect, mask: Mask) -> ([u64; 8], [u8; 3], u8) {
    let mut rgb = [0.; 3];
    let mut cyan = 0;
    let mut bright = 0;
    let mut a = [0f64; 768];
    let mut sum = [0.; 3];
    let mut weights = [0.; 256];
    let mut total = 0.;
    for j in 0..256 {
        let (x, y) = (j % 16, j / 16);
        if x == 0
            || y == 0
            || x == 15
            || y == 15
            || (mask == Mask::Stack && x < 10 && y < 5)
            || (mask == Mask::Badge
                && (!(2..14).contains(&x)
                    || !(2..10).contains(&y)
                    || (x < 6 && y < 5)
                    || (x >= 10 && y < 6)))
        {
            continue;
        }
        let weight = if x < 5 && y < 4 { 0.4 } else { 1. };
        weights[j] = weight;
        total += weight;
        for oy in [-0.019, 0., 0.019] {
            let yy = r.y + (((y as f64 + 0.5) / 16. + oy) * r.h as f64) as i32;
            for ox in [-0.019, 0., 0.019] {
                let xx = r.x + (((x as f64 + 0.5) / 16. + ox) * r.w as f64) as i32;
                let i = (yy as usize * s.width as usize + xx as usize) * 4;
                for k in 0..3 {
                    a[3 * j + k] += s.bgra[i + k] as f64
                }
            }
        }
        for k in 0..3 {
            a[j * 3 + k] /= 9.;
            sum[k] += a[j * 3 + k] * weight;
        }
        if mask == Mask::Badge && a[j * 3].min(a[j * 3 + 1]) - a[j * 3 + 2] >= 24. {
            cyan += 1;
        }
        if mask == Mask::Badge && a[j * 3..j * 3 + 3].iter().any(|p| *p > 90.) {
            for k in 0..3 {
                rgb[k] += a[j * 3 + 2 - k];
            }
            bright += 1;
        }
    }
    let color = if bright >= 6 {
        let sum = rgb.iter().sum::<f64>();
        rgb.map(|v| (v * 255. / sum).round() as u8)
    } else {
        [0; 3]
    };
    let sharpen = if mask == Mask::Badge { 0.07 } else { 0.2 };
    for i in 0..768 {
        a[i] = (a[i] - sum[i % 3] / total) * weights[i / 3]
    }
    let mut b = [0.; 768];
    for i in 0..768 {
        let row = i / 48 * 48;
        b[i] = a[i]
            - sharpen
                * (a[(i + 720) % 768]
                    + a[(i + 48) % 768]
                    + a[row + (i + 45) % 48]
                    + a[row + (i + 3) % 48])
    }
    let mut state = 0x38af824bu32;
    let mut out = [0u64; 8];
    for bit in 0..512 {
        let mut v = 0.;
        for k in 0..32 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let f = b[(state >> 12) as usize % 768];
            v += if k % 2 == 0 { f } else { -f };
        }
        if v > 0. {
            out[bit / 64] |= 1u64 << (bit % 64)
        }
    }
    (out, color, cyan)
}

// A few items differ only in a tiny centre highlight. The nearest variant
// can change when the identical item is resampled. Require a unanimous
// family from the full silhouette and a clear lead over unrelated art.
// Never pass a family through the quote or exact-name path.
fn ambiguous_family(s: &Shot, r: Rect) -> Option<(u32, &'static str)> {
    let h = fingerprint(s, r);
    let mut hits = Vec::new();
    for row in include_bytes!("review-index.bin").chunks_exact(74) {
        if row[0] != 2 || row[1] != 3 {
            continue;
        }
        let distance = row[10..]
            .chunks_exact(8)
            .zip(h)
            .map(|(a, b)| (u64::from_le_bytes(a.try_into().unwrap()) ^ b).count_ones())
            .sum::<u32>();
        let key: [u8; 8] = row[2..10].try_into().unwrap();
        hits.push((distance, key));
    }
    hits.sort_unstable();
    if hits.len() < 4
        || hits[0].0 > 137
        || hits[2].0 > 154
        || hits[2].0 - hits[0].0 >= 27
        || hits[3].0 - hits[0].0 < 35
    {
        return None;
    }
    let mut names = hits[..3]
        .iter()
        .map(|h| animori_market::exact_reward_key(h.1))
        .collect::<Option<Vec<_>>>()?;
    names.sort_unstable();
    if names
        == [
            "Guiding Palm of the Eye",
            "Guiding Palm of the Heart",
            "Guiding Palm of the Mind",
        ]
    {
        Some((hits[0].0, "Guiding Palm"))
    } else {
        None
    }
}

pub fn read(s: &Shot, board: &mut Ritual) {
    read_grid(s, board, false)
}
pub(super) fn read_grid(s: &Shot, board: &mut Ritual, cropped: bool) {
    if !board.cells.is_empty() {
        return;
    }
    let Some(panel) = board.placement else { return };
    let scale = s.height as f64 / 1440.;
    let x0 = (panel.x as f64 / scale).round() - 2.;
    let y0 = (panel.y as f64 / scale).round();
    let rect = |x: usize, y: usize, w: usize, h: usize| {
        if cropped {
            let u = |n: usize| panel.x + (panel.w * n as i32 + 6) / 12;
            let v = |n: usize| panel.y + (panel.h * n as i32 + 5) / 10;
            return Rect {
                x: u(x),
                y: v(y),
                w: u(x + w) - u(x),
                h: v(y + h) - v(y),
            };
        }
        let at = |a: f64, n: usize| ((a + 70.18 * n as f64) * scale).round() as i32;
        let (left, top) = (at(x0, x), at(y0, y));
        Rect {
            x: left,
            y: top,
            w: at(x0, x + w) - left,
            h: at(y0, y + h) - top,
        }
    };
    let pane = rect(0, 0, 12, 10);
    if pane.x < 0
        || pane.y < 0
        || pane.x + pane.w > s.width as i32
        || !cropped && pane.x + pane.w >= s.width as i32 * 6 / 10
        || pane.y + pane.h > s.height as i32
    {
        return;
    }
    let mut used = [false; 120];
    for (i, v) in used.iter_mut().enumerate() {
        *v = !crate::ritual_model::occupied(s, rect(i % 12, i / 12, 1, 1));
    }
    if used.iter().filter(|x| !**x).count() > 94 {
        return;
    }

    let mut picks = vec![];
    for i in 0..120 {
        if used[i] {
            continue;
        }
        let (x, y) = (i % 12, i / 12);
        for (w, h) in [
            (1, 1),
            (2, 2),
            (2, 3),
            (1, 2),
            (2, 4),
            (2, 1),
            (1, 3),
            (1, 4),
            (3, 1),
            (3, 2),
            (4, 1),
        ] {
            if x + w > 12
                || y + h > 10
                || (y..y + h).any(|yy| (x..x + w).any(|xx| used[yy * 12 + xx]))
            {
                continue;
            }
            let r = rect(x, y, w, h);
            if (w, h) == (2, 3) {
                if let Some((cost, label)) = ambiguous_family(s, r) {
                    picks.push((cost, x, y, w, h, shapes::palm(s, r).unwrap_or(label), true));
                    continue;
                }
            }
            if let Some((best, name)) = candidate(s, r, w, h) {
                // A narrow sprite is not stretched across both columns.
                if (w == 2 && h == 4 && weapons::narrow(name))
                    || !weapons::colour(s, r, name)
                    || !weapons::corroborates_sword(s, r, w, h, name) {
                    continue;
                }
                let family = shapes::family(name);
                picks.push((best, x, y, w, h, family.unwrap_or(name), family.is_some()));
            }
        }
    }
    picks.sort_unstable();
    for (score, x, y, w, h, name, family) in picks {
        if (y..y + h).any(|yy| (x..x + w).any(|xx| used[yy * 12 + xx])) {
            continue;
        }
        for yy in y..y + h {
            used[yy * 12 + x..yy * 12 + x + w].fill(true)
        }
        let area = rect(x, y, w, h);
        if family {
            board.families.push((area, name));
        }
        board.cells.push(Cell {
            rect: area,
            confidence: 1. - score as f64 / 512.,
            name: (!family).then(|| name.into()),
        });
    }
    let marks = std::array::from_fn(|i| {
        if used[i] {
            return Brackets::default();
        }
        let cell = rect(i % 12, i / 12, 1, 1);
        Brackets {
            start: ornate_corner(s, cell, false),
            end: ornate_corner(s, cell, true),
        }
    });
    for (cost, x, y, w, h, identity) in weapons::recover(s, &used, &marks, rect) {
        for row in y..y + h {
            used[row * 12 + x..row * 12 + x + w].fill(true);
        }
        let area = rect(x, y, w, h);
        let (cost, name) = match identity {
            weapons::Identity::Exact(name) => (cost, Some(name.into())),
            weapons::Identity::ShapeOnly => (cost, None),
            weapons::Identity::Family(name) => {
                board.families.push((area, name));
                let score = if name == "The Sentry" {
                    shapes::staff(s, area).map(|v| v.0).unwrap_or(cost)
                } else {
                    cost
                };
                (score, None)
            }
        };
        board.cells.push(Cell {
            rect: area,
            confidence: 1. - cost as f64 / 512.,
            name,
        });
    }
    for (x, y, w, h) in bounded_footprints(&used, &marks) {
        for row in y..y + h {
            used[row * 12 + x..row * 12 + x + w].fill(true)
        }
        let area = rect(x, y, w, h);
        let mut confidence = 0.;
        if (w, h) == (2, 4) && let Some((cost, family)) = shapes::staff(s, area) {
            board.families.push((area, family));
            confidence = 1. - cost as f64 / 512.;
        }
        board.cells.push(Cell { rect: area, name: None, confidence });
    }
    for (i, taken) in used.into_iter().enumerate() {
        if !taken {
            board.cells.push(Cell {
                rect: rect(i % 12, i / 12, 1, 1),
                name: None,
                confidence: 0.,
            })
        }
    }
    for cell in &mut board.cells {
        if cell.name.is_none()
            && cell.rect.w >= 26
            && cell.rect.h >= 26
            && (12 * cell.rect.w - pane.w).abs() <= 12
            && (10 * cell.rect.h - pane.h).abs() <= 10
        {
            if let Some((cost, name)) = covered_reward(s, cell.rect) {
                cell.name = Some(name.into());
                cell.confidence = 1. - cost as f64 / 512.;
            } else if let Some(cost) = shapes::omen(s, cell.rect) {
                board.families.push((cell.rect, "Omen"));
                cell.confidence = 1. - cost as f64 / 512.;
            }
        }
    }
    board.cells.sort_by_key(|c| (c.rect.y, c.rect.x));
    board.found = board.cells.iter().filter_map(|r| r.name.clone()).collect();
    board.corroborated |= board.found.len() >= 2;
    board.placement = Some(pane);
}

pub(super) fn candidate(s: &Shot, r: Rect, w: usize, h: usize) -> Option<(u32, &'static str)> {
    let candidates = include_bytes!("review-index.bin");
    let mut matches = Vec::new();
    for (dx, dy) in [
        (0, 0),
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-1, 1),
        (1, 1),
        (-1, -1),
        (1, -1),
    ] {
        let shifted = Rect {
            x: r.x + dx,
            y: r.y + dy,
            ..r
        };
        if shifted.x < 0
            || shifted.y < 0
            || shifted.x + r.w > s.width as i32
            || shifted.y + r.h > s.height as i32
        {
            continue;
        }
        let hash = fingerprint(s, shifted);
        let mut best = 513;
        let mut next = 513;
        let mut key = [0u8; 8];
        for row in candidates.chunks_exact(74) {
            if row[0] as usize != w || row[1] as usize != h {
                continue;
            }
            let score = row[10..]
                .chunks_exact(8)
                .zip(hash)
                .map(|(a, b)| (u64::from_le_bytes(a.try_into().unwrap()) ^ b).count_ones())
                .sum::<u32>();
            if score < best {
                next = best;
                best = score;
                key.copy_from_slice(&row[2..10]);
            } else if score < next {
                next = score;
            }
        }
        if dx == 0 && dy == 0 && best > 196 {
            break;
        }
        if best <= 154 && next - best >= 27 && key != [0; 8] {
            matches.push((best, key));
        }
        if best <= 137 && next - best >= 48 {
            break;
        }
    }

    matches.sort_unstable();
    let &(best, key) = matches.first()?;
    if matches.iter().any(|m| m.1 != key) {
        return None;
    }
    Some((best, animori_market::exact_reward_key(key)?))
}

// A badge, a stack count and a Tribute cost can cover three different
// parts of a reward. Only try this smaller mask on *unidentified* single
// cells, after larger outlines. The input rectangle selects pixels; its
// board coordinates are never part of the match.
fn covered_reward(s: &Shot, r: Rect) -> Option<(u32, &'static str)> {
    // Local review: 905 one-cell reference signatures, including 865
    // veto-only competitors. No pixels, positions or prices in the index.
    let catalog = include_bytes!("favours-signs.bin");
    let mut votes = 0;
    let mut winner = None;
    let mut strong = false;
    let mut score = 513;
    // Projecting the grid and the sprite separately can round both axes
    // away from the visual centre. Keep the original votes and every veto.
    // Only extend an inconclusive vote, without relaxing the colour test.
    let required = if r.w < 36 { 2 } else { 3 };
    for (i, (dx, dy)) in [
        (0, 0), (-1, 0), (1, 0), (0, -1), (0, 1),
        (-1, -1), (1, 1), (-1, 1), (1, -1),
        (0, -2), (0, 2), (-2, 0), (2, 0),
    ].into_iter().enumerate() {
        if i == 5 && (r.w < 40 || (strong && votes >= required)) { break; }
        let a = Rect {
            x: r.x + dx,
            y: r.y + dy,
            ..r
        };
        if a.x < 0 || a.y < 0 || a.x + a.w > s.width as i32 || a.y + a.h > s.height as i32 {
            continue;
        }
        let (hash, color, cyan) = projection(s, a, Mask::Badge);
        if color == [0; 3] {
            continue;
        }
        let mut first = 600;
        let mut next = 600;
        let mut key = [0u8; 8];
        for row in catalog.chunks_exact(76) {
            let dist = row[12..]
                .chunks_exact(8)
                .zip(hash)
                .map(|(a, b)| (u64::from_le_bytes(a.try_into().unwrap()) ^ b).count_ones())
                .sum::<u32>();
            // Distinguish differently coloured versions of the same
            // silhouette. Colour can penalise an eligible match but never
            // exclude a veto-only template from competition.
            let delta = if row[..8] == [0; 8] {
                0
            } else {
                row[8..11]
                    .iter()
                    .zip(color)
                    .map(|(x, y)| x.abs_diff(y) as u32)
                    .max()
                    .unwrap()
            };
            // Some Omens share an outline and differ only in their sparks.
            // Demand positive evidence of a cyan accent. Its absence alone
            // cannot select the purple lookalike, especially in dark images.
            let mismatch = cyan >= 3 && row[11] == 0 && row[..8] != [0; 8];
            let cost = dist + (2 * delta.saturating_sub(9)).min(50) + if mismatch { 30 } else { 0 };
            if cost < first {
                next = first;
                first = cost;
                key.copy_from_slice(&row[..8]);
                if delta > 16 || mismatch || (row[11] != 0 && cyan < 2) {
                    key = [0; 8];
                }
            } else {
                next = next.min(cost);
            }
        }
        if first > 136 || next - first < 12 {
            continue;
        }
        if key == [0; 8] || winner.is_some_and(|id| id != key) {
            return None;
        }
        winner = Some(key);
        votes += 1;
        strong |= next - first >= 22;
        score = score.min(first);
    }
    if !strong || votes < required {
        return None;
    }
    Some((score, animori_market::exact_reward_key(winner?)?))
}

// Read outlines only after all independent identity matches have been
// committed. A frame confirms a footprint, never a name or a valuation.
#[derive(Clone, Copy, Default)]
struct Brackets {
    start: bool,
    end: bool,
}

fn ornate_corner(s: &Shot, cell: Rect, end: bool) -> bool {
    // The bronze corner has two arms, a curl and a clear outside notch.
    // Reject a straight grid seam, orange text and solid blocks of colour.
    let side = (cell.w.min(cell.h) * 27 + 50) / 100;
    if side < 8
        || cell.x < 0
        || cell.y < 0
        || cell.x + cell.w > s.width as i32
        || cell.y + cell.h > s.height as i32
    {
        return false;
    }
    let mut counts = [0; 5];
    for y in 0..side {
        for x in 0..side {
            let (u, v) = if end {
                (cell.x + cell.w - 1 - x, cell.y + cell.h - 1 - y)
            } else {
                (cell.x + x, cell.y + y)
            };
            let [b, g, r] = crate::counts::pixel(s, u, v).map(i32::from);
            if r <= 140 || g <= 47 || r - g <= 36 || g - b <= 18 || b >= 108 {
                continue;
            }
            let (a, b) = (16 * x / side, 16 * y / side);
            counts[0] += 1;
            counts[1] += i32::from(a >= 4 && b < 4);
            counts[2] += i32::from(b >= 4 && a < 4);
            counts[3] += i32::from((6..12).contains(&a) && (6..12).contains(&b));
            counts[4] += i32::from(a >= 12 && b >= 12);
        }
    }
    let [all, h, v, curl, far] = counts.map(|n| 256 * n / (side * side));
    // At fractional scale the outer horizontal arm can lose a pixel.
    // Accept it only when both the upright and the inner curl are
    // correspondingly stronger, and the background notch is intact.
    let elbow = (h >= 8 && v >= 10 && curl >= 6)
        || (h >= 6 && v >= 24 && h + v >= 36 && curl >= 16 && far == 0);
    // Tiny corners need both intact arms and a strong curl, without a
    // single stray bronze fleck in the notch. This only groups otherwise
    // unnamed cells between two unique opposing marks. Never supplies an ID.
    if side < 11 {
        return (68..=134).contains(&all) && h>=8 && v>=10 && h+v>=35 && curl>=14 && far==0;
    }
    (61..=145).contains(&all) && elbow && far <= 3
}

// Accept a rectangle only if these marks can be paired uniquely in both
// directions. Do not cross known items, holes, or a second item's corners.
fn bounded_footprints(
    blocked: &[bool; 120],
    marks: &[Brackets; 120],
) -> Vec<(usize, usize, usize, usize)> {
    let mut possible = Vec::new();
    let mut votes = [0u8; 120];
    for i in 0..120 {
        if blocked[i] || !marks[i].start || marks[i].end {
            continue;
        }
        let (x, y) = (i % 12, i / 12);
        for (w, h) in [(1, 2), (1, 3), (1, 4), (2, 1), (2, 2), (2, 3), (2, 4)] {
            if x + w > 12 || y + h > 10 {
                continue;
            }
            let j = i + 12 * (h - 1) + w - 1;
            if !marks[j].end || marks[j].start || blocked[j] {
                continue;
            }
            if (y..y + h).any(|r| {
                (x..x + w).any(|c| {
                    let k = r * 12 + c;
                    blocked[k] || (k != i && marks[k].start) || (k != j && marks[k].end)
                })
            }) {
                continue;
            }
            possible.push((x, y, w, h));
            for r in y..y + h {
                for c in x..x + w {
                    votes[12 * r + c] += 1;
                }
            }
        }
    }
    possible.retain(|&(x, y, w, h)| (y..y + h).all(|r| (x..x + w).all(|c| votes[12 * r + c] == 1)));
    possible
}

#[cfg(test)]
mod outline_tests {
    use super::*;
    #[test]
    fn reject_partial_overlapping_and_embedded_items() {
        let mut b = [false; 120];
        let mut m = [Brackets::default(); 120];
        m[0].start = true;
        assert!(bounded_footprints(&b, &m).is_empty());
        m[37].end = true;
        assert_eq!(bounded_footprints(&b, &m), vec![(0, 0, 2, 4)]);
        b[24] = true;
        assert!(bounded_footprints(&b, &m).is_empty());
        b[24] = false;
        m[13] = Brackets {
            start: true,
            end: true,
        };
        assert!(bounded_footprints(&b, &m).is_empty());
        m[13] = Brackets::default();
        m[37].end = false;
        m[12].end = true;
        m[1].end = true;
        assert!(bounded_footprints(&b, &m).is_empty());
    }
    #[test]
    fn separate_two_complete_adjacent_items() {
        let b = [false; 120];
        let mut m = [Brackets::default(); 120];
        m[0].start = true;
        m[12].end = true;
        m[1].start = true;
        m[13].end = true;
        assert_eq!(bounded_footprints(&b, &m), vec![(0, 0, 1, 2), (1, 0, 1, 2)]);
    }
    #[test]
    fn colour_alone_does_not_make_a_corner() {
        for w in [32, 44, 60, 70, 140] {
            let cell = Rect {
                x: 0,
                y: 0,
                w,
                h: w,
            };
            let s = Shot {
                width: w as u32,
                height: w as u32,
                bgra: [5, 88, 220, 255].repeat((w * w) as usize),
                origin: (0, 0),
            };
            assert!(!ornate_corner(&s, cell, false));
            assert!(!ornate_corner(&s, cell, true));
        }
    }
}

#[cfg(test)]
mod reward_tests {
    use super::*;

    #[test]
    fn masked_badge_catalog_is_currency_only() {
        let table = include_bytes!("favours-signs.bin");
        assert_eq!(table.len(), 905 * 76);
        let mut keys = std::collections::HashSet::new();
        for row in table.chunks_exact(76) {
            if row[..8] == [0; 8] {
                assert_eq!(&row[8..12], &[0; 4]);
                continue;
            }
            let name = animori_market::exact_reward_key(row[..8].try_into().unwrap()).unwrap();
            assert!(name.starts_with("Omen of ") || name == "Sacred Bloom");
            assert!(keys.insert(name));
        }
        assert_eq!(keys.len(), 40);
    }

    #[test]
    fn blue_and_overlaid_digits_are_not_items() {
        let mut s = Shot {
            width: 64,
            height: 64,
            bgra: [50, 10, 10, 255].repeat(64 * 64),
            origin: (0, 0),
        };
        for y in 0..64 {
            for x in 0..64 {
                if y >= 42 || (y < 12 && (x <= 12 || x >= 49)) {
                    let i = (y * 64 + x) * 4;
                    s.bgra[i..i + 3].fill(if (x + y) % 4 == 0 { 215 } else { 32 });
                }
            }
        }
        assert!(
            covered_reward(
                &s,
                Rect {
                    x: 0,
                    y: 0,
                    w: 64,
                    h: 64
                }
            )
            .is_none()
        );
    }
}

// A reward flash needs a much wider lead than a normal item label.
// Distinct best and runner-up rows are required even for shared artwork.
pub(super) fn strong_belt(s:&Shot,r:Rect,name:&str)->bool {
    let hash=fingerprint(s,r);
    let mut ranks=include_bytes!("review-index.bin").chunks_exact(74)
        .filter(|a|a[0..2]==[2,1]).map(|a|{
            let d=a[10..].chunks_exact(8).zip(hash).map(|(q,h)|
                (u64::from_le_bytes(q.try_into().unwrap())^h).count_ones()).sum::<u32>();
            (d,<[u8;8]>::try_from(&a[2..10]).unwrap())
        }).collect::<Vec<_>>();
    ranks.sort_unstable();
    matches!(ranks.as_slice(),[(n,key),(next,_),..] if *n<=118 && next-n>=46
        && animori_market::exact_reward_key(*key)==Some(name))
}
