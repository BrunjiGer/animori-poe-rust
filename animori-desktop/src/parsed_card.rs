use serde_json::Value;

#[derive(Debug, PartialEq, Eq)]
pub struct Card {
    pub title: String,
    pub subtitle: String,
    pub rarity: String,
    pub properties: Vec<String>,
    pub modifiers: Vec<String>,
    pub corrupted: bool,
}

pub fn build(item: &Value, full: &str) -> Card {
    let base = item["Base"].as_str().unwrap_or("").trim();
    let title = item["Name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(base);
    let mut card = Card {
        title: if title.is_empty() {
            "Item".into()
        } else {
            title.into()
        },
        subtitle: if base != title {
            base.into()
        } else {
            String::new()
        },
        rarity: ["Unique", "Magic", "Rare", "Normal", "Currency"]
            .into_iter()
            .find(|k| item[*k].as_bool() == Some(true))
            .map(|k| {
                if k == "Currency" {
                    "CURRENCY".into()
                } else {
                    format!("{} ITEM", k.to_ascii_uppercase())
                }
            })
            .unwrap_or_else(|| "ITEM".into()),
        properties: Vec::new(),
        modifiers: Vec::new(),
        corrupted: false,
    };
    let mods = item["Mods"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    for (id, label) in [
        ("equipment_filters.dps", "Total DPS"),
        ("equipment_filters.pdps", "Physical DPS"),
    ] {
        if let Some(value) = mods
            .iter()
            .find(|m| m["Id"] == id)
            .and_then(|m| m["Roll"].as_f64())
            .filter(|n| n.is_finite() && *n > 0.0)
        {
            card.properties.push(format!("{label}: {value:.2}"));
        }
    }

    let mut past_header = false;
    for line in full
        .lines()
        .take(200)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if line.len() >= 4 && line.bytes().all(|b| b == b'-') {
            past_header = true;
            continue;
        }
        if line == "Corrupted" {
            card.corrupted = true;
            continue;
        }
        if !past_header || line.starts_with('{') {
            continue;
        }
        let property = line.split_once(':').is_some_and(|(key, _)| {
            matches!(
                key.trim(),
                "Physical Damage"
                    | "Elemental Damage"
                    | "Fire Damage"
                    | "Cold Damage"
                    | "Lightning Damage"
                    | "Chaos Damage"
                    | "Critical Hit Chance"
                    | "Critical Strike Chance"
                    | "Attacks per Second"
                    | "Reload Time"
                    | "Weapon Range"
                    | "Item Level"
                    | "Required Level"
                    | "Requires Level"
                    | "Rune Sockets"
                    | "Level"
                    | "Str"
                    | "Dex"
                    | "Int"
                    | "Armour"
                    | "Evasion Rating"
                    | "Energy Shield"
                    | "Chance to Block"
                    | "Block Chance"
                    | "Quality"
                    | "Sockets"
                    | "Stack Size"
                    | "Waystone Tier"
                    | "Spirit"
                    | "Requirements"
            )
        }) || line.starts_with("Requires ");
        let actual_mod = mods.iter().any(|m| {
            m["Actual"]
                .as_str()
                .is_some_and(|actual| actual.trim() == line)
        });
        let recognized_mod = line
            .as_bytes()
            .first()
            .is_some_and(|b| matches!(b, b'+' | b'-' | b'0'..=b'9'))
            || matches!(line,"Bejewelled" | "Bejeweled" | "Modifiable" | "Not enhanced")
            || [
                "Adds ",
                "Gain ",
                "Grants ",
                "Trigger ",
                "Cannot ",
                "You ",
                "Your ",
                "Has ",
                "Skills ",
                "Recover ",
                "Regenerate ",
                "No ",
                "All ",
                "Hits ",
                "Attacks ",
                "Enemies ",
                "While ",
                "Life ",
                "Mana ",
                "When ",
                "Every ",
                "Immune ",
                "Inflict ",
                "Damage ",
            ]
            .into_iter()
            .any(|prefix| line.starts_with(prefix));
        let target = if property {
            &mut card.properties
        } else if actual_mod || recognized_mod {
            &mut card.modifiers
        } else {
            continue;
        };
        if target.len() < 40 {
            target.push(line.chars().take(300).collect());
        }
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compact_weapon_uses_canonical_dps_and_keeps_tooltip_order() {
        let raw = "Item Class: Crossbows\r\nRarity: Rare\r\nExample Crossbow\r\nExtravagant Crossbow\r\n--------\r\nPhysical Damage: 335–451\r\nCold Damage: 35–53\r\nAttacks per Second: 1.38\r\n--------\r\nItem Level: 82\r\n--------\r\nAdds 35 to 53 Cold Damage\r\n+3 to Level of all Projectile Skills\r\nCorrupted";
        let item = animori_market::request(json!({"op":"parse","text":raw})).unwrap();
        let card = build(&item, raw);
        assert_eq!(card.title, "Example Crossbow");
        assert_eq!(card.subtitle, "Extravagant Crossbow");
        assert_eq!(card.rarity, "RARE ITEM");
        assert_eq!(
            card.properties,
            [
                "Total DPS: 603.06",
                "Physical DPS: 542.34",
                "Physical Damage: 335–451",
                "Cold Damage: 35–53",
                "Attacks per Second: 1.38",
                "Item Level: 82"
            ]
        );
        assert_eq!(
            card.modifiers,
            [
                "Adds 35 to 53 Cold Damage",
                "+3 to Level of all Projectile Skills"
            ]
        );
        assert!(card.corrupted);
    }

    #[test]
    fn uses_base_without_duplication_and_omits_currency_help() {
        let raw = "Item Class: Stackable Currency\nRarity: Currency\nDivine Orb\n--------\nStack Size: 1/20\n--------\nRight click this item then left click a magic, rare or unique item to apply it.";
        let card = build(&json!({"Base":"Divine Orb","Currency":true}), raw);
        assert_eq!(card.title, "Divine Orb");
        assert!(card.subtitle.is_empty() && card.modifiers.is_empty());
        assert_eq!(card.properties, ["Stack Size: 1/20"]);
        assert!(!card.corrupted);
    }
}
