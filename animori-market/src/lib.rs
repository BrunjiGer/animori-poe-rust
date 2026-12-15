use base64::{Engine, engine::general_purpose::URL_SAFE};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString, c_char},
    io::Write,
    sync::LazyLock,
};

const TOTAL: &str = "pseudo.pseudo_total_elemental_resistance";
const FLAT: &str = "sum.elemental_attacks";
const WEAPON_FLAT: &str = "sum.elemental_local";
const ATTACK_IDS: [&str; 3] = [
    "explicit.stat_1573130764",
    "explicit.stat_4067062424",
    "explicit.stat_1754445556",
];
const WEAPON_IDS: [&str; 3] = [
    "explicit.stat_709508406",
    "explicit.stat_1037193709",
    "explicit.stat_3336890334",
];
const PATH_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');
static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[+-]?[0-9]+(?:[.,][0-9]+)?").unwrap());
static RANGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([0-9])\([\d.+\-]+\)").unwrap());
static ROLL_RANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"([+-]?[0-9]+(?:[.,][0-9]+)?)\(\s*([+-]?[0-9]+(?:[.,][0-9]+)?)\s*[-−–]\s*([+-]?[0-9]+(?:[.,][0-9]+)?)\s*\)"
).unwrap()
});
static TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i) *\((implicit|crafted|enchant|rune|fractured|desecrated|sanctum|skill|собственное|зачарование|руна|расколотый|осквернённое|создано)\)\s*$").unwrap()
});
static CAPTION_HEAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[+-]?#%?\s+(?:to\s+)?").unwrap());
static CAPTION_RANGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)#\s+to\s+#\s*").unwrap());

struct Catalog {
    bases: Vec<(String, String)>,
    types: HashMap<String, String>,
    named_bases: HashSet<String>,
    ids: HashMap<String, Option<String>>,
    captions: HashMap<String, String>,
}
fn local_rows() -> Option<Vec<[String; 2]>> {
    use std::io::Read;
    let p = std::path::PathBuf::from(std::env::var_os("ANIMORI_LOCAL_CATALOG_GZ")?);
    if !p.is_absolute() {
        return None;
    }
    let file = std::fs::File::open(p).ok()?;
    if file.metadata().ok()?.len() > 16 * 1024 * 1024 {
        return None;
    }
    let cap = 64 * 1024 * 1024;
    let mut payload = Vec::new();
    GzDecoder::new(file)
        .take((cap + 1) as u64)
        .read_to_end(&mut payload)
        .ok()?;
    if payload.len() > cap {
        return None;
    }
    serde_json::from_slice(&payload).ok()
}

// Handwritten fixture rows only, not a game catalogue. Test IDs intentionally do not address trade.
fn synthetic_rows() -> Vec<[String; 2]> {
    [
        ("base", "Gold Ring"),
        ("base", "Runemastered Demo Tower"),
        ("unique-base", "Demo Sentinel\x1fRunemastered Demo Tower"),
        ("unique-base", "Demo Splinter\x1fDiamond"),
        ("unique-base", "Demo Prism\x1fDiamond"),
        ("unique-base", "Demo Other\x1fTime-Lost Diamond"),
        (
            "explicit.demo_blocked",
            "You take #% of damage from Blocked Hits",
        ),
        ("base", "Ancestral Sword"),
        ("base", "Siege Crossbow"),
        ("base", "Extravagant Crossbow"),
        ("base", "Waystone (Tier 15)"),
        ("market-type", "Uncut Skill Gem (Level 19)"),
        ("unique-base", "Blackheart\x1fIron Ring"),
        ("unique-base", "Demo Carver\x1fTwilight Longsword"),
        ("explicit.demo_life", "+# to maximum Life"),
        ("explicit.demo_fire", "+#% to Fire Resistance"),
        ("explicit.demo_cold", "+#% to Cold Resistance"),
        ("explicit.demo_chaos", "+#% to Chaos Resistance"),
        ("implicit.demo_fire", "+#% to Fire Resistance"),
        ("implicit.demo_cold", "+#% to Cold Resistance"),
        ("explicit.demo_str", "+# to Strength"),
        ("explicit.demo_res", "+#% to all Elemental Resistances"),
        ("explicit.demo_asp", "#% increased Attack Speed"),
        ("explicit.demo_phys", "#% increased Physical Damage"),
        ("explicit.demo_firedps", "Adds # to # Fire Damage"),
        ("explicit.demo_flatphys", "Adds # to # Physical Damage"),
        ("explicit.demo_acc", "+# to Accuracy Rating"),
        ("explicit.demo_crit", "#% increased Critical Hit Chance"),
        ("explicit.demo_melee", "+# to Level of all Melee Skills"),
        (ATTACK_IDS[0], "Adds # to # Fire Damage to Attacks"),
        (ATTACK_IDS[1], "Adds # to # Cold Damage to Attacks"),
        (ATTACK_IDS[2], "Adds # to # Lightning Damage to Attacks"),
        (WEAPON_IDS[1], "Adds # to # Cold Damage"),
    ]
    .into_iter()
    .map(|(id, label)| [id.into(), label.into()])
    .collect()
}
static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let synthetic =
        cfg!(test) || std::env::var_os("ANIMORI_SOURCE_FIXTURES").is_some_and(|v| v == "1");
    let rows = if synthetic {
        synthetic_rows()
    } else {
        local_rows().unwrap_or_default()
    };
    let mut c = Catalog {
        bases: Vec::new(),
        types: HashMap::new(),
        named_bases: HashSet::new(),
        ids: HashMap::new(),
        captions: HashMap::new(),
    };
    for [id, line] in rows {
        if id == "base" || id == "market-type" {
            c.types.insert(line.to_lowercase(), line.clone());
            if id == "base" {
                c.bases.push((format!(" {} ", line.to_lowercase()), line));
            }
            continue;
        }
        if id == "unique-base" {
            c.named_bases.insert(line);
            continue;
        }
        let (kind, _) = id.split_once('.').unwrap_or(("", ""));
        let key = format!("{kind}|{}", normalize(&line));
        c.ids
            .entry(key)
            .and_modify(|known| {
                if known.as_ref() != Some(&id) {
                    *known = None;
                }
            })
            .or_insert_with(|| Some(id.clone()));
        c.captions.entry(id).or_insert(line);
    }
    c.bases.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    c
});

pub fn unique_names_for_base(base: &str) -> Vec<&'static str> {
    let mut names: Vec<_> = CATALOG
        .named_bases
        .iter()
        .filter_map(|entry| {
            let (name, ty) = entry.split_once('\u{1f}')?;
            ty.eq_ignore_ascii_case(base).then_some(name)
        })
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

fn normalize(s: &str) -> String {
    s.replace("+#", "#")
        .replace("-#", "#")
        .to_lowercase()
        .replace('ё', "е")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn numbers(s: &str) -> impl Iterator<Item = f64> + '_ {
    NUMBER.find_iter(s).filter_map(|x| {
        x.as_str()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
    })
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Item {
    base: String,
    name: Option<String>,
    rare: bool,
    currency: bool,
    unique: bool,
    category: Option<String>,
    magic: bool,
    #[serde(default)]
    normal: bool,
    #[serde(default)]
    corrupted: bool,
    #[serde(default)]
    unidentified: bool,
    #[serde(default)]
    mods: Vec<PriceMod>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PriceMod {
    id: String,
    caption: String,
    roll: Option<f64>,
    auto: bool,
    actual: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lower: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    upper: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tier: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    affix: Option<String>,
}
impl PriceMod {
    fn new(id: &str, caption: &str, roll: Option<f64>, auto: bool, actual: Option<&str>) -> Self {
        Self {
            id: id.into(),
            caption: caption.into(),
            roll,
            auto,
            actual: actual.map(str::to_owned),
            lower: None,
            upper: None,
            tier: None,
            affix: None,
        }
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Choice {
    id: String,
    min: Option<f64>,
    max: Option<f64>,
}

fn category(value: &str) -> Option<String> {
    Some(
        match value.to_lowercase().as_str() {
            "rings" | "кольца" => "accessory.ring",
            "belts" | "пояса" => "accessory.belt",
            "amulets" | "амулеты" => "accessory.amulet",
            "boots" | "сапоги" | "обувь" => "armour.boots",
            "gloves" | "перчатки" => "armour.gloves",
            "helmets" | "шлемы" => "armour.helmet",
            "body armours" | "нательные доспехи" => "armour.chest",
            "quivers" | "колчаны" => "armour.quiver",
            "shields" | "tower shields" | "crest shields" | "targes" | "щиты" => {
                "armour.shield"
            }
            "foci" | "focuses" => "armour.focus",
            "bucklers" => "armour.buckler",
            "crossbows" | "арбалеты" => "weapon.crossbow",
            "bows" | "луки" => "weapon.bow",
            "one hand swords" | "one handed swords" | "one-handed swords" | "одноручные мечи" => {
                "weapon.onesword"
            }
            "two hand swords" | "two handed swords" | "two-handed swords" | "двуручные мечи" => {
                "weapon.twosword"
            }
            "one hand maces" | "one handed maces" | "one-handed maces" => "weapon.onemace",
            "two hand maces" | "two handed maces" | "two-handed maces" => "weapon.twomace",
            "one hand axes" | "one handed axes" | "one-handed axes" => "weapon.oneaxe",
            "two hand axes" | "two handed axes" | "two-handed axes" => "weapon.twoaxe",
            "wands" => "weapon.wand",
            "staves" => "weapon.staff",
            "quarterstaves" => "weapon.warstaff",
            "sceptres" => "weapon.sceptre",
            "spears" => "weapon.spear",
            "talismans" => "weapon.talisman",
            "daggers" => "weapon.dagger",
            "jewels" | "самоцветы" => "jewel",
            "waystones" | "путевые камни" => "map.waystone",
            "tablets" | "precursor tablets" | "планшеты" => "map.tablet",
            "logbooks" | "expedition logbooks" | "журналы экспедиций" => {
                "map.logbook"
            }
            "skill gems" | "камни умений" => "gem.activegem",
            "support gems" | "камни поддержки" => "gem.supportgem",
            "meta gems" => "gem.metagem",
            "uncut gems" => "gem",
            "charms" => "flask.charm",
            "life flasks" => "flask.life",
            "mana flasks" => "flask.mana",
            _ => return None,
        }
        .into(),
    )
}
fn split_header(line: &str) -> Option<(&str, &str)> {
    let (a, b) = line.split_once(':')?;
    Some((a.trim(), b.trim()))
}
fn parse(text: &str) -> Option<Item> {
    if text.len() > 75_000 {
        return None;
    }
    let mut lines = text.trim_start_matches('\u{feff}').lines().map(str::trim);
    let mut cat = None;
    let rarity = loop {
        match split_header(lines.next()?) {
            Some(("Rarity" | "Редкость" | "Seltenheit", v)) => break v,
            Some(("Item Class" | "Класс предмета" | "Класс предметов", v)) => {
                cat = category(v)
            }
            _ => {}
        }
    };
    let heading: Vec<_> = lines
        .by_ref()
        .take_while(|x| *x != "--------")
        .filter(|x| !x.is_empty())
        .take(3)
        .collect();
    if !(1..=2).contains(&heading.len()) {
        return None;
    }
    let unique = matches!(
        rarity,
        "Unique" | "Уникальный" | "Уникальное" | "Einzigartig"
    );
    let magic = matches!(rarity, "Magic" | "Волшебный" | "Магический" | "Magisch");
    let rare = magic || matches!(rarity, "Rare" | "Редкий" | "Редкое" | "Selten");
    let currency = matches!(rarity, "Currency" | "Валюта" | "Währung");
    let mut base = heading.last()?.to_string();
    let gem = rarity == "Gem"
        || base.starts_with("Uncut ") && base.contains(" Gem")
        || cat
            .as_deref()
            .is_some_and(|c| c == "gem" || c.starts_with("gem."));
    if gem && cat.is_none() {
        cat = Some("gem".into());
    }
    let rest: Vec<_> = lines.take(500).collect();
    let corrupted = rest
        .iter()
        .any(|s| matches!(*s, "Corrupted" | "Double Corrupted"));
    let unidentified = rest.contains(&"Unidentified");
    let mut mods = read_mods(rest.iter().copied());
    mods.retain(|m| m.id != "misc_filters.gem_sockets" || gem);
    if (rare || unique || rarity == "Normal" || gem) && cat.as_deref() != Some("map.waystone") {
        mods.push(PriceMod::new(
            if corrupted {
                "misc_filters.corrupted:true"
            } else {
                "misc_filters.corrupted:false"
            },
            if corrupted {
                "Corrupted only"
            } else {
                "Uncorrupted only"
            },
            None,
            true,
            None,
        ));
    }
    // Use only an explicit marker (or the advanced tooltip's Vaal unique affix).
    // Absence of a marker is not proof that the item is unmutated.
    if unique {
        let status = if rest.contains(&"Not Cultivated Vaal Unique") {
            Some(false)
        } else if rest.contains(&"Cultivated Vaal Unique")
            || rest.iter().any(|r| r.starts_with("{ Vaal Unique Modifier"))
        {
            Some(true)
        } else {
            None
        };
        if let Some(cultivated) = status {
            mods.push(PriceMod::new(
                if cultivated {
                    "misc_filters.mutated:true"
                } else {
                    "misc_filters.mutated:false"
                },
                if cultivated {
                    "Cultivated Vaal Unique"
                } else {
                    "Not Cultivated Vaal Unique"
                },
                None,
                false,
                None,
            ));
        }
    }
    if unidentified {
        mods.push(PriceMod::new(
            "misc_filters.identified:false",
            "Unidentified only",
            None,
            false,
            None,
        ));
    }
    if rest.contains(&"Mirrored") {
        mods.push(PriceMod::new(
            "misc_filters.mirrored:true",
            "Mirrored only",
            None,
            true,
            None,
        ));
    }
    mods.retain(|m| m.id != "misc_filters.gem_level" || gem);
    if magic && let Some(found) = decorated_base(&base) {
        base = found.to_owned();
    }
    // The exact clipboard text is preserved in the managed item view. Normalization here
    // is for market identity only. Newly released bases stay usable by their original name.
    let waystone = cat.as_deref() == Some("map.waystone")
        || base.to_ascii_lowercase().contains("waystone (tier ")
        || base.ends_with(" Waystone")
        || base == "Waystone";
    if waystone && cat.is_none() {
        cat = Some("map.waystone".into());
    }
    if waystone
        && !mods.iter().any(|m| m.id == "map_filters.map_tier")
        && let Some(n) = suffix_number(&base, " (Tier ")
    {
        mods.insert(
            0,
            PriceMod::new(
                "map_filters.map_tier",
                "Waystone tier",
                Some(n.into()),
                true,
                None,
            ),
        );
    }
    if gem
        && !mods.iter().any(|m| m.id == "misc_filters.gem_level")
        && let Some(n) = suffix_number(&base, " (Level ")
    {
        mods.insert(
            0,
            PriceMod::new(
                "misc_filters.gem_level",
                "Gem level",
                Some(n.into()),
                true,
                None,
            ),
        );
    }
    Some(Item {
        base,
        name: (heading.len() == 2).then(|| heading[0].into()),
        rare,
        currency,
        unique,
        category: cat,
        magic,
        normal: rarity == "Normal",
        corrupted,
        unidentified,
        mods,
    })
}

fn decorated_base(text: &str) -> Option<&'static str> {
    let query = format!(" {} ", text.to_lowercase());
    CATALOG
        .bases
        .iter()
        .find(|(k, _)| query.contains(k))
        .map(|(_, t)| t.as_str())
}

fn suffix_number(text: &str, marker: &str) -> Option<u32> {
    let (_, rest) = text.rsplit_once(marker)?;
    rest.split_once(')')?.0.parse().ok()
}
fn known_type(text: &str) -> Option<&'static str> {
    CATALOG.types.get(&text.to_lowercase()).map(String::as_str)
}
fn market_type(item: &Item) -> &str {
    known_type(&item.base)
        .or_else(|| item.base.strip_prefix("Superior ").and_then(known_type))
        .or_else(|| item.magic.then(|| decorated_base(&item.base)).flatten())
        .unwrap_or(&item.base)
}

fn read_mods<'a>(lines: impl IntoIterator<Item = &'a str>) -> Vec<PriceMod> {
    let mut out = Vec::new();
    let (mut phys, mut aps, mut chaos) = (0.0, 0.0, 0.0);
    let mut res = [0.0_f64; 4];
    let mut attr = [0.0_f64; 3];
    let (mut life, mut mana, mut es) = (0.0, 0.0, 0.0);
    let mut in_requires = false;
    let mut advanced_tier = None;
    let mut aggregate_elemental = None;
    let mut elemental_by_type = [0.0; 3];
    let mut side = None;
    for raw in lines {
        let raw = raw.trim();
        if raw.starts_with("----") {
            in_requires = false;
            advanced_tier = None;
            side = None;
            continue;
        }
        if raw.starts_with('{') {
            side = if raw.contains("Prefix Modifier") {
                Some("P")
            } else if raw.contains("Suffix Modifier") {
                Some("S")
            } else {
                None
            };
            advanced_tier = raw
                .split_once("Tier:")
                .and_then(|(_, s)| numbers(s).next())
                .and_then(|v| (v > 0.0 && v <= 25.0).then_some(v as u32));
            continue;
        }
        if raw.is_empty() || raw.len() > 1200 {
            continue;
        }
        if let Some((prop, val)) = split_header(raw) {
            if matches!(prop, "Requirements" | "Requires") && val.is_empty() {
                in_requires = true;
                continue;
            }
            if prop == "Sockets"
                && !val.is_empty()
                && val.split_whitespace().all(|slot| slot == "S")
            {
                let n = val.split_whitespace().count();
                if (1..=6).contains(&n)
                    && !out
                        .iter()
                        .any(|m: &PriceMod| m.id == "equipment_filters.rune_sockets")
                {
                    out.push(PriceMod::new(
                        "equipment_filters.rune_sockets",
                        "Rune sockets",
                        Some(n as f64),
                        n >= 3,
                        Some(raw),
                    ));
                }
                continue;
            }
            let separated = val.replace(['-', '–', '—'], " ");
            let nums: Vec<_> = numbers(&separated).collect();
            let Some(&n) = nums.first() else { continue };
            let (id, cap) = match prop {
                "Item Level" | "Уровень предмета" => {
                    ("type_filters.ilvl", "Item level")
                }
                "Quality" | "Качество" => ("type_filters.quality", "Quality"),
                "Waystone Tier" | "Waystone tier" | "Map Tier" | "Уровень путевого камня" => {
                    ("map_filters.map_tier", "Waystone tier")
                }
                "Level" if in_requires => ("req_filters.lvl", "Required level"),
                "Requires Level" | "Required Level" => ("req_filters.lvl", "Required level"),
                "Str" if in_requires => ("req_filters.str", "Required strength"),
                "Dex" if in_requires => ("req_filters.dex", "Required dexterity"),
                "Int" if in_requires => ("req_filters.int", "Required intelligence"),
                "Area Level" => ("misc_filters.area_level", "Area level"),
                "Rune Sockets" => ("equipment_filters.rune_sockets", "Rune sockets"),
                "Sockets" => ("misc_filters.gem_sockets", "Gem sockets"),
                "Block Chance" | "Chance to Block" => ("equipment_filters.block", "Block chance"),
                "Reload Time" => ("equipment_filters.reload_time", "Reload time"),
                "Level" | "Gem Level" | "Уровень" => ("misc_filters.gem_level", "Gem level"),
                "Armour" | "Броня" => ("equipment_filters.ar", "Armour"),
                "Evasion Rating" | "Уклонение" => {
                    ("equipment_filters.ev", "Evasion rating")
                }
                "Energy Shield" | "Энергетический щит" => {
                    ("equipment_filters.es", "Energy shield")
                }
                "Attacks per Second" | "Атак в секунду" => {
                    aps = n;
                    ("equipment_filters.aps", "Attacks per second")
                }
                "Critical Hit Chance" | "Шанс критического удара" => {
                    ("equipment_filters.crit", "Critical hit chance")
                }
                "Spirit" | "Дух" => ("equipment_filters.spirit", "Spirit"),
                "Physical Damage" | "Физический урон" if nums.len() == 2 => {
                    phys = (nums[0] + nums[1]) / 2.0;
                    continue;
                }
                "Elemental Damage" | "Урон от стихий" if nums.len() % 2 == 0 => {
                    aggregate_elemental = Some(nums.iter().sum::<f64>() / 2.0);
                    continue;
                }
                "Fire Damage" | "Урон от огня" if nums.len() == 2 => {
                    elemental_by_type[0] = (nums[0] + nums[1]) / 2.0;
                    continue;
                }
                "Cold Damage" | "Урон от холода" if nums.len() == 2 => {
                    elemental_by_type[1] = (nums[0] + nums[1]) / 2.0;
                    continue;
                }
                "Lightning Damage" | "Урон от молнии" if nums.len() == 2 => {
                    elemental_by_type[2] = (nums[0] + nums[1]) / 2.0;
                    continue;
                }
                "Chaos Damage" if nums.len() == 2 => {
                    chaos = (nums[0] + nums[1]) / 2.0;
                    continue;
                }
                _ => continue,
            };
            out.push(PriceMod::new(
                id,
                cap,
                Some(n),
                matches!(
                    id,
                    "map_filters.map_tier" | "misc_filters.gem_level" | "misc_filters.area_level"
                ) || (id == "equipment_filters.rune_sockets" && n >= 3.0)
                    || (id == "misc_filters.gem_sockets" && n >= 3.0),
                Some(raw),
            ));
            continue;
        }
        let kind = TAG
            .captures(raw)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_lowercase());
        let kind = match kind.as_deref().unwrap_or("explicit") {
            "собственное" => "implicit",
            "зачарование" => "enchant",
            "руна" => "rune",
            "расколотый" => "fractured",
            "осквернённое" => "desecrated",
            "создано" => "crafted",
            x => x,
        };
        let cut = TAG.replace(raw, "");
        let advanced = ROLL_RANGE.replace_all(&cut, "$1");
        let clean = RANGE.replace_all(&advanced, "$1");
        let key = normalize(&NUMBER.replace_all(&clean, "#"));
        let Some(Some(id)) = CATALOG.ids.get(&format!("{kind}|{key}")) else {
            continue;
        };
        let nums: Vec<_> = numbers(&clean).collect();
        let roll = match nums.as_slice() {
            [n] => Some(*n),
            [a, b] if key.contains("# to #") || key.contains("от # до #") => {
                Some((a + b) / 2.0)
            }
            _ => None,
        };
        // A recognized stat contributes to a pseudo only if its exact normalized
        // phrase is one of the fixed components, never via a substring guess.
        if let Some(v) = roll {
            let resist = match key.as_str() {
                "#% to all resistances" => [1., 1., 1., 1.],
                "#% to all elemental resistances" => [1., 1., 1., 0.],
                "#% to fire resistance" => [1., 0., 0., 0.],
                "#% to cold resistance" => [0., 1., 0., 0.],
                "#% to lightning resistance" => [0., 0., 1., 0.],
                "#% to chaos resistance" => [0., 0., 0., 1.],
                "#% to fire and cold resistances" => [1., 1., 0., 0.],
                "#% to fire and lightning resistances" => [1., 0., 1., 0.],
                "#% to cold and lightning resistances" => [0., 1., 1., 0.],
                "#% to fire and chaos resistances" => [1., 0., 0., 1.],
                "#% to cold and chaos resistances" => [0., 1., 0., 1.],
                "#% to lightning and chaos resistances" => [0., 0., 1., 1.],
                _ => [0.; 4],
            };
            for (subtotal, w) in res.iter_mut().zip(resist) {
                *subtotal += v * w;
            }
            let attributes = match key.as_str() {
                "# to all attributes" => [1., 1., 1.],
                "# to strength" => [1., 0., 0.],
                "# to dexterity" => [0., 1., 0.],
                "# to intelligence" => [0., 0., 1.],
                "# to strength and dexterity" => [1., 1., 0.],
                "# to strength and intelligence" => [1., 0., 1.],
                "# to dexterity and intelligence" => [0., 1., 1.],
                _ => [0.; 3],
            };
            for (subtotal, w) in attr.iter_mut().zip(attributes) {
                *subtotal += v * w;
            }
            match key.as_str() {
                "# to maximum life" => life += v,
                "# to maximum mana" => mana += v,
                "# to maximum energy shield" => es += v,
                _ => (),
            }
        }
        let template = CATALOG
            .captions
            .get(id)
            .map(String::as_str)
            .unwrap_or("Item modifier");
        let cap = CAPTION_RANGE.replace_all(template, "");
        let cap = CAPTION_HEAD.replace(&cap, "");
        let cap = cap.trim();
        let mut chars = cap.chars();
        let cap = chars
            .next()
            .map(|ch| ch.to_uppercase().collect::<String>() + chars.as_str())
            .unwrap_or_else(|| template.into());
        let mut choice = PriceMod::new(id, &cap, roll, false, Some(raw));
        choice.tier = advanced_tier;
        choice.affix = side.map(str::to_owned);
        if let Some(value) = roll {
            let groups: Vec<_> = ROLL_RANGE
                .captures_iter(&cut)
                .filter_map(|cap| {
                    let parsed = |i: usize| {
                        cap.get(i)?
                            .as_str()
                            .replace(',', ".")
                            .parse::<f64>()
                            .ok()
                            .filter(|n| n.is_finite())
                    };
                    let (min, max) = (parsed(2)?, parsed(3)?);
                    (min <= max).then_some((min, max))
                })
                .collect();
            if !groups.is_empty() && groups.len() == nums.len() && groups.len() <= 2 {
                let lo = groups.iter().map(|x| x.0).sum::<f64>() / (groups.len() as f64);
                let hi = groups.iter().map(|x| x.1).sum::<f64>() / (groups.len() as f64);
                if lo <= value && value <= hi {
                    choice.lower = Some(lo);
                    choice.upper = Some(hi);
                }
            }
        }
        out.push(choice);
    }
    for (id, keys, caption) in [
        (FLAT, ATTACK_IDS, "Total elemental damage to attacks"),
        (WEAPON_FLAT, WEAPON_IDS, "Total elemental weapon damage"),
    ] {
        let sum = out
            .iter()
            .filter(|m| keys.contains(&m.id.as_str()))
            .filter_map(|m| m.roll)
            .sum::<f64>();
        if sum > 0. {
            out.insert(0, PriceMod::new(id, caption, Some(sum), id == FLAT, None))
        }
    }
    for (id, label, v, enabled) in [
        (
            TOTAL,
            "Total elemental resistance",
            res[..3].iter().sum::<f64>(),
            true,
        ),
        (
            "pseudo.pseudo_total_chaos_resistance",
            "Total chaos resistance",
            res[3],
            true,
        ),
        (
            "pseudo.pseudo_total_fire_resistance",
            "Total fire resistance",
            res[0],
            false,
        ),
        (
            "pseudo.pseudo_total_cold_resistance",
            "Total cold resistance",
            res[1],
            false,
        ),
        (
            "pseudo.pseudo_total_lightning_resistance",
            "Total lightning resistance",
            res[2],
            false,
        ),
        (
            "pseudo.pseudo_total_attributes",
            "Total to Attributes",
            attr.iter().sum::<f64>(),
            false,
        ),
        (
            "pseudo.pseudo_total_strength",
            "Total strength",
            attr[0],
            false,
        ),
        (
            "pseudo.pseudo_total_dexterity",
            "Total dexterity",
            attr[1],
            false,
        ),
        (
            "pseudo.pseudo_total_intelligence",
            "Total intelligence",
            attr[2],
            false,
        ),
        (
            "pseudo.pseudo_total_life",
            "Total maximum life",
            if life != 0.0 {
                life + 2.0 * attr[0]
            } else {
                0.0
            },
            true,
        ),
        (
            "pseudo.pseudo_total_mana",
            "Total maximum mana",
            if mana != 0.0 {
                mana + 2.0 * attr[2]
            } else {
                0.0
            },
            false,
        ),
        (
            "pseudo.pseudo_total_energy_shield",
            "Total maximum energy shield",
            es,
            false,
        ),
    ] {
        if v != 0.0 {
            out.insert(0, PriceMod::new(id, label, Some(v), enabled, None));
        }
    }
    // Prefer the aggregate when both formats are supplied; never count the same damage twice.
    let ele = aggregate_elemental.unwrap_or_else(|| elemental_by_type.iter().sum());
    let display_dps = |average: f64| (average * aps * 100.0).round() / 100.0;
    if aps > 0. && phys > 0. {
        out.insert(
            0,
            PriceMod::new(
                "equipment_filters.pdps",
                "Physical DPS",
                Some(display_dps(phys)),
                false,
                None,
            ),
        )
    }
    if aps > 0.0 && ele > 0.0 {
        out.insert(
            0,
            PriceMod::new(
                "equipment_filters.edps",
                "Elemental DPS",
                Some(display_dps(ele)),
                false,
                None,
            ),
        );
    }
    if aps > 0. && phys + ele + chaos > 0. {
        out.insert(
            0,
            PriceMod::new(
                "equipment_filters.dps",
                "Total DPS",
                Some(display_dps(phys + ele + chaos)),
                true,
                None,
            ),
        )
    }
    // A repeated stat ID is not necessarily the first displayed roll.
    // There is no verified aggregate rule here. Keep the clipboard text
    // for display in the desktop; don't send an arbitrary occurrence.
    let mut seen = HashSet::new();
    let repeated: HashSet<_> = out
        .iter()
        .filter_map(|m| (!seen.insert(m.id.clone())).then_some(m.id.clone()))
        .collect();
    out.retain(|m| !repeated.contains(&m.id));
    out
}

fn num(x: f64) -> Value {
    if x.fract() == 0. && x.abs() <= 9_007_199_254_740_991. {
        json!(x as i64)
    } else {
        json!(x)
    }
}
/// Offer mode understood by the existing trade adapter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListingStatus {
    #[default]
    InstantBuyout,
    IncludeInPerson,
    Online,
    Any,
}
impl ListingStatus {
    pub fn provider(self) -> &'static str {
        match self {
            Self::InstantBuyout => "securable",
            Self::IncludeInPerson => "available",
            Self::Online => "online",
            Self::Any => "any",
        }
    }
}
/// Exact price denomination, not a currency conversion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListingCurrency {
    #[default]
    Any,
    Chaos,
    Divine,
    Exalted,
    ExaltedDivine,
}
impl ListingCurrency {
    pub fn provider(self) -> Option<&'static str> {
        Some(match self {
            Self::Any => return None,
            Self::Chaos => "chaos",
            Self::Divine => "divine",
            Self::Exalted => "exalted",
            Self::ExaltedDivine => "exalted_divine",
        })
    }
    pub fn matches(self, currency: &str) -> bool {
        let keys: &[&str] = match self {
            Self::Any => return true,
            Self::Chaos => &["chaos", "chaos-orb"],
            Self::Divine => &["divine", "divine-orb"],
            Self::Exalted => &["exalted", "exalted-orb"],
            Self::ExaltedDivine => &["divine", "divine-orb", "exalted", "exalted-orb"],
        };
        keys.iter().any(|key| currency.eq_ignore_ascii_case(key))
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListingAge {
    #[default]
    AnyTime,
    LastDay,
    LastThreeDays,
    LastWeek,
    LastTwoWeeks,
    LastMonth,
    LastTwoMonths,
}
impl ListingAge {
    pub fn provider(self) -> Option<&'static str> {
        Some(match self {
            Self::AnyTime => return None,
            Self::LastDay => "1day",
            Self::LastThreeDays => "3days",
            Self::LastWeek => "1week",
            Self::LastTwoWeeks => "2weeks",
            Self::LastMonth => "1month",
            Self::LastTwoMonths => "2months",
        })
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ListingOptions {
    pub status: ListingStatus,
    pub currency: ListingCurrency,
    pub age: ListingAge,
    pub collapse_seller: bool,
}
impl ListingOptions {
    fn write_trade(self, envelope: &mut Value) {
        let q = &mut envelope["query"];
        q["status"]["option"] = json!(self.status.provider());
        if let Some(price) = self.currency.provider() {
            q["filters"]["trade_filters"]["filters"]["price"]["option"] = json!(price);
        }
        if let Some(indexed) = self.age.provider() {
            q["filters"]["trade_filters"]["filters"]["indexed"]["option"] = json!(indexed);
        }
        if self.collapse_seller {
            q["filters"]["trade_filters"]["filters"]["collapse"]["option"] = json!("true");
        }
    }
}

fn build(item: &Item, selected: &[Choice], exact_base: bool, in_person: bool) -> Value {
    let mut q = json!({"status":{"option":if in_person {"available"} else {"securable"}}});
    if item.unique
        && let Some(n) = item.name.as_ref().filter(|x| !x.is_empty())
    {
        q["name"] = json!(n);
        // Distinguish the base and ascended variants of the same unique. A cached reward can
        // have the unique name but no trustworthy base. Never substitute the name for a type.
        let t = market_type(item);
        if CATALOG.named_bases.contains(&format!("{n}\u{1f}{t}")) {
            q["type"] = json!(t);
        }
    } else if exact_base || item.category.is_none() || !item.rare {
        let t = market_type(item);
        // Known map/gem variants use the trade site's canonical exact name. Preserve
        // generic type + numeric filter when the variant name isn't in the local snapshot.
        let gem_tier = item
            .mods
            .iter()
            .find(|m| m.id == "misc_filters.gem_level")
            .and_then(|m| m.roll);
        let map_tier = item
            .mods
            .iter()
            .find(|m| m.id == "map_filters.map_tier")
            .and_then(|m| m.roll);
        let specific = if t.starts_with("Uncut ") && t.ends_with(" Gem") {
            gem_tier.and_then(|level| known_type(&format!("{t} (Level {level})")))
        } else if item.category.as_deref() == Some("map.waystone") && known_type(t).is_none() {
            map_tier.and_then(|tier| known_type(&format!("Waystone (Tier {tier})")))
        } else {
            None
        };
        if item.category.as_deref() != Some("map.waystone")
            || specific.is_some()
            || known_type(t).is_some()
        {
            q["type"] = json!(specific.unwrap_or(t));
        }
    }
    let mut filter = Value::Object(Map::new());
    if let Some(cat) = &item.category {
        filter["type_filters"]["filters"]["category"]["option"] = json!(cat);
    }
    if item.rare {
        filter["type_filters"]["filters"]["rarity"]["option"] =
            json!(if item.magic { "magic" } else { "rare" });
    }
    if item.unique && q.get("name").is_none() {
        filter["type_filters"]["filters"]["rarity"]["option"] = json!("unique");
    }
    let mut stats = Vec::new();
    let mut groups = Vec::new();
    for choice in selected {
        let mut range = Map::new();
        if let Some(min) = choice.min {
            range.insert("min".into(), num(min));
        }
        if let Some(max) = choice.max {
            range.insert("max".into(), num(max));
        }
        match choice.id.as_str() {
            FLAT | WEAPON_FLAT => {
                let ids = if choice.id == FLAT {
                    ATTACK_IDS
                } else {
                    WEAPON_IDS
                };
                if range.is_empty() {
                    range.insert("min".into(), json!(0.01));
                }
                let weighted: Vec<_> = ids
                    .into_iter()
                    .map(|id| json!({"id":id,"value":{"weight":1}}))
                    .collect();
                groups.push(json!({"type":"weight","value":range,"filters":weighted}));
            }
            _ => {
                if let Some((section, field)) = choice.id.split_once('.')
                    && matches!(
                        section,
                        "equipment_filters"
                            | "type_filters"
                            | "misc_filters"
                            | "map_filters"
                            | "req_filters"
                    )
                {
                    // A numeric item property without any threshold is a no-op. Unlike an
                    // affix checked without bounds, an empty property object proves nothing.
                    if section == "misc_filters"
                        && let Some((field, option)) = field.split_once(':')
                        && matches!(field, "corrupted" | "identified" | "mirrored" | "mutated")
                        && matches!(option, "true" | "false")
                    {
                        filter[section]["filters"][field]["option"] = json!(option);
                    } else if !range.is_empty() {
                        filter[section]["filters"][field] = Value::Object(range);
                    }
                } else {
                    let mut stat = json!({"id":choice.id});
                    if !range.is_empty() {
                        stat["value"] = Value::Object(range);
                    }
                    stats.push(stat);
                }
            }
        }
    }
    if filter.as_object().is_some_and(|x| !x.is_empty()) {
        q["filters"] = filter;
    }
    if !stats.is_empty() || groups.is_empty() {
        groups.insert(0, json!({"type":"and","filters":stats}));
    }
    q["stats"] = json!(groups);
    json!({"query":q,"sort":{"price":"asc"}})
}
fn link(league: &str, envelope: &Value) -> Result<String, String> {
    let query = envelope
        .get("query")
        .filter(|v| v.is_object())
        .ok_or("missing query")?;
    // Synthetic fixture IDs are never handed off as if they were GGG filters.
    if query["stats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|group| group["filters"].as_array())
        .flatten()
        .filter_map(|row| row["id"].as_str())
        .any(|id| id.contains(".demo_"))
    {
        return Err("Sample criteria cannot be sent to official trade.".into());
    }
    if league.is_empty() || league.len() > 150 {
        return Err("invalid league".into());
    }
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&serde_json::to_vec(query).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let token = URL_SAFE.encode(gz.finish().map_err(|e| e.to_string())?);
    Ok(format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}/{token}",
        utf8_percent_encode(league, PATH_SEGMENT)
    ))
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    Version,
    Parse {
        text: String,
    },
    Read {
        lines: Vec<String>,
    },
    Build {
        item: Item,
        selected: Vec<Choice>,
        exact_base: bool,
        #[serde(default)]
        in_person: bool,
        options: Option<ListingOptions>,
    },
    Link {
        league: String,
        envelope: Value,
    },
}
fn execute(request: Request) -> Result<Value, String> {
    Ok(match request {
        Request::Version => json!(env!("CARGO_PKG_VERSION")),
        Request::Parse { text } => json!(parse(&text)),
        Request::Read { lines } => json!(read_mods(lines.iter().map(String::as_str))),
        Request::Build {
            item,
            selected,
            exact_base,
            in_person,
            options,
        } => {
            let mut envelope = build(&item, &selected, exact_base, in_person);
            if let Some(options) = options {
                options.write_trade(&mut envelope);
                if (exact_base || item.unique)
                    && envelope["query"]["type"].is_string()
                    && let Some(filters) =
                        envelope["query"]["filters"]["type_filters"]["filters"].as_object_mut()
                {
                    filters.remove("category");
                }

                if item.rare {
                    envelope["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"] =
                        json!("nonunique");
                } else if item.normal && !item.unique && !item.currency {
                    envelope["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"] =
                        json!("normal");
                }
            }
            envelope
        }
        Request::Link { league, envelope } => json!(link(&league, &envelope)?),
    })
}

/// JSON (UTF-8) in, freshly allocated JSON (UTF-8) out. Free only with animori_free.
/// # Safety
/// Input must be null or a valid, zero-terminated UTF-8 buffer alive for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn animori_request(input: *const c_char) -> *mut c_char {
    let result = std::panic::catch_unwind(|| -> Result<Value, String> {
        if input.is_null() {
            return Err("null request".into());
        }
        let bytes = unsafe { CStr::from_ptr(input) }.to_bytes();
        if bytes.len() > 1_000_000 {
            return Err("request too large".into());
        }
        let request = serde_json::from_slice::<Request>(bytes).map_err(|e| e.to_string())?;
        execute(request)
    });
    let reply = match result {
        Ok(Ok(data)) => json!({"ok":true,"data":data}),
        Ok(Err(error)) => json!({"ok":false,"error":error}),
        Err(_) => json!({"ok":false,"error":"native market panic"}),
    };
    CString::new(reply.to_string())
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}
/// # Safety
/// Pointer must be null or the live result of one animori_request call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn animori_free(out: *mut c_char) {
    if !out.is_null() {
        drop(unsafe { CString::from_raw(out) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(body: &str) -> Item {
        parse(&format!(
            "Item Class: Rings\r\nRarity: Rare\r\nThunder Loop\r\nGold Ring\r\n--------\r\n{body}"
        ))
        .unwrap()
    }

    #[test]
    fn advanced_tiers_pseudos_and_verified_trade_options() {
        let i = item(
            "Item Level: 84\nQuality: +21%\n--------\nRequirements:\nLevel: 60\nDex: 65\n--------\n{ Prefix Modifier \"Stalwart\" (Tier: 2) }\n+30(25-35) to Strength\n{ Prefix Modifier \"Healthy\" (Tier: 1) }\n+100(90-110) to maximum Life\n+10% to all Elemental Resistances\n+15% to Cold Resistance (implicit)\nCorrupted",
        );
        let get = |id: &str| i.mods.iter().find(|m| m.id == id).unwrap();
        assert_eq!(get(TOTAL).roll, Some(45.0));
        assert_eq!(get("pseudo.pseudo_total_life").roll, Some(160.0));
        assert_eq!(get("req_filters.lvl").roll, Some(60.0));
        assert_eq!(get("type_filters.ilvl").roll, Some(84.0));
        let life = get("explicit.demo_life");
        assert_eq!(
            (life.tier, life.lower, life.upper),
            (Some(1), Some(90.0), Some(110.0))
        );
        let data = execute(Request::Build {
            item: i,
            selected: vec![
                Choice {
                    id: "req_filters.lvl".into(),
                    min: None,
                    max: Some(60.0),
                },
                Choice {
                    id: "misc_filters.corrupted:true".into(),
                    min: None,
                    max: None,
                },
            ],
            exact_base: true,
            in_person: false,
            options: Some(ListingOptions {
                status: ListingStatus::Online,
                currency: ListingCurrency::ExaltedDivine,
                age: ListingAge::LastTwoMonths,
                collapse_seller: true,
            }),
        })
        .unwrap();
        assert_eq!(data["query"]["status"]["option"], "online");
        assert_eq!(data["query"]["type"], "Gold Ring");
        assert!(
            data["query"]["filters"]["type_filters"]["filters"]
                .get("category")
                .is_none()
        );
        let f = &data["query"]["filters"];
        assert_eq!(f["misc_filters"]["filters"]["corrupted"]["option"], "true");
        assert_eq!(f["req_filters"]["filters"]["lvl"]["max"], 60);
        assert_eq!(
            f["trade_filters"]["filters"]["price"]["option"],
            "exalted_divine"
        );
        assert_eq!(
            f["trade_filters"]["filters"]["indexed"]["option"],
            "2months"
        );
        assert_eq!(f["trade_filters"]["filters"]["collapse"]["option"], "true");
    }

    #[test]
    fn glyph_and_category_specific_search_criteria() {
        let item=parse("Item Class: Expedition Logbooks\nRarity: Currency\nExpedition Logbook\n--------\nArea Level: 80").unwrap();
        assert!(
            item.mods
                .iter()
                .any(|m| m.id == "misc_filters.area_level" && m.roll == Some(80.0) && m.auto)
        );
        let item=parse("Item Class: Crossbows\nRarity: Rare\nExample Piece\nSiege Crossbow\n--------\nPhysical Damage: 120-140\nChaos Damage: 20-40\nAttacks per Second: 2.00").unwrap();
        assert!(
            item.mods
                .iter()
                .any(|m| m.id == "equipment_filters.dps" && m.roll == Some(320.0))
        );
    }
    #[test]
    fn read_selected_and_composite() {
        let i = item(
            "+22% to Fire Resistance (implicit)\n+45% to Fire Resistance\n+45% to Cold Resistance\n+100 to maximum Life\nAdds 1 to 31 Lightning Damage to Attacks\nAdds 10 to 20 Fire Damage to Attacks\nAdds 3 to 9 Cold Damage to Attacks",
        );
        assert_eq!(
            i.mods.iter().find(|m| m.id == TOTAL).unwrap().roll,
            Some(112.)
        );
        assert_eq!(
            i.mods.iter().find(|m| m.id == FLAT).unwrap().roll,
            Some(37.)
        );
        assert!(
            i.mods
                .iter()
                .any(|m| m.id == "explicit.demo_life" && m.roll == Some(100.))
        );
        let env = build(
            &i,
            &[
                Choice {
                    id: TOTAL.into(),
                    min: Some(90.),
                    max: None,
                },
                Choice {
                    id: FLAT.into(),
                    min: Some(37.),
                    max: Some(50.),
                },
            ],
            false,
            false,
        );
        assert_eq!(
            env["query"]["filters"]["type_filters"]["filters"]["category"]["option"],
            "accessory.ring"
        );
        assert_eq!(
            env["query"]["stats"][1]["filters"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(env["query"]["stats"][1]["value"]["min"], 37);
        let url = link("Conquerors of Wraeclast", &env).unwrap();
        assert!(url.contains("Conquerors%20of%20Wraeclast/"));
        let data = URL_SAFE.decode(url.rsplit('/').next().unwrap()).unwrap();
        let decoded: Value = serde_json::from_reader(GzDecoder::new(data.as_slice())).unwrap();
        assert_eq!(decoded, env["query"]);
    }
    #[test]
    fn weapon_dps() {
        let m = read_mods([
            "Physical Damage: 100-200 (augmented)",
            "Elemental Damage: 10-20, 30-40",
            "Attacks per Second: 2.00",
        ]);
        assert_eq!(
            m.iter()
                .find(|m| m.id == "equipment_filters.dps")
                .unwrap()
                .roll,
            Some(400.)
        );
        assert_eq!(
            m.iter()
                .find(|m| m.id == "equipment_filters.pdps")
                .unwrap()
                .roll,
            Some(300.)
        );
    }
    #[test]
    fn weapon_dps_split_elemental_and_query_preserve_actual_total() {
        let header = [
            "Physical Damage: 335–451",
            "Cold Damage: 35-53",
            "Attacks per Second: 1.38",
        ];
        let check = |m: Vec<PriceMod>| {
            let get = |id: &str| m.iter().find(|m| m.id == id).unwrap().roll.unwrap();
            let physical = get("equipment_filters.pdps");
            let total = get("equipment_filters.dps");
            assert_eq!(physical, 542.34);
            assert_eq!(total, 603.06);
            assert!((total - physical - 60.72).abs() < 1e-8);
        };
        check(read_mods(header));
        check(read_mods(
            header.into_iter().chain(["Elemental Damage: 35-53"]),
        ));
        let text = format!(
            "Item Class: Crossbows\nRarity: Rare\nExample Crossbow\nExtravagant Crossbow\n--------\n{}\n--------\nAdds 35 to 53 Cold Damage",
            header.join("\n")
        );
        let item = request(json!({"op":"parse","text":text})).unwrap();
        let total = item["Mods"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["Id"] == "equipment_filters.dps")
            .unwrap()["Roll"]
            .clone();
        let q = request(json!({"op":"build","item":item,"selected":[{"Id":"equipment_filters.dps","Min":total}],"exact_base":false,"in_person":false})).unwrap();
        assert_eq!(
            q["query"]["filters"]["equipment_filters"]["filters"]["dps"]["min"],
            603.06
        );
    }
    #[test]
    fn search_uses_official_base_variants_and_property_groups() {
        let superior =
            parse("Item Class: Rings\nRarity: Normal\nSuperior Gold Ring\n--------\nQuality: +20%")
                .unwrap();
        assert_eq!(
            build(&superior, &[], true, false)["query"]["type"],
            "Gold Ring"
        );
        let waystone = parse("Item Class: Waystones\nRarity: Magic\nAbundant Waystone (Tier 15) of the Foe\n--------\nWaystone Tier: 15").unwrap();
        assert_eq!(waystone.base, "Waystone (Tier 15)");
        let query = build(
            &waystone,
            &[Choice {
                id: "map_filters.map_tier".into(),
                min: Some(15.),
                max: Some(15.),
            }],
            false,
            false,
        );
        assert_eq!(
            query["query"]["filters"]["map_filters"]["filters"]["map_tier"]["min"],
            15
        );
        assert_eq!(
            query["query"]["filters"]["type_filters"]["filters"]["category"]["option"],
            "map.waystone"
        );
        assert_eq!(
            build(&waystone, &[], true, false)["query"]["type"],
            "Waystone (Tier 15)"
        );
        let gem =
            parse("Item Class: Uncut Gems\nRarity: Currency\nUncut Skill Gem\n--------\nLevel: 19")
                .unwrap();
        assert_eq!(
            build(&gem, &[], true, false)["query"]["type"],
            "Uncut Skill Gem (Level 19)"
        );
        assert!(
            gem.mods
                .iter()
                .any(|x| x.id == "misc_filters.gem_level" && x.roll == Some(19.))
        );
        let unique = parse(
            "Item Class: Shields\nRarity: Unique\nDemo Sentinel\nRunemastered Demo Tower\n--------",
        )
        .unwrap();
        let query = build(&unique, &[], true, false);
        assert_eq!(query["query"]["name"], "Demo Sentinel");
        assert_eq!(query["query"]["type"], "Runemastered Demo Tower");
        let cached = Item {
            base: "Demo Sentinel".into(),
            ..unique
        };
        assert!(
            build(&cached, &[], true, false)["query"]
                .get("type")
                .is_none()
        );
        let spare = build(
            &superior,
            &[Choice {
                id: "type_filters.quality".into(),
                min: None,
                max: None,
            }],
            true,
            false,
        );
        assert!(
            spare["query"]["filters"]["type_filters"]["filters"]
                .get("quality")
                .is_none()
        );
    }
    #[test]
    fn unnamed_diamond_search_is_unique_and_exact_base() {
        let diamond =
            parse("Item Class: Jewels\nRarity: Unique\nDiamond\n--------\nUnidentified").unwrap();
        assert!(diamond.unidentified);
        let names = unique_names_for_base(&diamond.base);
        assert!(names.contains(&"Demo Splinter") && names.contains(&"Demo Prism"));
        assert!(!names.contains(&"Demo Other"));
        let q = build(&diamond, &[], true, false);
        assert_eq!(q["query"]["type"], "Diamond");
        assert_eq!(
            q["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],
            "unique"
        );
        assert!(q["query"]["name"].is_null());
        let named = Item {
            name: Some("Demo Splinter".into()),
            ..diamond
        };
        let q = build(&named, &[], true, false);
        assert_eq!(q["query"]["name"], "Demo Splinter");
        assert_eq!(q["query"]["type"], "Diamond");
    }

    #[test]
    fn blocked_hit_stat_preserves_max_only() {
        let shield = parse("Item Class: Shields\nRarity: Unique\nSvalinn\nCrucible Tower Shield\n--------\nYou take 2% of damage from Blocked Hits").unwrap();
        let f = shield.mods.iter().find(|m| m.roll == Some(2.)).unwrap();
        assert_eq!(f.id, "explicit.demo_blocked");
        let q = build(
            &shield,
            &[Choice {
                id: f.id.clone(),
                min: None,
                max: Some(2.0),
            }],
            true,
            false,
        );
        let v = &q["query"]["stats"][0]["filters"][0]["value"];
        assert!(v["min"].is_null());
        assert_eq!(v["max"].as_f64(), Some(2.0));
    }

    #[test]
    fn bad_input_unique_and_currency() {
        assert!(parse("stale clipboard").is_none());
        let unique =
            parse("Item Class: Belts\nRarity: Unique\nHeadhunter\nHeavy Belt\n--------").unwrap();
        let currency=parse("Item Class: Stackable Currency\nRarity: Currency\nDivine Orb\n--------\nStack Size: 2/10").unwrap();
        assert_eq!(
            build(&unique, &[], true, false)["query"]["name"],
            "Headhunter"
        );
        assert!(currency.currency);
        assert_eq!(
            build(&currency, &[], true, false)["query"]["type"],
            "Divine Orb"
        );
    }
}

pub fn request(input: Value) -> Result<Value, String> {
    execute(serde_json::from_value(input).map_err(|e| e.to_string())?)
}
#[cfg(test)]
#[test]
fn source_fixture_filters_are_never_sent_to_official_trade() {
    let criteria = json!({"query":{"stats":[{"type":"and","filters":[{"id":"explicit.demo_life","value":{"min":60}}]}]}});
    assert!(link("Preview", &criteria).is_err());
    let no_stat = json!({"query":{"name":"Manual Example","stats":[{"type":"and","filters":[]}]}});
    assert!(
        link("Preview", &no_stat)
            .unwrap()
            .starts_with("https://www.pathofexile.com/trade2/search/poe2/")
    );
}
