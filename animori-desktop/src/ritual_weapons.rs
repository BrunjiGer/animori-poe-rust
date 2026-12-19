//! Evidence for tall rewards that failed the normal full-rectangle pass.
//! No new art. Use the same index and the same veto-only competitors as
//! other rewards, including those whose catalogue keys collide.
use super::{Brackets, Rect, Shot, fingerprint, shapes};

pub(super) fn narrow(name: &str) -> bool {
    matches!(
        name,
        "The Sentry"
            | "Collapsing Horizon"
            | "Ako's Answer"
            | "Pillar of the Caged God"
            | "Duality"
            | "Matsya"
            | "Nazir's Judgement"
            | "The Blood Thorn"
    )
}

// The same asset is used by several bases in the current catalogue.
// The name is useful, but it cannot authorize a specific quote or a drop.
fn variant(name: &str) -> bool {
    narrow(name) && !matches!(name, "Collapsing Horizon" | "Ako's Answer")
}

fn full_width(w: usize, h: usize, name: &str) -> bool {
    match (w, h) {
        (1, 4) => matches!(
            name,
            "Dusk Vigil"
                | "The Whispering Ice"
                | "The Raven's Flock"
                | "The Searing Touch"
                | "The Unborn Lich"
                | "Sire of Shards"
                | "Screamcatcher"
                | "The Watcher in the Dark"
                | "Atziri's Rule"
                | "The Burden of Shadows"
                | "Taryn's Shiver"
                | "Earthbound"
                | "Ervig's Cane"
        ),
        (2, 3) => matches!(name, "Greentusk" | "Benevolence" | "Bluetongue" | "Redbeak"),
        (2, 4) => matches!(
            name,
            "Oro's Sacrifice"
                | "Shiversting"
                | "Agnar"
                | "Sable Edge"
                | "Makoto"
                | "Hiltless"
                | "Edge of Confluence"
        ),
        _ => false,
    }
}

// Opposite colour shortswords can have a similar silhouette. Colour may
// veto a shape, never elect an identity on its own.
pub(super) fn colour(s: &Shot, r: Rect, name: &str) -> bool {
    if !matches!(name, "Redbeak" | "Bluetongue" | "Greentusk") {
        return true;
    }
    let mut votes = [0usize; 3];
    for y in (r.y + r.h / 9..r.y + r.h * 8 / 9).step_by(2) {
        for x in (r.x + r.w / 10..r.x + r.w * 9 / 10).step_by(2) {
            let [b, g, r] = crate::counts::pixel(s, x, y).map(i32::from);
            if r.max(g) < 32 {
                continue;
            }
            votes[0] += usize::from(r > g + 13 && r > b + 12);
            votes[1] += usize::from(g > r + 12 && b > g + 5);
            votes[2] += usize::from(g > r + 9 && g > b + 6);
        }
    }
    let i = match name {
        "Redbeak" => 0,
        "Bluetongue" => 1,
        _ => 2,
    };
    votes[i] >= 8 && 2 * votes[i] > votes.iter().sum()
}

fn centred(s: &Shot, r: Rect) -> bool {
    // Quarterstaff sprites are one cell wide in a TWO-cell footprint.
    // Never classify the middle of two independent weapons as one staff.
    // Use both ends of the shaft and reject painted lateral strips.
    let mut bands = [0usize; 4];
    let mut outside = 0usize;
    for y in (r.h / 14..r.h * 13 / 14).step_by(2) {
        for x in (r.w / 14..r.w * 13 / 14).step_by(2) {
            let [_, g, red] = crate::counts::pixel(s, r.x + x, r.y + y);
            if g.max(red) < 40 {
                continue;
            }
            if x * 4 >= r.w && x * 4 < 3 * r.w {
                bands[(4 * y / r.h) as usize] += 1;
            } else if x * 5 < r.w || x * 5 > 4 * r.w {
                outside += 1;
            }
        }
    }
    bands.iter().all(|v| *v >= 2) && outside * 5 < bands.iter().sum()
}

// Full-height, 384-bit luminance projections of public
// UniqueWeapons catalogue art, centred at native aspect ratio on its game
// footprint. No sprite, player data, market value or board position.
// The generic index uses 16x16 RGB. Here the long axis needs more samples,
// especially on dark blue unavailable rewards. Elysium, Trephina and
// Splinterheart participate as competitors only.
#[rustfmt::skip]
const OUTLINES: &[(&str,usize,usize,[u64;6])] = &[
    ("Makoto",2,4,[0x14f95482c563d82e,0xc159482e81f49b1,0xb86e011fc244306,0xf2acf95e654da8d3,0x3bfb939f2636c57a,0x11a90f835bc7378b]),
    ("Sable Edge",2,4,[0x19655d22c9aace24,0xad14d4afe75c7d71,0xcb6ae205df256a01,0xf883616563df6cb2,0x697e191bae3e31fe,0x1fe90da7588710db]),
    ("The Watcher in the Dark",1,4,[0x8918fb9f0725960c,0xe575c49088550ff7,0xda6f92d24a72256,0x72bcf3551dd22c95,0x7b6d418f17e6782a,0x35a8ab02b3a7f08d]),
    ("Hiltless",2,4,[0x11014d833946a42c,0xd855490e1577df1,0x496ff2171ea46333,0x7221a25e496b2cb2,0x734c88983e26617b,0x37ab2f075a073689]),
    ("Edge of Confluence",2,4,[0x1012f88bb568dc48,0x2515fe40699f57f7,0x4ae6c83ea426a346,0xf2203c5d1de5ac93,0x23a545933696ebe2,0x11d8a782b8f7b389]),
    ("Agnar",2,4,[0x11236d1fa7eaeca4,0x51dd691ee5e7dd4,0x492b727bb7a4e151,0x70a9a55d416b2cba,0xfb4c0853be1e207a,0x76ae8f24b09f7659]),
    ("Ako's Answer",2,4,[0xfc59bbafa320ffe2,0x859fc49f6a1cef71,0xb96aa365dd7b78e6,0xf95e965019529c7a,0x71fbdbf30cf07afc,0x196abe6eb0b7f9fa]),
    ("Atziri's Rule",1,4,[0x1e549f23724a3e56,0xd7197c45aa51d739,0x81c2b7c1c1b10eb7,0xda327f94197fcaec,0x69cb9b3ec5516efd,0x9bf9263f10665972]),
    ("Benevolence",2,3,[0xa013ae832ce2566f,0x3177ce134b8d09c8,0x70e7fb7da0032b3c,0xc234607db7e1fd45,0x81baf5911d7b9ed7,0x14de7a527e8181e5]),
    ("Bluetongue",2,3,[0x18cd5f0785a78ae4,0x51fde9ae8467d56,0x592e7271bfa46954,0x33ada55d415b2c3b,0x7b6d9ad92eb5117a,0x73ab8f67d49f7699]),
    ("Collapsing Horizon",2,4,[0x37db1e8fcb295843,0xe7e8337a33cbb92,0x910d80a879a09995,0x2b783b611965896b,0x47b1940180610845,0x8870f56ac3f36694]),
    ("Duality",2,4,[0x3fdb1aab420b5c43,0x8edc932fa33cab53,0x9b2fb1a2fff49d94,0x23dd3b613944996f,0x1f994091061da65,0x8872f67ac7b3e705]),
    ("Dusk Vigil",1,4,[0x1c75a5af5b2e3730,0xa526dc5f0a7eef18,0x1c29540f9b90ab6,0xfa36ff5419e984cc,0xf1fa99710711f679,0x5ef88877708678f6]),
    ("Earthbound",1,4,[0x60994a82a720484a,0x9cd793cbe15d4d31,0x8b28e329d8e49360,0x72d6be5c654c0832,0x29f9d29b26f70af2,0x792f6ffb863693]),
    ("Elysium",2,3,[0x9c189f9c87edde65,0x2655fe01eb1d7b37,0xd9efca0974e5a3c6,0xba7093450dce0c37,0x7bed12eb26fad33e,0x99389e82f6825389]),
    ("Ervig's Cane",1,4,[0x61d4da61a0837d6,0xd57efd3e9a99d7ea,0xc940b5c18dbb2ea4,0x5b961a17317a00fc,0xf91ada4b48404a59,0x9ea93637d0af4e37]),
    ("Greentusk",2,3,[0x1d435d37c1a2c8aa,0x2d15fe8beede7db5,0x892a625d9d31e242,0x7a88b35d69dfa852,0x6b6d029bb6bea57e,0x3be91d27f497b689]),
    ("Matsya",2,4,[0x1fc99eaf02233cd6,0x2edf97cee97deb1d,0x9927b3787df01f06,0x82ba7b4421cd0d69,0x71ef99732663f6fd,0x9adbb64677b33885]),
    ("Nazir's Judgement",2,4,[0xa20f752801c85ce3,0xde6f5b2ab2c186e2,0xeb9c071b58a12486,0x38f147d4754953cb,0x130c9aec68db2814,0xde5c1539f09acb5e]),
    ("Oro's Sacrifice",2,4,[0xdc406f1325efcae0,0x50dbcb06c5679d6,0x490ff25bbea46b10,0x7abda15f095f2cb2,0xeb6c0ad92ede217a,0x6bab8d25b49f3659]),
    ("Pillar of the Caged God",2,4,[0x3efb0ea283225c63,0x8edc9366af7c2b73,0x8b2f9440ffe09991,0x279e3b653b4d892d,0xc7919809402342c5,0x8a32ff2ac3a3ef9c]),
    ("Redbeak",2,3,[0x18405f07a5e3c224,0x515d492ec4779d5,0x4b2af233bfa46357,0x73a9a15d414b2cb3,0xfb6c1a9b2e17217a,0x7fab0f27d19f26d9]),
    ("Screamcatcher",1,4,[0x4755e5e85e58306a,0xf76969e63aeb96f8,0x9a0a8780e9b386a3,0x36f5b8531a384df,0x7352fb1fe982e6c9,0x1fb9b53d93a44de3]),
    ("Shiversting",2,4,[0x18844f07a5ebeee0,0x440ddc9868447d57,0x4923727bb7a06151,0x33a7a14cc1db2cba,0xeb4c0a5bbacd2372,0x4aab8f2494df2e59]),
    ("Sire of Shards",1,4,[0x1654a6232a4ebfef,0xc520f55622e58739,0xa1c8d7c161e30e84,0xbab2e93009178cc8,0xf1fbb93bcf67567d,0x56f9366750ce08f6]),
    ("Splinterheart",2,4,[0xebca32051407aa74,0x76b3969d8cd1c8d9,0x7fab65482ae00497,0x6a28ba3f0988a44d,0xd3cbb1ae22a14f12,0xd398c841568af125]),
    ("Taryn's Shiver",1,4,[0x1e59068306613e6c,0x8f6fdef6eb7fcf30,0xc6e0f150f9b02f56,0x629eb755794f9c2d,0xd14af89924430e38,0x1eba2a7336b718c7]),
    ("The Blood Thorn",2,4,[0x51389b0f030b7c13,0x96ce1837aa5cab28,0xdb5ea7c324f196a6,0xea565fd0294dd94a,0xa3fb9b7680f2fafd,0x9971269af6b3d9e0]),
    ("The Burden of Shadows",1,4,[0x1614a166029c17e1,0xb528611e1b5beffa,0xdc0bb5813f53dca0,0xab855db7898394cc,0x61dabb9bd982f6dc,0x56a96426d4cfc9e1]),
    ("The Raven's Flock",1,4,[0xf5c948740c43ee0,0xd79dd49ec87dcfd3,0x980a14171300ec7,0x72b3fb551dd784cc,0xe34bdb9e07607e78,0x17c8a46770ac64b6]),
    ("The Searing Touch",1,4,[0x4c4862170fc622e5,0x258cfe9068534d5c,0x2961f100bba10b50,0xb28fb95781cb2c9c,0xf34b5b9b2f032638,0x57fbaa6470de64bb]),
    ("The Sentry",2,4,[0x7afb9a2b42035c43,0x8edcb36fa73cab13,0x932fb4487bf19d80,0xa65d3b6538451939,0x1f39d29c0615645,0x8830f76ee3a2ec04]),
    ("The Unborn Lich",1,4,[0x18d86f2712a93dea,0x97d5de52ebc5cb72,0x89c9f1539ce348f6,0xb332a2592976998e,0x615adbfb00eed6f1,0xbe5b1e0580853d17]),
    ("The Whispering Ice",1,4,[0x149a9fae93467f30,0x993ce155077ea9d2,0x931cd74279b93090,0x22b63771134e0d2b,0xef29dcbbc411267d,0x4e91bd67d2267e92]),
    ("Trephina",2,4,[0x1c14f7a2724b77a9,0xddb071784a6df6d8,0x8928e1d0c9930ab4,0x622038f53a4f0ec4,0xe9cbfbb38055e6f9,0x6b372033158f5c73]),
];
fn outline(s: &Shot, r: Rect) -> Option<[u64; 6]> {
    let mut v = Vec::with_capacity(720);
    for y in 1..39 {
        for x in 1..19 {
            if (y < 5 && (x < 5 || x >= 15)) || (y >= 35 && (x > 6 || y >= 38)) {
                continue;
            }
            v.push(shapes::sample(s, r, x, y, 20, 40, false));
        }
    }
    shapes::signs(&v)
}

fn outline_vote(s: &Shot, area: Rect, w: usize, h: usize) -> Option<(u32, &'static str)> {
    let step = (area.h / 100).clamp(1, 2);
    let mut best = 385;
    let mut support = 0;
    let mut chosen = None;
    // At small UI scales even a one-pixel vertical shift can hide a hilt.
    for (dx, dy) in [
        (-step, 0),
        (0, 0),
        (step, 0),
        (0, -1),
        (0, 1),
        (-step, -1),
        (-step, 1),
        (step, -1),
        (step, 1),
    ] {
        let r = Rect {
            x: area.x + dx,
            y: area.y + dy,
            ..area
        };
        if r.x < 0 || r.x + r.w > s.width as i32 || r.y < 0 || r.y + r.h > s.height as i32 {
            continue;
        }
        let Some(bits) = outline(s, r) else { continue };
        let (mut first, mut next, mut winner) = (385, 385, "");
        for &(name, width, height, reference) in OUTLINES {
            if (w, h) != (width, height) {
                continue;
            }
            let cost = reference
                .into_iter()
                .zip(bits)
                .map(|(a, b)| (a ^ b).count_ones())
                .sum::<u32>();
            if cost < first {
                next = first;
                first = cost;
                winner = name;
            } else if cost < next {
                next = cost;
            }
        }
        if first > 96 || next - first < 16 {
            continue;
        }
        if chosen.is_some_and(|v| v != winner) {
            return None;
        }
        chosen = Some(winner);
        support += 1;
        if next - first >= 22 {
            best = best.min(first);
        }
    }
    let name = chosen?;
    (support >= 2 && best <= 72 && colour(s, area, name)).then_some((best * 4 / 3, name))
}

pub(super) fn corroborates_sword(s: &Shot, r: Rect, w: usize, h: usize, name: &str) -> bool {
    if !matches!(name, "Shiversting" | "Agnar" | "Redbeak" | "Bluetongue") {
        return true;
    }
    // Similar swords can produce the same diagonal even when two
    // adjacent items are combined. Require the hilt as well.
    outline_vote(s, r, w, h).is_some_and(|(_, n)| n == name)
}

fn vote(s: &Shot, area: Rect, w: usize, h: usize, inner: bool) -> Option<(u32, &'static str)> {
    let sw = if inner { (area.h + 2) / 4 } else { area.w };
    let left = area.x + (area.w - sw) / 2;
    let index = include_bytes!("review-index.bin");
    let mut result = None;
    let mut best = 513;
    let mut support = 0;
    // Small seam errors grow towards the right of a wide board. Require
    // consistent support at more than one distinct alignment.
    let delta = (area.h / 80).clamp(1, 3);
    for dx in -delta..=delta {
        for dy in -1..=1 {
            let r = Rect {
                x: left + dx,
                y: area.y + dy,
                w: sw,
                ..area
            };
            if r.x < 0 || r.y < 0 || r.x + r.w > s.width as i32 || r.y + r.h > s.height as i32 {
                continue;
            }
            let fp = fingerprint(s, r);
            let (mut a, mut b, mut key) = (513, 513, [0; 8]);
            for row in index.chunks_exact(74) {
                if row[0] as usize != w || row[1] as usize != h {
                    continue;
                }
                let score = row[10..]
                    .chunks_exact(8)
                    .zip(fp)
                    .map(|(f, g)| (u64::from_le_bytes(f.try_into().unwrap()) ^ g).count_ones())
                    .sum::<u32>();
                if score < a {
                    b = a;
                    a = score;
                    key.copy_from_slice(&row[2..10]);
                } else if score < b {
                    b = score;
                }
            }
            if a > 151 || b - a < 30 {
                continue;
            }
            let name = animori_market::exact_reward_key(key)?;
            if !(if inner {
                narrow(name)
            } else {
                full_width(w, h, name)
            }) || result.is_some_and(|n| n != name)
            {
                return None;
            }
            result = Some(name);
            support += 1;
            best = best.min(a);
        }
    }
    let name = result?;
    (support >= 2 && best <= 130 && colour(s, area, name)).then_some((best, name))
}

pub(super) enum Identity {
    Exact(&'static str),
    Family(&'static str),
    ShapeOnly,
}

pub(super) fn recover(
    s: &Shot,
    used: &[bool; 120],
    marks: &[Brackets; 120],
    rect: impl Fn(usize, usize, usize, usize) -> Rect,
) -> Vec<(u32, usize, usize, usize, usize, Identity)> {
    let mut hits = vec![];
    let mut overlaps = [0; 120];
    for i in 0..120 {
        if used[i] {
            continue;
        }
        let (x, y) = (i % 12, i / 12);
        for (w, h) in [(2, 4), (1, 4), (2, 3)] {
            if x + w > 12 || y + h > 10 {
                continue;
            }
            let last = i + 12 * (h - 1) + w - 1;
            if (y..y + h).any(|r| {
                (x..x + w).any(|c| {
                    let k = r * 12 + c;
                    used[k] || (k != i && marks[k].start) || (k != last && marks[k].end)
                })
            }) {
                continue;
            }
            let area = rect(x, y, w, h);
            let thin = w == 2 && h == 4 && centred(s, area);
            let witnessed = marks[i].start || marks[last].end;
            let silhouette = outline_vote(s, area, w, h);
            let original = if thin || witnessed {
                vote(s, area, w, h, thin)
            } else {
                None
            };
            let resolved = match (original, silhouette) {
                // Two veto-only catalogue keys have the identical blade.
                // Retain one footprint, but no name, price or journal entry.
                (None, Some((cost, "Elysium"))) if cost <= 75 && w == 2 && h == 3 => {
                    Some((cost, None))
                }
                (Some((_, a)), Some((_, b))) if a != b => None,
                (Some((_, a)), None)
                    if matches!(a, "Agnar" | "Shiversting" | "Redbeak" | "Bluetongue") =>
                {
                    None
                }
                (Some((cost, n)), _) => Some((cost, Some(n))),
                (None, Some((cost, n)))
                    if ((thin && narrow(n)) || (full_width(w, h, n) && !thin))
                        && (witnessed || cost <= 75 || (thin && variant(n))) =>
                {
                    Some((cost, Some(n)))
                }
                _ => None,
            };
            if let Some((cost, name)) = resolved {
                hits.push((
                    cost,
                    x,
                    y,
                    w,
                    h,
                    match name {
                        None => Identity::ShapeOnly,
                        Some(n) if variant(n) || shapes::family(n).is_some() => Identity::Family(n),
                        Some(n) => Identity::Exact(n),
                    },
                ));
                for r in y..y + h {
                    for c in x..x + w {
                        overlaps[r * 12 + c] += 1;
                    }
                }
            }
        }
    }
    // When two possible footprints compete, retain neither. No splitting
    // of a confirmed neighbour and no greedy guess by position.
    hits.retain(|&(_, x, y, w, h, _)| {
        (y..y + h).all(|r| (x..x + w).all(|c| overlaps[12 * r + c] == 1))
    });
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogue_is_distinct_and_every_quote_name_is_indexed() {
        let mut names = std::collections::HashSet::new();
        for &(name, w, h, bits) in OUTLINES {
            assert!(names.insert(name));
            assert!(bits.iter().any(|&v| v != 0));
            if name == "Elysium" {
                continue;
            }
            let has = include_bytes!("review-index.bin")
                .chunks_exact(74)
                .any(|row| {
                    row[0] as usize == w
                        && row[1] as usize == h
                        && animori_market::exact_reward_key(row[2..10].try_into().unwrap())
                            == Some(name)
                });
            assert!(has, "{name}");
        }
    }
    #[test]
    fn no_item_on_uniform_ground() {
        let s = Shot {
            width: 120,
            height: 240,
            origin: (0, 0),
            bgra: [48, 8, 8, 255].repeat(120 * 240),
        };
        let r = Rect {
            x: 0,
            y: 0,
            w: 120,
            h: 240,
        };
        assert!(outline_vote(&s, r, 2, 4).is_none());
        assert!(
            recover(
                &s,
                &[false; 120],
                &[Brackets::default(); 120],
                |_, _, _, _| r
            )
            .is_empty()
        );
    }
    #[test]
    fn same_art_is_not_proof_of_a_specific_tier() {
        for n in [
            "The Sentry",
            "The Blood Thorn",
            "Pillar of the Caged God",
            "Duality",
            "Matsya",
            "Nazir's Judgement",
        ] {
            assert!(variant(n));
        }
        assert!(!variant("Collapsing Horizon"));
        assert!(!variant("Ako's Answer"));
        assert!(!full_width(2, 3, "Elysium"));
        assert!(!full_width(2, 4, "Headhunter"));
        assert!(full_width(2, 4, "Sable Edge"));
        assert!(full_width(1, 4, "Sire of Shards"));
        assert!(full_width(1, 4, "The Burden of Shadows"));
        assert!(full_width(2, 3, "Greentusk"));
    }
    #[test]
    fn shape_size_is_not_interchangeable() {
        assert!(full_width(1, 4, "Dusk Vigil"));
        assert!(!full_width(2, 4, "Dusk Vigil"));
        assert!(full_width(2, 3, "Bluetongue"));
        assert!(!full_width(2, 4, "Bluetongue"));
        assert!(full_width(2, 4, "Shiversting"));
        assert!(!full_width(2, 3, "Shiversting"));
    }
}
