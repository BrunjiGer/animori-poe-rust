//! Author-candidate data can corroborate exact per-item stats. It is an
//! additional proof source, not a fuzzy or caption-only fallback.
use super::{BlockReason, CATALOG, NUMBER, normalize, numbers};
use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};

struct Candidate {
    id: Result<String, BlockReason>,
    slots: Vec<Option<f64>>, // None is a sortable roll placeholder.
}
pub(super) struct Match<'a> {
    pub(super) id: &'a str,
    pub(super) rolls: Option<Vec<f64>>,
}
type Entries = HashMap<(String, String), HashMap<(String, String), Vec<Candidate>>>;
static SLOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#|[+-]?[0-9]+(?:[.,][0-9]+)?").unwrap());

static UNIQUE_STATS: LazyLock<Entries> = LazyLock::new(|| {
    let values: Vec<[String; 5]> = serde_json::from_slice(
        include_bytes!(concat!(env!("OUT_DIR"), "/unique-stat-signatures.json")),
    ).expect("verified local unique-stat signature format");
    index_rows(values)
});

fn index_rows(rows: Vec<[String; 5]>) -> Entries {
    let mut out = Entries::new();
    for [name, base, source, caption, id] in rows {
        if !matches!(source.as_str(), "explicit" | "implicit" | "fractured" | "desecrated")
            || caption.trim().is_empty()
            || !CATALOG.named_bases.contains(&format!("{name}\x1f{base}"))
        {
            continue;
        }
        let result = if id.is_empty() {
            Err(BlockReason::Ambiguous)
        } else {
            let Some((kind, number)) = id.split_once(".stat_") else { continue; };
            if kind != source || number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit())
                || !CATALOG.captions.contains_key(&id)
            {
                continue;
            }
            Ok(id)
        };
        let caption = normalize(&caption);
        let shape = normalize(&NUMBER.replace_all(&caption, "#"));
        let slots: Vec<_> = SLOT.find_iter(&caption).map(|x| numbers(x.as_str()).next()).collect();
        let list = out.entry((name, base)).or_default().entry((source, shape)).or_default();
        if let Some(other) = list.iter_mut().find(|x| x.slots == slots) {
            if other.id != result { other.id = Err(BlockReason::Ambiguous); }
        } else {
            list.push(Candidate { id: result, slots });
        }
    }
    out
}

pub(super) fn exact(name: &str, base: &str, kind: &str, label: &str, visible_text: &str)
    -> Option<Result<Match<'static>, BlockReason>>
{
    let item = UNIQUE_STATS.get(&(name.to_owned(), base.to_owned()))?;
    let variants = item.get(&(kind.to_owned(), label.to_owned()))?;
    Some(match_candidates(variants, visible_text))
}

fn match_candidates<'a>(variants: &'a [Candidate], visible_text: &str)
    -> Result<Match<'a>, BlockReason>
{
    let nums: Vec<_> = numbers(visible_text).collect();
    let mut selected: Option<Match<'_>> = None;
    for c in variants {
        let fixed = c.slots.iter().any(|x| x.is_some());
        if fixed && (nums.len() != c.slots.len() || nums.iter().zip(&c.slots)
            .any(|(&value, slot)| slot.is_some_and(|expected| value != expected)))
        {
            continue;
        }
        let id = c.id.as_ref().map_err(|e| *e)?;
        let rolls = fixed.then(|| nums.iter().zip(&c.slots)
            .filter_map(|(&value, slot)| slot.is_none().then_some(value)).collect());
        if selected.as_ref().is_some_and(|old| old.id != id || old.rolls != rolls) {
            return Err(BlockReason::Ambiguous);
        }
        selected = Some(Match { id, rolls });
    }
    selected.ok_or(BlockReason::UnverifiedVariant)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, base: &str, kind: &str, caption: &str, id: &str) -> [String; 5] {
        [name, base, kind, caption, id].map(str::to_owned)
    }

    #[test]
    fn exact_identity_source_and_known_ids_only_and_conflicts_stay_blocked() {
        let i = index_rows(vec![
            row("Astramentis", "Stellar Amulet", "explicit", "# to all Attributes", "explicit.stat_1379411836"),
            row("Astramentis", "Stellar Amulet", "implicit", "# to all Attributes", "implicit.stat_1379411836"),
            row("Astramentis", "Stellar Amulet", "explicit", "# to all Attributes", "explicit.stat_2897413282"),
            row("Astramentis", "Stellar Amulet", "explicit", "# to all Attributes", "explicit.stat_1379411836"),
            row("Astramentis", "Stellar Amulet", "fractured", "# to all Attributes", ""),
            row("Astramentis", "Stellar Amulet", "implicit", "# to all Attributes", "explicit.stat_1379411836"),
            row("Astramentis", "Unknown Base", "explicit", "# to all Attributes", "explicit.stat_1379411836"),
            row("Astramentis", "Stellar Amulet", "explicit", "# unverified id", "explicit.stat_999999999911"),
        ]);
        assert_eq!(i.len(), 1, "no wildcards across bases");
        let keys = i.get(&("Astramentis".into(), "Stellar Amulet".into())).unwrap();
        assert_eq!(keys.len(), 3);
        let resolve = |kind: &str| match_candidates(
            &keys[&(kind.into(),"# to all attributes".into())], "+5 to all Attributes"
        ).map(|m| m.id);
        assert_eq!(resolve("explicit"), Err(BlockReason::Ambiguous));
        assert_eq!(resolve("implicit"), Ok("implicit.stat_1379411836"));
        assert_eq!(resolve("fractured"), Err(BlockReason::Ambiguous));
    }

    #[test]
    fn literal_timing_is_not_an_item_roll_or_a_loose_match() {
        let table = index_rows(vec![row("Aegis Aurora", "Deified Crest Shield", "explicit",
            "Recover Energy Shield equal to #% of Armour over 4 seconds when you Block",
            "explicit.stat_1574714713")]);
        let keys=&table[&("Aegis Aurora".into(), "Deified Crest Shield".into())];
        let entries=&keys[&("explicit".into(),"recover energy shield equal to #% of armour over # seconds when you block".into())];
        let good=match_candidates(entries,"Recover Energy Shield equal to 2% of Armour over 4 seconds when you Block").unwrap();
        assert_eq!(good.id,"explicit.stat_1574714713");
        assert_eq!(good.rolls,Some(vec![2.]));
        assert!(matches!(match_candidates(entries,"Recover Energy Shield equal to 2% of Armour over 7 seconds when you Block"),
            Err(BlockReason::UnverifiedVariant)));
    }

    #[test]
    fn private_table_round_trips_across_the_exact_parser() {
        // Public/default builds do not embed the externally sourced table.
        // For a private build, exercise every trusted signature through the
        // same clipboard parser Alt+E uses, not just the lookup table itself.
        let raw: Vec<[String; 5]> = serde_json::from_slice(
            include_bytes!(concat!(env!("OUT_DIR"), "/unique-stat-signatures.json")),
        ).unwrap();
        if raw.is_empty() { return; }
        let admitted = UNIQUE_STATS.values().flat_map(|m|m.values()).flatten().filter(|c|c.id.is_ok()).count();
        let mut checked = 0;
        let mut unsupported = Vec::new();
        for [name, base, kind, caption, id] in &raw {
            if id.is_empty() { continue; }
            let suffix = if kind == "explicit" { String::new() } else {format!(" ({kind})")};
            let property = caption.replace('#', "17");
            let clipboard = format!("Rarity: Unique\n{name}\n{base}\n--------\n{property}{suffix}");
            let result = super::super::parse(&clipboard).unwrap();
            if result.mods.iter().any(|m| &m.id == id) {
                checked += 1;
            } else {
                unsupported.push(format!("{name} / {base} / {kind} / {caption} / {id}"));
            }
        }
        println!("Signature audit: {} identity pairs; {} rows supplied; {admitted} admitted; {checked} parse round-trips; {} withheld at parser", UNIQUE_STATS.len(), raw.len(), unsupported.len());
        for row in unsupported.iter().take(120) { println!("Withheld in clipboard parser: {row}"); }
        assert_eq!(checked, admitted, "trusted signatures lost in clipboard parser: {unsupported:?}");
    }
}
