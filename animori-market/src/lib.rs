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
mod unique_stats;
mod unique_proof;
mod catalog_shape;
mod resistance;

pub const TOTAL: &str = "pseudo.pseudo_total_elemental_resistance";
const FLAT: &str = "sum.elemental_attacks";
const WEAPON_FLAT: &str = "sum.elemental_local";
const ATTACK_IDS: &[&str] = &[
    "explicit.stat_1573130764",
    "explicit.stat_4067062424",
    "explicit.stat_1754445556",
    "implicit.stat_1573130764",
    "implicit.stat_1754445556",
    "fractured.stat_1754445556",
    "fractured.stat_4067062424",
    "fractured.stat_1573130764",
    "rune.stat_1573130764",
    "desecrated.stat_1754445556",
    "desecrated.stat_1573130764",
    "desecrated.stat_4067062424",
];
pub fn attack_component(id:&str)->bool {ATTACK_IDS.contains(&id)}
const WEAPON_IDS: &[&str] = &[
    "explicit.stat_709508406",
    "explicit.stat_1037193709",
    "explicit.stat_3336890334",
    "fractured.stat_1037193709",
    "fractured.stat_3336890334",
    "fractured.stat_709508406",
    "crafted.stat_1037193709",
    "crafted.stat_709508406",
    "crafted.stat_3336890334",
    "enchant.stat_3336890334",
    "enchant.stat_1037193709",
    "enchant.stat_709508406",
    "rune.stat_3336890334",
    "rune.stat_1037193709",
    "rune.stat_709508406",
    "desecrated.stat_3336890334",
    "desecrated.stat_709508406",
    "desecrated.stat_1037193709",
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

fn trade_key(s:&str)->String {
    use std::fmt::Write;
    let digest=ring::digest::digest(&ring::digest::SHA256,s.as_bytes());
    let mut key=String::with_capacity(32);
    for b in &digest.as_ref()[..16] {write!(&mut key,"{b:02x}").unwrap();}
    key
}
struct Catalog {
    data:Vec<(String,String,Vec<Option<f64>>,String)>,
    bases: Vec<(String, String)>,
    types: HashMap<String, String>,
    named_bases: HashSet<String>,
    ids: HashMap<String, Option<String>>,
    scope_ids: HashMap<String, HashSet<String>>,
    captions: HashMap<String, String>,
}
static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    type IndexRow=(String,String,String,String,Vec<Option<f64>>,String);
    let (types,pairs,rows):(Vec<String>,Vec<String>,Vec<IndexRow>) =
        serde_json::from_reader(GzDecoder::new(&include_bytes!("trade-keys.gz")[..]))
            .expect("public trading identifiers");
    let mut c = Catalog {
        data:Vec::new(),
        bases: Vec::new(),
        types: HashMap::new(),
        named_bases: HashSet::new(),
        ids: HashMap::new(),
        scope_ids: HashMap::new(),
        captions: HashMap::new(),
    };
    for line in types {
        c.types.insert(line.to_lowercase(), line.clone());
        c.bases.push((format!(" {} ", line.to_lowercase()), line));
    }
    c.named_bases.extend(pairs.into_iter().filter(|s|
        s.split_once('\u{1f}').is_some_and(|(n,b)|n!="INCOMPLETE" && !n.is_empty() && !b.is_empty())));
    for (id,key,plain,fixed,slots,multi) in rows {
        if !fixed.is_empty() || !multi.is_empty() {c.data.push((id.clone(),fixed,slots,multi));}
        c.scope_ids.entry(if plain.is_empty(){key.clone()}else{plain}).or_default().insert(id.clone());
        c.captions.entry(id.clone()).or_insert_with(||key.clone());
        c.ids
            .entry(key)
            .and_modify(|known| {
                if known.as_ref() != Some(&id) {
                    *known = None;
                }
            })
            .or_insert_with(|| Some(id.clone()));

    }
    c.bases.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    c
});

/// Exact public identifier, with no nearest-name or base-only fallback.
pub fn exact_reward_key(code:[u8;8])->Option<&'static str>{
    static LOOKUP:LazyLock<HashMap<[u8;8],Option<&'static str>>>=LazyLock::new(||{
        let mut out=HashMap::<[u8;8],Option<&'static str>>::new();
        for s in CATALOG.types.values().map(String::as_str).chain(CATALOG.named_bases.iter().filter_map(|s|s.split_once('\u{1f}').map(|v|v.0))){
            if s.is_empty()||s=="INCOMPLETE"{continue}
            let code=ring::digest::digest(&ring::digest::SHA256,s.as_bytes()).as_ref()[..8].try_into().unwrap();
            out.entry(code).and_modify(|v|if *v!=Some(s){*v=None}).or_insert(Some(s));
        }
        out
    });
    LOOKUP.get(&code).copied().flatten()
}
/// Within the geometric bounds of a Remnant only.
pub fn expedition_name(text:&str)->Option<&'static str>{
    reward_name(text).or_else(|| CATALOG.types.get(&text.trim().to_lowercase()).map(String::as_str))
}
pub fn reward_name(text:&str)->Option<&'static str>{
    let raw=text.trim();
    if let Some(name)=exact_unique_label(raw){return Some(name)}
    let name=CATALOG.types.get(&raw.to_lowercase())?.as_str();
    (name.starts_with("Omen of ")||name.ends_with(" Orb")||name.starts_with("Orb of ")||
        matches!(name,"Mirror of Kalandra"|"Chaos Shard"|"Exalted Shard"|"Regal Shard"|"Scroll of Wisdom"|"Vaal Shard"|"Artificer's Shard"|"Armourer's Scrap"|"Blacksmith's Whetstone"|"Arcanist's Etcher"|"Gemcutter's Prism"|"Glassblower's Bauble"|"Adaptive Alloy"|"Ancient Collarbone")).then_some(name)
}
pub fn exact_unique_label(text:&str)->Option<&'static str>{
    static NAMES:LazyLock<HashSet<&'static str>>=LazyLock::new(|| CATALOG.named_bases.iter()
        .filter_map(|s|s.split_once('\x1f').map(|v|v.0)).filter(|s|*s!="INCOMPLETE").collect());
    NAMES.get(text.trim()).copied()
}
/// An icon or a single row in the current economy must never decide between
/// multiple possible ordinary bases of the same named unique.
pub fn ordinary_unique_base(name:&str)->Option<&'static str>{
    static BASES:LazyLock<HashMap<&'static str,Option<&'static str>>>=LazyLock::new(||{
        let mut out=HashMap::new();
        for s in &CATALOG.named_bases {
            let Some((n,b))=s.split_once('\u{1f}')else{continue};
            if ["Runeforged ","Runemastered ","Replica "].iter().any(|p|b.starts_with(p)){continue}
            out.entry(n).and_modify(|prev|*prev=None).or_insert(Some(b));
        }
        out
    });
    BASES.get(name).copied().flatten()
}
pub fn unique_names_for_base(base: &str) -> Vec<&'static str> {
    let mut names: Vec<_> = CATALOG.named_bases.iter().filter_map(|entry| {
        let (name, ty) = entry.split_once('\u{1f}')?;
        ty.eq_ignore_ascii_case(base).then_some(name)
    }).collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// Exact identity only: an upgrade sharing a name with its ordinary base is
/// a separate member, not proof for another base or for the item's modifiers.
pub fn unique_pair_in_index(name: &str, base: &str) -> bool {
    let base = known_type(base).unwrap_or(base);
    CATALOG.named_bases.contains(&format!("{name}\u{1f}{base}"))
}

// The advanced clipboard may place source metadata in a dedicated header
// instead of repeating the parenthesized tag on the value line. Only use
// known labels; a new or translated header is not evidence for another ID.
fn clipboard_modifier_group(raw: &str) -> Option<&'static str> {
    if !raw.ends_with('}') { return None; }
    let body = raw.strip_prefix('{')?.strip_suffix('}')?.trim();
    [
        ("Implicit Modifier","implicit"),("Prefix Modifier","explicit"),
        ("Suffix Modifier","explicit"),("Unique Modifier","explicit"),
        ("Explicit Modifier","explicit"),("Rune Modifier","rune"),
        ("Enchant Modifier","enchant"),("Desecrated Modifier","desecrated"),
        ("Fractured Modifier","fractured"),("Crafted Modifier","crafted"),
        ("Fractured Prefix Modifier","fractured"),("Fractured Suffix Modifier","fractured"),
        ("Crafted Prefix Modifier","crafted"),("Crafted Suffix Modifier","crafted"),
    ].into_iter().find_map(|(prefix,kind)| {
        let rest=body.strip_prefix(prefix)?;
        (rest.is_empty() || rest.starts_with([' ', '\t', ':', '—', '–', '-'])).then_some(kind)
    })
}
fn unqualified_scope(s: &str) -> &str {
    [" (local)"," (global)"," (на предмете)"," (глобальный)"]
        .into_iter().find_map(|suffix|s.strip_suffix(suffix)).unwrap_or(s)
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
    #[serde(default, skip_serializing_if = "is_false")]
    explicitly_untradeable: bool,
    #[serde(default)]
    mods: Vec<PriceMod>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blocked_mods: Vec<BlockedMod>,
}
fn is_false(v: &bool) -> bool { !v }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
enum BlockReason { Ambiguous, UnknownClass, UnverifiedScope, Duplicate, UnknownSource, UnverifiedVariant }
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all="PascalCase")]
struct BlockedMod { actual: String, reason: BlockReason }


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
            "daggers" | "кинжалы" => "weapon.dagger",
            "claws" => "weapon.claw", "flails" => "weapon.flail",
            "fishing rods" => "weapon.rod", "traps" => "weapon.trap",
            "relics" | "sanctum relics" | "реликвии" => "sanctum.relic",
            "map fragments" => "map.fragment", "breachstones" => "map.breachstone",
            "ultimatums" | "inscribed ultimatums" => "map.ultimatum",
            "trial coins" | "baryas" => "map.barya", "pinnacle keys" => "map.bosskey",
            "divination cards" => "card", "omens" => "currency.omen",
            "runes" => "currency.rune", "soul cores" => "currency.soulcore",
            "idols" => "currency.idol", "socketables" | "augments" => "currency.socketable",
            "jewels" | "самоцветы" => "jewel",
            "waystones" | "путевые камни" => "map.waystone",
            "tablets" | "precursor tablets" | "планшеты" => "map.tablet",
            "logbooks" | "expedition logbooks" | "журналы экспедиций" => {
                "map.logbook"
            }
            "skill gems" | "камни умений" => "gem.activegem",
            "support gems" | "lineage support gems" | "камни поддержки" => "gem.supportgem",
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
        .any(|s| matches!(*s, "Corrupted" | "Double Corrupted" | "Осквернено" | "Осквернён" | "Осквернённый"));
    let unidentified = rest.contains(&"Unidentified");
    // A missing trade identity says nothing about tradability. Trust only
    // an explicit, whole-line item restriction from the copied tooltip.
    let explicitly_untradeable = rest.iter().any(|s| matches!(*s,"Untradeable" | "Cannot be traded"));
    let proven_unique_source = unique && !unidentified
        && !rest.iter().any(|s| *s == "Cultivated Vaal Unique" || s.starts_with("{ Vaal Unique Modifier"));
    let identity = match heading.as_slice() {
        [n, b] if proven_unique_source => Some((*n, *b)),
        _ => None,
    };
    let (mut mods,blocked_mods) = read_mods_with_item(rest.iter().copied(), identity, cat.as_deref(), unique);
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
        let status = if rest.contains(&"Not Cultivated Vaal Unique") { Some(false) }
        else if rest.contains(&"Cultivated Vaal Unique") || rest.iter().any(|r| r.starts_with("{ Vaal Unique Modifier")) { Some(true) }
        else { None };
        if let Some(cultivated) = status {
            mods.push(PriceMod::new(
                if cultivated { "misc_filters.mutated:true" } else { "misc_filters.mutated:false" },
                if cultivated { "Cultivated Vaal Unique" } else { "Not Cultivated Vaal Unique" },
                None, false, None,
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
        explicitly_untradeable,
        mods,
        blocked_mods,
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
    read_mods_with_item(lines, None, None, false).0
}
#[derive(Clone,Copy)]
enum LocalScope { Weapon, Armour, Shield, Sceptre, Belt, Critical }
impl LocalScope {
    fn applies(self,category:&str) -> Option<bool> {
        let armour=matches!(category,"armour.chest"|"armour.boots"|"armour.gloves"|"armour.helmet"|"armour.shield"|"armour.buckler"|"armour.focus");
        Some(match self {
            Self::Weapon => category.starts_with("weapon."),
            Self::Belt => category=="accessory.belt",
            Self::Sceptre => category=="weapon.sceptre",
            Self::Critical if matches!(category,"weapon.sceptre"|"weapon.wand"|"weapon.staff"|"weapon.rod")=>return None,
            Self::Critical=>category.starts_with("weapon."),
            Self::Armour => armour,
            Self::Shield if matches!(category,"armour.shield"|"armour.buckler") => true,
            Self::Shield if armour => return None, // armour without intrinsic Block
            Self::Shield => false,
        })
    }
}

// Exact verified rules confirmed against the trade stat crosswalk. Resolve
// only against a supplied catalog; never rewrite a namespace or assume a collision has
// the same class rule. Unreviewed conflicts are intentionally unavailable.
fn stat_id(kind:&str,key:&str,category:Option<&str>) -> Result<Option<&'static str>,BlockReason> {
    let lookup=|caption:&str| CATALOG.ids.get(&trade_key(&format!("{kind}|{caption}")));
    let lookup_result=lookup(key);
    let same_label_collision=lookup_result.is_some_and(Option::is_none);
    let exact=lookup_result.and_then(|x|x.as_deref());
    let ordinary=|| if same_label_collision {Err(BlockReason::Ambiguous)} else {Ok(exact)};
    if unqualified_scope(key)!=key {return ordinary();}
    let candidates=CATALOG.scope_ids.get(&trade_key(&format!("{kind}|{key}")));
    let Some(candidates)=candidates.filter(|ids|ids.len()>1) else {return ordinary();};
    let scope_rule = [
        (LocalScope::Critical,"stat_2375316951","stat_587431675"),
        (LocalScope::Sceptre,"stat_3984865854","stat_1416406066"),
        (LocalScope::Belt,"stat_2582079000","stat_1416292992"),
        (LocalScope::Weapon,"stat_210067635","stat_681332047"),
        (LocalScope::Weapon,"stat_691932474","stat_803737631"),
        // Exact trade IDs of the game stats base_all_attributes (weapon)
        // and additional_all_attributes (non-weapon). Same visible text.
        (LocalScope::Weapon,"stat_2897413282","stat_1379411836"),
        (LocalScope::Armour,"stat_3484657501","stat_809229260"),
        (LocalScope::Armour,"stat_53045048","stat_2144192055"),
        (LocalScope::Armour,"stat_4052037485","stat_3489782002"),
        (LocalScope::Armour,"stat_1062208444","stat_2866361420"),
        (LocalScope::Armour,"stat_124859000","stat_2106365538"),
        (LocalScope::Shield,"stat_2481353198","stat_4147897060"),
    ].into_iter().find(|(_,a,b)| {
        candidates.iter().any(|x|x.split_once('.').is_some_and(|(_,h)|h==*a))
            && candidates.iter().any(|x|x.split_once('.').is_some_and(|(_,h)|h==*b))
    });
    let Some((scope,local,global))=scope_rule else {
        return Err(if same_label_collision {BlockReason::Ambiguous} else {BlockReason::UnverifiedScope});
    };
    let is_local=scope.applies(category.ok_or(BlockReason::UnknownClass)?)
        .ok_or(BlockReason::UnverifiedScope)?;
    let (wanted,other)=if is_local {(local,global)}else{(global,local)};
    // Reject a third candidate even for an otherwise-known phrase.
    if candidates.iter().any(|id| !id.split_once('.').is_some_and(|(k,h)|k==kind && (h==wanted||h==other))) {
        return Err(BlockReason::Ambiguous);
    }
    let matching=candidates.iter().find(|id|id.split_once('.').is_some_and(|(_,hash)|hash==wanted));
    matching.map(|id|Some(id.as_str())).ok_or(BlockReason::UnverifiedScope)
}

const MAY_AFFECT_ATTRIBUTES: u8 = 1;
const MAY_AFFECT_RESISTS: u8 = 2;
const MAY_AFFECT_LIFE: u8 = 4;
const MAY_AFFECT_MANA: u8 = 8;
const MAY_AFFECT_ES: u8 = 16;

fn aggregate_component(key: &str) -> u8 {
    match key {
        "# to all attributes" | "# to strength" | "# to dexterity" | "# to intelligence"
        | "# to strength and dexterity" | "# to strength and intelligence" | "# to dexterity and intelligence" => MAY_AFFECT_ATTRIBUTES,
        "#% to all resistances" | "#% to all elemental resistances"
        | "#% to fire resistance" | "#% to cold resistance" | "#% to lightning resistance" | "#% to chaos resistance"
        | "#% to fire and cold resistances" | "#% to fire and lightning resistances" | "#% to cold and lightning resistances"
        | "#% to fire and chaos resistances" | "#% to cold and chaos resistances" | "#% to lightning and chaos resistances" => MAY_AFFECT_RESISTS,
        "# to maximum life" => MAY_AFFECT_LIFE,
        "# to maximum mana" => MAY_AFFECT_MANA,
        "# to maximum energy shield" => MAY_AFFECT_ES,
        _ => 0,
    }
}

fn read_mods_with_item<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    identity: Option<(&str, &str)>,
    category: Option<&str>,
    suppress_partial_unique_pseudos: bool,
) -> (Vec<PriceMod>, Vec<BlockedMod>) {
    let mut out = Vec::new();
    let mut blocked = Vec::new();
    let (mut phys, mut aps, mut chaos) = (0.0, 0.0, 0.0);
    let mut res = [0.0_f64; 4];
    let mut attr = [0.0_f64; 3];
    let (mut life, mut mana, mut es) = (0.0, 0.0, 0.0);
    let mut in_requires = false;
    let mut advanced_tier = None;
    let mut aggregate_elemental = None;
    let mut elemental_by_type = [0.0; 3];
    let mut side = None;
    let mut source_group = None;
    let mut unknown_header = false;
    let mut incomplete = 0_u8;
    let mut aggregate_ids = HashMap::<String, u8>::new();
    let lines:Vec<_>=lines.into_iter().collect();
    let gear_res=(!suppress_partial_unique_pseudos && category.is_some_and(|c|c.starts_with("accessory.")||c.starts_with("armour.")||c.starts_with("weapon.")))
        .then(||resistance::sum(&lines));
    let joined=catalog_shape::join(lines);
    for (line_index,raw) in joined.iter().enumerate() {
        let raw = raw.trim();
        if raw.starts_with("----") {
            in_requires = false;
            advanced_tier = None;
            side = None;
            source_group = None;
            unknown_header = false;
            continue;
        }
        if raw.starts_with('{') {
            source_group = clipboard_modifier_group(raw);
            unknown_header = source_group.is_none();
            side = if raw.contains("Prefix Modifier") {Some("P")}
                else if raw.contains("Suffix Modifier") {Some("S")} else {None};
            advanced_tier = raw
                .split_once("Tier:")
                .and_then(|(_, s)| numbers(s).next())
                .and_then(|v| (v > 0.0 && v <= 25.0).then_some(v as u32));
            continue;
        }
        if raw.is_empty() || raw.len() > 1200 {
            continue;
        }
        let tag = TAG
            .captures(raw)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_lowercase());
        let uncertain_source = unknown_header && tag.is_none();
        let inferred_skill=tag.is_none() && source_group.is_none() && !unknown_header
            && (raw.starts_with("Grants Skill:") || raw.starts_with("Дарует умение:"));
        let kind = match tag.as_deref().or(source_group).unwrap_or(if inferred_skill {"skill"} else {"explicit"}) {
            "собственное" => "implicit",
            "зачарование" => "enchant",
            "руна" => "rune",
            "расколотый" => "fractured",
            "осквернённое" => "desecrated",
            "создано" => "crafted",
            x => x,
        };
        let uncertain_source=uncertain_source || source_group.is_some_and(|hint|matches!(hint,"implicit"|"rune"|"fractured"|"desecrated"|"enchant"|"crafted")&&hint!=kind);
        // A colon does not always mark a property. Keep known full affixes
        // such as Snakepit's slot-specific lines on the modifier path, but
        // don't reinterpret arbitrary unfamiliar headings or properties.
        let split = split_header(raw).filter(|_| {
            let cut = TAG.replace(raw, "");
            let advanced = ROLL_RANGE.replace_all(&cut, "$1");
            let visible = RANGE.replace_all(&advanced, "$1");
            let mask = normalize(&NUMBER.replace_all(&visible, "#"));
            if CATALOG.ids.contains_key(&trade_key(&format!("{kind}|{mask}"))) ||
                CATALOG.ids.contains_key(&trade_key(&format!("{kind}|{}",normalize(&visible)))) ||
                matches!(catalog_shape::literal(kind,&mask,&visible,identity),Ok(Some(_))) {
                return false;
            }
            !identity.is_some_and(|(name, base)| {
                let cut = TAG.replace(raw, "");
                let advanced = ROLL_RANGE.replace_all(&cut, "$1");
                let visible = RANGE.replace_all(&advanced, "$1");
                let caption = normalize(&NUMBER.replace_all(&visible, "#"));
                unique_stats::exact(name, base, kind, &caption, &visible).is_some()
            })
        });
        if let Some((prop, val)) = split {
            if matches!(prop, "Requirements" | "Requires") && val.is_empty() {
                in_requires = true;
                continue;
            }
            let socket_list = val.strip_suffix(" (augmented)").unwrap_or(val).trim();
            if prop == "Sockets" && !socket_list.is_empty() && socket_list.split_whitespace().all(|slot|slot == "S") {
                let n = socket_list.split_whitespace().count();
                if (1..=6).contains(&n) {
                    out.push(PriceMod::new("equipment_filters.rune_sockets", "Rune sockets", Some(n as f64), n>=3, Some(raw)));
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
                "Runic Ward" => ("equipment_filters.ward","Runic ward"),
                "Total Augment Sockets" => ("equipment_filters.total_augment_sockets","Total augment sockets"),
                "Augmentable Sockets" => ("equipment_filters.rune_sockets","Augmentable sockets"),
                "Pack Size" | "Waystone Packsize" => ("map_filters.map_packsize","Pack size"),
                "Monster Effectiveness" => ("map_filters.map_magic_monsters","Monster effectiveness"),
                "Monster Rarity" => ("map_filters.map_rare_monsters","Monster rarity"),
                "Revives" | "Waystone Revives" => ("map_filters.map_revives","Revives"),
                "Waystone Drop Chance" => ("map_filters.map_bonus","Waystone drop chance"),
                "Waystone IIR" => ("map_filters.map_iir","Waystone item rarity"),
                "Sacred Water" => ("misc_filters.sanctum_gold","Sacred water"),
                "Unidentified Tier" => ("misc_filters.unidentified_tier","Unidentified tier"),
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
        let cut = TAG.replace(raw, "");
        let advanced = ROLL_RANGE.replace_all(&cut, "$1");
        let clean = RANGE.replace_all(&advanced, "$1");
        let normalized = normalize(&NUMBER.replace_all(&clean, "#"));
        let (key, negate) = match normalized.as_str() {
            "#% reduced rarity of items found" => ("#% increased rarity of items found", true),
            "#% reduced attack speed" => ("#% increased attack speed", true),
            "#% reduced attack speed (local)" => ("#% increased attack speed (local)", true),
            "parried lasts for an additional # seconds" => ("parried lasts for an additional # second", false),
            key => (key,false),
        };
        let affects = if suppress_partial_unique_pseudos {aggregate_component(key)} else {0};
        if uncertain_source {
            incomplete |= affects;
            blocked.push(BlockedMod{actual:raw.into(),reason:BlockReason::UnknownSource});
            continue;
        }
        // For this exact unique, base_spirit_from_equipment is documented in
        // the item data and keyed by this exact ID in the static trade metadata.
        // For unknowns and every other item, leave ambiguous IDs unresolved.
        const EQUIPMENT_SPIRIT: &str = "explicit.stat_3981240776";
        let ventor_spirit = (identity==Some(("Ventor's Gamble","Gold Ring")) && kind=="explicit" && key=="# to spirit"
            && CATALOG.captions.get(EQUIPMENT_SPIRIT).is_some_and(|s| *s==trade_key(&format!("{kind}|{key}"))))
            .then_some(EQUIPMENT_SPIRIT);
        let verified = identity.and_then(|(name, base)| {
            unique_stats::exact(name, base, kind, key, &clean)
                .or_else(|| (key != normalized).then(|| unique_stats::exact(name, base, kind, &normalized, &clean)).flatten())
        });
        let resolution = verified.map_or_else(|| {
            if let Some((id,rolls))=catalog_shape::literal(kind,key,&clean,identity)? {
                return Ok((Some(id),Some(rolls)));
            }
            if category==Some("jewel") && key=="recover #% of maximum mana on kill" {
                let jewel_key=format!("{kind}|{key} (jewel)");
                let jewel=CATALOG.ids.get(&trade_key(&jewel_key)).and_then(|v|v.as_deref());
                if jewel.is_some_and(|id|id.ends_with(".stat_1604736568")) {return Ok((jewel,None));}
                return Err(BlockReason::UnverifiedScope);
            }
            let checked=identity.and_then(|pair|unique_proof::exact(pair,kind,key)
                .or_else(||unique_proof::legacy_keystone(pair,kind,key,&joined,line_index)));
            checked.or(ventor_spirit).map_or_else(||stat_id(kind,key,category),|id|Ok(Some(id))).map(|id| (id, None))
        }, |proof| proof.map(|m| (Some(m.id), m.rolls)));
        let (id, proved_rolls) = match resolution {
            Ok((Some(id), rolls))=>(id, rolls),
            Ok((None, _))=>{
                incomplete |= affects;
                continue;
            },
            Err(reason)=>{
                incomplete |= affects;
                blocked.push(BlockedMod{actual:raw.into(),reason});
                continue;
            }
        };
        let nums: Vec<_> = proved_rolls.unwrap_or_else(|| numbers(&clean).collect())
            .into_iter().map(|n|if negate {-n}else{n}).collect();
        let roll = match nums.as_slice() {
            [n] => Some(*n),
            [a, b] if key.contains("# to #") || key.contains("от # до #") => {
                Some((a + b) / 2.0)
            }
            _ => None,
        };
        if affects != 0 {
            if roll.is_none() || aggregate_ids.insert(id.into(), affects).is_some() {
                // Avoid showing or sending a misleading partial pseudo when a
                // source is unclear or the same provider predicate is repeated.
                incomplete |= affects;
            }
        }
        // A recognized stat contributes to a pseudo only if its exact normalized
        // phrase is one of the fixed components, never via a substring guess.
        if let Some(v) = roll {
            let resist = match key {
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
            let attributes = match key {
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
            match key {
                "# to maximum life" => life += v,
                "# to maximum mana" => mana += v,
                "# to maximum energy shield" => es += v,
                _ => (),
            }
        }
        // Render the line actually copied. No game descriptions stored in the index.
        let caption_source = NUMBER.replace_all(&clean,"#");
        let template=caption_source.as_ref();
        let cap = CAPTION_RANGE.replace_all(template, "");
        let cap = CAPTION_HEAD.replace(&cap, "");
        let cap = cap.trim();
        let mut chars = cap.chars();
        let cap = chars
            .next()
            .map(|ch| ch.to_uppercase().collect::<String>() + chars.as_str())
            .unwrap_or_else(|| template.into());
        let cap=cap.split_whitespace().collect::<Vec<_>>().join(" ");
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
                    let range = if negate {(-max,-min)}else{(min,max)};
                    (min <= max).then_some(range)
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
        // Refuse an aggregate when a repeated input ID would itself be
        // rejected below. A genuine implicit and explicit have distinct IDs.
        let mut unique = HashSet::new();
        if out.iter().filter(|m|keys.contains(&m.id.as_str())).any(|m|!unique.insert(m.id.as_str())) {
            continue;
        }
        let sum = out
            .iter()
            .filter(|m| keys.contains(&m.id.as_str()))
            .filter_map(|m| m.roll)
            .sum::<f64>();
        if sum > 0. {
            out.insert(0, PriceMod::new(id, caption, Some(sum), id == FLAT, None))
        }
    }
    // A known direct component was not proved. Do not show the remaining
    // subtotal as if it represented the complete selected item's attributes.
    if let Some(aggregate)=gear_res {res=aggregate;}
    if incomplete & MAY_AFFECT_RESISTS != 0 { res = [0.; 4]; }
    if incomplete & MAY_AFFECT_ATTRIBUTES != 0 { attr = [0.; 3]; }
    if incomplete & (MAY_AFFECT_ATTRIBUTES | MAY_AFFECT_LIFE) != 0 { life = 0.; }
    if incomplete & (MAY_AFFECT_ATTRIBUTES | MAY_AFFECT_MANA) != 0 { mana = 0.; }
    if incomplete & MAY_AFFECT_ES != 0 { es = 0.; }
    for (id, label, v, enabled) in [
        (
            TOTAL,
            "Total elemental resistance (sum)",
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
        ("pseudo.pseudo_total_attributes", "Total to Attributes", attr.iter().sum::<f64>(), false),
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
    // Advanced copies can print both the socket list and its numeric
    // property. Equivalent statements agree. A conflict remains blocked.
    let mut socket_counts = HashSet::new();
    out.retain(|m| m.id != "equipment_filters.rune_sockets"
        || socket_counts.insert(m.roll.map(f64::to_bits)));
    // A repeated stat ID is not necessarily the first displayed roll.
    // There is no verified aggregate rule here. Keep the clipboard text
    // for display in the desktop; don't send an arbitrary occurrence.
    let mut seen = HashSet::new();
    let repeated: HashSet<_> = out.iter().filter_map(|m| {
        (!seen.insert(m.id.clone())).then_some(m.id.clone())
    }).collect();
    out.retain(|m| {
        if !repeated.contains(&m.id) { return true; }
        if let Some(actual)=&m.actual {
            blocked.push(BlockedMod{actual:actual.clone(),reason:BlockReason::Duplicate});
        }
        false
    });
    (out,blocked)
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

/// User-initiated official browser fallback, without app-selected stats.
/// Preserve the full copied name and base even when our snapshot does not
/// recognize the pair; never silently widen to all versions of the same name.
pub fn unique_identity_query(name: &str, base: &str, options: ListingOptions) -> Result<Value, String> {
    let safe = |s: &str| !s.is_empty() && s.len() <= 160 && s.trim() == s
        && !s.chars().any(char::is_control);
    if !safe(name) || !safe(base) || name.eq_ignore_ascii_case(base) {
        return Err("A complete unique name and base are needed.".into());
    }
    let canonical = known_type(base).filter(|&t| unique_pair_in_index(name, t)).unwrap_or(base);
    let mut q = json!({"query":{"name":name, "type":canonical,
        "stats":[{"type":"and","filters":[]}]}, "sort":{"price":"asc"}});
    options.write_trade(&mut q);
    Ok(q)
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
        if unique_pair_in_index(n,t) {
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
fn prune_filters(query:&mut Value){
    if let Some(filters)=query.get_mut("filters").and_then(Value::as_object_mut) {
        filters.retain(|_,group|group["filters"].as_object().is_some_and(|o|!o.is_empty()));
        if filters.is_empty(){query.as_object_mut().unwrap().remove("filters");}
    }
}
fn link(league: &str, envelope: &Value) -> Result<String, String> {
    let query = envelope
        .get("query")
        .filter(|v| v.is_object())
        .ok_or("missing query")?;
    // Native global Trade keeps Affinity and other enumerated stat IDs whole.
    // A split "value.option" opens an Unavailable Stat in the browser.
    for group in query["stats"].as_array().into_iter().flatten(){
        for stat in group["filters"].as_array().into_iter().flatten(){
            if let Some(id)=stat.get("id").and_then(Value::as_str)
                && (stat["value"].get("option").is_some() || (id.contains('|') && !CATALOG.captions.contains_key(id))) {
                return Err("Unverified Trade stat variant. Clear that line and select a verified modifier.".into());
            }
        }
    }
    let mut wire=query.clone();
    prune_filters(&mut wire);
    let query=&wire;
    if league.is_empty() || league.len() > 150 || league.trim()!=league || league.chars().any(char::is_control) {
        return Err("invalid league".into());
    }
    if serde_json::to_string(query).map_err(|e| e.to_string())?.contains(".demo_") {
        return Err("Synthetic filters are not valid trade URL inputs.".into());
    }
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&serde_json::to_vec(query).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let token = URL_SAFE.encode(gz.finish().map_err(|e| e.to_string())?);
    if token.len()>7400 {return Err("Search link too long. Remove some filters.".into());}
    Ok(format!(
        "https://pathofexile2.com/trade/search/poe2/{}/{token}",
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
            if item.explicitly_untradeable {return Err("This item is marked untradeable.".into());}
            for c in &selected {
                if c.min.zip(c.max).is_some_and(|(a,b)|a>b) || c.min.into_iter().chain(c.max).any(|x|!x.is_finite()||x.abs()>1e9) {
                    return Err(format!("Invalid range for {}",c.id));
                }
            }
            let mut envelope = build(&item, &selected, exact_base, in_person);
            if let Some(options) = options {
                options.write_trade(&mut envelope);
                if (exact_base || item.unique)
                    && envelope["query"]["type"].is_string()
                    && let Some(filters) =
                        envelope.pointer_mut("/query/filters/type_filters/filters").and_then(Value::as_object_mut)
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
            prune_filters(&mut envelope["query"]);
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

    #[test]
    fn global_trade_uses_the_official_query_path_and_preserves_ventor_bounds() {
        let query = json!({
            "name": "Ventor's Gamble",
            "type": "Gold Ring",
            "status": {"option": "securable"},
            "stats": [{"type": "and", "filters": [{
                "id": "explicit.stat_3372524247", "value": {"min": 10, "max": 40}
            }]}]
        });
        let envelope = json!({"query": query, "sort": {"price": "asc"}});
        let url = link("Conquerors of Wraeclast", &envelope).unwrap();
        let encoded = url.strip_prefix(
            "https://pathofexile2.com/trade/search/poe2/Conquerors%20of%20Wraeclast/"
        ).unwrap();
        let bytes = URL_SAFE.decode(encoded).unwrap();
        let actual: Value = serde_json::from_reader(GzDecoder::new(&bytes[..])).unwrap();
        assert_eq!(actual, query);
    }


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
        let life = get("explicit.stat_3299347043");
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
                .any(|m| m.id == "explicit.stat_3299347043" && m.roll == Some(100.))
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
            ATTACK_IDS.len()
        );
        assert_eq!(env["query"]["stats"][1]["value"]["min"], 37);
        let url = link("Conquerors of Wraeclast", &env).unwrap();
        assert!(url.contains("Conquerors%20of%20Wraeclast/"));
        let data = URL_SAFE.decode(url.rsplit('/').next().unwrap()).unwrap();
        let decoded: Value = serde_json::from_reader(GzDecoder::new(data.as_slice())).unwrap();
        assert_eq!(decoded, env["query"]);
    }
    const GREENTUSK:&str=r#"Item Class: One Hand Swords
Rarity: Unique
Greentusk
Sanctuary Sword
--------
Physical Damage: 18-39
Critical Hit Chance: 5.00%
Attacks per Second: 1.67
--------
Item Level: 80
--------
{ Implicit Modifier }
Parried lasts for an additional +1 second
--------
{ Unique Modifier }
Adds 10 to 20 Physical Damage
{ Unique Modifier }
15(10-15)% increased Attack Speed
{ Unique Modifier }
+12 to Dexterity
{ Unique Modifier }
Engage applies Parried on Hit while in Off-hand
Hits do not remove the Parried Debuff while in your Main Hand
All Hits count as Consuming the Parried Debuff while in your Main Hand"#;

    #[test]
    fn weapon_speed_and_generic_speed_have_separate_trade_ids() {
        let cases = [
            ("One Hand Swords","Engraved Sword",Some("explicit.stat_210067635")),
            ("Two Hand Swords","Slender Sword",Some("explicit.stat_210067635")),
            ("Gloves","Iron Gauntlets",Some("explicit.stat_681332047")),
            ("Rings","Gold Ring",Some("explicit.stat_681332047")),
            ("Unrecognized class","Unknown base",None),
        ];
        for (kind,base,want) in cases {
            let item=parse(&format!("Item Class: {kind}\nRarity: Rare\nDemo\n{base}\n--------\n15% increased Attack Speed")).unwrap();
            let actual=item.mods.iter().find(|m|m.actual.as_deref()==Some("15% increased Attack Speed"));
            assert_eq!(actual.map(|m|m.id.as_str()),want,"{kind}");
            if let Some(selected)=actual {
                assert_eq!(selected.roll,Some(15.));
            }
        }
        let unknown = read_mods(["15% increased Attack Speed"]);
        assert!(!unknown.iter().any(|m|m.id.contains("681332047")||m.id.contains("210067635")));
        let sword=parse("Item Class: One Hand Swords\nRarity: Rare\nTest Sword\nSanctuary Sword\n--------\n12% increased Attack Speed (implicit)\n15% reduced Attack Speed").unwrap();
        let found=|id:&str|sword.mods.iter().find(|m|m.id==id).and_then(|m|m.roll);
        assert_eq!(found("implicit.stat_681332047"),Some(12.));
        assert_eq!(found("explicit.stat_210067635"),Some(-15.));
    }

    #[test]
    fn greentusk_parried_keeps_implicit_namespace_with_singular_and_plural() {
        for (word,value) in [("+1 second",1.),("+2 seconds",2.)] {
            let text=GREENTUSK.replace("+1 second",word);
            let item=parse(&text).unwrap();
            let parried=item.mods.iter().find(|m|m.id=="implicit.stat_2427429583").unwrap();
            let speed=item.mods.iter().find(|m|m.id=="explicit.stat_210067635").unwrap();
            assert_eq!((parried.roll,speed.roll),(Some(value),Some(15.)));
            assert!(!item.mods.iter().any(|m|m.id=="explicit.stat_2427429583"||m.id=="explicit.stat_681332047"));
            let outbound=build(&item,&[Choice{id:parried.id.clone(),min:parried.roll,max:None},Choice{id:speed.id.clone(),min:speed.roll,max:None}],true,false);
            assert_eq!(outbound["query"]["stats"][0]["filters"][0]["id"], "implicit.stat_2427429583");
            assert_eq!(outbound["query"]["stats"][0]["filters"][1]["id"], "explicit.stat_210067635");
            assert_eq!(outbound["query"]["stats"][0]["filters"][0]["value"]["min"].as_f64(),Some(value));
            assert_eq!(outbound["query"]["stats"][0]["filters"][1]["value"]["min"],15);
        }
        // Identical text outside the implicit group does not create a bogus
        // explicit Parried ID, even on the same item.
        let wrong=GREENTUSK.replace("{ Implicit Modifier }","{ Unique Modifier }");
        assert!(!parse(&wrong).unwrap().mods.iter().any(|m|m.id.ends_with(".stat_2427429583")));
    }

    const VENTOR:&str=r#"Item Class: Rings
Rarity: Unique
Ventor's Gamble
Gold Ring
--------
Item Level: 79
--------
{ Implicit Modifier }
7(6-15)% increased Rarity of Items found
--------
{ Unique Modifier }
+41(0-80) to maximum Life
{ Unique Modifier }
+5(0-20) to Spirit
{ Unique Modifier }
18(-25-25)% increased Rarity of Items found
{ Unique Modifier }
+31(-40-+40)% to Fire Resistance
{ Unique Modifier }
+38(-40-+40)% to Cold Resistance
{ Unique Modifier }
+17(-40-+40)% to Lightning Resistance"#;

    #[test]
    fn normal_scope_map_fails_closed_and_only_uses_verified_source_ids() {
        let accepted=[
            ("# to accuracy rating",Some("weapon.onesword"),"explicit.stat_691932474"),
            ("# to accuracy rating",Some("accessory.ring"),"explicit.stat_803737631"),
            ("# to armour",Some("armour.chest"),"explicit.stat_3484657501"),
            ("# to armour",Some("accessory.ring"),"explicit.stat_809229260"),
            ("#% increased armour",Some("armour.boots"),"explicit.stat_1062208444"),
            ("#% increased evasion rating",Some("armour.gloves"),"explicit.stat_124859000"),
            ("#% increased evasion rating",Some("jewel"),"explicit.stat_2106365538"),
            ("# to evasion rating",Some("armour.helmet"),"explicit.stat_53045048"),
            ("# to maximum energy shield",Some("armour.focus"),"explicit.stat_4052037485"),
            ("# to maximum energy shield",Some("accessory.ring"),"explicit.stat_3489782002"),
            ("#% increased block chance",Some("armour.shield"),"explicit.stat_2481353198"),
            ("#% increased block chance",Some("jewel"),"explicit.stat_4147897060"),
            ("#% повышение скорости атаки",Some("weapon.onesword"),"explicit.stat_210067635"),
        ];
        for (text,cat,id) in accepted {assert_eq!(stat_id("explicit",text,cat),Ok(Some(id)),"{text} {cat:?}");}
        assert_eq!(stat_id("explicit","# to armour",None),Err(BlockReason::UnknownClass));
        assert_eq!(stat_id("explicit","# to spirit",Some("accessory.ring")),Err(BlockReason::Ambiguous));
        assert_eq!(stat_id("explicit","#% increased block chance",Some("armour.chest")),Err(BlockReason::UnverifiedScope));
        let unknown=parse("Item Class: Boots\nRarity: Rare\nMystery Boot\nFelt Boots\n--------\n{ Unreviewed Modifier }\n15% increased Movement Speed").unwrap();
        assert_eq!(unknown.blocked_mods[0].reason,BlockReason::UnknownSource);
        assert!(!unknown.mods.iter().any(|m|m.id=="explicit.stat_2250533757"));
    }

    #[test]
    fn native_all_resistance_is_not_a_pseudo_sum_and_signed_rolls_stay_signed() {
        let item=parse("Item Class: Rings\nRarity: Rare\nDemo Ring\nGold Ring\n--------\n-12% to Fire Resistance\n+25% to Cold Resistance\n-5% to Lightning Resistance\n+9% to Chaos Resistance\n+10% to all Elemental Resistances").unwrap();
        let slots=[
            ("explicit.stat_3372524247",-12.),("explicit.stat_4220027924",25.),
            ("explicit.stat_1671376347",-5.),("explicit.stat_2923486259",9.),
            ("explicit.stat_2901986750",10.),(TOTAL,38.),
            ("pseudo.pseudo_total_cold_resistance",35.),("pseudo.pseudo_total_fire_resistance",-2.),
            ("pseudo.pseudo_total_lightning_resistance",5.),("pseudo.pseudo_total_chaos_resistance",9.),
        ];
        for (id,v) in slots {assert_eq!(item.mods.iter().find(|m|m.id==id).unwrap().roll,Some(v),"{id}");}
        let predicates=[
            Choice{id:"explicit.stat_2901986750".into(),min:Some(10.),max:None},
            Choice{id:TOTAL.into(),min:Some(38.),max:None},
            Choice{id:"explicit.stat_3372524247".into(),min:Some(-12.),max:Some(-2.)},
        ];
        let q=build(&item,&predicates,false,false);
        assert_eq!(q["query"]["stats"],json!([{"type":"and","filters":[
            {"id":"explicit.stat_2901986750","value":{"min":10}},
            {"id":"pseudo.pseudo_total_elemental_resistance","value":{"min":38}},
            {"id":"explicit.stat_3372524247","value":{"min":-12,"max":-2}},
        ]}]));
        let ventor=parse(VENTOR).unwrap();
        assert_eq!(ventor.mods.iter().find(|m|m.id==TOTAL).unwrap().roll,Some(86.));
        assert!(!ventor.mods.iter().any(|m|m.id=="explicit.stat_2901986750"||m.id=="pseudo.pseudo_total_all_elemental_resistances"));
    }

    #[test]
    fn ventor_copy_preserves_rarity_sources_and_exact_spirit() {
        for full in [
            VENTOR.to_owned(),
            VENTOR.replace("{ Implicit Modifier }\n", "").replace("7(6-15)% increased Rarity of Items found", "7(6-15)% increased Rarity of Items found (implicit)"),
            VENTOR.replace("7(6-15)%","7%").replace("+5(0-20)","+5").replace("18(-25-25)%","18%"),
        ] {
            let item=parse(&full).unwrap();
            let ids=[("implicit.stat_3917489142",7.),("explicit.stat_3917489142",18.),("explicit.stat_3981240776",5.),
                ("explicit.stat_3299347043",41.),(TOTAL,86.)];
            for (id,v) in ids {
                let found:Vec<_>=item.mods.iter().filter(|m|m.id==id).collect();
                assert_eq!(found.len(),1,"{id}");
                assert_eq!(found[0].roll,Some(v),"{id}");
            }
            assert!(!item.mods.iter().any(|m|m.id=="explicit.stat_2704225257"));
        }
    }

    #[test]
    fn reduced_rarity_uses_signed_roll_and_ambiguous_spirit_stays_unmapped() {
        let signed=VENTOR.replace("18(-25-25)% increased","18(-25-25)% reduced");
        let m = parse(&signed).unwrap().mods.into_iter().find(|m|m.id=="explicit.stat_3917489142").unwrap();
        assert_eq!((m.roll,m.lower,m.upper),(Some(-18.),Some(-25.),Some(25.)));
        let one=VENTOR.replace("Ventor's Gamble","Other Ring");
        let false_rare=VENTOR.replace("Rarity: Unique","Rarity: Rare");
        for copy in [one,false_rare,VENTOR.to_owned()+"\n--------\nCultivated Vaal Unique"] {
            assert!(!parse(&copy).unwrap().mods.iter().any(|m|m.id.contains("3981240776")||m.id.contains("2704225257")));
        }
        // Lost source metadata floor: do not guess that the first line has
        // the base implicit when there is no verified header or tag.
        let missing=VENTOR.replace("{ Implicit Modifier }\n","");
        assert!(!parse(&missing).unwrap().mods.iter().any(|m|m.id=="implicit.stat_3917489142"));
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
            "Item Class: Crossbows\nRarity: Rare\nBehemoth Sever\nExtravagant Crossbow\n--------\n{}\n--------\nAdds 35 to 53 Cold Damage",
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
        let unique = parse("Item Class: Shields\nRarity: Unique\nSvalinn\nRunemastered Crucible Tower Shield\n--------").unwrap();
        let query = build(&unique, &[], true, false);
        assert_eq!(query["query"]["name"], "Svalinn");
        assert_eq!(query["query"]["type"], "Runemastered Crucible Tower Shield");
        let cached = Item {
            base: "Svalinn".into(),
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
    fn every_embedded_named_base_round_trips_through_the_desktop_query() {
        assert!(!CATALOG.named_bases.is_empty());
        for row in &CATALOG.named_bases {
            let (name, base) = row.split_once('\u{1f}').unwrap();
            let named = parse(&format!("Rarity: Unique\n{name}\n{base}\n--------")).unwrap();
            assert!(unique_names_for_base(base).contains(&name), "Missing {name}, {base}");
            let q = execute(Request::Build { item:named, selected:vec![], exact_base:true,
                in_person:false, options:Some(ListingOptions::default()) }).unwrap();
            assert_eq!(q["query"]["name"], name);
            assert_eq!(q["query"]["type"], base, "Wrong market identity for {name}");
            let unidentified = parse(&format!("Rarity: Unique\n{base}\n--------\nUnidentified")).unwrap();
            let base_only = build(&unidentified, &[], true, false);
            assert!(unidentified.unidentified && base_only["query"].get("name").is_none());
            assert_eq!(base_only["query"]["type"], base);
            assert_eq!(base_only["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"], "unique");
        }
    }

    #[test]
    fn every_indexed_unique_has_a_stat_free_exact_browser_url() {
        use std::io::Read;
        let options=ListingOptions { status:ListingStatus::InstantBuyout,
            currency:ListingCurrency::Divine, age:ListingAge::LastDay, collapse_seller:false };
        for row in &CATALOG.named_bases {
            let (name, base) = row.split_once('\u{1f}').unwrap();
            assert!(unique_pair_in_index(name, base));
            let payload=unique_identity_query(name,base,options).unwrap();
            let url=link("Conquerors of Wraeclast",&payload).unwrap();
            let token=url.rsplit('/').next().unwrap();
            let wire=URL_SAFE.decode(token).unwrap();
            let mut json_text=String::new();
            GzDecoder::new(wire.as_slice()).read_to_string(&mut json_text).unwrap();
            let query:Value=serde_json::from_str(&json_text).unwrap();
            assert_eq!(query["name"],name);
            assert_eq!(query["type"],base,"exact upgrade identity for {name}");
            assert_eq!(query["stats"],json!([{"type":"and","filters":[]}]));
            assert_eq!(query["filters"],json!({"trade_filters":{"filters":{
                "price":{"option":"divine"},"indexed":{"option":"1day"}
            }}}));
        }
        println!("Exact no-stat browser URLs round-tripped for {} catalog identity pairs",CATALOG.named_bases.len());
    }

    #[test]
    fn exact_browser_search_does_not_guess_when_the_variant_is_unknown() {
        let fresh_class="Unverified Tower Shield";
        assert!(!unique_pair_in_index("Svalinn",fresh_class));
        let q=unique_identity_query("Svalinn",fresh_class,ListingOptions::default()).unwrap();
        assert_eq!(q["query"]["type"],fresh_class);
        assert!(unique_identity_query("Svalinn","Svalinn",ListingOptions::default()).is_err());
        assert!(unique_identity_query("Svalinn","Other\r\nName",ListingOptions::default()).is_err());
        let marked=parse("Rarity: Unique\nSvalinn\nCrucible Tower Shield\n--------\nCannot be traded").unwrap();
        let unrelated=parse("Rarity: Unique\nSvalinn\nCrucible Tower Shield\n--------\nCannot be traded when used in fiction").unwrap();
        assert!(marked.explicitly_untradeable && !unrelated.explicitly_untradeable);
    }

    #[test]
    fn gems_and_unique_tablets_keep_correct_identity_and_level() {
        for (class, name, base) in [("Tablets", "The Grand Project", "Irradiated Tablet"),
            ("Precursor Tablets", "Freedom of Faith", "Ritual Tablet")] {
            let text = format!("Item Class: {class}\nRarity: Unique\n{name}\n{base}\n--------");
            let q = build(&parse(&text).unwrap(), &[], true, false);
            assert_eq!(q["query"]["name"], name);
            assert_eq!(q["query"]["type"], base);
        }
        let gem = parse("Item Class: Skill Gems\nRarity: Gem\nEviscerate\n--------\nLevel: 19\nQuality: +20%").unwrap();
        let q = build(&gem, &[Choice { id:"misc_filters.gem_level".into(), min:Some(19.), max:Some(19.) }], true, false);
        assert_eq!(q["query"]["type"], "Eviscerate");
        assert_eq!(q["query"]["filters"]["misc_filters"]["filters"]["gem_level"]["min"], 19);
        assert!(gem.mods.iter().any(|m| m.id == "misc_filters.gem_level" && m.roll == Some(19.)));
        assert!(gem.mods.iter().any(|m| m.id == "type_filters.quality" && m.roll == Some(20.)));
    }

    #[test]
    fn unnamed_diamond_search_is_unique_and_exact_base() {
        let diamond = parse("Item Class: Jewels\nRarity: Unique\nDiamond\n--------\nUnidentified").unwrap();
        assert!(diamond.unidentified);
        let names = unique_names_for_base(&diamond.base);
        assert!(names.contains(&"From Nothing") && names.contains(&"Megalomaniac"));
        assert!(!names.contains(&"Against the Darkness"));
        let q = build(&diamond, &[], true, false);
        assert_eq!(q["query"]["type"], "Diamond");
        assert_eq!(q["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"], "unique");
        assert!(q["query"]["name"].is_null());
        let named = Item {name: Some("From Nothing".into()), ..diamond};
        let q = build(&named, &[], true, false);
        assert_eq!(q["query"]["name"], "From Nothing");
        assert_eq!(q["query"]["type"], "Diamond");
    }

    #[test]
    fn blocked_hit_stat_preserves_max_only() {
        let shield = parse("Item Class: Shields\nRarity: Unique\nSvalinn\nCrucible Tower Shield\n--------\nYou take 2% of damage from Blocked Hits").unwrap();
        let f = shield.mods.iter().find(|m|m.roll==Some(2.)).unwrap();
        assert_eq!(f.id, "explicit.stat_2905515354");
        let q = build(&shield, &[Choice {id:f.id.clone(), min:None, max:Some(2.0)}], true, false);
        let v = &q["query"]["stats"][0]["filters"][0]["value"];
        assert!(v["min"].is_null());
        assert_eq!(v["max"].as_f64(),Some(2.0));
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

#[test]
fn sable_evaluate_mods_and_query_use_official_filter_ids() {
    let raw = "Item Class: Two Hand Swords\nRarity: Unique\nSable Edge\nCovetous Blade\n--------\nQuality: +20% (augmented)\nPhysical Damage: 320-485 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.25\n--------\nRequirements:\nLevel: 65\n--------\nSockets: S S\n--------\nItem Level: 82\n--------\n36% increased Physical Damage (rune)\n--------\n{ Implicit Modifier }\nLeeches 18.57(15.00-20.00)% of Physical Damage as Life (implicit)\n--------\n{ Unique Modifier }\n268(250-350)% increased Physical Damage\n{ Unique Modifier }\n+3(1-3) to Level of all Melee Skills\n{ Unique Modifier }\n+18(11-21) to Strength\n+18(11-21) to Dexterity\n+18(11-21) to Intelligence\n--------\nNot Cultivated Vaal Unique\nModifiable";
    let item = parse(raw).unwrap();
    for m in &item.mods {
        eprintln!("{} :: {} :: {:?}", m.id, m.caption, m.roll);
    }
    for (id,roll) in [
        ("equipment_filters.dps",503.13),
        ("equipment_filters.pdps",503.13),
        ("equipment_filters.rune_sockets",2.),
        ("equipment_filters.crit",5.),
        ("equipment_filters.aps",1.25),
        ("pseudo.pseudo_total_attributes",54.),
        ("pseudo.pseudo_total_strength",18.),
        ("pseudo.pseudo_total_dexterity",18.),
        ("pseudo.pseudo_total_intelligence",18.),
    ] { assert!(item.mods.iter().any(|m| m.id==id && m.roll==Some(roll)), "{id}"); }
    assert!(item.mods.iter().any(|m| m.roll==Some(18.57)), "leech");
    assert!(item.mods.iter().any(|m| m.roll==Some(268.)), "weapon modifier");
    assert!(item.mods.iter().any(|m| m.roll==Some(3.) && m.caption.contains("Melee Skills")), "melee");
    let q = build(&item,
        &[Choice{id:"pseudo.pseudo_total_attributes".into(),min:Some(54.),max:None},
          Choice{id:"misc_filters.mutated:false".into(),min:None,max:None}],true,false);
    assert_eq!(q["query"]["filters"]["misc_filters"]["filters"]["mutated"]["option"], "false");
    assert_eq!(q["query"]["stats"][0]["filters"][0]["id"],"pseudo.pseudo_total_attributes");
    assert_eq!(q["query"]["stats"][0]["filters"][0]["value"]["min"],54.);
    // User-selected explicit rolls, distinct from the rune's identical stat hash.
    let q = execute(Request::Build {
        item,
        selected: vec![
            Choice { id: "explicit.stat_1509134228".into(), min: Some(268.), max: None },
            Choice { id: "explicit.stat_9187492".into(), min: Some(3.), max: None },
        ],
        exact_base: true,
        in_person: false,
        options: Some(ListingOptions {
            status: ListingStatus::InstantBuyout,
            currency: ListingCurrency::Divine,
            ..Default::default()
        }),
    }).unwrap();
    assert_eq!(q["query"]["name"], "Sable Edge");
    assert_eq!(q["query"]["type"], "Covetous Blade");
    assert_eq!(q["query"]["status"]["option"], "securable");
    assert_eq!(q["query"]["filters"]["trade_filters"]["filters"]["price"]["option"], "divine");
    assert!(q["query"]["filters"]["misc_filters"].is_null());
    assert_eq!(q["query"]["stats"], json!([{"type":"and","filters":[
        {"id":"explicit.stat_1509134228","value":{"min":268}},
        {"id":"explicit.stat_9187492","value":{"min":3}}
    ]}]));
    assert!(!parse(&raw.replace("Not Cultivated Vaal Unique","")).unwrap().mods.iter().any(|m| m.id.starts_with("misc_filters.mutated:")));
}

#[cfg(test)]
mod trade42_review {
    use super::*;
    fn jewel(body:&str)->Item {
        parse(&format!("Item Class: Jewels\nRarity: Rare\nTest Stone\nTime-Lost Diamond\n--------\n{body}")).unwrap()
    }
    #[test]
    fn chronomancy_uses_the_printed_roll_and_stat_scope() {
        // Identical suffix. Each query uses a printed roll per notable, never the
        // tree's effective total (e.g. five notables) or the trap-only modifier.
        let cases = [
            ("Jewels", "Time-Lost Emerald", "Notable Passive Skills in Radius also grant 3% increased Cooldown Recovery Rate", "explicit.stat_2149603090", 3., None),
            ("Boots", "Iron Greaves", "24% increased Cooldown Recovery Rate", "explicit.stat_1004011302", 24., Some(30.)),
            ("Boots", "Iron Greaves", "30% increased Cooldown Recovery Rate", "explicit.stat_1004011302", 30., None),
            ("Jewels", "Time-Lost Emerald", "Notable Passive Skills in Radius also grant 3% increased Cooldown Recovery Rate for throwing Traps", "explicit.stat_93265040", 3., None),
        ];
        for (class, base, line, id, roll, max) in cases {
            let item = parse(&format!("Item Class: {class}\nRarity: Magic\n{base} of Chronomancy\n--------\n{line}")).unwrap();
            let relevant:Vec<_> = item.mods.iter().filter(|m|m.id.starts_with("explicit.stat_")).collect();
            assert_eq!(relevant.len(), 1, "{line} {:?}",item.mods);
            assert_eq!(relevant[0].id,id);
            assert_eq!(relevant[0].roll,Some(roll));
            let query=build(&item,&[Choice{id:relevant[0].id.clone(),min:relevant[0].roll,max}],false,false);
            let url=link("Conquerors of Wraeclast",&query).unwrap();
            let raw=URL_SAFE.decode(url.rsplit('/').next().unwrap()).unwrap();
            let decoded:Value=serde_json::from_reader(GzDecoder::new(&raw[..])).unwrap();
            let filters=&decoded["stats"][0]["filters"];
            assert_eq!(filters.as_array().unwrap().len(),1);
            assert_eq!(filters[0]["id"],id);
            assert_eq!(filters[0]["value"]["min"].as_f64(),Some(roll));
            assert_eq!(filters[0]["value"]["max"].as_f64(),max);
            println!("{} | {} | {}",base,line,filters);
        }
    }
    #[test]
    fn jewel_source_scope_is_distinct_from_generic() {
        let a=jewel("Recover 2% of maximum Mana on Kill");
        assert!(a.mods.iter().any(|m|m.id=="explicit.stat_1604736568" && m.roll==Some(2.)));
        let b=parse("Item Class: Rings\nRarity: Rare\nOther\nGold Ring\n--------\nRecover 2% of maximum Mana on Kill").unwrap();
        assert!(b.mods.iter().any(|m|m.id=="explicit.stat_1030153674"));
    }
    #[test]
    fn passive_radius_name_seed_and_skill_options_survive_link() {
        for (text,id,roll) in [
            ("Passives in Radius of Giant's Blood can be Allocated\nwithout being connected to your tree","explicit.stat_2422708892|32349",None),
            ("Remembrancing 4731 songworthy deeds by the line of Vorana\nPassives in radius are Conquered by the Kalguur","explicit.stat_3418580811|21",Some(4731.)),
            ("+3 to Level of all Attrition Skills","explicit.stat_448592698|5",Some(3.)),
            ("Allocates Barbaric Strength","explicit.stat_2954116742|50562",None),
            ("50% increased Effect of Jewel Socket Passive Skills\ncontaining Corrupted Magic Jewels","explicit.stat_461663422",Some(50.)),
            ("Notable Passive Skills in Radius also grant 4% increased Attack Speed","explicit.stat_2822644689",Some(4.)),
            ("9% increased Damage while you have an active Charm","explicit.stat_627767961",Some(9.))
        ] {
            let item=jewel(text);
            assert!(item.mods.iter().any(|m|m.id==id&&m.roll==roll),"{id} {text} {:?}",item.mods);
            let envelope=build(&item,&[Choice{id:id.to_owned(),min:roll,max:None}],false,false);
            let url=link("Conquerors of Wraeclast",&envelope).unwrap();
            let raw=URL_SAFE.decode(url.rsplit('/').next().unwrap()).unwrap();
            let result:Value=serde_json::from_reader(GzDecoder::new(&raw[..])).unwrap();
            assert_eq!(result["stats"][0]["filters"][0]["id"],id);
            if let Some(n)=roll {assert_eq!(result["stats"][0]["filters"][0]["value"]["min"].as_f64(),Some(n));}
        }
        let unknown=jewel("Passives in Radius of Imaginary Keystone can be Allocated\nwithout being connected to your tree");
        assert!(!unknown.mods.iter().any(|m|m.id.starts_with("explicit.stat_2422708892")));
    }
    #[test]
    fn fixed_counts_are_not_rolls() {
        let a=jewel("5% increased Area of Effect for Attacks per 10 Intelligence");
        let b=jewel("5% increased Area of Effect for Attacks per 15 Intelligence");
        assert!(a.mods.iter().any(|m|m.id=="explicit.stat_434750362"&&m.roll==Some(5.)));
        assert!(!b.mods.iter().any(|m|m.id=="explicit.stat_434750362"));
    }
    #[test]
    fn rune_and_corruption_are_independent() {
        let id="rune.stat_3372524247";
        assert!(CATALOG.captions.contains_key(id));
        for raw in ["+13% to Fire Resistance (rune)", "{ Rune Modifier }\n+13% to Fire Resistance"] {
            let a=jewel(&format!("{raw}\n--------\nCorrupted"));
            assert!(a.corrupted);
            assert!(a.mods.iter().any(|m|m.id==id&&m.roll==Some(13.)));
            assert!(!a.mods.iter().any(|m|m.id=="explicit.stat_3372524247"));
            let q=build(&a,&[Choice{id:"misc_filters.corrupted:true".into(),min:None,max:None}],false,false);
            assert_eq!(q["query"]["filters"]["misc_filters"]["filters"]["corrupted"]["option"],"true");
        }
        assert!(!jewel("Corrupted Blood cannot be inflicted on you").corrupted);
    }
    #[test]
    fn associated_skill_and_jewel_collision_do_not_guess() {
        let a=jewel("Grants Skill: Level 13 Raise Shield");
        assert!(a.mods.iter().any(|m|m.id=="skill.shield_block" && m.roll==Some(13.)));
        let b=jewel("+2 to Level of all Skeletal Sniper Skills");
        assert!(!b.mods.iter().any(|m|m.id.starts_with("explicit.stat_448592698|")));
    }
    #[test]
    fn no_partial_line_match_across_headers_or_separators() {
        for mid in ["--------","{ Rune Modifier }"] {
            let a=jewel(&format!("50% increased Effect of Jewel Socket Passive Skills\n{mid}\ncontaining Corrupted Magic Jewels"));
            assert!(!a.mods.iter().any(|m|m.id=="explicit.stat_461663422"));
        }
    }
}

#[cfg(test)]
mod native_affinity {
    use super::*;
    #[test] fn native_affinity_keeps_each_pipe_id_and_weight(){
        let filters:Vec<_>=[("2541588780|7",45),("3850797892|28",35),("1867001943|5",20),("2541588780|17",38),("2541588780|5",30),("3850797892|29",30)].into_iter()
        .map(|(id,weight)|json!({"id":format!("explicit.stat_{id}"),"value":{"weight":weight}})).collect();
        let q=json!({"status":{"option":"securable"},"name":"Pale Sovereign's Demand","type":"Diamond","stats":[{"type":"weight","filters":filters,"value":{"min":80}}]});
        let url=link("Conquerors of Wraeclast",&json!({"query":q})).unwrap();
        let gz=URL_SAFE.decode(url.rsplit('/').next().unwrap()).unwrap();
        assert_eq!(serde_json::from_reader::<_,Value>(GzDecoder::new(gz.as_slice())).unwrap(),q);
        for bad in [json!({"id":"explicit.stat_2541588780","value":{"option":7}}),json!({"id":"explicit.stat_2541588780|9999"})]{
            assert!(link("Standard",&json!({"query":{"stats":[{"type":"and","filters":[bad]}]}})).is_err());
        }
    }
}

#[cfg(test)]
mod selected_roll_checks {
    use super::*;
    fn rolls(text: &str, id: &str) -> Vec<f64> {
        let item = parse(&format!("Item Class: Rings\nRarity: Rare\nAsh Coil\nGold Ring\n--------\nItem Level: 84\n--------\n{text}")).unwrap();
        item.mods.into_iter().filter(|m| m.id==id).filter_map(|m|m.roll).collect()
    }
    #[test]
    fn flat_sum_needs_unambiguous_ids() {
        let lightning = "Adds 2 to 18 Lightning Damage to Attacks";
        let both = format!("{lightning}\nAdds 10 to 20 Cold Damage to Attacks");
        assert_eq!(rolls(&both, FLAT), [25.]);
        assert!(rolls(&format!("{both}\n{both}"), FLAT).is_empty());
        assert_eq!(rolls(&format!("{lightning} (implicit)\n--------\n{both}"), FLAT), [35.]);
    }
    #[test]
    fn socket_lines_agree_or_are_not_used() {
        let key = "equipment_filters.rune_sockets";
        assert_eq!(rolls("Sockets: S S\nRune Sockets: 2",key), [2.]);
        assert_eq!(rolls("Rune Sockets: 4\nSockets: S S S S (augmented)",key), [4.]);
        assert!(rolls("Rune Sockets: 4\nSockets: S S",key).is_empty());
    }
}
