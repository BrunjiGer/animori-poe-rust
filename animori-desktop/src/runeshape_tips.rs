//! Conservative, partial identification of rune effects. Only coarse counts
//! of chromatic/dark pixels in 6 x 6 regions. No screenshots or icons stored.
use super::*;
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Effect {
    Ward,
    Wisdom,
    Soul,
    Tempest,
    Tidal,
    Earth,
    Celestial,
    Toxic,
    Fire,
    Cold,
    Momentum,
    Protective,
    Bloodletting,
    Stone,
    Adaptive,
    Arcane,
    Electrocuting,
    Cyclonic,
    Vision,
    Rebirth,
    Prismatic,
    Volcanic,
    Moon,
    Opulent,
    Rage,
    Sky,
    Life,
    Bond,
    Death,
    Oath,
    Time,
    Power,
}
impl Effect {
    pub fn name(self) -> &'static str {
        match self {
            Self::Toxic => "Toxic",
            Self::Celestial => "Celestial",
            Self::Earth => "Earth",
            Self::Tidal => "Tidal",
            Self::Tempest => "Tempest",
            Self::Wisdom => "Wisdom",
            Self::Ward => "Ward",
            Self::Soul => "Soul",
            Self::Fire => "Fire",
            Self::Cold => "Cold",
            Self::Momentum => "Momentum",
            Self::Protective => "Protective",
            Self::Bloodletting => "Bloodletting",
            Self::Stone => "Stone",
            Self::Adaptive => "Adaptive",
            Self::Arcane => "Arcane",
            Self::Electrocuting => "Electrocuting",
            Self::Cyclonic => "Cyclonic",
            Self::Vision => "Vision",
            Self::Rebirth => "Rebirth",
            Self::Prismatic => "Prismatic",
            Self::Volcanic => "Volcanic",
            Self::Moon => "Moon",
            Self::Opulent => "Opulent",
            Self::Rage => "Rage",
            Self::Sky => "Sky",
            Self::Life => "Life",
            Self::Bond => "Bond",
            Self::Death => "Death",
            Self::Oath => "Oath",
            Self::Time => "Time",
            Self::Power => "Power",
        }
    }
    pub fn danger(self) -> &'static str {
        match self {
            Self::Toxic => "Poison + volatiles",
            Self::Celestial => "Death explosions",
            Self::Earth => "Earth spires",
            Self::Tidal => "Tidal waves",
            Self::Tempest => "Shock + chill",
            Self::Wisdom => "Monster XP",
            Self::Ward => "Ward boost",
            Self::Soul => "Union of souls",
            Self::Fire => "Extra fire",
            Self::Cold => "Extra cold",
            Self::Momentum => "Fast monsters",
            Self::Protective => "Proximity shields",
            Self::Bloodletting => "NO LIFE LEECH",
            Self::Stone => "Armour + prison",
            Self::Adaptive => "Elemental adaptation",
            Self::Arcane => "Stunning nova",
            Self::Electrocuting => "Electrocution",
            Self::Cyclonic => "Armour break",
            Self::Vision => "Curse reflect",
            Self::Rebirth => "May respawn",
            Self::Prismatic => "Ailments",
            Self::Volcanic => "Ignited ground",
            Self::Moon => "Moon beams",
            Self::Opulent => "Rarer monsters",
            Self::Rage => "Enrage",
            Self::Sky => "Tornadoes",
            Self::Life => "Shared life",
            Self::Bond => "Rare mods spread",
            Self::Death => "Stronger merges",
            Self::Oath => "More enemies",
            Self::Time => "Rarer respawns",
            Self::Power => "Boosts other mods",
        }
    }
    pub fn description(self) -> (&'static str, &'static str) {
        match self {
            Self::Toxic => ("Poison 35%, on-death volatiles", "70%"),
            Self::Celestial => ("Elemental explosions on death", "Same text"),
            Self::Earth => ("Earth spires", "Same text"),
            Self::Tidal => ("Summons tidal waves", "Same text"),
            Self::Tempest => (
                "All hits can shock/chill, raw 60% avoidance vs immunity in tooltip",
                "Immunity explicit",
            ),
            Self::Wisdom => ("More monster XP", "Higher XP, not currency"),
            Self::Ward => (
                "Ward and more damage while warded",
                "Stronger ward and damage",
            ),
            Self::Soul => ("Union of Souls", "Same text"),
            Self::Fire => ("Extra fire damage 10%", "20%"),
            Self::Cold => ("Extra cold damage 10%", "20%"),
            Self::Momentum => ("Movement +15%, slow resistance", "+30%, speed floor"),
            Self::Protective => ("Periodic proximity shields", "Same text"),
            Self::Bloodletting => (
                "No life or ES leech from foes. Corrupted Blood. Foes leech 190% physical attack damage",
                "Still no leech, foes leech 260%",
            ),
            Self::Stone => (
                "Armoured, prison, stun threshold +100%",
                "Threshold +200%, stronger armour",
            ),
            Self::Adaptive => (
                "30% less matching elemental damage per adaptation",
                "Adaptation, inspect stacks",
            ),
            Self::Arcane => ("ES 30% of life. Stunning nova when depleted", "ES 60%"),
            Self::Electrocuting => (
                "10% extra lightning, electrocution and shocked trails",
                "20%",
            ),
            Self::Cyclonic => ("Exposure, armour break and Wither on hit", "Same text"),
            Self::Vision => ("Curse reflection, 20% shock/chill reflection", "60%"),
            Self::Rebirth => ("Enemies may respawn", "Same text"),
            Self::Prismatic => (
                "All hits can inflict ailments, elemental resists +15%",
                "+30%, extra random element 20%",
            ),
            Self::Volcanic => ("Extra fire 15%, ignite trails", "30%"),
            Self::Moon => ("Moon beams", "Same text"),
            Self::Opulent => (
                "Higher monster rarity",
                "Separate Power flag, magnitude unspecified",
            ),
            Self::Rage => ("Periodic enrage", "Same text"),
            Self::Sky => ("Elemental tornadoes", "Same text"),
            Self::Life => (
                "Shared life, regeneration reduced 80%",
                "Reduction 60%, tougher monsters",
            ),
            Self::Bond => ("More rares and mods. Mod transfer and healing 25%", "50%"),
            Self::Death => ("Slain enemies can merge into stronger ones", "Same text"),
            Self::Oath => ("May spawn an ally summoner", "Same text"),
            Self::Time => ("Possible higher-rarity respawn", "Same text"),
            Self::Power => ("Empowers other runes", "No verified second multiplier"),
        }
    }
}
const SAMPLES: &[(Effect, u8, [u8; 36])] = &[
    (
        Effect::Ward,
        0,
        [
            1, 6, 19, 2, 1, 0, 5, 17, 33, 21, 17, 12, 24, 40, 26, 33, 31, 10, 13, 37, 24, 30, 8,
            34, 4, 32, 15, 29, 29, 13, 4, 18, 24, 37, 15, 3,
        ],
    ),
    (
        Effect::Wisdom,
        0,
        [
            0, 0, 0, 0, 0, 0, 1, 18, 11, 17, 18, 10, 18, 26, 17, 12, 21, 14, 14, 19, 14, 34, 27, 9,
            17, 19, 36, 28, 22, 9, 11, 30, 30, 18, 24, 2,
        ],
    ),
    (
        Effect::Bloodletting,
        0,
        [
            0, 0, 23, 46, 14, 0, 0, 8, 9, 21, 36, 0, 9, 56, 25, 28, 10, 0, 4, 33, 29, 39, 38, 3, 0,
            0, 21, 8, 1, 1, 0, 9, 39, 39, 10, 0,
        ],
    ),
    (
        Effect::Protective,
        0,
        [
            0, 5, 6, 2, 9, 0, 0, 41, 23, 25, 20, 13, 19, 19, 12, 17, 21, 19, 27, 20, 20, 22, 11, 0,
            6, 15, 25, 4, 10, 0, 0, 0, 17, 0, 23, 0,
        ],
    ),
    (
        Effect::Adaptive,
        0,
        [
            3, 14, 26, 28, 18, 1, 0, 7, 20, 15, 25, 15, 30, 0, 29, 41, 6, 33, 43, 29, 31, 52, 31,
            9, 18, 20, 0, 31, 0, 0, 17, 0, 0, 19, 0, 7,
        ],
    ),
    (
        Effect::Opulent,
        2,
        [
            0, 0, 0, 1, 2, 0, 0, 2, 6, 8, 17, 8, 17, 16, 25, 25, 21, 21, 11, 10, 9, 17, 17, 8, 16,
            21, 21, 19, 19, 7, 14, 12, 22, 22, 20, 18,
        ],
    ),
    (
        Effect::Fire,
        0,
        [
            4, 7, 3, 4, 18, 3, 3, 34, 37, 28, 33, 20, 4, 15, 47, 39, 6, 0, 36, 51, 15, 31, 42, 3,
            18, 17, 42, 1, 29, 4, 4, 8, 15, 30, 2, 0,
        ],
    ),
    (
        Effect::Adaptive,
        0,
        [
            0, 8, 17, 18, 10, 0, 0, 10, 15, 19, 18, 5, 18, 0, 25, 31, 8, 36, 37, 27, 20, 38, 24, 6,
            21, 14, 9, 32, 1, 0, 7, 3, 0, 16, 0, 4,
        ],
    ),
    (
        Effect::Opulent,
        2,
        [
            0, 0, 0, 1, 1, 0, 0, 0, 2, 9, 10, 5, 16, 12, 16, 17, 11, 14, 3, 2, 1, 9, 5, 7, 13, 17,
            13, 14, 16, 0, 3, 5, 8, 9, 4, 10,
        ],
    ),
    (
        Effect::Soul,
        1,
        [
            1, 17, 29, 36, 13, 0, 2, 41, 34, 17, 16, 10, 22, 48, 43, 28, 24, 24, 26, 29, 39, 28,
            15, 13, 5, 38, 41, 28, 59, 18, 4, 12, 22, 17, 6, 0,
        ],
    ),
    (
        Effect::Tempest,
        0,
        [
            0, 0, 15, 0, 2, 0, 0, 18, 41, 18, 45, 10, 0, 3, 34, 22, 0, 21, 0, 37, 32, 23, 20, 0, 0,
            1, 41, 23, 21, 0, 0, 32, 36, 0, 0, 0,
        ],
    ),
    (
        Effect::Tidal,
        0,
        [
            0, 7, 24, 0, 5, 0, 0, 42, 5, 22, 23, 13, 25, 24, 11, 22, 0, 26, 6, 18, 4, 28, 14, 5, 0,
            33, 39, 26, 12, 0, 0, 10, 0, 27, 0, 0,
        ],
    ),
    (
        Effect::Earth,
        0,
        [
            4, 8, 35, 0, 4, 0, 10, 20, 48, 0, 19, 16, 26, 33, 32, 16, 20, 28, 31, 19, 27, 14, 5,
            19, 14, 22, 26, 26, 27, 6, 0, 20, 26, 14, 13, 0,
        ],
    ),
    (
        Effect::Celestial,
        0,
        [
            0, 4, 31, 10, 0, 0, 30, 7, 32, 1, 14, 0, 19, 16, 35, 44, 2, 0, 0, 4, 49, 39, 15, 11, 0,
            22, 31, 2, 12, 30, 0, 0, 22, 22, 26, 0,
        ],
    ),
    (
        Effect::Toxic,
        0,
        [
            0, 2, 29, 0, 12, 2, 2, 24, 17, 52, 31, 0, 6, 43, 0, 31, 15, 0, 0, 0, 8, 50, 0, 0, 0,
            15, 40, 3, 18, 0, 0, 9, 28, 23, 14, 0,
        ],
    ),
    (
        Effect::Oath,
        1,
        [
            3, 19, 15, 21, 22, 3, 31, 16, 20, 24, 20, 36, 12, 19, 35, 45, 33, 16, 19, 21, 39, 43,
            25, 14, 33, 37, 11, 23, 27, 29, 8, 11, 30, 37, 12, 11,
        ],
    ),
    (
        Effect::Electrocuting,
        0,
        [
            0, 0, 22, 22, 22, 0, 8, 35, 13, 32, 22, 0, 0, 10, 22, 8, 32, 22, 20, 35, 20, 34, 32,
            15, 0, 30, 0, 22, 15, 0, 0, 14, 0, 22, 0, 0,
        ],
    ),
    (
        Effect::Rage,
        0,
        [
            0, 11, 0, 5, 2, 0, 12, 49, 15, 33, 15, 21, 6, 27, 7, 0, 4, 14, 0, 18, 22, 19, 33, 13,
            0, 18, 29, 28, 19, 1, 0, 17, 16, 13, 11, 0,
        ],
    ),
    (
        Effect::Volcanic,
        0,
        [
            0, 0, 40, 0, 0, 0, 0, 12, 33, 7, 4, 0, 0, 35, 4, 0, 20, 20, 15, 53, 48, 22, 35, 1, 8,
            43, 26, 32, 12, 0, 2, 0, 19, 37, 0, 0,
        ],
    ),
    (
        Effect::Arcane,
        0,
        [
            0, 0, 28, 11, 0, 0, 0, 8, 53, 21, 16, 6, 33, 0, 31, 39, 3, 17, 33, 14, 62, 34, 27, 2,
            10, 4, 29, 29, 41, 0, 0, 0, 22, 0, 23, 0,
        ],
    ),
    (
        Effect::Bond,
        1,
        [
            0, 14, 18, 9, 11, 1, 16, 14, 18, 12, 21, 0, 23, 26, 15, 20, 25, 11, 24, 30, 25, 15, 14,
            33, 20, 20, 24, 17, 5, 29, 0, 9, 32, 15, 26, 8,
        ],
    ),
    (
        Effect::Prismatic,
        0,
        [
            0, 0, 16, 9, 9, 0, 4, 20, 12, 13, 32, 5, 13, 22, 10, 38, 23, 0, 14, 1, 29, 1, 30, 0, 0,
            4, 23, 43, 40, 8, 0, 2, 10, 25, 16, 0,
        ],
    ),
    (
        Effect::Cyclonic,
        0,
        [
            1, 15, 35, 35, 5, 0, 3, 23, 21, 7, 0, 0, 0, 45, 35, 6, 5, 2, 0, 15, 46, 36, 14, 6, 0,
            31, 33, 13, 0, 0, 0, 0, 29, 41, 30, 1,
        ],
    ),
    (
        Effect::Life,
        1,
        [
            0, 18, 19, 18, 17, 0, 30, 12, 20, 24, 18, 39, 22, 27, 31, 29, 21, 26, 18, 28, 29, 20,
            38, 23, 26, 18, 19, 39, 7, 17, 0, 20, 49, 27, 19, 4,
        ],
    ),
    (
        Effect::Moon,
        0,
        [
            0, 9, 23, 31, 16, 0, 8, 24, 23, 30, 19, 20, 31, 29, 10, 14, 22, 28, 29, 5, 9, 17, 28,
            24, 7, 19, 0, 29, 21, 16, 0, 0, 21, 26, 9, 0,
        ],
    ),
    (
        Effect::Sky,
        0,
        [
            0, 31, 20, 10, 8, 3, 0, 18, 17, 0, 6, 19, 18, 14, 22, 24, 11, 5, 0, 36, 20, 32, 19, 0,
            0, 7, 28, 20, 4, 18, 0, 1, 41, 1, 15, 0,
        ],
    ),
    (
        Effect::Rebirth,
        0,
        [
            0, 5, 9, 0, 5, 0, 19, 46, 41, 6, 26, 23, 3, 22, 5, 34, 0, 25, 36, 26, 6, 30, 0, 5, 16,
            25, 45, 13, 0, 0, 0, 4, 17, 1, 0, 0,
        ],
    ),
    (
        Effect::Momentum,
        0,
        [
            1, 2, 15, 0, 1, 0, 0, 29, 19, 26, 29, 22, 10, 32, 0, 38, 20, 22, 32, 12, 39, 19, 16,
            11, 3, 15, 38, 35, 21, 8, 7, 33, 1, 23, 4, 4,
        ],
    ),
    (
        Effect::Power,
        1,
        [
            3, 34, 19, 28, 22, 4, 12, 30, 23, 26, 20, 9, 24, 40, 46, 44, 28, 21, 28, 39, 23, 21,
            32, 33, 26, 24, 27, 33, 22, 35, 8, 28, 33, 17, 20, 0,
        ],
    ),
    (
        Effect::Death,
        1,
        [
            0, 6, 16, 17, 6, 0, 15, 36, 16, 22, 20, 36, 28, 25, 43, 21, 25, 32, 30, 17, 32, 29, 26,
            25, 26, 17, 19, 26, 24, 18, 0, 13, 32, 23, 31, 0,
        ],
    ),
    (
        Effect::Adaptive,
        0,
        [
            0, 8, 15, 17, 10, 0, 0, 6, 20, 17, 22, 3, 18, 0, 27, 31, 9, 42, 38, 27, 20, 38, 25, 8,
            21, 15, 6, 33, 0, 0, 0, 5, 0, 18, 0, 0,
        ],
    ),
    (
        Effect::Time,
        1,
        [
            0, 5, 23, 18, 21, 0, 18, 37, 36, 43, 23, 17, 45, 22, 22, 37, 9, 25, 18, 15, 20, 55, 26,
            27, 22, 35, 17, 47, 43, 32, 5, 38, 24, 31, 15, 0,
        ],
    ),
    (
        Effect::Opulent,
        2,
        [
            0, 0, 0, 1, 2, 0, 0, 1, 3, 10, 11, 6, 16, 16, 20, 17, 12, 17, 5, 8, 4, 9, 6, 9, 14, 23,
            17, 12, 18, 1, 6, 11, 12, 9, 2, 12,
        ],
    ),
    (
        Effect::Fire,
        0,
        [
            1, 2, 1, 3, 8, 0, 6, 31, 24, 16, 34, 18, 0, 10, 46, 38, 1, 2, 28, 45, 9, 24, 32, 0, 23,
            18, 32, 3, 26, 6, 7, 9, 18, 25, 5, 4,
        ],
    ),
    (
        Effect::Vision,
        0,
        [
            0, 9, 14, 20, 0, 0, 27, 33, 0, 27, 3, 0, 10, 38, 11, 17, 38, 23, 43, 1, 49, 14, 45, 27,
            10, 1, 42, 37, 11, 0, 0, 0, 17, 10, 0, 0,
        ],
    ),
    (
        Effect::Bloodletting,
        0,
        [
            0, 0, 21, 52, 18, 0, 0, 3, 4, 27, 16, 0, 9, 58, 8, 22, 32, 0, 0, 48, 39, 52, 34, 0, 3,
            8, 16, 10, 6, 6, 0, 9, 46, 43, 12, 0,
        ],
    ),
    (
        Effect::Cold,
        0,
        [
            0, 0, 0, 24, 13, 0, 2, 20, 17, 50, 2, 8, 13, 33, 28, 3, 2, 10, 0, 35, 37, 24, 16, 0,
            19, 16, 23, 0, 21, 0, 0, 5, 13, 24, 29, 0,
        ],
    ),
    (
        Effect::Stone,
        0,
        [
            0, 0, 9, 22, 0, 0, 2, 30, 14, 47, 42, 15, 32, 49, 13, 38, 10, 19, 0, 23, 0, 31, 14, 20,
            0, 0, 0, 31, 13, 0, 0, 0, 4, 23, 0, 0,
        ],
    ),
];
// Bilinear sampling avoids assigning antialiased strokes to another
// colour family when the pitch is fractional at smaller UI scales.
fn sample(s: &Shot, x: i32, y: i32) -> (i32, i32, i32) {
    let mut color = (0, 0, 0);
    for j in 0..=1 {
        for i in 0..=1 {
            let pixel = rgb(s, x.div_euclid(54) + i, y.div_euclid(54) + j);
            let w = (54 - i * 54 - x.rem_euclid(54)).abs() * (54 - j * 54 - y.rem_euclid(54)).abs();
            color.0 += pixel.0 * w;
            color.1 += pixel.1 * w;
            color.2 += pixel.2 * w;
        }
    }
    (color.0 / 2916, color.1 / 2916, color.2 / 2916)
}
fn classify(s: &Shot, x: i32, y: i32, p: i32) -> Option<Effect> {
    let mut costs = [999i32; SAMPLES.len()];
    for ox in -2..=2 {
        for oy in -2..=2 {
            let mut values = [0i32; 36];
            let (mut violet, mut gold) = (0, 0);
            for j in 0..36 {
                for k in 0..36 {
                    let (r, g, b) = sample(
                        s,
                        (x + ox) * 54 + (k - 18) * p,
                        (y + oy) * 54 + (j - 18) * p,
                    );
                    if b > r + 17 && b > 130 && g < 191 {
                        violet += 1
                    }
                    if r > 205 && g > 148 && b < 158 {
                        gold += 1
                    }
                    values[(j / 6 * 6 + k / 6) as usize] += (240 - g).clamp(0, 230);
                }
            }
            for (i, (_, family, ideal)) in SAMPLES.iter().enumerate() {
                let observed = if gold >= 72 {
                    2
                } else if violet > 75 {
                    1
                } else {
                    0
                };
                if *family != observed {
                    continue;
                }
                let scale: i32 = ideal.iter().map(|&a| a as i32).sum();
                let error: i32 = ideal
                    .iter()
                    .zip(values)
                    .map(|(&a, b)| (a as i32 - b / 64).abs())
                    .sum();
                costs[i] = costs[i].min(error * 1000 / scale);
            }
        }
    }
    let (i, d) = costs.iter().copied().enumerate().min_by_key(|(_, v)| *v)?;
    // Several paper tones and AA profiles can describe one glyph. Keep
    // the full rejection margin between *different* identities.
    if d <= 220
        && !costs
            .iter()
            .enumerate()
            .any(|(j, &n)| SAMPLES[j].0 != SAMPLES[i].0 && n < d + 70)
    {
        Some(SAMPLES[i].0)
    } else {
        None
    }
}
// Require a known recipe and its observed colour/shape together. Multiple
// variants or duplicate slots are not inferred from just a reward name.
pub(super) fn effects(s: &Shot, m: &Mark, name: &str) -> Vec<Option<Effect>> {
    use Effect::*;
    let p = (m.band.w + 6) / 12;
    let (name, qty) = reward_parts(name);
    let expected: &[Effect] = match (name, m.count, qty) {
        ("Skill Level 20: Skyfall", 6, None) => {
            &[Tempest, Celestial, Protective, Ward, Wisdom, Oath]
        }
        ("Skill Level 20: Triskelion Cascade", 6, None) => {
            &[Arcane, Celestial, Stone, Ward, Wisdom, Bond]
        }
        ("Skill Level 20: Runic Reprieve", 6, None) => {
            &[Bloodletting, Prismatic, Rebirth, Ward, Wisdom, Soul]
        }
        ("Skill Level 20: Leylines", 6, None) => &[Arcane, Celestial, Rebirth, Ward, Wisdom, Life],
        ("Skill Level 20: Animus Exchange", 6, None) => {
            &[Arcane, Prismatic, Electrocuting, Ward, Wisdom, Oath]
        }
        ("Support: Healing Runes", 4, None) => &[Electrocuting, Prismatic, Protective, Ward],
        ("Skill: Skyfall", 4, None) => &[Tempest, Celestial, Protective, Ward],
        ("Skill: Triskelion Cascade", 4, None) => &[Cold, Celestial, Stone, Ward],
        ("Orb of Alchemy", 3, Some(1)) => &[Adaptive, Rebirth, Prismatic],
        ("Chaos Orb", 3, Some(1)) => &[Adaptive, Tidal, Bloodletting],
        ("Exalted Orb", 3, Some(2)) => &[Adaptive, Arcane, Tidal],
        ("Runic Alloy", 2, Some(1)) => &[Adaptive, Rebirth],
        ("Regal Orb", 2, Some(1)) => &[Adaptive, Moon],
        ("Exalted Orb", 2, Some(1)) => &[Adaptive, Protective],
        ("Sovereign Alloy", 6, Some(1)) => &[Adaptive, Rebirth, Moon, Toxic, Power, Oath],
        ("Perfect Chaos Orb", 6, Some(1)) => {
            &[Adaptive, Celestial, Oath, Power, Opulent, Celestial]
        }
        ("Perfect Exalted Orb", 6, Some(1)) => &[Adaptive, Life, Earth, Power, Opulent, Oath],
        ("Perfect Orb of Transmutation", 5, Some(1)) => &[Adaptive, Death, Sky, Oath, Celestial],
        ("Perfect Orb of Augmentation", 5, Some(1)) => &[Adaptive, Time, Sky, Tidal, Rebirth],
        ("Chaos Orb", 5, Some(3)) => &[Adaptive, Oath, Death, Rebirth, Tempest],
        ("Mystic Alloy", 5, Some(1)) => &[Adaptive, Rebirth, Time, Arcane, Electrocuting],
        ("Random Currency", 5, Some(5)) => &[Adaptive, Opulent, Death, Tempest, Tidal],
        ("Swift Alloy", 4, Some(1)) => &[Adaptive, Rebirth, Soul, Fire],
        ("Greater Regal Orb", 6, Some(3)) => {
            &[Oath, Cyclonic, Momentum, Moon, Opulent, Bloodletting]
        }
        ("Greater Chaos Orb", 6, Some(3)) => &[Oath, Ward, Rage, Volcanic, Opulent, Time],
        ("Greater Exalted Orb", 6, Some(3)) => {
            &[Oath, Arcane, Bond, Electrocuting, Opulent, Prismatic]
        }
        ("Greater Chaos Orb", 4, Some(1)) => &[Oath, Electrocuting, Rage, Volcanic],
        ("Greater Exalted Orb", 4, Some(1)) => &[Oath, Arcane, Bond, Prismatic],
        ("Greater Regal Orb", 4, Some(1)) => &[Oath, Cyclonic, Life, Moon],
        ("Transcendent Alloy", 7, Some(1)) => {
            &[Sky, Rebirth, Momentum, Rage, Power, Electrocuting, Death]
        }
        ("Perfect Orb of Augmentation", 8, Some(3)) => &[
            Adaptive,
            Time,
            Opulent,
            Fire,
            Time,
            Vision,
            Bloodletting,
            Rebirth,
        ],
        ("Vorana's Carnage", 8, Some(1)) => {
            &[Rage, Bond, Cold, Fire, Power, Bloodletting, Opulent, Stone]
        }
        _ => &[],
    };
    (0..m.count)
        .map(|j| {
            let actual = classify(
                s,
                m.rune.x + m.rune.w / 2 + (1 + j - m.slot) * p,
                m.rune.y + m.rune.h / 2,
                p,
            );
            // Unindexed recipes and conflicting glyphs never gain a positive carry.
            // Flag the no-leech glyph independently of OCR and transfer position.
            actual.filter(|v| *v == Bloodletting || expected.get(j as usize) == Some(v))
        })
        .collect()
}
impl Mark {
    pub fn carried(&self) -> Option<Effect> {
        // Do not silently record just one rune from a two-marker choice.
        if self.paired.is_some() {
            return None;
        }
        self.effects
            .get((self.slot - 1) as usize)
            .copied()
            .flatten()
    }
}
#[path = "runeshape_track.rs"]
mod track;
pub use track::{Action, Chain, Strip};
#[path = "runeshape_plan.rs"]
mod plan;
pub use plan::{Choice, Destination};
use plan::{analyze, rank};
#[derive(Debug)]
pub struct Hint {
    pub area: Rect,
    pub begin: i32,
    pub end: i32,
    pub reward: String,
    pub rune: Rect,
    pub second: Option<Rect>,
    pub caption: String,
    pub risk: String,
    pub note: String,
    pub critical: bool,
    pub best: bool,
    pub priced: bool,
    pub strip: Option<Strip>,
    pub carry: String,
    pub price: String,
    pub alert: &'static str,
    pub selectable: bool,
}
pub fn advice(
    lines: &[Line],
    marks: &[Mark],
    book: &crate::prices::Book,
    league: &str,
    unit: &str,
    loading: bool,
    chain: &Chain,
) -> Vec<Hint> {
    let now = chrono::Utc::now();
    let choices = Choice::from_scan(lines, marks);
    let linked = chain.applicable(league, &choices);
    let prev = if linked { chain.active(league) } else { &[] };
    let off = linked && chain.off;
    let (pending, has_gap) = if linked {
        chain.predictions(true)
    } else {
        (vec![], false)
    };
    let mut base = prev.to_vec();
    for &e in &pending {
        track::add(&mut base, e)
    }
    let strip = linked.then(|| chain.strip());
    let locked = strip.as_ref().is_some_and(|s| s.locked);
    let ranking = if off || !linked || has_gap || locked {
        None
    } else {
        rank(&choices, &base, chain.target.as_ref(), league, now)
    };
    lines
        .iter()
        .zip(marks)
        .enumerate()
        .map(|(i, (l, m))| {
            let (name, qty) = reward_parts(&l.text);
            let q = qty.filter(|_| book.league == league).and_then(|n| {
                let q = crate::expedition_prices::quote(book, name, now)?;
                let cost = q.value * n as f64;
                (cost.is_finite() && cost > 0.).then(|| {
                    let v = book.format(cost, unit);
                    if q.fresh {
                        v
                    } else {
                        format!("~{v} {}m", q.age_minutes)
                    }
                })
            });
            let priced = q.is_some();
            let price = q.unwrap_or_else(|| {
                if name == "Random Currency" || super::gem_label(name).is_some() {
                    "No quote".into()
                } else if qty.is_none() {
                    "Unread".into()
                } else if loading {
                    "Loading".into()
                } else {
                    "No quote".into()
                }
            });
            let info = analyze(&choices[i], prev);
            let c = &choices[i];
            let mut gain = vec![];
            let missing = c.marked().any(|e| e.is_none());
            for e in c.marked().flatten() {
                if !base.contains(&e) {
                    track::add(&mut gain, e)
                }
            }
            let carry = if off {
                "Off".into()
            } else if c.second.is_some() && !gain.is_empty() {
                c.marked()
                    .map(|v| match v {
                        Some(e) if prev.contains(&e) => format!("{} (held)", e.name()),
                        Some(e) if pending.contains(&e) => format!("{} (plan)", e.name()),
                        Some(e) => format!("+{}", e.name()),
                        None => "unknown".into(),
                    })
                    .collect::<Vec<_>>()
                    .join("  ")
            } else {
                c.marked_names()
            };
            let caption = format!("{price} > {carry}");
            let best = ranking.is_some_and(|(n, _)| n == i);
            let mut after = base.clone();
            for &e in &gain {
                track::add(&mut after, e)
            }
            let critical = info.critical || pending.contains(&Effect::Bloodletting);
            let alert = if info.local {
                "! here"
            } else if prev.contains(&Effect::Bloodletting) {
                "! held"
            } else if info.critical {
                "! carry"
            } else if critical {
                "! plan"
            } else if info.unknown {
                "?"
            } else if !info.risk.starts_with("Check") {
                "!"
            } else {
                "i"
            };
            let risk = if pending.contains(&Effect::Bloodletting) && !info.critical {
                "NO LIFE LEECH / planned".into()
            } else {
                info.risk
            };
            let note = if off {
                "Transfer disabled".into()
            } else if locked {
                if strip.as_ref().is_some_and(|v| v.selected == Some(i)) {
                    "Confirmed / see Held".into()
                } else {
                    "Not selected".into()
                }
            } else if missing && gain.is_empty() {
                "Check marked rune".into()
            } else if gain.is_empty() && c.marked().flatten().all(|e| prev.contains(&e)) {
                "Already held / no new carry".into()
            } else if gain.is_empty() {
                "Already planned".into()
            } else {
                let label = if best {
                    if ranking.unwrap().1 {
                        "For goal"
                    } else {
                        "Best fit"
                    }
                } else {
                    "If taken"
                };
                let extra = if missing || has_gap { " + ?" } else { "" };
                if base.is_empty() && !has_gap && !missing {
                    if best {
                        label.into()
                    } else if c.second.is_some() {
                        "Two possible carries".into()
                    } else {
                        "New carry".into()
                    }
                } else {
                    format!("{label}  {}{extra}", track::names(&after))
                }
            };
            let step = (m.band.w + 6) / 12;
            let area = Rect {
                x: m.band.x + step * m.count + step / 9,
                y: m.band.y,
                w: if !m.wrapped && qty.is_none() {
                    step * 2
                } else if !m.wrapped {
                    l.rect.x - m.band.x - step * m.count - step / 4
                } else {
                    m.band.w - step * m.count - step / 5
                },
                h: step * 9 / 10,
            };
            Hint {
                area,
                begin: m.band.x,
                end: m.band.x + m.band.w,
                reward: l.text.clone(),
                rune: m.rune,
                second: m.paired.map(|(_, r)| r),
                caption,
                risk,
                note,
                critical,
                best,
                priced,
                carry,
                price,
                alert,
                selectable: c.identifiable() && linked && !off,
                strip: if i == 0 { strip.clone() } else { None },
            }
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recipe_price_is_guaranteed_quantity_only_and_league_bound() {
        let now = chrono::Utc::now();
        let mut book = crate::prices::Book {
            league: "Test".into(),
            ..Default::default()
        };
        let raw = serde_json::json!({"core":{"primary":"divine","rates":{"chaos":2.0,"exalted":30.0}},"items":[{"id":"perfect-orb-of-augmentation","name":"Perfect Orb of Augmentation"}],"lines":[{"id":"perfect-orb-of-augmentation","primaryValue":0.5}]});
        crate::prices::apply_feed(&mut book, "Currency", 200, None, Some(&raw), now).unwrap();
        let rect = Rect {
            x: 0,
            y: 0,
            w: 648,
            h: 100,
        };
        let mut mark = Mark {
            rune: rect,
            band: rect,
            count: 8,
            slot: 4,
            paired: None,
            wrapped: true,
            effects: vec![None; 8],
        };
        mark.effects[3] = Some(Effect::Fire);
        let lines = vec![Line {
            text: "3x Perfect Orb of Augmentation".into(),
            rect,
        }];
        let mut chain = Chain::default();
        chain.observe(
            "Test",
            now,
            vec![Choice {
                name: "prior".into(),
                qty: Some(1),
                slots: vec![Some(Effect::Power)],
                cursor: 0,
                second: None,
            }],
        );
        chain.record_row("prior", Some(1), now, false).unwrap();
        chain.observe(
            "Test",
            now,
            Choice::from_scan(&lines, std::slice::from_ref(&mark)),
        );
        let a = |league| {
            advice(
                &lines,
                std::slice::from_ref(&mark),
                &book,
                league,
                "chaos",
                false,
                &chain,
            )
        };
        let r = a("Test");
        assert!(
            r[0].priced && r[0].caption.contains("1.50 div > Fire") && !r[0].best,
            "{:?}",
            r
        );
        assert!(r[0].risk.contains("unknown") && r[0].note.contains("Power"));
        assert!(!a("Other")[0].priced && a("Other")[0].caption.contains("No quote"));
        mark.effects[3] = None;
        let r = advice(&lines, &[mark], &book, "Test", "chaos", false, &chain);
        assert!(r[0].risk.contains("unknown") && !r[0].caption.contains("Fire"));
    }
    #[test]
    fn a_held_only_ledger_cannot_claim_or_suggest_a_mark() {
        assert!(
            advice(
                &[],
                &[],
                &Default::default(),
                "L",
                "chaos",
                false,
                &Chain::default()
            )
            .is_empty()
        );
    }
}

#[cfg(test)]
mod forecast_tests {
    use super::*;
    use Effect::*;
    use chrono::Utc;
    #[test]
    fn held_opulent_no_new_carry_unknown_and_no_price_power() {
        let r = Rect {
            x: 0,
            y: 0,
            w: 610,
            h: 40,
        };
        let mark = |slots: Vec<Option<Effect>>| Mark {
            band: r,
            rune: r,
            slot: 1,
            count: 2,
            paired: None,
            wrapped: true,
            effects: slots,
        };
        let lines = vec![
            Line {
                text: "1x A".into(),
                rect: r,
            },
            Line {
                text: "1x B".into(),
                rect: r,
            },
        ];
        let mut marks = vec![
            mark(vec![Some(Opulent), Some(Power)]),
            mark(vec![Some(Power), Some(Fire)]),
        ];
        let t = Utc::now();
        let mut chain = Chain::default();
        chain.observe("L", t, Choice::from_scan(&lines[..1], &marks[..1]));
        chain.act(t, Action::Pick(0)).unwrap();
        chain.act(t, Action::Done).unwrap();
        chain.observe("L", t, Choice::from_scan(&lines, &marks));
        let render = |s: &Chain, marks: &[Mark]| {
            advice(&lines, marks, &Default::default(), "L", "chaos", false, s)
        };
        let h = render(&chain, &marks);
        assert!(!h[0].best && !h[1].priced && h[1].best);
        assert_eq!(h[0].note, "Already held / no new carry");
        assert!(h[1].note.contains("Opulent + Power"));
        chain.act(t, Action::Pick(1)).unwrap();
        marks[1].effects[0] = None;
        chain.observe("L", t, Choice::from_scan(&lines, &marks));
        assert!(chain.act(t, Action::Done).is_err());
        assert!(
            !chain
                .strip()
                .buttons
                .iter()
                .any(|(_, a)| *a == Action::Done)
        );
        assert_eq!(chain.active("L"), &[Opulent]);
        assert_eq!(render(&chain, &marks)[1].carry, "unknown");
        chain.clear(true);
        assert!(chain.act(t, Action::Pick(0)).is_err());
        assert!(
            render(&chain, &marks)
                .iter()
                .all(|r| !r.best && !r.selectable)
        );
    }
}
