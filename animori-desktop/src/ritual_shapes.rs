//! Local review recognition of partly hidden art. Only compact sign statistics
//! from the catalogue are stored. These matches never authorize a price.
use super::{Rect, Shot, candidate};

/// A two-cell footprint does not imply two cells of painted pixels. The three
/// Gothic Quarterstaff tiers share a centred 108 by 420 sprite. Only inspect
/// the inner silhouette after verifying the entire contiguous footprint.
pub(super) fn staff(s: &Shot, r: Rect) -> Option<(u32, &'static str)> {
    let w = (r.h * 108 + 210) / 420;
    if w < 26 || w >= r.w || (r.w * 2 - r.h).abs() > 4 {
        return None;
    }
    let inner = Rect {
        x: r.x + (r.w - w) / 2,
        w,
        ..r
    };
    let (score, name) = candidate(s, inner, 2, 4)?;
    (score <= 128 && name == "The Sentry").then_some((score, name))
}

pub(super) fn family(name: &'static str) -> Option<&'static str> {
    match name {
        "The Sentry" => Some(name),
        "Guiding Palm of the Eye" | "Guiding Palm of the Heart" | "Guiding Palm of the Mind" => {
            Some("Guiding Palm")
        }
        _ => None,
    }
}

// A darkened reward can lose nearly all of its colour. Use comparisons of
// local brightness instead. Flat or very low contrast patches supply no vote.
pub(super) fn signs<const WORDS: usize>(v: &[i32]) -> Option<[u64; WORDS]> {
    if v.iter().max()? - v.iter().min()? < 36_000 {
        return None;
    }
    let mut state = 0x03db4289u32;
    let mut result = [0u64; WORDS];
    for word in &mut result {
        for bit in 0..64 {
            let mut sum = 0;
            for i in 0..16 {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                let value = v[(state >> 12) as usize % v.len()];
                sum += if i % 2 == 0 { value } else { -value };
            }
            if sum > 0 {
                *word |= 1 << bit;
            }
        }
    }
    Some(result)
}

fn distance<const N: usize>(a: [u64; N], b: [u64; N]) -> u32 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| (x ^ y).count_ones())
        .sum()
}

fn valid(s: &Shot, r: Rect) -> bool {
    r.x >= 0
        && r.y >= 0
        && r.w >= 38
        && r.h >= 38
        && r.x.checked_add(r.w).is_some_and(|v| v <= s.width as i32)
        && r.y.checked_add(r.h).is_some_and(|v| v <= s.height as i32)
}

pub(super) fn sample(s: &Shot, r: Rect, x: i32, y: i32, w: i32, h: i32, rgb: bool) -> i32 {
    let mut total = 0;
    for j in [1, 3, 5] {
        let py = r.y + (y * 6 + j) * r.h / (6 * h);
        for i in [1, 3, 5] {
            let px = r.x + (x * 6 + i) * r.w / (6 * w);
            let index = (py as usize * s.width as usize + px as usize) * 4;
            let c = &s.bgra[index..index + 3];
            let (b, g, r) = (c[0] as i32, c[1] as i32, c[2] as i32);
            total += if rgb {
                299 * r + 587 * g + 114 * b
            } else {
                500 * (r + g)
            };
        }
    }
    total / 9
}

// One consensus for all five VoodooOmens3 designs. Neither their hue nor a
// price may be inferred when the badge and stack text obscure the details.
const OMEN: [u64; 4] = [
    0xa7f40f52a1f944f1,
    0x378fa507b4683cb1,
    0xec3fe05123426ef2,
    0xd9d5be258e3cad58,
];
pub(super) fn omen(s: &Shot, r: Rect) -> Option<u32> {
    if !valid(s, r) || r.w.abs_diff(r.h) > 2 {
        return None;
    }
    let mut best = 257;
    let mut voters = 0;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let area = Rect {
                x: r.x + dx,
                y: r.y + dy,
                ..r
            };
            if !valid(s, area) {
                continue;
            }
            let mut v = Vec::with_capacity(98);
            for y in 2..14 {
                for x in 2..18 {
                    if (x < 6 && y < 6)
                        || (x >= 13 && y < 7)
                        || (y >= 9 && (5..=13).contains(&x))
                        || (x >= 12 && y >= 12)
                    {
                        continue;
                    }
                    v.push(sample(s, area, x, y, 20, 20, false));
                }
            }
            if let Some(sig) = signs(&v) {
                let d = distance(sig, OMEN);
                if d <= 42 {
                    voters += 1;
                    best = best.min(d);
                }
            }
        }
    }
    (voters >= 3 && best <= 35).then_some(best * 2)
}

// Eye, Heart and Mind have distinct light patterns in the palm. Only use
// this second vote after all three full silhouettes have won as a family.
// Keep the result descriptive until a tooltip has verified the variant.
const PALMS: [[u64; 8]; 3] = [
    [
        0xe1285413cddde0ea,
        0xb62a4f6fca817bf2,
        0x723dc0dfa537963,
        0xfef3f8f978beb9dc,
        0x398918ebc52dc13f,
        0x971b1c4ebd2228a8,
        0xa3b8da74e07b7ff5,
        0x2bc9e06688bb7508,
    ],
    [
        0xf1295532cd5dc0fa,
        0x362a8f6fc2017be3,
        0x123dc8cfa41e16b,
        0xfef3f8f969be19de,
        0x2da919f2d52d4035,
        0x97591c4fbd221e88,
        0xbbb99a74e07b7ff5,
        0x6fcd6162aabb7708,
    ],
    [
        0xe12d542ecd5de8fa,
        0xb62a096fc20173e6,
        0x7215c09fa5b716b,
        0xfee3f8f979fe99de,
        0x2fa9194fc529c13f,
        0x875b1c6fbd220980,
        0xb399da54e07b75f5,
        0x2bd9fba782bbe720,
    ],
];
fn choose(scores: [u32; 3]) -> Option<&'static str> {
    let mut ranks = [
        (scores[0], "Guiding Palm of the Eye"),
        (scores[1], "Guiding Palm of the Heart"),
        (scores[2], "Guiding Palm of the Mind"),
    ];
    ranks.sort_unstable();
    (ranks[0].0 <= 48 && ranks[1].0 - ranks[0].0 >= 18).then_some(ranks[0].1)
}
pub(super) fn palm(s: &Shot, r: Rect) -> Option<&'static str> {
    if !valid(s, r) || r.w < 54 || (3 * r.w - 2 * r.h).abs() > 5 {
        return None;
    }
    let mut scores = [513; 3];
    let step = ((r.w + 50) / 100).clamp(1, 3);
    for dy in -step..=step {
        for dx in -step..=step {
            let area = Rect {
                x: r.x + dx,
                y: r.y + dy,
                ..r
            };
            if !valid(s, area) {
                continue;
            }
            let mut v = Vec::with_capacity(228);
            for y in 17..29 {
                for x in 17..36 {
                    v.push(sample(s, area, x, y, 42, 63, true));
                }
            }
            if let Some(sig) = signs(&v) {
                for (i, pattern) in PALMS.iter().enumerate() {
                    scores[i] = scores[i].min(distance(sig, *pattern));
                }
            }
        }
    }
    choose(scores)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_art_never_becomes_a_quote_key() {
        assert_eq!(family("The Sentry"), Some("The Sentry"));
        assert_eq!(family("Guiding Palm of the Eye"), Some("Guiding Palm"));
        assert_eq!(family("Dusk Vigil"), None);
        assert_eq!(choose([67, 43, 72]), Some("Guiding Palm of the Heart"));
        assert_eq!(choose([27, 39, 78]), None);
        assert_eq!(choose([49, 77, 85]), None);
        assert_eq!(choose([39, 39, 74]), None);
    }
    #[test]
    fn dark_empty_or_clipped_rewards_have_no_identity() {
        let s = Shot {
            width: 140,
            height: 210,
            bgra: vec![45; 140 * 210 * 4],
            origin: (0, 0),
        };
        for x in [-1, 0, 1, 81] {
            let r = Rect {
                x,
                y: 0,
                w: 70,
                h: 70,
            };
            assert_eq!(omen(&s, r), None);
            assert_eq!(palm(&s, Rect { h: 105, ..r }), None);
            assert_eq!(staff(&s, Rect { h: 140, ..r }), None);
        }
    }
}
