//! Additive item resistances for equipment. A trade stat id is never inferred
//! from these captions: the output feeds the existing aggregate IDs only.
use super::{RANGE, ROLL_RANGE, clipboard_modifier_group};
use regex::Regex;
use std::{collections::HashSet, sync::LazyLock};

const FIRE: u8 = 1;
const COLD: u8 = 2;
const LIGHTNING: u8 = 4;
const CHAOS: u8 = 8;
const ELEMENTS: u8 = FIRE | COLD | LIGHTNING;

fn mask(s: &str) -> Option<u8> {
    let label = s
        .strip_prefix("to ")
        .or_else(|| s.strip_prefix("к "))
        .unwrap_or(s);
    let label = label
        .strip_prefix("сопротивлению ")
        .or_else(|| label.strip_prefix("сопротивлениям "))
        .or_else(|| label.strip_prefix("сопротивление "))
        .unwrap_or(label);
    let label = label
        .strip_suffix(" resistances")
        .or_else(|| label.strip_suffix(" resistance"))
        .or_else(|| label.strip_suffix(" res"))
        .or_else(|| label.strip_prefix("resistance to "))
        .or_else(|| label.strip_prefix("resistances to "))
        .or_else(|| {
            (s.starts_with("к сопротивлен") || s.starts_with("сопротивлен")).then_some(label)
        })?;
    match label {
        "all elemental" | "elemental" | "всем стихиям" => return Some(ELEMENTS),
        "all" | "все" | "всем" => return Some(ELEMENTS | CHAOS),
        _ => {}
    }
    let mut bits = 0;
    for word in label.split(|c: char| c.is_whitespace() || matches!(c, ',' | '/' | '&' | '+' | ';'))
    {
        let e = match word {
            "" | "and" | "и" => continue,
            "fire" | "огню" => FIRE,
            "cold" | "холоду" => COLD,
            "lightning" | "молнии" => LIGHTNING,
            "chaos" | "хаосу" => CHAOS,
            _ => return None,
        };
        if bits & e != 0 {
            return None;
        }
        bits |= e;
    }
    (bits != 0).then_some(bits)
}

fn term(s: &str) -> Option<(u8, i32)> {
    static VALUE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^([+-]?\d{1,4})\s*%\s+(.+)$").unwrap());
    let caps = VALUE.captures(s)?;
    Some((mask(&caps[2])?, caps[1].parse().ok()?))
}
fn source(s: &str) -> Option<&'static str> {
    match s {
        "implicit" | "собственное" => Some("implicit"),
        "rune" | "руна" => Some("rune"),
        "fractured" | "расколотый" => Some("fractured"),
        "crafted" | "создано" => Some("crafted"),
        "enchant" | "зачарование" => Some("enchant"),
        "desecrated" | "осквернённое" | "оскверненное" => {
            Some("desecrated")
        }
        "explicit" => Some("explicit"),
        "corrupted" | "corruption" => Some("corrupted"),
        "sanctum" | "soul core" | "augment" | "socketed" => Some("augment"),
        _ => None,
    }
}
fn terms(line: &str) -> Vec<(u8, i32)> {
    if let Some(t) = term(line) {
        return vec![t];
    }
    // Split independent, fully quantified clauses, never the "and" within
    // a pair. A qualifier on a compound line must not become a free bonus.
    static SPLIT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?:, |; | and | и | / )([+-]?\d)").unwrap());
    static OTHER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"^[+-]?\d{1,4}(?:% increased (?:armour|evasion rating|maximum energy shield|rarity of items found)| to (?:maximum life|maximum mana|strength|dexterity|intelligence|all attributes|accuracy rating|maximum energy shield))$").unwrap()
    });
    let split = SPLIT.replace_all(line, "\n$1");
    let mut result = vec![];
    for part in split.lines() {
        if let Some(t) = term(part) {
            result.push(t)
        } else if !OTHER.is_match(part) {
            return vec![];
        }
    }
    result
}

pub(super) fn sum(lines: &[&str]) -> [f64; 4] {
    let mut source_hint = Some("explicit");
    let mut block = 0;
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for &raw in lines {
        let raw = raw.trim();
        if raw.starts_with("----") {
            block += 1;
            source_hint = Some("explicit");
            continue;
        }
        if raw.starts_with('{') {
            block += 1;
            source_hint = clipboard_modifier_group(raw).or(match raw {
                "{ Corrupted Modifier }" | "{ Corruption Modifier }" => Some("corrupted"),
                "{ Augment Modifier }" | "{ Soul Core Modifier }" => Some("augment"),
                _ => None,
            });
            continue;
        }
        if raw.len() > 1200 || !raw.contains('%') {
            continue;
        }
        let text = raw
            .replace(['−', '–'], "-")
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let mut line = text.as_str();
        let mut kind = source_hint;
        if let Some((left, tag)) = line.strip_suffix(')').and_then(|s| s.rsplit_once(" (")) {
            if tag != "augmented" {
                let Some(src) = source(tag) else { continue };
                if source_hint.is_some_and(|h| h != "explicit" && h != src) {
                    continue;
                }
                kind = Some(src);
            }
            line = left;
        }
        let Some(kind) = kind else {
            continue;
        };
        let rolled = ROLL_RANGE.replace_all(line, "$1");
        let clean = RANGE.replace_all(&rolled, "$1");
        for (bits, value) in terms(&clean) {
            if seen.insert((block, kind, bits, value)) {
                entries.push((block, kind, bits, value));
            }
        }
    }
    // A combined affix can be displayed with its individual breakdown.
    // Only collapse a complete same-roll expansion within the same source
    // block. Different affixes and implicit/explicit rolls remain additive.
    let mut res = [0.; 4];
    let mut expanded = HashSet::new();
    for &(block, kind, bits, value) in &entries {
        if bits.count_ones() <= 1 {
            continue;
        }
        let parts: Vec<_> = [FIRE, COLD, LIGHTNING, CHAOS]
            .into_iter()
            .filter(|&b| bits & b != 0)
            .map(|b| (block, kind, b, value))
            .collect();
        if parts.iter().all(|t| seen.contains(t)) {
            expanded.extend(parts);
        }
    }
    for entry @ (_, _, bits, value) in entries {
        if expanded.contains(&entry) {
            continue;
        }
        for (i, total) in res.iter_mut().enumerate() {
            if bits & (1 << i) != 0 {
                *total += f64::from(value);
            }
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Choice, TOTAL, build, parse};
    fn item(lines: &str) -> crate::Item {
        parse(&format!(
            "Item Class: Rings\nRarity: Rare\nAsh Coil\nGold Ring\n--------\n{lines}"
        ))
        .unwrap()
    }
    fn total(text: &str) -> Option<f64> {
        item(text)
            .mods
            .into_iter()
            .find(|s| s.id == TOTAL)
            .and_then(|s| s.roll)
    }
    #[test]
    fn equivalent_rings_and_inclusive_thresholds() {
        for f in [
            "+40% to Fire Resistance\n+40% to Lightning Resistance\n+40% to Cold Resistance",
            "+15% to all Elemental Resistances (implicit)\n+20% to Fire and Lightning Resistances\n+35% to Cold Resistance\n+49% to Chaos Resistance",
            "+20% to all Resistances\n+30% to Lightning & Cold Resistance",
            "+40% to Fire, Cold and Lightning Resistances",
            "+40% to lightning resistance (fractured)\n+40% to Cold Resistance (desecrated)\n+40% to Fire Resistance (rune)",
            "+35% to Cold Resistance and +40% to Lightning Resistance\n+45% to Fire and Chaos Resistances",
            "+20% to all Elemental Resistances (enchant)\n+60 to maximum Life, +30% to Cold / Fire Resistances",
            "+10% к сопротивлению всем стихиям (собственное)\n+35% к сопротивлению огню и холоду\n+20% к сопротивлениям молнии и хаосу",
        ] {
            assert_eq!(total(f), Some(120.), "{f}");
        }
        for v in [119, 120, 121] {
            let f = format!(
                "+40% to Cold Resistance\n+40% to Fire Resistance\n+{}% to Lightning Resistance",
                v - 80
            );
            assert_eq!(total(&f), Some(v as f64));
        }
        let ring = item("+40% to all Elemental Resistances\n+4% to Chaos Resistance");
        for (lo, hi) in [
            (Some(120.), None),
            (Some(120.), Some(120.)),
            (None, Some(121.)),
            (Some(-20.), Some(20.)),
        ] {
            let q = build(
                &ring,
                &[Choice {
                    id: TOTAL.into(),
                    min: lo,
                    max: hi,
                }],
                false,
                false,
            );
            let filters = &q["query"]["stats"][0]["filters"];
            assert_eq!(filters.as_array().unwrap().len(), 1);
            assert_eq!(filters[0]["id"], TOTAL);
            assert_eq!(filters[0]["value"]["min"].as_f64(), lo);
            assert_eq!(filters[0]["value"]["max"].as_f64(), hi);
            assert_eq!(
                q["query"]["filters"]["type_filters"]["filters"]["category"]["option"],
                "accessory.ring"
            );
            assert!(q["query"].get("type").is_none() && q["query"].get("name").is_none());
        }
    }
    #[test]
    fn signs_sources_rolls_conditions() {
        let lines = "{ Implicit Modifier }\n+20(10-25)% to all Elemental Resistances\n{ Suffix Modifier \"of Ice\" (Tier: 1) }\n+30(21–33)% to Cold Resistance\n{ Suffix Modifier }\n+30% to Cold Resistance\n--------\n−5(-10-+5)% to Fire Resistance (rune)\n+5% to Fire Resistance (crafted)";
        assert_eq!(total(lines), Some(120.));
        assert_eq!(
            total("+14% to Cold Resistance (implicit)\n+14% to Cold Resistance"),
            Some(28.)
        );
        assert_eq!(total("+28% to Chaos Resistance"), None);
        assert_eq!(
            total("-8% to Fire Resistance\n+8% to Cold Resistance"),
            None
        );
        assert_eq!(total("-20% to Cold and Chaos Resistances"), Some(-20.));
        assert_eq!(
            total(
                "+20% to Fire Resistance\n+2% to maximum Fire Resistance\n+4% to Cold Resistance while moving\n+7% to Fire and Lightning Resistances per Equipped Item with a Cold Resistance Modifier\nMinions have +50% to all Elemental Resistances\n+3% to Fire Resistance (unverified)"
            ),
            Some(20.)
        );
    }
    #[test]
    fn do_not_recount_expansion_or_pseudo() {
        assert_eq!(
            total(
                "+40% to All Elemental Resistances\n+40% to Fire Resistance\n+40% to Cold Resistance\n+40% to Lightning Resistance\n120% Total Elemental Resistance\n+120% total Elemental Resistance (pseudo)"
            ),
            Some(120.)
        );
        assert_eq!(
            total(
                "+20% to Fire and Cold Resistances\n+20% to Cold Resistance\n+20% to Fire Resistance\n+20% to Fire Resistance\n+40% to Lightning Resistance\n+40% to Lightning Resistance (implicit)"
            ),
            Some(120.)
        );
        assert_eq!(total("+120% total Elemental Resistance (pseudo)"), None);
        assert_eq!(
            total("+10% to all Elemental Resistances\n+10% to Cold Resistance"),
            Some(40.)
        );
    }
    #[test]
    fn separate_attack_sources_and_no_conditional_damage() {
        let ring = item(
            "Adds 2 to 18 Lightning Damage to Attacks (implicit)\nAdds 10 to 20 Cold Damage to Attacks\nAdds 1 to 9 Fire Damage to Attacks (rune)\nAdds 1 to 50 Fire Damage to Attacks against Ignited Enemies (rune)",
        );
        assert_eq!(
            ring.mods
                .iter()
                .find(|m| m.id == crate::FLAT)
                .and_then(|m| m.roll),
            Some(30.)
        );
        let q = build(
            &ring,
            &[Choice {
                id: crate::FLAT.into(),
                min: Some(30.),
                max: None,
            }],
            false,
            false,
        );
        let names = q["query"]["stats"][0]["filters"].to_string();
        assert!(
            names.contains("implicit.stat_1754445556")
                && names.contains("rune.stat_1573130764")
                && !names.contains("627339348")
        );
    }
    #[test]
    fn flat_attack_ranges_are_not_count_or_spells() {
        let ring = item(
            "Adds 2 to 18 Lightning Damage to Attacks\nAdds 10 to 20 Cold Damage to Attacks\nAdds 41 to 103 Fire Damage to Spells",
        );
        let get = |id: &str| ring.mods.iter().find(|s| s.id == id).and_then(|s| s.roll);
        assert_eq!(get("explicit.stat_1754445556"), Some(10.));
        assert_eq!(get("explicit.stat_4067062424"), Some(15.));
        assert_eq!(get(crate::FLAT), Some(25.));
        let q = build(
            &ring,
            &[Choice {
                id: crate::FLAT.into(),
                min: Some(25.),
                max: Some(40.),
            }],
            false,
            false,
        );
        let g = &q["query"]["stats"][0];
        assert_eq!(g["type"], "weight");
        assert_eq!(g["value"]["min"], 25);
        assert_eq!(g["value"]["max"], 40);
        assert!(
            g["filters"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["value"]["weight"] == 1)
        );
    }
}
