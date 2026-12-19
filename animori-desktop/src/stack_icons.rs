//! Identity for square stash stacks. The caller supplies only an image and a
//! crop. The layout, quantity, league and market cannot choose an item.
//! No pixel or player samples in the reference bank.
use crate::{counts::pixel, ritual_model::Rect, scan::Shot};
use std::sync::LazyLock;

const BITS: usize = 1536;
const N: usize = 32;
type Signature = [u64; BITS / 64];
type Hue = [u8; 24];
struct Sample {
    key: [u8; 8],
    role: u8,
    saturation: u8,
    hue: Hue,
    signature: Signature,
}
const COLOUR: u8 = 6;
// Non-eligible items compete but cannot win. Duplicate tiers occur once,
// with a separate reading of the numeral at the bottom of the icon.
const VETO: u8 = 254;
const DUPLICATE: u8 = 255;
const DATA: &[u8; 905 * 226] = include_bytes!("stack-detail.bin");
static BANK: LazyLock<Vec<Sample>> = LazyLock::new(|| {
    DATA.chunks_exact(226)
        .map(|a| Sample {
            key: a[..8].try_into().unwrap(),
            role: a[8],
            saturation: a[9],
            hue: a[10..34].try_into().unwrap(),
            signature: std::array::from_fn(|i| {
                u64::from_le_bytes(a[34 + i * 8..42 + i * 8].try_into().unwrap())
            }),
        })
        .collect()
});

// Projection of local contrast, retaining small differences between rune
// glyphs. Neither printed quantity nor the tier badge is part of the hash.
static PICKS: LazyLock<Vec<[usize; 16]>> = LazyLock::new(|| {
    let mut v = 198824763u32;
    (0..BITS)
        .map(|_| {
            std::array::from_fn(|_| {
                v = v.wrapping_mul(1664525).wrapping_add(1013904223);
                (v >> 22) as usize
            })
        })
        .collect()
});
fn ink(x: usize, y: usize) -> bool {
    (3..29).contains(&x) && (3..29).contains(&y) && (y >= 10 || x >= 20) && (y < 22 || x < 21)
}

#[derive(Default, Clone)]
struct Paint {
    bins: [f64; 24],
    saturation: u32,
    n: u32,
}
impl Paint {
    fn push(&mut self, rgb: [i32; 3]) {
        let peak = *rgb.iter().max().unwrap();
        if peak <= 945 {
            return;
        }
        let sat = (peak - *rgb.iter().min().unwrap()) as f64 / 9.;
        self.saturation += (sat * 9.).round() as u32;
        self.n += 1;
        if sat < 14. || peak < 954 {
            return;
        }
        let [red, g, b] = rgb.map(f64::from);
        let h = ((g - b) * 3.0_f64.sqrt()).atan2(2. * red - g - b) * 12. / std::f64::consts::PI;
        let i = (h.floor() as i32).rem_euclid(24) as usize;
        let v = h - h.floor();
        let w = (sat - 12.).powf(1.6);
        self.bins[i] += w * (1. - v);
        self.bins[(i + 1) % 24] += w * v;
    }
    fn read(&self) -> (u8, Hue) {
        let mass = self.bins.iter().sum::<f64>().max(1.);
        let sat = (self.saturation as f64 / (9 * self.n.max(1)) as f64).round() as u8;
        (
            sat,
            std::array::from_fn(|i| {
                ((self.bins[(i + 23) % 24] + self.bins[i] + self.bins[(i + 1) % 24]) * 85. / mass)
                    .round() as u8
            }),
        )
    }
}
fn axis(start: i32, size: i32) -> [[i32; 3]; N] {
    let inset = (size + 35) / 70;
    std::array::from_fn(|i| {
        [2, 5, 8].map(|f| start + inset + (10 * i as i32 + f) * (size - 2 * inset) / 320)
    })
}
fn project(s: &Shot, r: Rect, dx: i32, dy: i32, mut paint: Option<&mut Paint>) -> Signature {
    let mut luma = [0i32; N * N];
    let xx = axis(r.x, r.w);
    let yy = axis(r.y, r.h);
    for (y, ys) in yy.iter().enumerate() {
        for (x, xs) in xx.iter().enumerate() {
            let mut rgb = [0i32; 3];
            for &py in ys {
                let py = (py + dy).clamp(r.y, r.y + r.h - 1);
                for &px in xs {
                    let px = (px + dx).clamp(r.x, r.x + r.w - 1);
                    let [b, g, red] = pixel(s, px, py);
                    rgb[0] += red as i32;
                    rgb[1] += g as i32;
                    rgb[2] += b as i32;
                }
            }
            if let Some(p) = &mut paint
                && ink(x, y)
            {
                p.push(rgb)
            }
            luma[y * N + x] = rgb[0] * 299 + rgb[1] * 587 + rgb[2] * 114;
        }
    }
    let mut feature = [0f32; N * N];
    let mut total = 0.;
    let mut n = 0.;
    for y in 3..29 {
        for x in 3..29 {
            if !ink(x, y) {
                continue;
            }
            let i = y * N + x;
            let v = luma[i] as f32
                - 0.22 * (luma[i - 2] + luma[i + 2] + luma[i - 2 * N] + luma[i + 2 * N]) as f32;
            feature[i] = v;
            total += v;
            n += 1.;
        }
    }
    for y in 3..29 {
        for x in 3..29 {
            if ink(x, y) {
                feature[y * N + x] -= total / n
            }
        }
    }
    let mut sig = [0; BITS / 64];
    for (i, row) in PICKS.iter().enumerate() {
        let mut v = 0.;
        for pair in row.chunks_exact(2) {
            v += feature[pair[0]] - feature[pair[1]];
        }
        if v > 0. {
            sig[i / 64] |= 1u64 << (i % 64)
        }
    }
    sig
}
fn distance(a: &Signature, b: &Signature) -> u32 {
    a.iter().zip(b).map(|(u, v)| (u ^ v).count_ones()).sum()
}
fn hue_error(a: &Hue, b: &Hue) -> u32 {
    a.iter().zip(b).map(|(&u, &v)| u.abs_diff(v) as u32).sum()
}
// A capture decoded in a different RGB order can look like a valid
// recolour. If another colour order explains both chroma and artwork
// substantially better, abstain. Do not "fix" the colours or use the rival.
fn unreliable_channels(winner: &Sample, hue: &Hue, sat: u8) -> bool {
    let fit = hue_error(&winner.hue, hue) + 4 * u32::from(sat.abs_diff(winner.saturation));
    if fit < 18 {
        return false;
    }
    let permutations = [(8, 1), (16, 1), (0, -1), (8, -1), (16, -1)].map(|(offset, sign)| {
        std::array::from_fn(|j| hue[(offset + 24 + sign * j as i32) as usize % 24])
    });
    BANK.iter().any(|a| {
        if a.role != COLOUR
            || sat.abs_diff(a.saturation) > 10
            || distance(&winner.signature, &a.signature) > 460
        {
            return false;
        }
        permutations.iter().any(|h| {
            let err = hue_error(&a.hue, h) + 4 * u32::from(sat.abs_diff(a.saturation));
            err <= 56 && err + 10 < fit
        })
    })
}
#[path = "essence_icons.rs"]
mod essence;

fn choose(
    probes: &[Signature],
    sat: u8,
    hues: Hue,
    crop: Option<(&Shot, Rect)>,
    compact: &mut bool,
) -> Option<&'static Sample> {
    let mut best = [(u32::MAX, 0, 0, 0, 0); 2];
    let mut fit = [[u32::MAX; 3]; 905];
    let mut closest = (u32::MAX, 0);
    for (i, a) in BANK.iter().enumerate() {
        if a.role == DUPLICATE {
            continue;
        }
        let mut nearest = [u32::MAX; 3];
        for p in probes {
            let score = distance(p, &a.signature);
            if score < nearest[2] {
                nearest[2] = score;
                if nearest[2] < nearest[1] {
                    nearest.swap(1, 2)
                }
                if nearest[1] < nearest[0] {
                    nearest.swap(0, 1)
                }
            }
        }
        fit[i] = nearest;
        closest = closest.min((nearest[0], i));
        // Colour is a separate piece of evidence. A grey reference panel
        // cannot disambiguate palette swaps. A genuinely near-neutral icon
        // in a colour capture must still agree on low chroma.
        let neutral =
            sat >= 5 && sat <= 23 && a.saturation <= 23 && sat.abs_diff(a.saturation) <= 6
            && (sat <= 11 || hue_error(&hues,&a.hue) <= 335);
        let err = if sat < 5 {
            0
        } else if neutral {
            u32::from(sat.abs_diff(a.saturation)) * 10
        } else {
            hue_error(&hues, &a.hue)
        };
        // A hue histogram is normalised by mass. Keep absolute chroma
        // as separate evidence when two shapes and their hues are close.
        let score = nearest[0]
            + err / 2
            + if a.role == COLOUR && sat >= 5 {
                u32::from(sat.abs_diff(a.saturation))
            } else {
                0
            };
        let row = (score, i, nearest[0], nearest[2], err);
        if score < best[0].0 {
            best[1] = best[0];
            best[0] = row
        } else if score < best[1].0 {
            best[1] = row
        }
    }
    let (score, i, shape, third, err) = best[0];
    let family = essence::family(closest.1);
    *compact = family != 0;
    if (1..=4).contains(&family) {
        let (s, r) = crop?;
        return essence::resolve(s, r, family, &fit, sat, &hues);
    }
    if (1..=4).contains(&essence::family(i)) {
        return None;
    }
    let a = &BANK[i];
    if a.role == VETO || shape > 356 || third > 477 || best[1].0 - score < 40 {
        return None;
    }
    if a.role == COLOUR
        && (sat < 5
            || err > 140
            || score > 398
            || sat.abs_diff(a.saturation) > 23
            // A nearly white icon can have a tiny, unstable histogram.
            // Require a distinctive multi-probe shape AND matching absolute
            // chroma before disregarding the hue of that residual tint.
            || (hue_error(&hues, &a.hue) > 335 && !(sat<=10 && a.saturation<=5
                && sat.abs_diff(a.saturation)<=5 && shape<=255 && third<=410
                && best[1].0-score>=68 && crop.is_some()))
            || unreliable_channels(a, &hues, sat))
    {
        return None;
    }
    Some(a)
}
pub fn identify(s: &Shot, r: Rect) -> Option<&'static str> {
    if r.w < 38
        || r.w.abs_diff(r.h) > 2
        || r.x < 0
        || r.y < 0
        || r.x + r.w > s.width as i32
        || r.y + r.h > s.height as i32
    {
        return None;
    }
    let step = ((r.w + 56) / 112).max(1);
    let mut probes = Vec::with_capacity(25);
    let mut paint = Paint::default();
    for dy in -2..=2 {
        for dx in -2..=2 {
            probes.push(project(
                s,
                r,
                dx * step,
                dy * step,
                (dx == 0 && dy == 0).then_some(&mut paint),
            ));
        }
    }
    // Vacant wells may display an accurate but very dim drawing of the
    // expected item. Require multiple bright samples outside the number.
    if paint.n < 5 {
        return None;
    }
    let (sat, hues) = paint.read();
    let mut compact = false;
    let entry = choose(&probes, sat, hues, Some((s, r)), &mut compact).or_else(|| {
        // A tight crop can clip a corner of a compact well. Expand only
        // the local alignment search on this same frame. All pixels remain
        // inside r, and the full shape and colour vetoes still apply.
        if !compact || sat < 5 {
            return None;
        }
        for dy in -4i32..=4 {
            for dx in -4i32..=4 {
                if dx.abs().max(dy.abs()) <= 2 {
                    continue;
                }
                probes.push(project(s, r, dx * step, dy * step, None));
            }
        }
        let sample = choose(&probes, sat, hues, Some((s, r)), &mut compact)?;
        compact.then_some(sample)
    })?;
    match entry.role {
        1..=5 => Some(ORBS[entry.role as usize - 1][badge(s, r)?]),
        _ => animori_market::exact_reward_key(entry.key),
    }
}
// Two public market identities omitted by the square-only bank. Each row
// contains mean saturation, 24 hue bins and 1536 projection signs. Kept
// separate to preserve veto/duplicate roles and the existing row numbering.
// Source keys: mapfragment/{tangamazukey,kingofthemisthead}. No pixels.
const FRAGMENTS: &[u8; 2*217] = include_bytes!("fragment-signs.bin");
fn special_fragment(s: &Shot,r: Rect) -> Option<&'static str> {
    if r.h<38 || r.x<0 || r.y<0 || r.x+r.w>s.width as i32 || r.y+r.h>s.height as i32 {return None;}
    let wide=r.w.abs_diff(2*r.h)<=2;
    if !wide && r.w.abs_diff(r.h)>2{return None;}
    let row=&FRAGMENTS[217*usize::from(wide)..];
    let mut p=Paint::default();
    let sig:Signature=std::array::from_fn(|i|u64::from_le_bytes(row[25+8*i..33+8*i].try_into().unwrap()));
    let centre=project(s,r,0,0,Some(&mut p));
    if p.n<18 || distance(&centre,&sig)>540{return None;}
    let (sat,hue)=p.read();
    if sat<8 || sat.abs_diff(row[0])>18 || hue_error(&hue,row[1..25].try_into().unwrap())>164{return None;}
    let step=((r.h+56)/112).max(1);
    let mut best=[u32::MAX;3];
    for y in -2..=2 {
        for x in -2..=2 {
            let delta=distance(&sig,&project(s,r,x*step,y*step,None));
            if delta<best[2]{best[2]=delta;best.sort_unstable();}
        }
    }
    if best[0]>337 || best[2]>445 {return None}
    Some(if wide{"Head of the King"}else{"Raven's Reflection"})
}

pub fn read(s: &Shot, r: Rect) -> Option<&'static str> {
    identify(s, r).or_else(|| crate::loose_orbs::identify(s, r)).or_else(|| special_fragment(s,r))
}
pub fn confirm(s: &Shot, mut tab: crate::stash::Stash) -> crate::stash::Stash {
    for cell in &mut tab.cells {
        cell.name = read(s, cell.rect).map(str::to_owned);
        cell.confidence = if cell.name.is_some() { 1. } else { 0. };
    }
    tab.names = tab.cells.iter().filter_map(|c| c.name.clone()).collect();
    tab
}
// Same art in the catalog. Only the separately rendered II / III distinguishes
// these tiers. Never infer a tier from a slot number or a price.
const ORBS: [[&str; 3]; 5] = [
    [
        "Orb of Transmutation",
        "Greater Orb of Transmutation",
        "Perfect Orb of Transmutation",
    ],
    [
        "Orb of Augmentation",
        "Greater Orb of Augmentation",
        "Perfect Orb of Augmentation",
    ],
    ["Regal Orb", "Greater Regal Orb", "Perfect Regal Orb"],
    ["Exalted Orb", "Greater Exalted Orb", "Perfect Exalted Orb"],
    ["Chaos Orb", "Greater Chaos Orb", "Perfect Chaos Orb"],
];
fn badge(s: &Shot, r: Rect) -> Option<usize> {
    let start = r.y + (49 * r.h + 35) / 70;
    let end = r.y + (61 * r.h + 35) / 70;
    let mut light = [0u32; 70];
    for (i, value) in light.iter_mut().enumerate().take(67).skip(42) {
        let x = r.x + ((i as i32 * 2 + 1) * r.w) / 140;
        *value = (start..end)
            .map(|y| *crate::counts::pixel(s, x, y).iter().min().unwrap() as u32)
            .sum::<u32>()
            / ((end - start) as u32);
    }
    if light[56..65].iter().all(|&v| v < 115) && light[46..56].iter().all(|&v| v < 180) {
        return Some(0);
    }
    let stripe = |x: usize| {
        let band = &light[x..x + 3];
        band.iter().any(|&v| v >= 202) && band.iter().filter(|&&v| v >= 132).count() >= 2
    };
    let gap = |x: usize| light[x..x + 3].iter().copied().min().unwrap() < 95;
    let mut result = None;
    for x in 44..=49 {
        if stripe(x + 6) && stripe(x + 12) && gap(x + 3) && gap(x + 9) && gap(x + 15) {
            let tier = if stripe(x) {
                2
            } else if light[44..x + 3].iter().all(|&v| v < 185) {
                1
            } else {
                continue;
            };
            if result.is_some_and(|p| p != tier) {
                return None;
            }
            result = Some(tier);
        }
    }
    result
}

// Hashes are the existing catalogue name keys, independently checked
// against the released TowerAugment records. The slot cannot select a name.
const TABLET_BASES: &[(u64, &str)] = &[
    (0x9cea5f24341a78c3, "Abyss Tablet"),
    (0x2f9e3d4a5e9c5c48, "Breach Tablet"),
    (0x6b48a6b534d4e5ed, "Delirium Tablet"),
    (0x7cc7f3a95a563531, "Expedition Tablet"),
    (0xee5040acd4ffcf78, "Irradiated Tablet"),
    (0xb39fc5c33df2e5f2, "Overseer Tablet"),
    (0xce9eadd4c16c32d0, "Ritual Tablet"),
    (0xc2ab3589296bbb92, "Temple Tablet"),
];

// Distinct unique art in the catalogue and the English UniqueTablets feed.
// A match identifies the depicted item, never its rolls or remaining uses.
const UNIQUE_TABLETS: &[(u64, &str)] = &[
    (0x02092bb96d95e9f9, "Wraeclast Besieged"),
    (0x1f4b8f506da0629e, "Unforeseen Consequences"),
    (0x222496583519affa, "Clear Skies"),
    (0x375d6435d41cb6ae, "Mastered Domain"),
    (0x553e76775b02615a, "Visions of Paradise"),
    (0x6688e052a2b58119, "Season of the Hunt"),
    (0x868833ec0ea35d93, "The Grand Project"),
    (0xa1c7aeb2b79ee95f, "Freedom of Faith"),
    (0xc19277ea4bf4d893, "Cruel Hegemony"),
];

pub fn unique_tablet(name: &str) -> bool {
    UNIQUE_TABLETS.iter().any(|&(_, s)| s.eq_ignore_ascii_case(name.trim()))
}

pub fn rolled_base(s: &str) -> bool {
    TABLET_BASES
        .iter()
        .any(|&(_, name)| name.eq_ignore_ascii_case(s.trim()))
}

pub fn tablet(s: &Shot, r: Rect) -> Option<&'static str> {
    if r.w < 40
        || r.h != r.w
        || r.x < 0
        || r.y < 0
        || r.x + r.w > s.width as i32
        || r.y + r.h > s.height as i32
    {
        return None;
    }
    let step = ((r.w + 55) / 110).max(1);
    let mut paint = Paint::default();
    let mut views = Vec::with_capacity(25);
    for j in -2..=2 {
        for i in -2..=2 {
            views.push(project(
                s,
                r,
                i * step,
                j * step,
                (i == 0 && j == 0).then_some(&mut paint),
            ));
        }
    }
    if paint.n < 7 {
        // Small glints can fall between subsamples. Require corroborating
        // colour from two adjacent alignments of the same crop.
        if paint.n < 4 { return None; }
        let mut supported = 0;
        for (dx,dy) in [(-step,0),(step,0),(0,-step),(0,step)] {
            let mut nearby = Paint::default();
            project(s, r, dx, dy, Some(&mut nearby));
            if nearby.n >= 7 && nearby.read().0 >= 5 {
                supported += 1;
                if nearby.n > paint.n { paint = nearby; }
            }
        }
        if supported < 2 { return None; }
    }
    let (sat, hue) = paint.read();
    if sat < 5 {
        return None;
    }
    let mut winners = [(u32::MAX, 0, u32::MAX); 2];
    for (i, sample) in BANK.iter().enumerate() {
        let mut scores = [0; 25];
        for (v, signature) in views.iter().enumerate() {
            scores[v] = distance(signature, &sample.signature);
        }
        scores.select_nth_unstable(2);
        let row = (*scores[..3].iter().min()?, i, scores[2]);
        if row.0 < winners[0].0 {
            winners[1] = winners[0];
            winners[0] = row;
        } else if row.0 < winners[1].0 {
            winners[1] = row;
        }
    }
    let (first, i, third) = winners[0];
    let sample = &BANK[i];
    // Low-chroma stone may have no hue histogram. Only accept a distinct
    // shape supported by three alignments and the same non-zero low chroma.
    let stone = sat >= 5 && sat <= 13 && (5..=13).contains(&sample.saturation)
        && sat.abs_diff(sample.saturation) <= 4 && first <= 360 && third <= 425
        && winners[1].0 - first >= 150 && (hue.iter().all(|v| *v == 0)
            || sample.hue.iter().all(|v| *v == 0));
    if first > 457
        || third > 530
        || winners[1].0 - first < 100
        || (!stone && hue_error(&hue, &sample.hue) > 128)
    {
        return None;
    }
    let key = u64::from_be_bytes(sample.key);
    if let Some(&(_, name)) = UNIQUE_TABLETS.iter().find(|&&(k, _)| k == key) {
        return (first <= 400 && third <= 470 && winners[1].0 - first >= 125
            && sat >= 14 && sat.abs_diff(sample.saturation) <= 22
            && hue_error(&hue, &sample.hue) <= 112).then_some(name);
    }
    TABLET_BASES
        .iter()
        .find(|&&(k, _)| k == key)
        .map(|&(_, n)| n)
}

#[test]
fn rolled_base_excludes_unrelated_quotes() {
    for &(_, name) in TABLET_BASES {
        assert!(rolled_base(name));
    }
    for &(key, n) in UNIQUE_TABLETS {
        assert!(unique_tablet(n) && !rolled_base(n));
        assert_eq!(BANK.iter().filter(|r| r.key == key.to_be_bytes()).count(), 1);
        assert_eq!(crate::unique_reference::category(n), Some("UniqueTablets"));
    }
    assert!(!unique_tablet("Irradiated Tablet"));
    assert!(!rolled_base("Tablet"));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_art_and_unlisted_entries_can_block_but_never_supply_an_item() {
        let mut blocked = 0;
        for s in BANK.iter().filter(|a| a.role == VETO) {
            let candidate = choose(&[s.signature; 3], s.saturation, s.hue, None, &mut false);
            assert!(candidate.is_none());
            blocked += 1;
        }
        assert!(blocked > 400);
    }
    #[test]
    fn shape_alone_cannot_confirm_recoloured_variants() {
        let mut count = 0;
        for s in BANK.iter().filter(|a| a.role == COLOUR) {
            assert!(choose(&[s.signature; 3], 0, [0; 24], None, &mut false).is_none());
            count += 1;
        }
        assert!(count > 150);
    }
    #[test]
    fn no_guess_when_empty_even_if_the_layout_supplies_a_popular_currency() {
        let s = Shot {
            width: 175,
            height: 96,
            origin: (0, 0),
            bgra: vec![0; 175 * 96 * 4],
        };
        let name = "Exalted Orb".to_owned();
        let tab = crate::stash::Stash {
            tab: "Orbs".into(),
            names: vec![name.clone()],
            cells: vec![crate::ritual_model::Cell {
                rect: Rect {
                    x: 75,
                    y: 8,
                    w: 70,
                    h: 70,
                },
                name: Some(name),
                confidence: 1.,
            }],
            counts: vec![Some(8)],
        };
        let out = confirm(&s, tab);
        assert!(out.names.is_empty());
        assert_eq!(out.cells[0].name, None);
        assert_eq!(out.counts[0], Some(8));
        let (rows, missing) = crate::counts::rows(&out);
        assert!(rows.is_empty());
        assert_eq!(missing.len(), 1);
        assert!(missing[0].contains("8 units excluded"));
    }
    #[test]
    fn family_needs_separate_roman_numeral_evidence() {
        let r = Rect {
            x: 11,
            y: 6,
            w: 70,
            h: 70,
        };
        let mut s = Shot {
            width: 97,
            height: 90,
            origin: (0, 0),
            bgra: vec![20; 97 * 90 * 4],
        };
        for (x, tier) in [(59, None), (53, Some(1)), (47, Some(2))] {
            for y in 49..61 {
                for k in x..x + 3 {
                    let i = 4 * ((y + r.y) * 97 + k + r.x) as usize;
                    s.bgra[i..i + 3].fill(240);
                }
            }
            assert_eq!(badge(&s, r), tier);
        }
    }
}
