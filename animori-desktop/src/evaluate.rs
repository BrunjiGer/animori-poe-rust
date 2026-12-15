//! Local interpretation of public Evaluate profiles; no external pricing model.
//! We never synthesize prices or send out an unrecognized modifier.
use crate::tooltip_ui;
use serde_json::Value;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Default)]
pub enum Profile {
    Craft,
    #[default]
    Quick,
    Exact,
    Broad,
    Eighty,
    Seventy,
}

impl Profile {
    pub fn name(self) -> &'static str {
        match self {
            Self::Craft => "Crafting Base",
            Self::Quick => "Quick Price",
            Self::Exact => "Exact Match",
            Self::Broad => "Broad (-10%)",
            Self::Eighty => "80%",
            Self::Seventy => "70%",
        }
    }

    pub fn options(item: &Value, gear: bool) -> &'static [Self] {
        if item["Unique"] == true {
            &[Self::Exact, Self::Broad, Self::Eighty, Self::Seventy]
        } else if gear {
            &[Self::Craft, Self::Quick, Self::Broad]
        } else {
            &[Self::Quick, Self::Broad]
        }
    }

    pub fn initial(item: &Value, gear: bool, raw: &str) -> Self {
        if item["Unique"] == true {
            Self::Exact
        } else if gear
            && (item["Normal"] == true
                || raw.lines().any(|s| s.trim() == "Exceptional")
                || item["Mods"].as_array().is_some_and(|mods| {
                    mods.iter().any(|m| {
                        m["Id"]
                            .as_str()
                            .is_some_and(|id| id.starts_with("fractured."))
                    })
                }))
        {
            Self::Craft
        } else {
            Self::Quick
        }
    }

    pub fn base_mod(id: &str) -> bool {
        matches!(
            id,
            "type_filters.ilvl" | "type_filters.quality" | "equipment_filters.rune_sockets"
        ) || id.starts_with("implicit.")
            || id.starts_with("fractured.")
            || id.starts_with("misc_filters.corrupted:")
            || id.starts_with("misc_filters.mirrored:")
    }

    pub fn defaults(
        self,
        model: &Value,
        id: &str,
        value: Option<f64>,
        unique: bool,
    ) -> (String, String) {
        let limits = (model["Lower"].as_f64(), model["Upper"].as_f64());
        let Some(v) = value.filter(|n| n.is_finite()) else {
            return Default::default();
        };
        if matches!(id, "map_filters.map_tier" | "misc_filters.gem_level") {
            return tooltip_ui::bounds(id, Some(v), false);
        }
        if matches!(
            id,
            "type_filters.ilvl"
                | "type_filters.quality"
                | "equipment_filters.rune_sockets"
                | "misc_filters.gem_sockets"
        ) {
            return (v.to_string(), String::new());
        }
        let label = model["Caption"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let inverse = id.starts_with("req_filters.")
            || id == "equipment_filters.reload_time"
            || matches!(
                id.split_once('.').map(|x| x.1),
                Some("stat_2905515354" | "stat_3694078435")
            )
            || (label.starts_with("you take ") && label.contains("of damage from blocked hits"))
            || label.contains("fewer enemies to be surrounded")
            || label.contains("increased tribute")
            || label.contains("reduced movement speed penalty from using skills while moving");
        if inverse {
            // Never silently worsen the player's ceiling (e.g. 2% taken on block).
            return (String::new(), v.to_string());
        }
        // Exact Match keeps this item's identity and today's observed
        // threshold. For beneficial rolls, better values are comparable.
        // Only an explicit user-entered upper limit should cap that stat.
        match self {
            Self::Craft | Self::Quick | Self::Exact => (v.to_string(), String::new()),
            Self::Broad => tooltip_ui::market_bounds(id, Some(v), true, false, unique, limits),
            Self::Eighty | Self::Seventy => {
                let delta = if self == Self::Eighty { 0.2 } else { 0.3 };
                let floor = match limits {
                    (Some(lo), Some(hi)) if lo <= v && hi >= v => (v - (hi - lo) * delta).max(lo),
                    _ => v - v.abs() * delta,
                };
                (((floor * 100.).round() / 100.).to_string(), String::new())
            }
        }
    }
}

pub fn gem(item: &Value) -> bool {
    item["Mods"]
        .as_array()
        .is_some_and(|mods| mods.iter().any(|m| m["Id"] == "misc_filters.gem_level"))
}

pub fn auto_search(item: &Value, raw: &str) -> bool {
    if item["Category"]
        .as_str()
        .is_some_and(|c| c.starts_with("map."))
    {
        return false;
    }
    (item["Unique"] == true && item["Unidentified"] != true && item["Name"].is_string())
        || gem(item)
        || (item["Currency"] == true && crate::compact_price::stack_size(raw).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn profile_and_search_are_separate() {
        let base = json!({"Normal":true});
        assert_eq!(Profile::initial(&base, true, ""), Profile::Craft);
        let broken = json!({"Rare":true,"Mods":[{"Id":"fractured.stat_42"}]});
        assert_eq!(Profile::initial(&broken, true, ""), Profile::Craft);
        assert!(!auto_search(&broken, ""));
        let rare = json!({"Rare":true});
        assert_eq!(Profile::initial(&rare, true, ""), Profile::Quick);
        assert_eq!(
            Profile::initial(&rare, true, "Exceptional\n"),
            Profile::Craft
        );
        let unique = json!({"Unique":true,"Name":"Svalinn"});
        assert_eq!(Profile::initial(&unique, false, ""), Profile::Exact);
        assert!(auto_search(&unique, ""));
        assert!(!auto_search(
            &json!({"Unique":true,"Unidentified":true}),
            ""
        ));
        assert!(!auto_search(
            &json!({"Unique":true,"Category":"map.tablet","Name":"U"}),
            ""
        ));
        assert!(auto_search(&json!({"Currency":true}), "Stack Size: 1/10"));
        assert!(auto_search(
            &json!({"Mods":[{"Id":"misc_filters.gem_level"}]}),
            ""
        ));
        assert!(!Profile::base_mod("equipment_filters.ar"));
        assert!(!Profile::base_mod("explicit.stat_42"));
        assert!(Profile::base_mod("fractured.stat_42"));
    }

    #[test]
    fn weaker_comparables_and_inverse_limits() {
        let row = json!({});
        let id = "explicit.stat_42";
        for (p, floor) in [
            (Profile::Quick, "100"),
            (Profile::Broad, "90"),
            (Profile::Eighty, "80"),
            (Profile::Seventy, "70"),
        ] {
            assert_eq!(
                p.defaults(&row, id, Some(100.), true),
                (floor.into(), String::new())
            );
            assert_eq!(
                p.defaults(&row, "explicit.stat_2905515354", Some(2.), true),
                (String::new(), "2".into())
            );
        }
        assert_eq!(
            Profile::Eighty.defaults(&row, id, Some(-10.), true).0,
            "-12"
        );
        assert_eq!(
            Profile::Seventy
                .defaults(&json!({"Lower":20,"Upper":30}), id, Some(21.), true)
                .0,
            "20"
        );
        assert_eq!(
            Profile::Exact.defaults(&row, id, Some(17.), true),
            ("17".into(), "".into())
        );
        assert_eq!(
            Profile::Quick.defaults(&row, "req_filters.lvl", Some(80.), false),
            (String::new(), "80".into())
        );
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SortBy {
    #[default]
    Price,
    Listed,
    Dps,
    Level,
    ItemLevel,
    GemLevel,
    Quality,
}

pub fn app_metric(item: &Value, profile: Profile) -> SortBy {
    if profile == Profile::Craft {
        SortBy::ItemLevel
    } else if gem(item) {
        SortBy::GemLevel
    } else if item["Category"]
        .as_str()
        .is_some_and(|c| c.starts_with("weapon."))
    {
        SortBy::Dps
    } else if item["Unique"] == true {
        SortBy::Level
    } else {
        SortBy::ItemLevel
    }
}

impl SortBy {
    pub fn field(self) -> &'static str {
        match self {
            Self::Price => "price",
            Self::Listed => "indexed",
            Self::Dps => "dps",
            Self::Level => "level",
            Self::ItemLevel => "ilvl",
            Self::Quality => "quality",
            Self::GemLevel => "gem_level",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Price => "PRICE",
            Self::Listed => "LISTED",
            Self::Dps => "DPS",
            Self::Level => "rLvL",
            Self::ItemLevel => "iLvL",
            Self::Quality => "Q%",
            Self::GemLevel => "LvL",
        }
    }
    pub fn value(self, row: &crate::market::Listing) -> String {
        let prop = |prefix: &str| {
            row.details
                .iter()
                .find_map(|s| s.strip_prefix(prefix))
                .and_then(|s| {
                    s.trim()
                        .trim_start_matches('+')
                        .split(['%', ' '])
                        .next()?
                        .parse::<u16>()
                        .ok()
                })
                .map(|v| v.to_string())
        };
        match self {
            Self::Dps => row.total_dps.map(|v| format!("{v:.0}")),
            Self::Level => row.required_level.map(|l| l.to_string()),
            Self::ItemLevel => prop("Item level:"),
            Self::Quality => prop("Quality:"),
            Self::GemLevel => prop("Level:"),
            _ => None,
        }
        .unwrap_or_else(|| "—".into())
    }
}

/// Compare only when every price has a recent, same-league denominator.
/// Keep the trade service's order for a mixed ledger with incomplete FX.
pub fn normalized(
    book: &crate::prices::Book,
    offers: &[crate::market::Listing],
    league: &str,
) -> Option<Vec<f64>> {
    if league != book.league || offers.iter().all(|o| o.currency == offers[0].currency) {
        return None;
    }
    let now = chrono::Utc::now();
    offers
        .iter()
        .map(|o| {
            let name = match o.currency.as_str() {
                "chaos" => return Some(o.price),
                "exalted" => "Exalted Orb",
                "divine" => "Divine Orb",
                "mirror" => "Mirror of Kalandra",
                _ => return None,
            };
            let q = book.quote(name, now)?;
            let value = o.price * q.value;
            (q.fresh && value.is_finite()).then_some(value)
        })
        .collect()
}

pub fn common_value(
    offers: &[crate::market::Listing],
    prices: &[f64],
    index: usize,
) -> Option<String> {
    if prices.len() != offers.len() || prices.is_empty() {
        return None;
    }
    let mut counts = std::collections::BTreeMap::new();
    for o in offers {
        *counts.entry(o.currency.as_str()).or_insert(0usize) += 1;
    }
    let (currency, _) = counts.into_iter().max_by_key(|(_, n)| *n)?;
    if currency == offers.get(index)?.currency {
        return None;
    }
    let common = offers.iter().position(|o| o.currency == currency)?;
    let v = prices[index] * offers[common].price / prices[common];
    (v.is_finite() && v > 0.0).then(|| {
        if v < 0.01 {
            format!("<0.01 {currency}")
        } else {
            format!("~{v:.2} {currency}")
        }
    })
}

#[cfg(test)]
mod price_tests {
    use super::*;
    #[test]
    fn comparison_uses_one_complete_recent_league() {
        let mut book = crate::prices::Book::default();
        let listing = |price, unit: &str| crate::market::Listing {
            price,
            currency: unit.into(),
            name: "Item".into(),
            age: String::new(),
            seller_state: None,
            account: None,
            required_level: Some(22),
            total_dps: None,
            details: vec!["Quality: +12% (augmented)".into(), "Item level: 76".into()],
        };
        let offers = [
            listing(0.5, "divine"),
            listing(25.0, "chaos"),
            listing(55.0, "chaos"),
        ];
        book.league = "Test".into();
        book.source_at = Some(chrono::Utc::now());
        assert!(normalized(&book, &offers, "Test").is_none());
        book.exchange(&serde_json::json!({"core":{"primary":"chaos","rates":{}},
                "items":[{"id":"divine","name":"Divine Orb"}],
                "lines":[{"id":"divine","primaryValue":100}]}))
            .unwrap();
        assert!(normalized(&book, &offers, "Other").is_none());
        let values = normalized(&book, &offers, "Test").unwrap();
        assert_eq!(values, [50., 25., 55.]);
        assert_eq!(
            common_value(&offers, &values, 0).as_deref(),
            Some("~50.00 chaos")
        );
        assert!(common_value(&offers, &values, 1).is_none());
        book.source_at = Some(chrono::Utc::now() - chrono::Duration::minutes(100));
        assert!(normalized(&book, &offers, "Test").is_none());
        assert_eq!(SortBy::ItemLevel.value(&offers[0]), "76");
        assert_eq!(SortBy::Quality.value(&offers[0]), "12");
        assert_eq!(SortBy::Level.value(&offers[0]), "22");
    }
}
