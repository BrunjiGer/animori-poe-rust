//! A quote for a unique base is a category estimate, never a filtered listing.
//! Keep the provider unit and require an exact catalogue pair and corruption flag.
use crate::prices::{Book, UNIQUE_FEEDS};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static CATEGORIES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("unique_categories.json"))
        .expect("checked public category keys")
});

pub fn category(name: &str) -> Option<&'static str> {
    let feed = CATEGORIES.get(name)?;
    UNIQUE_FEEDS.iter().find(|v| **v == feed.as_str()).copied()
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Price {
    raw: f64,
    currency: String,
    listings: u64,
}
pub type Table = HashMap<String, Price>;
fn key(name: &str, base: &str, corrupted: bool) -> String {
    format!("{name}\u{1f}{base}\u{1f}{}", u8::from(corrupted))
}
pub fn parse(feed: &str, response: &Value) -> Result<Table, String> {
    let primary = response["core"]["primary"]
        .as_str()
        .ok_or("Missing unique unit")?;
    if !matches!(primary, "divine" | "exalted" | "chaos") {
        return Err("Unsupported unique price unit".into());
    }
    let mut result = Table::new();
    let mut seen = HashSet::new();
    for line in response["lines"]
        .as_array()
        .ok_or("Invalid unique price rows")?
    {
        let Some((name, base)) = line["name"].as_str().zip(line["baseType"].as_str()) else {
            continue;
        };
        let (name, base) = (name.trim(), base.trim());
        if category(name) != Some(feed) || !animori_market::unique_pair_in_index(name, base) {
            continue;
        }
        let Some(corrupted) = line["corrupted"].as_bool() else {
            continue;
        };
        let k = key(name, base, corrupted);
        // Even a second zero or unpriced variant makes a pair ambiguous.
        if !seen.insert(k.clone()) {
            result.remove(&k);
            continue;
        }
        if !(line["variant"].is_null()
            || line["variant"]
                .as_str()
                .is_some_and(|s| s.trim().is_empty()))
        {
            continue;
        }
        let Some(raw) = line["primaryValue"]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.)
        else {
            continue;
        };
        let Some(listings) = line["listingCount"].as_u64().filter(|n| *n > 0) else {
            continue;
        };
        result.insert(
            k,
            Price {
                raw,
                currency: primary.into(),
                listings,
            },
        );
    }
    Ok(result)
}

pub struct Estimate {
    pub text: String,
    pub minutes: i64,
}
pub fn lookup(
    book: &Book,
    league: &str,
    name: &str,
    base: &str,
    corrupted: bool,
    now: DateTime<Utc>,
) -> Option<Estimate> {
    if book.league != league || !animori_market::unique_pair_in_index(name, base) {
        return None;
    }
    let feed = book.feeds.get(category(name)?)?;
    let minutes = now.signed_duration_since(feed.checked_at?).num_minutes();
    if !(-5..90).contains(&minutes) {
        return None;
    }
    let row = feed
        .unique_pairs
        .as_ref()?
        .get(&key(name, base, corrupted))?;
    if !row.raw.is_finite() || row.raw <= 0. || row.listings == 0 {
        return None;
    }
    let unit = match row.currency.as_str() {
        "chaos" => "c",
        "divine" => "div",
        "exalted" => "ex",
        _ => return None,
    };
    let v = row.raw;
    let value = if v < 0.0001 {
        "<0.0001".into()
    } else if v < 0.1 {
        format!("{v:.4}")
    } else {
        format!("{v:.2}")
    };
    Some(Estimate {
        text: format!("~{value} {unit}"),
        minutes: minutes.max(0),
    })
}

// A named category reference, not an assertion about the item, its rolls,
// corruption, drop eligibility or the price on its acquisition date.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum MarketBand {
    High,
    Middle,
    Low,
    Unknown,
}
impl MarketBand {
    pub fn label(self) -> &'static str {
        match self {
            Self::High => "10+ div",
            Self::Middle => "1 to <10 div",
            Self::Low => "<1 div",
            Self::Unknown => "No quote",
        }
    }
}
pub fn market_band(
    book: &Book,
    league: &str,
    name: &str,
    now: DateTime<Utc>,
) -> (MarketBand, Option<i64>) {
    let get = || {
        let base = animori_market::ordinary_unique_base(name)?;
        let estimate = lookup(book, league, name, base, false, now)?;
        let row = book
            .feeds
            .get(category(name)?)?
            .unique_pairs
            .as_ref()?
            .get(&key(name, base, false))?;
        if row.currency != "divine" {
            return None;
        }
        Some((
            if row.raw >= 10. {
                MarketBand::High
            } else if row.raw >= 1. {
                MarketBand::Middle
            } else {
                MarketBand::Low
            },
            Some(estimate.minutes),
        ))
    };
    get().unwrap_or((MarketBand::Unknown, None))
}
#[test]
fn clean_market_reference_requires_current_exact_pair() {
    use MarketBand::*;
    use chrono::Duration;
    let t = Utc::now();
    let n = "Astramentis";
    let base = animori_market::ordinary_unique_base(n).unwrap();
    for (val, want) in [
        (0., Unknown),
        (0.9999, Low),
        (1., Middle),
        (9.99999, Middle),
        (10., High),
    ] {
        let mut b = Book {
            league: "A".into(),
            ..Default::default()
        };
        let row = serde_json::json!({"name":n,"baseType":base,"primaryValue":val,"listingCount":3,"corrupted":false});
        let mut js =
            serde_json::json!({"core":{"primary":"divine","rates":{"chaos":4.0}},"lines":[row]});
        for j in 0..5 {
            if j == 1 {
                js["lines"][0]["corrupted"] = true.into()
            }
            if j == 2 {
                js["lines"][0]["corrupted"] = false.into();
                js["lines"][0]["variant"] = "rare".into()
            }
            if j == 3 {
                js["lines"][0]["variant"] = Value::Null;
                js["lines"] = serde_json::json!([row, row])
            }
            if j == 4 {
                js["lines"] = serde_json::json!([row]);
                js["core"]["primary"] = "chaos".into()
            }
            if let Ok(()) =
                crate::prices::apply_feed(&mut b, category(n).unwrap(), 200, None, Some(&js), t)
                    .map(|_| ())
            {
                assert_eq!(
                    market_band(&b, "A", n, t).0,
                    if j == 0 { want } else { Unknown }
                );
                assert_eq!(market_band(&b, "B", n, t).0, Unknown);
                assert_eq!(
                    market_band(&b, "A", n, t + Duration::minutes(90)).0,
                    Unknown
                )
            } else {
                assert!(j > 0 || val == 0.)
            }
        }
    }
}
/// Use only the identified clipboard item. User guesses in an unidentified
/// selector and cultivated Vaal uniques have no matching variant field here.
pub fn identity(item: &Value) -> Option<(&str, &str, bool)> {
    if item["Unique"] != true
        || item["Unidentified"] != false
        || item["ExplicitlyUntradeable"] == true
        || !item["SelectedUnique"].is_null()
        || item["Mods"]
            .as_array()?
            .iter()
            .any(|m| m["Id"] == "misc_filters.mutated:true")
    {
        return None;
    }
    let (name, base, corrupted) = (
        item["Name"].as_str()?,
        item["Base"].as_str()?,
        item["Corrupted"].as_bool()?,
    );
    (animori_market::unique_pair_in_index(name, base) && category(name).is_some())
        .then_some((name, base, corrupted))
}
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use serde_json::json;
    #[test]
    fn exact_pair_only_no_fallback_for_other_versions() {
        let t = Utc::now();
        let row = |base: &str, n: f64| json!({"name":"Aurseize","baseType":base,"primaryValue":n,"listingCount":2,"corrupted":false});
        let ordinary = "Layered Gauntlets";
        let special = "Runemastered Layered Gauntlets";
        let mut data = json!({"core":{"primary":"divine","rates":{"chaos":19.0}},"lines":[row(ordinary,0.2),row(special,7.)]});
        let mut book = Book {
            league: "A".into(),
            ..Default::default()
        };
        let apply = |b: &mut Book, d: &Value| {
            crate::prices::apply_feed(b, "UniqueArmours", 200, None, Some(d), t).unwrap()
        };
        apply(&mut book, &data);
        let at = |b: &Book, l: &str, base: &str, corr: bool, mins: i64| {
            lookup(b, l, "Aurseize", base, corr, t + Duration::minutes(mins)).map(|p| p.text)
        };
        assert_eq!(
            at(&book, "A", ordinary, false, 0).as_deref(),
            Some("~0.20 div")
        );
        assert_eq!(
            at(&book, "A", special, false, 89).as_deref(),
            Some("~7.00 div")
        );
        assert!(at(&book, "A", ordinary, true, 0).is_none());
        assert!(at(&book, "A", ordinary, false, 90).is_none());
        assert!(at(&book, "B", ordinary, false, 0).is_none());
        assert!(at(&book, "A", "Iron Gauntlets", false, 0).is_none());
        assert!(parse("UniqueWeapons", &data).unwrap().is_empty());
        data["lines"][1]["variant"] = json!("Other");
        apply(&mut book, &data);
        assert!(at(&book, "A", special, false, 0).is_none());
        data["lines"] = json!([row(ordinary, 0.2), row(special, 1.), row(special, 0.)]);
        apply(&mut book, &data);
        assert!(at(&book, "A", special, false, 0).is_none());
        let saved: Book = serde_json::from_slice(&serde_json::to_vec(&book).unwrap()).unwrap();
        assert_eq!(
            at(&saved, "A", ordinary, false, 0).as_deref(),
            Some("~0.20 div")
        );
    }
}
