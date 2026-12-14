//! Item tooltip -> exact supported trade criteria. No fuzzy guessing when
//! a localised, newly added, or ambiguous line has no known provider ID.
use serde_json::Value;

pub const TOOLTIP_ID: i32 = 258;
pub const TOGGLE_TOOLTIP: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 72;

#[derive(Clone)]
pub struct Line {
    pub text: String,
    pub index: Option<usize>,
}

fn normalized(s: &str) -> String {
    s.trim()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn lines(card: &crate::parsed_card::Card, item: &Value) -> Vec<Line> {
    let mods = item["Mods"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let add = |out: &mut Vec<Line>, title: &str, candidates: &[String]| {
        if candidates.is_empty() {
            return;
        }
        out.push(Line {
            text: title.to_owned(),
            index: None,
        });
        for line in candidates {
            let wanted = normalized(line);
            let mut matches = mods.iter().enumerate().filter(|(_, m)| {
                if let Some(raw) = m["Actual"].as_str() {
                    return wanted == normalized(raw);
                }
                let id = m["Id"].as_str().unwrap_or_default();
                let label = wanted.split_once(':').map(|x| x.0).unwrap_or("");
                matches!(
                    (id, label),
                    ("equipment_filters.dps", "total dps")
                        | ("equipment_filters.pdps", "physical dps")
                        | ("equipment_filters.edps", "elemental dps")
                )
            });
            let index = matches
                .next()
                .map(|x| x.0)
                .filter(|_| matches.next().is_none());
            out.push(Line {
                text: line.clone(),
                index,
            });
        }
    };
    let mut out = Vec::new();
    add(&mut out, "PROPERTIES", &card.properties);
    add(&mut out, "ITEM MODIFIERS", &card.modifiers);
    if card.corrupted {
        out.push(Line {
            text: "Corrupted".into(),
            index: None,
        });
    }
    if out.is_empty() {
        out.push(Line {
            text: "No equipment modifiers".into(),
            index: None,
        });
    }
    out
}

pub fn bounds(id: &str, observed: Option<f64>, broad: bool) -> (String, String) {
    let Some(value) = observed.filter(|v| v.is_finite()) else {
        return (String::new(), String::new());
    };
    if !broad {
        return (value.to_string(), value.to_string());
    }
    let discrete = matches!(id, "map_filters.map_tier" | "misc_filters.gem_level");
    let n = if discrete {
        value
    } else {
        ((value - value.abs() * 0.10) * 100.0).round() / 100.0
    };
    (
        n.to_string(),
        if discrete {
            value.to_string()
        } else {
            String::new()
        },
    )
}

/// Return bounded similar/crafting filters without conflating base identity.
/// Advanced unique roll bounds are only used if the item actually supplied them.
pub fn market_bounds(
    id: &str,
    observed: Option<f64>,
    similar: bool,
    base: bool,
    unique: bool,
    limits: (Option<f64>, Option<f64>),
) -> (String, String) {
    let Some(value) = observed else {
        return (String::new(), String::new());
    };
    if !similar || matches!(id, "map_filters.map_tier" | "misc_filters.gem_level") {
        return bounds(id, Some(value), false);
    }
    if id.starts_with("req_filters.") || matches!(id.split_once('.').map(|x| x.1), Some("stat_2905515354" | "stat_3694078435")) {
        return (String::new(), value.to_string());
    }
    if matches!(
        id,
        "type_filters.ilvl"
            | "equipment_filters.rune_sockets"
            | "misc_filters.gem_sockets"
            | "type_filters.quality"
    ) {
        return (value.to_string(), String::new());
    }
    if let (Some(lo), Some(hi)) = limits
        && unique
    {
        let default = (value - (hi - lo) * 0.1).max(lo);
        return (
            ((default * 100.0).floor() / 100.0).to_string(),
            String::new(),
        );
    }
    if base {
        let min = ((value - value.abs() * 0.02) * 100.0).floor() / 100.0;
        return (min.to_string(), String::new());
    }
    bounds(id, Some(value), true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn exact_broad_negative_and_discrete_are_distinct() {
        assert_eq!(
            market_bounds("explicit.stat_2905515354", Some(2.), true, false, true, (Some(0.),Some(20.))),
            ("".into(), "2".into())
        );
        assert_eq!(
            market_bounds("explicit.stat_2905515354", Some(2.), false, false, true, (None,None)),
            ("2".into(), "2".into())
        );
        assert_eq!(
            bounds("explicit.stat_2", Some(17.), false),
            ("17".into(), "17".into())
        );
        assert_eq!(
            bounds("explicit.stat_2", Some(17.), true),
            ("15.3".into(), "".into())
        );
        assert_eq!(
            bounds("explicit.stat_2", Some(-10.), true),
            ("-11".into(), "".into())
        );
        assert_eq!(
            bounds("misc_filters.gem_level", Some(18.), true),
            ("18".into(), "18".into())
        );
    }
    #[test]
    fn unsupported_or_ambiguous_tooltip_lines_are_not_guessed() {
        let item = json!({"Mods":[
            {"Id":"explicit.stat_1","Actual":"+22 Strength"},{"Id":"implicit.stat_1","Actual":"+22 Strength"},
            {"Id":"explicit.stat_2","Actual":"1% increased Attack Speed"},
            {"Id":"equipment_filters.dps","Roll":420.},
        ]});
        let card = crate::parsed_card::Card {
            title: "Sword".into(),
            subtitle: "Blade".into(),
            rarity: "RARE ITEM".into(),
            properties: vec!["Total DPS: 420".into()],
            modifiers: vec![
                "+22 Strength".into(),
                "1% increased Attack Speed".into(),
                "Cannot Ignite".into(),
            ],
            corrupted: false,
        };
        let rows = lines(&card, &item);
        assert_eq!(
            rows.iter().map(|l| l.index).collect::<Vec<_>>(),
            [None, Some(3), None, None, Some(2), None]
        );
    }
}
