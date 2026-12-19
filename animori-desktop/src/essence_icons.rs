//! A single Essence silhouette represents many different items. Use the
//! outline only to select a tier, then require a distinct colour match.
//! No reference came from a player's screenshot. Rows are indexed by
//! the same catalogue order as stack-detail.bin.
use super::*;

struct Ref {
    index: usize,
    family: u8,
    contrast: [f64; 18],
}
static ESSENCES: LazyLock<Vec<Ref>> = LazyLock::new(|| {
    const DATA: &[u8; 82 * 39] = include_bytes!("essence-colour.bin");
    DATA.chunks_exact(39)
        .map(|a| Ref {
            index: u16::from_le_bytes([a[0], a[1]]) as usize,
            family: a[2],
            contrast: std::array::from_fn(|i| {
                i16::from_le_bytes([a[3 + i * 2], a[4 + i * 2]]) as f64 / 64.
            }),
        })
        .collect()
});
static FAMILY: LazyLock<[u8; 905]> = LazyLock::new(|| {
    let mut f = [0; 905];
    for a in ESSENCES.iter() {
        f[a.index] = a.family
    }
    f
});

pub(super) fn family(i: usize) -> u8 {
    FAMILY[i]
}

// Screen brightness differs from the catalogue. Signed channel
// differences retain colour and suppress a common lighting offset.
fn signature(s: &Shot, r: Rect) -> Option<[f64; 18]> {
    let mut channels = [[0u32; 511]; 3];
    let mut sums = [0i32; 3];
    let mut n = 0;
    for y in 0..r.h {
        for x in 0..r.w {
            if 100 * x <= 4 * r.w
                || 100 * x >= 93 * r.w
                || 100 * y <= 4 * r.h
                || 100 * y >= 94 * r.h
                || (100 * x <= 40 * r.w && 100 * y <= 36 * r.h)
            {
                continue;
            }
            let [b, g, a] = pixel(s, r.x + x, r.y + y).map(i32::from);
            if a.max(b).max(g) < 100 {
                continue;
            }
            for (j, v) in [a - g, g - b, b - a].into_iter().enumerate() {
                channels[j][(v + 255) as usize] += 1;
                sums[j] += v;
            }
            n += 1;
        }
    }
    if n < 36 {
        return None;
    }
    let mut out = [0.; 18];
    for j in 0..3 {
        out[j] = sums[j] as f64 / n as f64;
        let mut count = 0;
        let mut p = 0;
        for (i, k) in channels[j].iter().enumerate() {
            count += k;
            while p < 5 && count * 10 > (2 * p + 1) as u32 * (n - 1) {
                out[3 + 3 * p + j] = i as f64 - 255.;
                p += 1;
            }
        }
    }
    Some(out)
}

pub(super) fn resolve(
    s: &Shot,
    r: Rect,
    family: u8,
    fit: &[[u32; 3]; 905],
    sat: u8,
    hues: &Hue,
) -> Option<&'static Sample> {
    if !(1..=4).contains(&family) || sat < 5 {
        return None;
    }
    let sig = signature(s, r)?;
    let mut best = [(f64::INFINITY, 0, 0); 2];
    for a in ESSENCES.iter().filter(|a| a.family == family) {
        let sample = &BANK[a.index];
        let delta = hue_error(hues, &sample.hue);
        let mut cost = delta as f64 / 24. + f64::from(sat.abs_diff(sample.saturation)) / 5.;
        for (j, (&x, y)) in sig.iter().zip(a.contrast).enumerate() {
            cost += (x - y).abs() * (0.35 / 18. + if j < 3 { 0.65 / 3. } else { 0. });
        }
        let hit = (cost, a.index, delta);
        if cost < best[0].0 {
            best[1] = best[0];
            best[0] = hit
        } else if cost < best[1].0 {
            best[1] = hit
        }
    }
    let (cost, i, delta) = best[0];
    let candidate = &BANK[i];
    if cost > 22.
        || best[1].0 - cost < 4.5
        || delta > 155
        || sat.abs_diff(candidate.saturation) > 24
        || fit[i][0] > 376
        || fit[i][2] > 500
        || candidate.role != COLOUR
        || unreliable_channels(candidate, hues, sat)
    {
        return None;
    }
    // Different tiers and other object classes compete on their actual
    // graphic. A colour match cannot override a competing shape.
    if fit
        .iter()
        .enumerate()
        .any(|(j, f)| self::family(j) != family && f[0] < fit[i][0] + 78)
    {
        return None;
    }
    Some(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_palette_has_one_distinct_catalogue_entry() {
        let mut counts = [0; 6];
        let mut seen = std::collections::HashSet::new();
        for a in ESSENCES.iter() {
            assert!(seen.insert(a.index));
            assert_eq!(BANK[a.index].role, COLOUR);
            assert_eq!(family(a.index), a.family);
            counts[a.family as usize] += 1;
        }
        assert_eq!(counts, [0, 19, 19, 19, 19, 6]);
    }

    #[test]
    fn dim_silhouettes_and_gray_samples_do_not_confirm_a_palette() {
        let r = Rect {
            x: 0,
            y: 0,
            w: 64,
            h: 64,
        };
        let mut shot = Shot {
            width: 64,
            height: 64,
            bgra: vec![64; 64 * 64 * 4],
            origin: (0, 0),
        };
        assert_eq!(signature(&shot, r), None);
        assert_eq!(identify(&shot, r), None);
        shot.bgra.fill(172);
        assert_eq!(signature(&shot, r), Some([0.; 18]));
        for i in 1..=4 {
            assert!(resolve(&shot, r, i, &[[0; 3]; 905], 0, &[0; 24]).is_none());
        }
    }
}
