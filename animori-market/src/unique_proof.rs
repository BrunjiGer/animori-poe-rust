//! Confirmed item-specific collisions. Names and base types are public facts.
//! Source evidence: matching 2026-12-18 poe.ninja named stats and the local
//! official Trade catalogue, cross-checked with game data and PoB trade hashes.
//! Optional lines require their own printed value, source and verified item pair.
//! Never apply a rule to another base, kind, label or to an unknown Trade ID.
use super::{CATALOG, trade_key};

pub(super) fn exact(pair: (&str, &str), kind: &str, label: &str) -> Option<&'static str> {
    let id = match (kind, label, pair) {
        // additional_all_attributes
        (
            "explicit",
            "# to all attributes",
            ("Abyssus", "Goliath Greathelm")
            | ("Astramentis", "Stellar Amulet")
            | ("Bonemeld", "Gold Amulet")
            | ("Carnage Heart", "Amber Amulet")
            | ("Constricting Command", "Runemastered Viper Cap")
            | ("Constricting Command", "Viper Cap")
            | ("Crown of Eyes", "Runemastered Vermeil Circlet")
            | ("Crown of Eyes", "Vermeil Circlet")
            | ("Eshtera's Path", "Ring")
            | ("Eye of Chayula", "Gold Amulet")
            | ("Pariah's Embrace", "Cloaked Mail")
            | ("Pariah's Embrace", "Runemastered Cloaked Mail")
            | ("Perandus Seal", "Gold Ring")
            | ("Quecholli", "Crumbling Maul")
            | ("Quecholli", "Runeforged Crumbling Maul")
            | ("Safrin's Resolve", "Ring")
            | ("Serpent's Egg", "Gold Amulet")
            | ("Sylvan's Effigy", "Stoic Sceptre")
            | ("The Flesh Poppet", "Runeforged Vicious Talisman")
            | ("The Flesh Poppet", "Vicious Talisman")
            | ("The Hallowed Monarch", "Lavish Crown")
            | ("Veil of the Night", "Martyr Crown")
            | ("Veil of the Night", "Runemastered Martyr Crown")
            | ("Zaida's Longevity", "Ring"),
        ) => "explicit.stat_1379411836",
        // local_ward
        (
            "explicit",
            "# to maximum runic ward",
            ("Svalinn", "Crucible Tower Shield")
            | ("Svalinn", "Runemastered Crucible Tower Shield"),
        ) => "explicit.stat_774059442",
        // base_spirit_from_equipment
        (
            "explicit",
            "# to spirit",
            ("Alpha's Howl", "Plumed Cap")
            | ("Alpha's Howl", "Runemastered Plumed Cap")
            | ("Ancestral Arbalest", "Piercing Crossbow")
            | ("Beacon of Azis", "Solar Amulet")
            | ("Chober Chaber", "Leaden Greathammer")
            | ("Chober Chaber", "Runeforged Leaden Greathammer")
            | ("Enfolding Dawn", "Pilgrim Vestments")
            | ("Enfolding Dawn", "Runemastered Pilgrim Vestments")
            | ("Gloamgown", "Elementalist Robe")
            | ("Ligurium Talisman", "Lapis Amulet")
            | ("Pariah's Embrace", "Cloaked Mail")
            | ("Pariah's Embrace", "Runemastered Cloaked Mail")
            | ("Prism Guardian", "Intricate Crest Shield")
            | ("Prism Guardian", "Runemastered Intricate Crest Shield")
            | ("Silks of Veneration", "Arcane Raiment")
            | ("Soul Mantle", "Runemastered Sacrificial Mantle")
            | ("Soul Mantle", "Sacrificial Mantle")
            | ("The Fallen Formation", "Lamellar Mail")
            | ("The Leviathan", "Chieftain Cuirass")
            | ("Waveshaper", "Runemastered Tideseer Mantle")
            | ("Waveshaper", "Tideseer Mantle")
            | ("Yriel's Fostering", "Strider Vest"),
        ) => "explicit.stat_3981240776",
        // keystone_blood_magic
        (
            "explicit",
            "blood magic",
            ("Blood Price", "Fierce Greathelm")
            | ("Blood Price", "Runemastered Fierce Greathelm")
            | ("Mask of the Sanguimancer", "Face Mask")
            | ("Mask of the Sanguimancer", "Runemastered Face Mask"),
        ) => "explicit.stat_2801937280",
        // enemies_in_presence_are_blinded
        (
            "explicit",
            "enemies in your presence are blinded",
            ("Sandstorm Visage", "Chain Tiara"),
        ) => "explicit.stat_1464727508",
        // enemies_in_presence_are_blinded_by_the_wendigo
        (
            "explicit",
            "enemies in your presence are blinded",
            ("Gloomform", "Runemastered Waxed Jacket")
            | ("Gloomform", "Waxed Jacket")
            | ("Vestige of Darkness", "Runemastered Tenebrous Crown")
            | ("Vestige of Darkness", "Tenebrous Crown"),
        ) => "explicit.stat_2080373320",
        // experience_gain_+%
        (
            "explicit",
            "#% increased experience gain",
            ("Cornathaum", "Heavy Crown") | ("Cornathaum", "Runemastered Heavy Crown"),
        ) => "explicit.stat_3666934677",
        // keystone_pain_attunement
        (
            "explicit",
            "pain attunement",
            ("Crown of Thorns", "Runemastered Twig Circlet") | ("Crown of Thorns", "Twig Circlet"),
        ) => "explicit.stat_98977150",
        // keystone_unwavering_stance
        (
            "explicit",
            "unwavering stance",
            ("Ezomyte Peak", "Runemastered Soldier Greathelm")
            | ("Ezomyte Peak", "Soldier Greathelm"),
        ) => "explicit.stat_1683578560",
        // keystone_zealots_oath
        ("explicit", "zealot's oath", ("Geofri's Sanctuary", "Revered Vestments")) => {
            "explicit.stat_1315418254"
        }
        // keystone_giants_blood
        (
            "explicit",
            "giant's blood",
            ("Treefingers", "Riveted Mitts") | ("Treefingers", "Runemastered Riveted Mitts"),
        ) => "explicit.stat_1875158664",
        // keystone_eldritch_battery
        (
            "explicit",
            "eldritch battery",
            ("Visage of Ayah", "Beaded Circlet")
            | ("Visage of Ayah", "Runemastered Beaded Circlet"),
        ) => "explicit.stat_2262736444",
        // keystone_vaal_pact
        (
            "explicit",
            "vaal pact",
            ("Atziri's Acuity", "Moulded Mitts")
            | ("Atziri's Acuity", "Runemastered Moulded Mitts"),
        ) => "explicit.stat_2257118425",
        // additional_all_attributes
        (
            "implicit",
            "# to all attributes",
            ("Astramentis", "Stellar Amulet")
            | ("Fellflight", "Stellar Amulet")
            | ("Fixation of Yix", "Stellar Amulet")
            | ("Hinekora's Sight", "Stellar Amulet")
            | ("Hinekora's Will", "Stellar Amulet")
            | ("Strugglescream", "Stellar Amulet"),
        ) => "implicit.stat_1379411836",
        // base_maximum_ward
        (
            "implicit",
            "# to maximum runic ward",
            ("Duality", "Runemastered Warding Quarterstaff")
            | ("Duality", "Warding Quarterstaff")
            | ("Eventide Petals", "Veridical Chain"),
        ) => "implicit.stat_3336230913",
        // base_spirit_from_equipment
        (
            "implicit",
            "# to spirit",
            ("Beacon of Azis", "Solar Amulet")
            | ("Fireflower", "Solar Amulet")
            | ("Immaculate Adherence", "Solar Amulet")
            | ("Sacrosanctum", "Runemastered Corvus Mantle"),
        ) => "implicit.stat_3981240776",
        // UniqueLocalDazeBuildup1: local_weapon_daze_chance_%, not global daze
        (
            "explicit",
            "dazes on hit",
            ("Nazir's Judgement", "Steelpoint Quarterstaff")
            | ("Nazir's Judgement", "Runeforged Steelpoint Quarterstaff"),
        ) => "explicit.stat_2933846633",
        // UniqueKulemakSpiritAndSpiritReservationEfficiency_1: the flat part only
        ("desecrated", "# to spirit", ("The Unborn Lich", "Ravenous Staff")) => {
            "desecrated.stat_3981240776"
        }
        // UniqueShrineBuffAlternating1: both durations are constants.
        (
            "explicit",
            "every 10 seconds, gain a random non-damaging shrine buff for 20 seconds",
            ("The Hammer of Faith", "Giant Maul"),
        ) => "explicit.stat_2879778895",
        _ => return None,
    };
    let signature = trade_key(&format!("{kind}|{label}"));
    (CATALOG.captions.get(id) == Some(&signature) && super::unique_pair_in_index(pair.0, pair.1))
        .then_some(id)
}

// GGG 1.0 removed the fixed keystone. The historical Mail Sabatons
// exported keystone_iron_reflexes (UniqueIronReflexes1). The other Trade
// caption belongs to local_vivisection_random_keystone_index. Require
// explicit evidence on the clipboard, never infer the line from the name.
pub(super) fn legacy_keystone(
    pair: (&str, &str),
    kind: &str,
    label: &str,
    lines: &[String],
    index: usize,
) -> Option<&'static str> {
    if pair != ("The Knight-errant", "Mail Sabatons")
        || kind != "explicit"
        || label != "iron reflexes"
    {
        return None;
    }
    let header = lines.get(index.checked_sub(1)?)?.trim();
    let body = header.strip_prefix('{')?.strip_suffix('}')?.trim();
    if !body.starts_with("Unique Modifier")
        || super::clipboard_modifier_group(header) != Some("explicit")
        || !lines
            .get(index)?
            .trim()
            .eq_ignore_ascii_case("Iron Reflexes")
        || lines.iter().any(|s| {
            let s = s.to_ascii_lowercase();
            s.contains("valour") || s.contains("alternating every")
        })
    {
        return None;
    }
    let id = "explicit.stat_326965591";
    (CATALOG.captions.get(id) == Some(&trade_key("explicit|iron reflexes"))
        && super::unique_pair_in_index(pair.0, pair.1))
    .then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn selected(
        class: &str,
        name: &str,
        base: &str,
        lines: &str,
        expected: &[(&str, Option<f64>)],
    ) {
        use super::super::{Choice, build, parse};
        let raw = format!(
            "Item Class: {class}\nRarity: Unique\n{name}\n{base}\n--------\nItem Level: 80\n--------\n{lines}"
        );
        let item = parse(&raw).unwrap();
        let mut choices = Vec::new();
        for &(id, roll) in expected {
            let found = item
                .mods
                .iter()
                .find(|x| x.id == id)
                .unwrap_or_else(|| panic!("{raw}: missing {id}"));
            assert_eq!(found.roll, roll);
            choices.push(Choice {
                id: found.id.clone(),
                min: roll,
                max: None,
            });
        }
        let q = build(&item, &choices, true, false);
        let filters = q["query"]["stats"][0]["filters"].as_array().unwrap();
        assert_eq!(filters.len(), expected.len());
        for &(id, roll) in expected {
            let f = filters.iter().find(|f| f["id"] == id).unwrap();
            assert_eq!(f["value"]["min"].as_f64(), roll);
            assert!(f["value"]["max"].is_null() && f["value"]["option"].is_null());
        }
    }
    #[test]
    fn nazir_daze_uses_local_weapon_id_on_both_known_bases() {
        for base in [
            "Steelpoint Quarterstaff",
            "Runeforged Steelpoint Quarterstaff",
        ] {
            selected(
                "Quarterstaves",
                "Nazir's Judgement",
                base,
                "{ Unique Modifier }\nDazes on Hit",
                &[("explicit.stat_2933846633", None)],
            );
        }
        assert_eq!(
            exact(
                ("Nazir's Judgement", "Other Quarterstaff"),
                "explicit",
                "dazes on hit"
            ),
            None
        );
    }
    #[test]
    fn lich_desecrated_spirit_keeps_two_independent_printed_rolls() {
        selected(
            "Staves",
            "The Unborn Lich",
            "Ravenous Staff",
            "{ Desecrated Modifier }\n+78 to Spirit\n12% increased Spirit Reservation Efficiency of Skills",
            &[
                ("desecrated.stat_3981240776", Some(78.)),
                ("desecrated.stat_53386210", Some(12.)),
            ],
        );
        assert_eq!(
            exact(
                ("The Unborn Lich", "Ravenous Staff"),
                "explicit",
                "# to spirit"
            ),
            None
        );
        assert_eq!(
            exact(
                ("The Unborn Lich", "Other Staff"),
                "desecrated",
                "# to spirit"
            ),
            None
        );
    }
    #[test]
    fn faith_shrine_has_no_roll_and_requires_both_durations() {
        let line = "Every 10 seconds, gain a random non-damaging Shrine buff for 20 seconds";
        selected(
            "Two Hand Maces",
            "The Hammer of Faith",
            "Giant Maul",
            line,
            &[("explicit.stat_2879778895", None)],
        );
        for text in [
            line.replace("10", "11"),
            line.replace("20", "21"),
            format!("{line} (implicit)"),
        ] {
            let raw = format!(
                "Item Class: Two Hand Maces\nRarity: Unique\nThe Hammer of Faith\nGiant Maul\n--------\n{text}"
            );
            let item = super::super::parse(&raw).unwrap();
            assert!(!item.mods.iter().any(|x| x.id == "explicit.stat_2879778895"));
        }
    }
    #[test]
    fn knight_legacy_requires_the_printed_intrinsic_on_its_original_base() {
        let old = "{ Unique Modifier }\nIron Reflexes";
        selected(
            "Boots",
            "The Knight-errant",
            "Mail Sabatons",
            old,
            &[("explicit.stat_326965591", None)],
        );
        for (base, lines) in [
            ("Mail Sabatons", "{ Prefix Modifier }\nIron Reflexes"),
            (
                "Mail Sabatons",
                "{ Unique Modifier }\nIron Reflexes (implicit)",
            ),
            (
                "Mail Sabatons",
                "{ Unique Modifier }\nIron Reflexes\nGain 1 Valour for every metre travelled",
            ),
            (
                "Mail Sabatons",
                "{ Unique Modifier }\nIron Reflexes\nAlternating every 5 seconds:",
            ),
            ("Runemastered Mail Sabatons", old),
        ] {
            let raw = format!(
                "Item Class: Boots\nRarity: Unique\nThe Knight-errant\n{base}\n--------\n{lines}"
            );
            let item = super::super::parse(&raw).unwrap();
            assert!(!item.mods.iter().any(|x| x.id == "explicit.stat_326965591"
                || x.id.starts_with("explicit.stat_3831171903")));
        }
    }
    #[test]
    fn knight_errant_current_stats_do_not_select_legacy_iron_reflexes() {
        for base in ["Mail Sabatons", "Runemastered Mail Sabatons"] {
            selected(
                "Boots",
                "The Knight-errant",
                base,
                "Gain 1 Valour for every metre travelled\nAlternating every 5 seconds:\n100% increased Armour\n100% increased Evasion Rating",
                &[
                    ("explicit.stat_3633615598", Some(1.)),
                    ("explicit.stat_3686924792", None),
                ],
            );
            let raw = format!(
                "Item Class: Boots\nRarity: Unique\nThe Knight-errant\n{base}\n--------\nIron Reflexes"
            );
            let item = super::super::parse(&raw).unwrap();
            assert!(!item.mods.iter().any(|x| x.id == "explicit.stat_326965591"
                || x.id.starts_with("explicit.stat_3831171903")));
        }
    }
    #[test]
    fn intrinsic_keystones_are_not_the_selectable_keystone_stat() {
        use super::super::{Choice, build, parse};
        for (class, name, base, line, id) in [
            (
                "Helmets",
                "Crown of Thorns",
                "Twig Circlet",
                "Pain Attunement",
                "explicit.stat_98977150",
            ),
            (
                "Helmets",
                "Ezomyte Peak",
                "Runemastered Soldier Greathelm",
                "Unwavering Stance",
                "explicit.stat_1683578560",
            ),
            (
                "Helmets",
                "Visage of Ayah",
                "Beaded Circlet",
                "Eldritch Battery",
                "explicit.stat_2262736444",
            ),
            (
                "Gloves",
                "Treefingers",
                "Riveted Mitts",
                "Giant's Blood",
                "explicit.stat_1875158664",
            ),
            (
                "Body Armours",
                "Geofri's Sanctuary",
                "Revered Vestments",
                "Zealot's Oath",
                "explicit.stat_1315418254",
            ),
            (
                "Helmets",
                "Cornathaum",
                "Heavy Crown",
                "5% increased Experience gain",
                "explicit.stat_3666934677",
            ),
        ] {
            let raw =
                format!("Item Class: {class}\nRarity: Unique\n{name}\n{base}\n--------\n{line}");
            let item = parse(&raw).unwrap();
            let found = item
                .mods
                .iter()
                .find(|m| m.id == id)
                .unwrap_or_else(|| panic!("{name}"));
            assert_eq!(found.roll, (name == "Cornathaum").then_some(5.0));
            let query = build(
                &item,
                &[Choice {
                    id: found.id.clone(),
                    min: found.roll,
                    max: None,
                }],
                true,
                false,
            );
            let filter = &query["query"]["stats"][0]["filters"][0];
            assert_eq!(filter["id"], id);
            assert!(filter["value"]["option"].is_null());
            assert_eq!(filter["value"]["min"].as_f64(), found.roll);
        }
        assert_eq!(
            exact(
                ("The Knight-errant", "Mail Sabatons"),
                "explicit",
                "iron reflexes"
            ),
            None
        );
        assert_eq!(
            exact(
                ("Crown of Thorns", "Twig Circlet"),
                "implicit",
                "pain attunement"
            ),
            None
        );
        assert_eq!(
            exact(
                ("Ezomyte Peak", "Soldier Greathelm"),
                "explicit",
                "pain attunement"
            ),
            None
        );
    }

    #[test]
    fn identical_text_different_ids_and_real_negative_cases() {
        let blind = "enemies in your presence are blinded";
        let at = |name, base| exact((name, base), "explicit", blind);
        assert_eq!(
            at("Sandstorm Visage", "Chain Tiara"),
            Some("explicit.stat_1464727508")
        );
        assert_eq!(
            at("Vestige of Darkness", "Runemastered Tenebrous Crown"),
            Some("explicit.stat_2080373320")
        );
        assert_eq!(
            at("Gloomform", "Runemastered Waxed Jacket"),
            Some("explicit.stat_2080373320")
        );
        assert_eq!(
            at("Vestige of Darkness", "Tenebrous Crown"),
            Some("explicit.stat_2080373320")
        );
        assert_eq!(
            at("Gloomform", "Waxed Jacket"),
            Some("explicit.stat_2080373320")
        );
        assert_eq!(at("Sandstorm Visage", "Missing base"), None);
        assert_eq!(
            exact(
                ("Greentusk", "Sanctuary Sword"),
                "explicit",
                "# to all attributes"
            ),
            None
        );
        assert_eq!(
            exact(
                ("Duality", "Warding Quarterstaff"),
                "explicit",
                "# to maximum runic ward"
            ),
            None
        );
        assert_eq!(
            exact(
                ("Svalinn", "Crucible Tower Shield"),
                "explicit",
                "# to maximum runic ward"
            ),
            Some("explicit.stat_774059442")
        );
        assert!(!super::super::unique_pair_in_index(
            "INCOMPLETE",
            "Bastard Sword"
        ));
        assert!(!super::super::unique_names_for_base("Bastard Sword").contains(&"INCOMPLETE"));
        assert_eq!(super::super::ordinary_unique_base("Grand Spectrum"), None);
        assert_eq!(
            super::super::ordinary_unique_base("Aurseize"),
            Some("Layered Gauntlets")
        );
    }
}
