//! Fixed PoE2 specialist slots only. Desktop coordinates from the MIT
//! poe2pricer data/ui/stash-tabs.json (see THIRD_PARTY_NOTICES). No PNGs.
//! Each layout must win on repeated independent frame edges. Unreadable
//! quantities, unfamiliar slots and free slots must never get default units.
use crate::{
    counts::{blue, pixel, specialist_count},
    ritual_model::{Cell, Rect},
    scan::Shot,
    stash::Stash,
};
use std::sync::LazyLock;
type Slot = (i32, i32, i32, i32, String, bool);
#[derive(serde::Deserialize)]
struct Tab {
    title: String,
    slots: Vec<Slot>,
}
static TABS: LazyLock<Vec<Tab>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("fixed-tabs.json")).expect("built-in tab definitions")
});
#[derive(Clone, Copy)]
struct Pose {
    scale: f64,
    dx: i32,
    dy: i32,
}
impl Pose {
    fn rect(&self, c: &Slot) -> Rect {
        let px = |x: i32| (x as f64 * self.scale / 2.).round() as i32;
        Rect {
            x: px(c.0 - c.2) + self.dx,
            y: px(c.1 - c.3) + self.dy,
            w: px(2 * c.2),
            h: px(2 * c.3),
        }
    }
}
fn complete(s: &Shot, r: Rect) -> bool {
    r.x >= 0 && r.y >= 0 && r.x + r.w <= s.width as i32 && r.y + r.h <= s.height as i32
}
pub(crate) fn edge(s: &Shot, r: Rect, scale: f64) -> i32 {
    visible_edges(s, r, scale, false)
}
fn visible_edges(s: &Shot, r: Rect, scale: f64, clipped_top: bool) -> i32 {
    if !complete(s, r) {
        return 0;
    }
    let gray = |x, y| {
        let [b, g, r] = pixel(s, x, y);
        (r as i32 + g as i32 * 2 + b as i32) / 4
    };
    let mut hits = 0;
    for side in 0..4 {
        if side == 2 && clipped_top { continue; }
        let at = |d: i32, t: i32| {
            let x = r.x + r.w * t / 10;
            let y = r.y + r.h * t / 10;
            match side {
                0 => gray(r.x - d, y),
                1 => gray(r.x + r.w + d, y),
                2 => gray(x, r.y - d),
                _ => gray(x, r.y + r.h + d),
            }
        };
        let average = |d| (2..=8).step_by(2).map(|t| at(d, t)).sum::<i32>() / 4;
        let (mut hi, mut lo) = (0, 255);
        for p in -1..=(6. * scale).ceil() as i32 {
            let v = average(p);
            hi = hi.max(v);
            lo = lo.min(v);
        }
        let inner = average(-(3. * scale).round() as i32);
        if hi - lo >= 44 && hi - inner >= 29 {
            hits += 1
        }
    }
    hits
}
fn score(s: &Shot, tab: &Tab, p: Pose) -> Option<(i32, usize)> {
    let (mut edges, mut n, mut strong) = (0, 0, 0);
    for slot in tab.slots.iter().filter(|c| !c.5) {
        let r = p.rect(slot);
        if !complete(s, r) {
            continue;
        }
        let hits = edge(s, r, p.scale);
        strong += usize::from(hits >= 3);
        edges += hits;
        n += 1;
    }
    if n < 10 || n * 5 < tab.slots.len() as i32 * 3 {
        return None;
    }
    Some((edges * 250 / n, strong))
}
fn filled(s: &Shot, r: Rect) -> bool {
    let mut azure = 0;
    let mut bright = 0;
    for j in 1..16 {
        for i in 1..16 {
            let c = pixel(s, r.x + r.w * i / 16, r.y + r.h * j / 16);
            azure += i32::from(blue(c));
            bright += i32::from(c.iter().all(|&v| v > 124))
        }
    }
    azure >= 36 || bright >= 9
}
// Several narrow wells have a rounded centre offset. Require two
// distinct vertical rims before correcting the origin of a count crop.
fn align_well(s: &Shot, r: Rect, scale: f64) -> Rect {
    let step = |v: f64| (v * scale).round() as i32;
    let strength = |x: i32| -> i32 {
        (2..=8)
            .map(|j| {
                let [b, g, a] = pixel(s, x, r.y + r.h * j / 10).map(i32::from);
                (a + 2 * g + b) / 4
            })
            .sum::<i32>()
            / 7
    };
    let paired = |dx: i32| {
        let l = strength(r.x + dx - step(3.));
        let u = strength(r.x + dx + r.w + step(1.));
        l.min(u)
    };
    let limit = step(3.);
    let (value, shift) = (-limit..=limit).map(|x| (paired(x), x)).max().unwrap();
    if value >= 118 && value - paired(0) > 60 && shift.abs() >= step(1.5) {
        let candidate = Rect {
            x: r.x + shift,
            ..r
        };
        if complete(s, candidate) && edge(s, candidate, scale) >= 3 {
            return candidate;
        }
    }
    r
}
// A vertical obscuration can leave the first digit readable while
// hiding the next one. Test native pixels before interpolation hides
// that edge. Require a flat block through the full height of the line.
fn blocked_line(s: &Shot, r: Rect) -> bool {
    let mut run = 0;
    for x in r.w / 5..r.w * 4 / 5 {
        let top = r.y + r.h * 6 / 64;
        let v = pixel(s, r.x + x, top);
        if (top + 1..r.y + r.h * 21 / 64).all(|y| pixel(s, r.x + x, y) == v) {
            run += 1;
            if run * 64 >= r.w * 8 {
                return true;
            }
        } else {
            run = 0
        }
    }
    false
}
// On reduced 64px wells bright facets can resemble a continuation of
// the count. Normalise this same crop to higher sampling densities,
// keeping the entire line (even its tail). Never substitute a default.
// A disagreement, even about a suffix, invalidates the whole reading.
fn compact_count(s: &Shot, r: Rect, scale: f64) -> Option<u32> {
    if !(0.75..0.90).contains(&scale) || r.w != r.h || !complete(s, r) || !(47..=58).contains(&r.w)
    {
        return None;
    }
    let ink = |x: i32, y: i32| {
        let [b, g, a] = pixel(s, r.x + x.clamp(0, r.w - 1), r.y + y.clamp(0, r.h - 1));
        f64::from(b.min(g).min(a))
    };
    let mut found = None;
    let mut agreements = 0;
    // Compare two near-native widths sampled at different phases and
    // a larger one. Two widths must agree, without contradictory votes.
    for z in [60, 63, 96] {
        let k = f64::from(z) / f64::from(r.w);
        let mut bgra = Vec::with_capacity(4 * (z * z) as usize);
        let pos = |v| {
            let x = (f64::from(v) + 0.5) / k - 0.5;
            (x.floor() as i32, x - x.floor())
        };
        for row in 0..z {
            let (y, dy) = pos(row);
            for col in 0..z {
                let (x, dx) = pos(col);
                let line = |j| ink(x, j) * (1. - dx) + ink(x + 1, j) * dx;
                let u = ((1. - dy) * line(y) + dy * line(y + 1)).round() as u8;
                bgra.extend_from_slice(&[u, u, u, 255]);
            }
        }
        let crop = Shot {
            width: z as u32,
            height: z as u32,
            bgra,
            origin: (0, 0),
        };
        let region = Rect {
            x: 0,
            y: 0,
            w: z,
            h: z,
        };
        let mut hit = false;
        // Panel pitch and the rounded cell width constrain the sampling phase.
        for pitch in [scale, f64::from(r.w) / 64.] {
            if let Some(n) = specialist_count(&crop, region, pitch * k) {
                if found.is_some_and(|m| m != n) {
                    return None;
                }
                found = Some(n);
                hit = true;
            }
        }
        agreements += i32::from(hit);
    }
    if agreements >= 2 { found } else { None }
}
fn collect(s: &Shot, tab: &Tab, p: Pose) -> Stash {
    let mut cells = vec![];
    let mut counts = vec![];
    for c in &tab.slots {
        let mut r = p.rect(c);
        // A crop may lose one pixel of the top border. Keep the slot
        // only if the side walls still support it and all text fits.
        if tab.title == "Expedition"
            && (-2..0).contains(&r.y)
            && r.x >= 0
            && r.x + r.w <= s.width as i32
            && r.y + r.h < s.height as i32
        {
            let trimmed = Rect {
                y: 0,
                h: r.h + r.y,
                ..r
            };
            // At reduced resolution one side can blur into its border.
            // Require independent support on all three visible edges
            // before using a trimmed square in that case. Never count
            // off-screen pixels as a confirming top edge.
            let sides = side_support(s, trimmed, p.scale);
            if sides == 2
                || (sides == 1 && p.scale < 1. && visible_edges(s, trimmed, p.scale, true) == 3)
            {
                r = trimmed;
            }
        }
        if !complete(s, r) {
            if !c.5 {
                // Do not let an absent edge of a cropped screenshot appear empty.
                cells.push(Cell {
                    rect: Rect {
                        x: r.x.clamp(0, s.width as i32 - 1),
                        y: r.y.clamp(0, s.height as i32 - 1),
                        w: 0,
                        h: 0,
                    },
                    name: None,
                    confidence: 0.,
                });
                counts.push(None);
            }
            continue;
        }
        if !filled(s, r) {
            continue;
        }
        // The coloured inner rim is not available on monochrome scans.
        // Keep the original registration there to avoid shifting the digit.
        if c.2 == 64 && c.3 == 64 && (1..8).any(|y| {
            (1..8).any(|x| blue(pixel(s, r.x+r.w*x/8, r.y+r.h*y/8)))
        }) {
            r = align_well(s, r, p.scale);
        }
        let verified = edge(s, r, p.scale) >= 2;
        let name = (verified && !c.4.is_empty()).then(|| c.4.clone());
        let qty = if verified && c.2==140 && c.3==70 && r.w.abs_diff(2*r.h)<=2 {
            // Wide well: the quantity is anchored to the top-left, independent of art aspect.
            specialist_count(s,Rect{w:r.h,..r},p.scale)
        } else if verified
            && r.w.abs_diff(r.h) <= 2
            && c.2 <= 70
            && !(c.2 == 64 && blocked_line(s, r))
        {
            specialist_count(s, r, p.scale).or_else(|| {
                if c.2 == 64 && c.3 == 64 && edge(s, r, p.scale) >= 3 {
                    compact_count(s, r, p.scale)
                } else {
                    None
                }
            })
        } else {
            None
        };
        cells.push(Cell {
            rect: r,
            confidence: if name.is_some() { 1. } else { 0. },
            name,
        });
        counts.push(qty);
    }
    if tab.title=="Orbs"{crate::numerals::orb_counts(s,&cells,&mut counts,p.scale);}
    Stash {
        tab: tab.title.clone(),
        names: cells.iter().filter_map(|c| c.name.clone()).collect(),
        cells,
        counts,
    }
}
pub fn detect(s: &Shot) -> Option<Stash> {
    let (w, h) = (s.width as f64, s.height as f64);
    let mut poses = Vec::new();
    if w / h >= 1.15 {
        let factor = h / 1440.;
        let excess = w / factor - 2560.;
        let shift = if excess >= 0. { excess / 2. } else { 5. };
        poses.push(Pose {
            scale: factor,
            dx: ((298. + shift) * factor).round() as i32,
            dy: (55. * factor).round() as i32,
        });
        for shift in [0., 47.] {
            let scale = h / 1440.;
            poses.push(Pose {
                scale,
                dx: 0,
                dy: (shift * scale).round() as i32,
            })
        }
    }
    if (0.77..=1.20).contains(&(w / h)) {
        for (wide, x, y) in [
            (888., 13., 132.),
            (820., 40., 240.),
            (900., 6., 132.),
            (900., 0., 130.),
            (890., 0., 0.),
        ] {
            let scale = w / wide;
            poses.push(Pose {
                scale,
                dx: -(scale * x).round() as i32,
                dy: -(scale * y).round() as i32,
            });
        }
    }
    poses.retain(|p| (0.62..=2.55).contains(&p.scale));
    if poses.is_empty() {
        return registered_panel(s);
    }
    let mut scores = vec![];
    for t in TABS.iter().chain(EARLIER.iter()) {
        if let Some((score, n, p)) = poses
            .iter()
            .filter_map(|&p| score(s, t, p).map(|(r, n)| (r, n, p)))
            .max_by_key(|e| e.0)
        {
            scores.push((score, n, p, t))
        }
    }
    scores.sort_by_key(|v| std::cmp::Reverse(v.0));
    let Some(&(best, n, p, tab)) = scores.first() else { return registered_panel(s); };
    let other = scores
        .iter()
        .find(|e| e.3.title != tab.title)
        .map_or(0, |v| v.0);

    if best < 715 || n < 7 || best - other < 135 || !accepts_page(s, &tab.title, p) {
        return registered_panel(s);
    }
    // An almost fitting preset on a cropped colour panel can be off by
    // an entire numeral across its width. Prefer independently measured
    // borders when the panel has enough occupied cells to register.
    if matches!(tab.title.as_str(), "Essence" | "Delirium" | "Orbs" | "Fragments")
        && let Some(panel) = registered_panel(s)
        && panel.tab == tab.title
    {
        return Some(panel);
    }
    Some(layout_read(s, tab, p))
}
pub fn audit(book: &crate::prices::Book, at: chrono::DateTime<chrono::Utc>) {
    for tab in TABS.iter() {
        let named = tab.slots.iter().filter(|s| !s.4.is_empty()).count();
        let quotes = tab
            .slots
            .iter()
            .filter(|s| !s.4.is_empty() && book.quote(&s.4, at).is_some_and(|q| q.fresh))
            .count();
        println!(
            "Layout {} | slots {} | named {} | listed unit estimates {} | unquoted {}",
            tab.title,
            tab.slots.len(),
            named,
            quotes,
            named - quotes
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        prices::Book,
        store,
        toolkit::{History, Snapshot},
    };
    #[test]
    fn every_tab_keeps_duplicates_unpriced_zero_and_unknown_separate() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wealth.json");
        let at = chrono::Utc::now();
        let mut saved = History::default();
        assert_eq!(TABS.len(), 13);
        assert_eq!(TABS.iter().map(|t| t.slots.len()).sum::<usize>(), 531);
        assert_eq!(
            TABS.iter()
                .flat_map(|t| t.slots.iter())
                .filter(|s| !s.4.is_empty())
                .count(),
            517
        );
        for t in TABS.iter() {
            let a = &t.slots[0].4;
            let b = &t.slots[1].4;
            let c = &t.slots[2].4;
            let cell = |n: Option<&str>| Cell {
                name: n.map(str::to_owned),
                rect: Rect {
                    x: 5,
                    y: 6,
                    w: 70,
                    h: 70,
                },
                confidence: 1.,
            };
            let stash = Stash {
                tab: t.title.clone(),
                cells: vec![
                    cell(Some(a)),
                    cell(Some(a)),
                    cell(Some(b)),
                    cell(None),
                    cell(Some(a)),
                    cell(Some(c)),
                ],
                names: vec![],
                counts: vec![Some(3), Some(3), Some(1), Some(1), None, Some(7)],
            };
            let (rows, missing) = crate::counts::rows(&stash);
            assert_eq!(missing.len(), 2);
            let mut book = Book::default();
            book.league = "Test".into();
            book.source_at = Some(at);
            book.index.insert(a.to_lowercase(), (a.clone(), 1.25));
            book.index.insert(b.to_lowercase(), (b.clone(), 0.0));
            let tabs = [t.title.clone()].into();
            let mut result = Snapshot::calculate("Test", &rows, &tabs, &book, at).unwrap();
            assert_eq!(
                (result.rows.len(), result.excluded, result.total),
                (3, 2, 7.5)
            );
            assert_eq!(
                Snapshot::calculate("Other", &rows, &tabs, &book, at)
                    .unwrap()
                    .excluded,
                3
            );
            assert_eq!(
                Snapshot::calculate(
                    "Test",
                    &rows,
                    &tabs,
                    &book,
                    at + chrono::Duration::minutes(121)
                )
                .unwrap()
                .excluded,
                3
            );
            result.unread = missing;
            saved.add(result);
            store::write(&path, &saved).unwrap();
            let back: History = store::read(&path).unwrap();
            assert_eq!(back.snapshots.len(), saved.snapshots.len());
            let item = &back.snapshots[0];
            assert_eq!(item.tabs, tabs);
            assert_eq!((item.total, item.unread.len(), item.excluded), (7.5, 2, 2));
            assert_eq!(
                item.rows
                    .iter()
                    .find(|v| &v.item.name == a)
                    .unwrap()
                    .item
                    .qty,
                6
            );
        }
    }
}

// A cropped older page can have the same slot artwork but a different
// layout. Never project the modern slot names onto that image. First locate
// framed, occupied squares, then classify their contents independently.
// Panel crops have no reliable relation between screenshot width and UI
// scale. Each occupied blue square votes for translations of fixed slots.
// A candidate must explain the occupied positions AND the surrounding
// empty frames. Never label free cells by shape, or resolve edition ties here.
fn registration_slot(a: &Slot) -> bool {
    matches!(a.2, 64 | 70) && a.2 == a.3 && !a.5
}
// A sparse Fragments panel may contain only three occupied square cells.
// Align their relative positions, then require the independent frames of
// the empty and oversized wells too. No name is assigned by this fit.
fn sparse_fragments(s: &Shot, cells: &[Rect]) -> Option<Stash> {
    if !(3..=5).contains(&cells.len()) {return None;}
    let tab=TABS.iter().find(|t|t.title=="Fragments")?;
    let slots:Vec<_>=tab.slots.iter().filter(|a|registration_slot(a)).collect();
    let mut best=None;
    let mut high=0;
    for c in cells {
        for r in cells {
            if r.x-c.x < 4*c.w || c.w.abs_diff(r.w)>3 { continue }
            for &i in &slots {
                for &j in &slots {
                    if j.0-i.0<520 {continue}
                    let mut scale=2.*f64::from(r.x-c.x)/f64::from(j.0-i.0);
                    if !(0.62..=2.55).contains(&scale) ||
                       (70.*scale-f64::from(c.w)).abs()>3. || (70.*scale-f64::from(r.w)).abs()>3. {continue}
                    if (scale-1.).abs()<0.004 {scale=1.}
                    let a=Pose{dx:0,dy:0,scale}.rect(i);
                    let seed=Pose{dx:c.x-a.x,dy:c.y-a.y,scale};
                    let close=|a:Rect,b:Rect|a.x.abs_diff(b.x)<=4&&a.y.abs_diff(b.y)<=4;
                    if !close(seed.rect(j),*r)||!cells.iter().any(|z|z.y.abs_diff(c.y)>2*c.w as u32){continue}
                    if !cells.iter().all(|b| slots.iter().any(|a|close(seed.rect(a),*b))){continue}
                    for u in -2i32..=2 {
                        for v in -2i32..=2 {
                            let pose=Pose{dx:seed.dx+u,dy:seed.dy+v,..seed};
                            let Some((value,n))=score(s,tab,pose)else{continue};
                            if n<15 || value<805 || !tab.slots.iter().filter(|a|a.2>a.3).any(|a|edge(s,pose.rect(a),scale)>=3){continue}
                            let rank=value+6*n as i32-3*(u.abs()+v.abs());
                            if rank>high {best=Some(pose);high=rank}
                        }
                    }
                }
            }
        }
    }
    best.map(|pose|layout_read(s,tab,pose))
}

fn registered_panel(s: &Shot) -> Option<Stash> {
    // Registration also operates on wide game frames. The square-crop
    // fallback below must not classify arbitrary inventory on such frames.
    let mut cells = islands_for(s, true);
    if cells.len() < 6 {
        return sparse_fragments(s,&cells);
    }
    cells.sort_by_key(|c| c.w);
    let side = cells[cells.len() / 2].w;
    cells.retain(|r| r.w.abs_diff(side) <= 3);
    if cells.len() < 6 {
        return None;
    }
    let mut candidates = vec![];
    for t in TABS.iter().chain(EARLIER.iter()) {
        if cells.len() > t.slots.len() + 1 {
            continue;
        }
        // Essence has smaller wells at the same UI scale. The inner blue
        // component misses about one edge pixel. Use this only as a seed
        // for the pitch fit, then validate against separate empty frames.
        let compact = t.slots.iter().any(|a| a.2 == 64 && a.3 == 64);
        let base = Pose {
            scale: if compact {
                f64::from(side + 1) / 64.
            } else if t.title == "Delirium" {
                // At small sizes the blue mask may bleed into the bezel.
                // Start with the smaller quartile and refit by centre spacing.
                f64::from(cells[cells.len() / 4].w) / 70.
            } else {
                f64::from(side) / 70.
            },
            dx: 0,
            dy: 0,
        };
        let mut votes = vec![];
        for slot in t.slots.iter().filter(|a| registration_slot(a)) {
            let r = base.rect(slot);
            for c in &cells {
                let x = c.x - r.x;
                let y = c.y - r.y;
                let wide = s.width*10>s.height*12;
                let x_limit = if wide { (s.width as i32/2).max(side*3) } else { side*3 };
                if x >= -side*3 && x <= x_limit && y.abs() <= side * 5 {
                    votes.push((x, y));
                }
            }
        }
        votes.sort_unstable();
        let tolerance = if compact || t.title == "Delirium" {
            7
        } else {
            (side / 16).clamp(3, 7)
        };
        let mut tried: Vec<(i32, i32)> = vec![];
        for &(x, y) in &votes {
            if tried
                .iter()
                .any(|&(a, b)| (x - a).abs() <= tolerance && (y - b).abs() <= tolerance)
            {
                continue;
            }
            let i = votes.partition_point(|a| a.0 < x - tolerance);
            let j = votes.partition_point(|a| a.0 <= x + tolerance);
            let mut cluster: Vec<_> = votes[i..j]
                .iter()
                .copied()
                .filter(|&(_, v)| (v - y).abs() <= tolerance)
                .collect();
            if cluster.len() < 6 || cluster.len() * 5 < cells.len() * 4 {
                continue;
            }
            let dx = cluster[cluster.len() / 2].0;
            cluster.sort_unstable_by_key(|a| a.1);
            let dy = cluster[cluster.len() / 2].1;
            tried.push((dx, dy));
            let pose = refine_pitch(t, &cells, Pose { dx, dy, ..base }, tolerance);
            let Some((quality, strong)) = score(s, t, pose) else {
                continue;
            };
            if quality < 675 || strong < 10 {
                continue;
            }
            let mut rows = std::collections::BTreeSet::new();
            let mut columns = std::collections::BTreeSet::new();
            let mut matches = 0;
            let mut independent = 0;
            let mut aligned = 0;
            for slot in t.slots.iter().filter(|a| !a.5) {
                let r = pose.rect(slot);
                if !complete(s, r) {
                    continue;
                }
                if cells.iter().any(|c| {
                    (c.x - r.x).abs() <= tolerance
                        && (c.y - r.y).abs() <= tolerance
                        && c.w.abs_diff(r.w) <= 3
                }) {
                    rows.insert(slot.1);
                    columns.insert(slot.0);
                    matches += 1;
                } else {
                    independent += 1;
                    if edge(s, r, pose.scale) >= 3 {
                        aligned += 1;
                    }
                }
            }
            if matches < 6
                || matches * 5 < cells.len() * 4
                || rows.len() < 3
                || columns.len() < 2
                || aligned < 5
                || aligned * 2 < independent
            {
                continue;
            }
            // Dense, periodic rows can match shifted by one full row.
            // Count missing frames against the candidate, so a clipped
            // partial match cannot beat an independently aligned whole tab.
            let quality = if compact {
                let visible = t
                    .slots
                    .iter()
                    .filter(|slot| !slot.5 && complete(s, pose.rect(slot)))
                    .count();
                quality * visible as i32 / t.slots.len() as i32
            } else {
                quality
            };
            candidates.push((quality, pose, t));
        }
    }
    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    let &(value, p, t) = candidates.first()?;
    if value < 750
        || !accepts_page(s, &t.title, p)
        || candidates.iter().skip(1).any(|&(n, other, tab)| {
            value - n < 100
                && (tab.title != t.title
                    || (p.dx - other.dx).abs() > 4
                    || (p.dy - other.dy).abs() > 4)
        })
    {
        return None;
    }
    Some(layout_read(s, t, p))
}
// A one-pixel bias on a 70 px square becomes several pixels at the
// opposite edge of the panel. Recover pitch from separated cell pairs,
// then refit the offset. Never infer a quantity from the fit.
fn refine_pitch(tab: &Tab, cells: &[Rect], pose: Pose, tolerance: i32) -> Pose {
    let mut pairs = Vec::new();
    for a in tab.slots.iter().filter(|a| registration_slot(a)) {
        let r = pose.rect(a);
        if let Some(b) = cells
            .iter()
            .find(|c| (c.x - r.x).abs() <= tolerance && (c.y - r.y).abs() <= tolerance)
        {
            pairs.push((a, b));
        }
    }
    let mut estimates = vec![];
    for (i, (a, b)) in pairs.iter().enumerate() {
        for (other, r) in &pairs[..i] {
            for (dx, du) in [(a.0 - other.0, b.x - r.x), (a.1 - other.1, b.y - r.y)] {
                if dx.abs() < 320 {
                    continue;
                }
                let k = 2. * f64::from(du) / f64::from(dx);
                if (pose.scale - k).abs() < 0.035 {
                    estimates.push(k);
                }
            }
        }
    }
    if estimates.len() < 4 || pairs.len() < 6 {
        return pose;
    }
    estimates.sort_by(f64::total_cmp);
    let mut k = estimates[estimates.len() / 2];
    if (k - 1.).abs() < 0.002 {
        k = 1.;
    }
    let model = Pose {
        dx: 0,
        dy: 0,
        scale: k,
    };
    let mut x = vec![];
    let mut y = vec![];
    for (a, b) in pairs {
        let r = model.rect(a);
        x.push(b.x - r.x);
        y.push(b.y - r.y);
    }
    x.sort_unstable();
    y.sort_unstable();
    Pose {
        dx: x[x.len() / 2],
        dy: y[y.len() / 2],
        ..model
    }
}
#[test]
fn compact_resampling_rejects_flat_and_truncated_inputs() {
    for w in [48, 54, 57] {
        let mut s = Shot {
            width: w,
            height: w,
            bgra: vec![96; (4 * w * w) as usize],
            origin: (0, 0),
        };
        let k = f64::from(w) / 64.;
        let r = Rect {
            x: 0,
            y: 0,
            w: w as i32,
            h: w as i32,
        };
        for v in [0, 96, 180, 255] {
            s.bgra.fill(v);
            assert!(blocked_line(&s, r));
            assert_eq!(compact_count(&s, r, k), None);
            assert_eq!(compact_count(&s, Rect { x: 1, ..r }, k), None);
        }
    }
}
#[test]
fn compact_wells_fit_their_own_pitch_after_translation() {
    let tab = TABS.iter().find(|t| t.title == "Essence").unwrap();
    for k in [0.85, 1., 1.25, 1.5] {
        let p = Pose {
            scale: k,
            dx: -20,
            dy: -149,
        };
        let cells: Vec<_> = tab
            .slots
            .iter()
            .filter(|a| registration_slot(a))
            .map(|a| p.rect(a))
            .collect();
        assert_eq!(cells.len(), 82);
        let near = Pose {
            scale: k - 0.009,
            dx: p.dx + 4,
            dy: p.dy + 5,
        };
        let exact = refine_pitch(tab, &cells, near, 7);
        assert!((exact.scale - k).abs() < 0.005);
        assert!((exact.dx - p.dx).abs() <= 2 && (exact.dy - p.dy).abs() <= 2);
        assert_eq!(refine_pitch(tab, &cells[..3], near, 7).scale, near.scale);
    }
}
#[test]
fn panel_alignment_needs_independent_frames_and_separated_positions() {
    let tab = TABS.iter().find(|t| t.title == "Expedition").unwrap();
    for k in [0.8, 1., 1.25, 1.5] {
        let p = Pose {
            scale: k,
            dx: -23,
            dy: -122,
        };
        let cells = tab
            .slots
            .iter()
            .filter(|a| a.2 == 70 && !a.5)
            .map(|a| p.rect(a))
            .collect::<Vec<_>>();
        let near = Pose {
            scale: k - 1. / 70.,
            dx: p.dx + 6,
            dy: p.dy + 9,
        };
        let exact = refine_pitch(tab, &cells, near, 6);
        assert!((exact.scale - k).abs() < 0.005);
        assert!((exact.dx - p.dx).abs() <= 2 && (exact.dy - p.dy).abs() <= 2);
        assert_eq!(refine_pitch(tab, &cells[..3], near, 6).scale, near.scale);
    }
    let p = Pose {
        scale: 1.,
        dx: -18,
        dy: -120,
    };
    let mut s = Shot {
        width: 880,
        height: 920,
        bgra: vec![0; 880 * 920 * 4],
        origin: (0, 0),
    };
    for slot in tab.slots.iter().filter(|a| a.2 == 70 && !a.5).take(11) {
        let r = p.rect(slot);
        for y in r.y - 3..r.y + r.h + 3 {
            for x in r.x - 3..r.x + r.w + 3 {
                let j = ((y * 880 + x) * 4) as usize;
                let inner = (r.y..r.y + r.h).contains(&y) && (r.x..r.x + r.w).contains(&x);
                s.bgra[j..j + 4].copy_from_slice(if inner {
                    &[72, 15, 12, 255]
                } else {
                    &[210, 205, 200, 255]
                });
            }
        }
    }
    assert!(islands(&s).len() >= 6);
    assert!(
        registered_panel(&s).is_none(),
        "occupied cells alone cannot distinguish a panel"
    );
}

fn islands(s: &Shot) -> Vec<Rect> {
    islands_for(s, false)
}
fn islands_for(s: &Shot, registration: bool) -> Vec<Rect> {
    let (w, h) = (s.width as usize, s.height as usize);
    let wide = w * 10 > h * 12;
    if w < 350 || h < 350 || w * 10 < h * 7 || (wide && !registration)
        || w * h > if wide { 10_000_000 } else { 5_000_000 } {
        return vec![];
    }
    let mut mask = vec![false; w*h];
    // Ignore the right inventory. A registered candidate still needs
    // multiple rows, independent bezel evidence and a unique pitch.
    let end = if wide { (w/2 + h/4).min(w) } else { w };
    for (row, pixels) in mask.chunks_exact_mut(w).zip(s.bgra.chunks_exact(w*4)) {
        for (flag, p) in row[..end].iter_mut().zip(pixels.chunks_exact(4)) {
            *flag = p[0] > 21 && 100 * u32::from(p[0]) > 165 * u32::from(p[1].max(p[2]));
        }
    }
    let mut cells = vec![];
    let mut stack = Vec::new();
    for seed in 0..mask.len() {
        if !mask[seed] {
            continue;
        }
        mask[seed] = false;
        stack.push(seed);
        let (mut minx, mut maxx, mut miny, mut maxy, mut area) = (w, 0, h, 0, 0);
        while let Some(j) = stack.pop() {
            let (x, y) = (j % w, j / w);
            minx = minx.min(x);
            maxx = maxx.max(x);
            miny = miny.min(y);
            maxy = maxy.max(y);
            area += 1;
            for py in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for px in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let k = py * w + px;
                    if mask[k] {
                        mask[k] = false;
                        stack.push(k)
                    }
                }
            }
        }
        let (dx, dy) = (maxx + 1 - minx, maxy + 1 - miny);
        if !(40..=158).contains(&dx)
            || dx.abs_diff(dy) > 3
            || area * 6 < dx * dy
            || minx < 4
            || miny < 4
            || maxx + 5 >= w
            || maxy + 5 >= h
        {
            continue;
        }
        let r = Rect {
            x: minx as i32,
            y: miny as i32,
            w: dx as i32,
            h: dy as i32,
        };
        let scale = dx as f64 / 70.;
        let e = edge(s, r, scale);
        if e >= 2 {
            cells.push(r)
        }
        if cells.len() > 110 {
            return vec![];
        }
    }
    cells
}
#[cfg(feature = "review-search")]
pub(super) fn recognize_crop(s: &Shot) -> Option<Stash> {
    let mut rects = islands(s);
    if rects.len() < 6 {
        return None;
    }
    rects.sort_by_key(|r| r.w);
    let side = rects[rects.len() / 2].w;
    rects.retain(|r| r.w.abs_diff(side) <= 3);
    if rects.len() < 6 {
        return None;
    }
    rects.sort_by_key(|r| (r.y, r.x));
    let scale = side as f64 / 70.;
    let mut counts = Vec::new();
    let mut cells = Vec::new();
    let mut hits = vec![0usize; TABS.len()];
    for r in rects {
        let icon = crate::fingerprints::candidate(s, r, 1, 1);
        let name = crate::stack_icons::identify(s,r).or_else(||icon.map(|v| v.1));
        for (i, t) in TABS.iter().enumerate() {
            if name.is_some_and(|n| t.slots.iter().any(|a| a.4 == n)) {
                hits[i] += 1
            }
        }
        let qty = specialist_count(s, r, scale);
        cells.push(Cell {
            rect: r,
            name: name.map(str::to_owned),
            confidence: icon.map_or(0., |v| 1. - v.0 as f64 / 512.),
        });
        counts.push(qty);
    }
    let (best, &score) = hits.iter().enumerate().max_by_key(|v| v.1)?;
    if score < 3 || hits.iter().filter(|&&n| n + 1 >= score).count() != 1 {
        return None;
    }
    let tab = &TABS[best];
    let pose = register(s, tab, &cells, scale)?;
    if !accepts_page(s, &tab.title, pose) {
        return None;
    }
    if tab.title == "Orbs" {
        return Some(collect(s, tab, pose));
    }
    // An old Ritual panel can lack entire modern columns. Even after
    // registration, price only names confirmed by the item classifier.
    if score * 2 < cells.len() {
        return None;
    }
    for cell in &mut cells {
        if cell
            .name
            .as_deref()
            .is_some_and(|n| !tab.slots.iter().any(|a| a.4 == n))
        {
            cell.name = None;
            cell.confidence = 0.;
        }
    }
    let names = cells.iter().filter_map(|c| c.name.clone()).collect();
    Some(Stash {
        tab: tab.title.clone(),
        names,
        cells,
        counts,
    })
}

// Match a translated crop by multiple independently identified items.
// Names on a changed page are not inferred from a relative shift alone.
#[cfg(feature = "review-search")]
fn register(s: &Shot, t: &Tab, cells: &[Cell], scale: f64) -> Option<Pose> {
    let base = Pose {
        scale,
        dx: 0,
        dy: 0,
    };
    let mut votes = Vec::new();
    for c in cells {
        let Some(name) = &c.name else { continue };
        let mut slots = t.slots.iter().filter(|slot| slot.4 == *name);
        let Some(slot) = slots.next() else { continue };
        if slots.next().is_some() {
            continue;
        }
        let r = base.rect(slot);
        if r.w.abs_diff(c.rect.w) > 3 {
            continue;
        }
        votes.push((c.rect.x - r.x, c.rect.y - r.y, slot.0, slot.1))
    }
    if votes.len() < 6 {
        return None;
    }
    // A controller crop can be resampled at a fractional scale. Fit the
    // pitch from pairs of far-apart labels, not from one rounded width.
    let mut ratio = vec![];
    for (i, a) in votes.iter().enumerate() {
        for b in &votes[..i] {
            for (offset, diff) in [(a.0 - b.0, a.2 - b.2), (a.1 - b.1, a.3 - b.3)] {
                if diff.abs() > 500 {
                    let k = scale + 2. * f64::from(offset) / f64::from(diff);
                    if (k - scale).abs() < 0.04 {
                        ratio.push(k)
                    }
                }
            }
        }
    }
    ratio.sort_by(f64::total_cmp);
    let refined = ratio.get(ratio.len() / 2).copied().unwrap_or(scale);
    for v in &mut votes {
        v.0 += ((scale - refined) * f64::from(v.2 - 70) / 2.).round() as i32;
        v.1 += ((scale - refined) * f64::from(v.3 - 70) / 2.).round() as i32;
    }
    let scale = refined;
    votes.sort_unstable_by_key(|v| v.0);
    let dx = votes[votes.len() / 2].0;
    votes.sort_unstable_by_key(|v| v.1);
    let dy = votes[votes.len() / 2].1;
    let observed = votes.len();
    votes.retain(|v| v.0.abs_diff(dx) <= 3 && v.1.abs_diff(dy) <= 3);
    if votes.len() < 6
        || votes.len() * 4 < observed * 3
        || votes
            .iter()
            .map(|v| v.3)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            < 3
    {
        return None;
    }
    let pose = Pose { dx, dy, scale };
    let (support, n) = score(s, t, pose)?;
    (support >= 720 && n >= 9).then_some(pose)
}

// Some game updates move only a single row. Others put a new item in
// an old slot. Use *different frame positions* to choose a layout, never
// price a disputed cell when the distinguishing area is absent or unclear.
static EARLIER: LazyLock<Vec<Tab>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("earlier-tabs.json")).expect("historical tab definitions")
});
fn corresponding(a: &Slot, b: &Slot) -> bool {
    a.0.abs_diff(b.0) <= 6 && a.1.abs_diff(b.1) <= 6 && a.2 == b.2 && a.3 == b.3
}
// The upper Expedition row can lose its top border in a crop.
// Long straight sides separate a slot from a bright parchment edge.
fn side_support(s: &Shot, r: Rect, scale: f64) -> i32 {
    let reach = (5. * scale).ceil() as i32;
    let mut hits = 0;
    for x in [r.x, r.x + r.w] {
        if x - reach < 0 || x + reach >= s.width as i32 {
            continue;
        }
        let mut low = 255;
        let mut high = 0;
        for u in x - reach..=x + reach {
            let mut sum = 0;
            for k in 2..=13 {
                let [b, g, red] = pixel(s, u, r.y + k * r.h / 15);
                sum += i32::from(b) + 2 * i32::from(g) + i32::from(red);
            }
            let level = sum / 48;
            low = low.min(level);
            high = high.max(level);
        }
        if high - low >= 78 {
            hits += 1
        }
    }
    hits
}
fn structural_evidence(s: &Shot, tab: &Tab, other: &Tab, pose: Pose) -> (usize, i32) {
    let mut votes = 0;
    let mut points = 0;
    for c in tab
        .slots
        .iter()
        .filter(|c| !c.5 && !other.slots.iter().any(|b| corresponding(b, c)))
    {
        let mut r = pose.rect(c);
        // The crop can shave a single pixel off a border. Only count
        // the remaining three edges as evidence. Do not invent pixels.
        if r.y < 0 && r.y >= -2 {
            r.h += r.y;
            r.y = 0;
        }
        if !complete(s, r) {
            continue;
        }
        let n = edge(s, r, pose.scale);
        points += if tab.title == "Expedition" {
            side_support(s, r, pose.scale) * 2
        } else {
            n
        };
        votes += 1;
    }
    (votes, points)
}
fn edition(a: (usize, i32), b: (usize, i32)) -> Option<bool> {
    if a.0 < 3 || b.0 < 3 {
        return None;
    }
    let x = a.1 * 100 / a.0 as i32;
    let y = b.1 * 100 / b.0 as i32;
    if x.max(y) < 215 || (x - y).abs() < 48 {
        return None;
    }
    Some(y > x)
}
fn layout_read(s: &Shot, chosen: &Tab, pose: Pose) -> Stash {
    let Some(earlier) = EARLIER.iter().find(|t| t.title == chosen.title) else {
        return collect(s, chosen, pose);
    };
    let current = TABS.iter().find(|t| t.title == chosen.title).unwrap();
    let a = structural_evidence(s, current, earlier, pose);
    let b = structural_evidence(s, earlier, current, pose);
    match edition(a, b) {
        Some(true) => collect(s, earlier, pose),
        Some(false) => collect(s, current, pose),
        None => {
            // Under a tie we can only name slots shared by both revisions.
            let mut safe = Tab {
                title: current.title.clone(),
                slots: current.slots.clone(),
            };
            for slot in &mut safe.slots {
                if !earlier
                    .slots
                    .iter()
                    .any(|c| corresponding(slot, c) && slot.4 == c.4)
                {
                    slot.4.clear();
                }
            }
            collect(s, &safe, pose)
        }
    }
}
#[test]
fn shifted_runestones_require_distinguishing_geometry() {
    assert_eq!(edition((0, 0), (6, 24)), None);
    assert_eq!(edition((5, 20), (5, 19)), None);
    assert_eq!(edition((7, 14), (7, 27)), Some(true));
    assert_eq!(edition((7, 27), (7, 14)), Some(false));
    let old = EARLIER.iter().find(|t| t.title == "Runes II").unwrap();
    let new = TABS.iter().find(|t| t.title == "Runes II").unwrap();
    let s = old
        .slots
        .iter()
        .find(|s| s.4 == "Ancient Rune of Shattering")
        .unwrap();
    assert!(
        new.slots
            .iter()
            .any(|a| corresponding(a, s) && a.4 == "Ancient Rune of Retaliation")
    );
}

// poe2pricer v1.6.0 stash-tabs.json: the five Socketable page buttons.
// The button cannot establish a layout. When visible, it can disprove
// otherwise plausible geometry. A crop may omit this entire row.
const PAGES: [&str; 5] = [
    "Runes I",
    "Runes II",
    "Soul Cores",
    "Idols",
    "Other Augments",
];
fn button(p: Pose, i: usize) -> Rect {
    let px = |v: i32| (v as f64 * p.scale).round() as i32;
    let x = 252 + 82 * i as i32;
    Rect {
        x: px(x) + p.dx,
        y: px(235) + p.dy,
        w: px(x + 54) - px(x),
        h: px(241) - px(235),
    }
}
fn accepts_page(s: &Shot, title: &str, p: Pose) -> bool {
    let Some(want) = PAGES.iter().position(|&name| name == title) else {
        return true;
    };
    let mut light = [0.; 5];
    for (i, l) in light.iter_mut().enumerate() {
        let r = button(p, i);
        if r.x < 0
            || r.y < 0
            || r.w <= 0
            || r.h <= 0
            || r.x + r.w > s.width as i32
            || r.y + r.h > s.height as i32
        {
            return true;
        }
        let mut sum = 0i32;
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                let [b, _, red] = pixel(s, x, y);
                sum += i32::from(red) - i32::from(b);
            }
        }
        *l = sum as f64 / f64::from(r.w * r.h);
    }
    let other = light
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != want)
        .map(|(_, v)| *v)
        .fold(f64::NEG_INFINITY, f64::max);
    // When none of the orange strips is lit, retain the existing strict
    // geometry check. With visible highlights, a tie is inconclusive.
    light[want].max(other) < 70. || light[want] - other >= 25.
}

#[test]
fn socketable_pages_follow_glow_at_desktop_and_folder_offsets() {
    assert_eq!(
        TABS.iter()
            .find(|t| t.title == PAGES[4])
            .unwrap()
            .slots
            .len(),
        17
    );
    for scale in [0.67, 0.75, 1., 1.25, 1.5, 2.] {
        for (dx, dy) in [(0, 0), (0, 47), (298, 55)] {
            let p = Pose {
                scale,
                dx: (dx as f64 * scale).round() as i32,
                dy: (dy as f64 * scale).round() as i32,
            };
            let (w, h) = ((950. * scale).ceil() as u32, (310. * scale).ceil() as u32);
            let mut s = Shot {
                width: w,
                height: h,
                bgra: vec![0; (4 * w * h) as usize],
                origin: (0, 0),
            };
            let paint = |s: &mut Shot, idx, red, blue| {
                let r = button(p, idx);
                for y in r.y..r.y + r.h {
                    for x in r.x..r.x + r.w {
                        let j = 4 * (y as usize * w as usize + x as usize);
                        s.bgra[j..j + 4].copy_from_slice(&[blue, 96, red, 255]);
                    }
                }
            };
            for (k, page) in PAGES.iter().enumerate() {
                paint(&mut s, k, 203, 32);
                for (i, caption) in PAGES.iter().enumerate() {
                    assert_eq!(accepts_page(&s, caption, p), i == k);
                }
                assert!(accepts_page(&s, "Fragments", p));
                paint(&mut s, (k + 1) % 5, 195, 32);
                assert!(!accepts_page(&s, page, p));
                paint(&mut s, (k + 1) % 5, 123, 123);
                paint(&mut s, k, 93, 93);
                assert!(accepts_page(&s, page, p));
            }
        }
    }
}
