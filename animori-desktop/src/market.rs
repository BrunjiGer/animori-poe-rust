pub use animori_market::{ListingAge, ListingCurrency, ListingOptions, ListingStatus};
use chrono::{DateTime, Utc};
use reqwest::StatusCode;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fmt,
    sync::Arc,
    time::{Duration, Instant},
};

const PAGE: usize = 10;
const MAX_IDS: usize = 50;
const CURSOR_AGE: Duration = Duration::from_secs(120);

#[derive(Clone, Default, PartialEq)]
pub struct Listing {
    pub name: String,
    pub price: f64,
    pub currency: String,
    pub age: String,
    pub details: Vec<String>,
    pub required_level: Option<u16>,
    pub total_dps: Option<f64>,
    /// The server's public seller display name; never log or persist it.
    pub account: Option<String>,
    pub seller_state: Option<SellerState>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SellerState {
    Online,
    Away,
    Offline,
}
impl SellerState {
    pub fn caption(self) -> &'static str {
        match self {
            Self::Online => "Online",
            Self::Away => "AFK",
            Self::Offline => "Offline",
        }
    }
}
impl fmt::Debug for Listing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Listing")
            .field("price", &self.price)
            .field("currency", &self.currency)
            .field("required_level", &self.required_level)
            .field("total_dps", &self.total_dps)
            .finish_non_exhaustive()
    }
}
impl Listing {
    fn age_seconds(&self, now: DateTime<Utc>) -> Option<i64> {
        let timestamp = DateTime::parse_from_rfc3339(&self.age).ok()?.to_utc();
        let seconds = now.signed_duration_since(timestamp).num_seconds();
        (seconds >= -60).then_some(seconds.max(0))
    }

    /// Humanized UTC-based index age; absent when the provider omitted its timestamp.
    pub fn relative_age(&self, now: DateTime<Utc>) -> Option<String> {
        let secs = self.age_seconds(now)?;
        Some(match secs {
            0..=59 => "<1m ago".into(),
            60..=3599 => format!("{}m ago", secs / 60),
            3600..=86399 => format!("{}h ago", secs / 3600),
            _ => format!("{}d ago", secs / 86400),
        })
    }
}

#[derive(Debug, Default)]
pub struct Results {
    pub total: usize,
    pub considered: usize,
    pub available: usize,
    pub listings: Vec<Listing>,
    pub more: Option<Cursor>,
}

#[derive(Debug, PartialEq, Clone)]
pub enum MarketError {
    Busy,
    Blocked,
    Wait(u64),
    InvalidRequest,
    TooComplex,
    Expired,
    Network,
    Http(u16),
    InvalidResponse,
    FiltersChanged,
    Cancelled,
}
impl MarketError {
    pub fn diagnostic(&self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::Blocked => "blocked",
            Self::Wait(_) => "cooldown",
            Self::InvalidRequest => "request_rejected",
            Self::TooComplex => "query_too_complex",
            Self::Expired => "cursor_expired",
            Self::Network => "unavailable",
            Self::Http(_) => "http_failure",
            Self::InvalidResponse => "invalid_response",
            Self::FiltersChanged => "filters_changed",
            Self::Cancelled => "cancelled",
        }
    }
}
impl fmt::Display for MarketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => f.write_str("A trade request is already in progress."),
            Self::Blocked => f.write_str(
                "Direct offers are not available in this source build. Use the official trade link.",
            ),
            Self::Wait(s) => write!(
                f,
                "Trade cooldown: wait {s}s before trying again. No automatic retry."
            ),
            Self::InvalidRequest => {
                f.write_str("Trade rejected these filters. Check your selection and league.")
            }
            Self::TooComplex => f.write_str(
                "Trade declined this complex search. Deselect a criterion, then search again.",
            ),
            Self::Expired => {
                f.write_str("This search expired. Select Search listings to start a fresh search.")
            }
            Self::Network => {
                f.write_str("Could not reach official trade. Try manually or use your browser.")
            }
            Self::Http(s) => write!(f, "Official trade returned HTTP {s}. No automatic retry."),
            Self::InvalidResponse => f.write_str(
                "Trade returned an unexpected response. Use official trade in your browser.",
            ),
            Self::FiltersChanged => {
                f.write_str("Filters changed. Select Search listings to start a fresh search.")
            }
            Self::Cancelled => f.write_str("Offer request cancelled."),
        }
    }
}
#[derive(Debug)]
struct Search {
    id: String,
    ids: Vec<String>,
    league: String,
    query: Value,
    total: usize,
    expires_at: Instant,
}
#[derive(Debug, Clone)]
pub struct Cursor {
    immutable: Arc<Search>,
    next: usize,
}
impl Cursor {
    pub fn can_resume(&self, league: &str, query: &Value, now: Instant) -> Result<(), MarketError> {
        if self.immutable.league != league || &self.immutable.query != query {
            Err(MarketError::FiltersChanged)
        } else if now >= self.immutable.expires_at {
            Err(MarketError::Expired)
        } else {
            Ok(())
        }
    }
}

pub fn item(text: &str) -> Result<Value, String> {
    let v = animori_market::request(json!({"op":"parse","text":text}))?;
    if v.is_null() {
        Err("Couldn't read the item. Hover over it and press Price Check again.".into())
    } else {
        Ok(v)
    }
}
pub fn query(
    item: &Value,
    filters: &[Value],
    exact: bool,
    in_person: bool,
) -> Result<Value, String> {
    animori_market::request(
        json!({"op":"build","item":item,"selected":filters,"exact_base":exact,"in_person":in_person}),
    )
}
pub fn query_with_options(
    item: &Value,
    filters: &[Value],
    exact: bool,
    options: ListingOptions,
) -> Result<Value, String> {
    animori_market::request(
        json!({"op":"build","item":item,"selected":filters,"exact_base":exact,"options":options}),
    )
}

/// Never transmit client-only options or unrecognized envelope data.
fn provider_query(query: &Value) -> Value {
    json!({"query":query["query"], "sort":query["sort"]})
}

pub fn link(league: &str, query: &Value) -> Result<String, String> {
    let s = animori_market::request(json!({"op":"link","league":league,"envelope":query}))?;
    s.as_str()
        .map(str::to_owned)
        .ok_or("Invalid trade link".into())
}

fn delay(header: Option<&str>, now: chrono::DateTime<chrono::Utc>) -> u64 {
    header
        .and_then(|s| {
            s.parse().ok().or_else(|| {
                chrono::DateTime::parse_from_rfc2822(s)
                    .ok()
                    .map(|d| (d.timestamp() - now.timestamp()).max(0) as u64)
            })
        })
        .unwrap_or(120)
        .clamp(5, 86_400)
}

fn response_status(
    status: StatusCode,
    retry_hint: Option<&str>,
    is_fetch: bool,
) -> Result<(), MarketError> {
    if status == StatusCode::TOO_MANY_REQUESTS {
        return Err(MarketError::Wait(delay(retry_hint, chrono::Utc::now())));
    }
    if matches!(status.as_u16(), 401 | 403) || status.is_redirection() {
        return Err(MarketError::Blocked);
    }
    if is_fetch && matches!(status.as_u16(), 404 | 410) {
        return Err(MarketError::Expired);
    }
    if status == StatusCode::BAD_REQUEST {
        return Err(MarketError::InvalidRequest);
    }
    if !status.is_success() {
        return Err(MarketError::Http(status.as_u16()));
    }
    Ok(())
}
fn rejected(data: &[u8]) -> MarketError {
    if let Ok(v) = serde_json::from_slice::<Value>(data)
        && v["error"]["message"]
            .as_str()
            .is_some_and(|s| s.to_ascii_lowercase().contains("too complex"))
    {
        MarketError::TooComplex
    } else {
        MarketError::InvalidRequest
    }
}
fn input_id(v: &str) -> bool {
    !v.is_empty() && v.len() <= 256
        && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
fn compact(value: &Value, max: usize) -> String {
    value
        .as_str()
        .unwrap_or("")
        .chars()
        .filter(|ch| {
            !ch.is_control() && !matches!(*ch, '\u{200b}'..='\u{200f}' | '\u{061c}' | '\u{feff}' | '\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}
fn details(item: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(level) = item["ilvl"].as_u64().filter(|n| *n > 0 && *n <= 150) {
        out.push(format!("Item level: {level}"));
    }
    for key in ["properties", "requirements"] {
        for p in item[key].as_array().into_iter().flatten().take(12) {
            let n = compact(&p["name"], 36);
            let v: Vec<_> = p["values"]
                .as_array()
                .into_iter()
                .flatten()
                .take(4)
                .map(|x| compact(&x[0], 42))
                .filter(|s| !s.is_empty())
                .collect();
            if !n.is_empty() && !v.is_empty() {
                out.push(format!("{n}: {}", v.join(" / ")));
            }
        }
    }
    for key in [
        "implicitMods",
        "runeMods",
        "explicitMods",
        "fracturedMods",
        "craftedMods",
        "enchantMods",
        "desecratedMods",
        "sanctumMods",
    ] {
        for m in item[key].as_array().into_iter().flatten().take(12) {
            let s = compact(m, 110);
            if !s.is_empty() {
                out.push(s);
            }
        }
    }
    if item["corrupted"] == true {
        out.push("Corrupted".into());
    }
    if out.len() > 140 {
        out.truncate(139);
        out.push("Additional details available on official trade.".into());
    }
    out
}
fn required_level(item: &Value) -> Option<u16> {
    item["requirements"]
        .as_array()?
        .iter()
        .take(12)
        .find_map(|p| {
            if !matches!(
                p["name"].as_str()?,
                "Level" | "Required Level" | "Requires Level"
            ) {
                return None;
            }
            let level = p["values"][0][0].as_str()?.trim().parse::<u16>().ok()?;
            (level > 0 && level <= 150).then_some(level)
        })
}

fn range_mean(value: &str) -> Option<f64> {
    let (a, b) = value.split_once(['-', '–', '—'])?;
    let a: f64 = a.trim().parse().ok()?;
    let b: f64 = b.trim().parse().ok()?;
    (a.is_finite() && b.is_finite() && a >= 0.0 && b >= a).then_some((a + b) / 2.0)
}

fn total_dps(item: &Value) -> Option<f64> {
    let mut averages: [Option<f64>; 6] = [None; 6];
    let mut aps = None;
    for p in item["properties"].as_array()?.iter().take(30) {
        let Some(name) = p["name"].as_str() else {
            continue;
        };
        let Some(values) = p["values"].as_array() else {
            continue;
        };
        if name == "Attacks per Second" {
            let parsed = values
                .first()
                .and_then(|v| v[0].as_str())
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v > 0.0);
            aps = aps.or(parsed);
            continue;
        }
        let index = match name {
            "Physical Damage" => 0,
            "Elemental Damage" => 1,
            "Fire Damage" => 2,
            "Cold Damage" => 3,
            "Lightning Damage" => 4,
            "Chaos Damage" => 5,
            _ => continue,
        };
        if averages[index].is_some() || values.is_empty() || values.len() > 4 {
            continue;
        }
        // Aggregate is authoritative when both aggregate and per-element values are present.
        // Do not present a partial damage number if one of the supplied ranges is invalid.
        let ranges = values
            .iter()
            .flat_map(|p| p[0].as_str().unwrap_or("").split([',', '/']));
        let mut sum = 0.0;
        for range in ranges {
            sum += range_mean(range)?;
        }
        averages[index] = Some(sum);
    }
    let mean = averages[0].unwrap_or(0.)
        + averages[1].unwrap_or_else(|| averages[2..5].iter().flatten().sum())
        + averages[5].unwrap_or(0.);
    let dps = (mean * aps? * 100.0).round() / 100.0;
    (dps.is_finite() && dps > 0.).then_some(dps)
}

fn listing_page(data: &Value, requested: &[String]) -> Result<Vec<Listing>, MarketError> {
    let rows = data["result"]
        .as_array()
        .ok_or(MarketError::InvalidResponse)?;
    let mut by_id = HashMap::new();
    for v in rows.iter().take(30) {
        let Some(id) = v["id"]
            .as_str()
            .filter(|id| requested.iter().any(|x| x == *id))
        else {
            continue;
        };
        by_id.entry(id).or_insert(v);
    }
    // Keep provider's search order regardless of response row order. Ignore
    // objects that were not requested, including invalid or now unpriced rows.
    Ok(requested
        .iter()
        .filter_map(|id| {
            let v = by_id.get(id.as_str())?;
            let price = v["listing"]["price"]["amount"].as_f64()?;
            if !price.is_finite() || price <= 0.0 {
                return None;
            }
            let currency = compact(&v["listing"]["price"]["currency"], 24);
            if currency.is_empty() || !v["item"].is_object() {
                return None;
            }
            let item = &v["item"];
            let title = compact(&item["name"], 75);
            let ty = compact(&item["typeLine"], 75);
            let name = match (title.is_empty(), ty.is_empty()) {
                (false, false) if title != ty => format!("{title} · {ty}"),
                (false, _) => title,
                (_, false) => ty,
                _ => "Item".into(),
            };
            Some(Listing {
                name,
                price,
                currency,
                age: compact(&v["listing"]["indexed"], 40),
                details: details(item),
                required_level: required_level(item),
                total_dps: total_dps(item),
                account: Some(compact(&v["listing"]["account"]["name"], 75))
                    .filter(|name| !name.is_empty()),
                seller_state: match &v["listing"]["account"]["online"] {
                    x if x["status"] == "afk" => Some(SellerState::Away),
                    x if x.is_object() => Some(SellerState::Online),
                    x if x.is_null() && v["listing"]["account"].is_object() => {
                        Some(SellerState::Offline)
                    }
                    _ => None,
                },
            })
        })
        .collect())
}

fn search_page(
    source: &Value,
    league: &str,
    query: &Value,
    now: Instant,
    f: impl FnOnce(&str, &[String]) -> Result<Value, MarketError>,
) -> Result<Results, MarketError> {
    let total = source["total"]
        .as_u64()
        .ok_or(MarketError::InvalidResponse)?
        .try_into()
        .map_err(|_| MarketError::InvalidResponse)?;
    let raw = source["result"]
        .as_array()
        .ok_or(MarketError::InvalidResponse)?;
    let mut seen = HashSet::new();
    let ids: Vec<_> = raw
        .iter()
        .filter_map(Value::as_str)
        .filter(|id| input_id(id) && seen.insert(*id))
        .take(MAX_IDS)
        .map(str::to_owned)
        .collect();
    if ids.is_empty() {
        if !raw.is_empty() {
            return Err(MarketError::InvalidResponse);
        }
        return Ok(Results {
            total,
            ..Default::default()
        });
    }
    let id = source["id"]
        .as_str()
        .filter(|s| input_id(s))
        .ok_or(MarketError::InvalidResponse)?;
    let state = Arc::new(Search {
        id: id.into(),
        ids,
        total,
        league: league.into(),
        query: query.clone(),
        expires_at: now + CURSOR_AGE,
    });
    fetch_page(
        Cursor {
            immutable: state,
            next: 0,
        },
        league,
        query,
        now,
        f,
    )
}
fn fetch_page(
    c: Cursor,
    league: &str,
    query: &Value,
    now: Instant,
    fetch: impl FnOnce(&str, &[String]) -> Result<Value, MarketError>,
) -> Result<Results, MarketError> {
    c.can_resume(league, query, now)?;
    let end = (c.next + PAGE).min(c.immutable.ids.len());
    let ids = &c.immutable.ids[c.next..end];
    let data = fetch(&c.immutable.id, ids)?;
    let listings = listing_page(&data, ids)?;
    Ok(Results {
        total: c.immutable.total,
        considered: end,
        available: c.immutable.ids.len(),
        listings,
        more: (end < c.immutable.ids.len()).then(|| Cursor {
            immutable: c.immutable,
            next: end,
        }),
    })
}

pub fn search_if(
    _: &str, _: &Value, _: impl Fn() -> bool,
) -> Result<Results, MarketError> {
    Err(MarketError::Blocked)
}
pub fn more(
    _: Cursor, _: &str, _: &Value, _: impl Fn() -> bool,
) -> Result<Results, MarketError> {
    Err(MarketError::Blocked)
}

const FIXTURE: &str = include_str!("../../fixtures/offers-sanitized.json");
pub fn fixture_request(
    league: &str,
    query: &Value,
    cursor: Option<Cursor>,
) -> Result<Results, MarketError> {
    let mut f: Value = serde_json::from_str(FIXTURE).map_err(|_| MarketError::InvalidResponse)?;
    let filters = &query["query"]["filters"]["trade_filters"]["filters"];
    let denomination = filters["price"]["option"].as_str();
    let indexed = filters["indexed"]["option"].as_str();
    let collapse = filters["collapse"]["option"] == "true";
    if denomination.is_some() || indexed.is_some() || collapse {
        let mut excluded = HashSet::new();
        let mut accounts = HashSet::new();
        for page in ["page1", "page2"] {
            if let Some(rows) = f[page]["result"].as_array_mut() {
                rows.retain_mut(|row| {
                    let name = row["listing"]["account"]["name"].as_str();
                    let currency = row["listing"]["price"]["currency"]
                        .as_str()
                        .unwrap_or_default();
                    let accepted = denomination.is_none_or(|v| {
                        if v == "exalted_divine" {
                            matches!(currency, "exalted" | "divine")
                        } else {
                            v == currency
                        }
                    });
                    if accepted && (!collapse || name.is_none_or(|n| accounts.insert(n.to_owned())))
                    {
                        if indexed.is_some() {
                            row["listing"]["indexed"] =
                                json!((Utc::now() - chrono::Duration::hours(2)).to_rfc3339());
                        }
                        true
                    } else {
                        if let Some(id) = row["id"].as_str() {
                            excluded.insert(id.to_owned());
                        }
                        false
                    }
                });
            }
        }
        let accepted: HashMap<String, (String, f64)> = ["page1", "page2"]
            .iter()
            .flat_map(|p| f[p]["result"].as_array().into_iter().flatten())
            .filter_map(|r| {
                Some((
                    r["id"].as_str()?.to_owned(),
                    (
                        r["listing"]["price"]["currency"].as_str()?.to_owned(),
                        r["listing"]["price"]["amount"].as_f64()?,
                    ),
                ))
            })
            .collect();
        let same_currency = accepted
            .values()
            .next()
            .is_some_and(|(first, _)| accepted.values().all(|(c, _)| c == first));
        if let Some(ids) = f["search"]["result"].as_array_mut() {
            ids.retain(|id| !id.as_str().is_some_and(|s| excluded.contains(s)));
            if same_currency {
                ids.sort_by(|a, b| {
                    let price = |v: &Value| {
                        v.as_str()
                            .and_then(|id| accepted.get(id))
                            .map_or(f64::INFINITY, |(_, p)| *p)
                    };
                    price(a).total_cmp(&price(b))
                });
            }
        }
        let count = ["page1", "page2"]
            .iter()
            .filter_map(|p| f[p]["result"].as_array().map(Vec::len))
            .sum::<usize>();
        f["search"]["total"] = json!(count);
    }
    let at = Instant::now();
    let combined = json!({"result":f["page1"]["result"].as_array().into_iter().flatten()
        .chain(f["page2"]["result"].as_array().into_iter().flatten()).cloned().collect::<Vec<_>>()});
    let fetch = |_id: &str, _ids: &[String]| Ok(combined.clone());
    if let Some(cursor) = cursor {
        fetch_page(cursor, league, query, at, fetch)
    } else {
        search_page(&f["search"], league, query, at, fetch)
    }
}
#[cfg(test)]
pub fn fixture(page: usize) -> Result<Results, MarketError> {
    let f: Value = serde_json::from_str(FIXTURE).map_err(|_| MarketError::InvalidResponse)?;
    let q = json!({"query":{"status":{"option":"securable"},"stats":[{"filters":[{"id":"pseudo.pseudo_total_elemental_resistance","value":{"min":90}}]}]}});
    let instant = Instant::now();
    let first = search_page(&f["search"], "Preview League", &q, instant, |_, _| {
        Ok(f["page1"].clone())
    })?;
    if page == 1 {
        Ok(first)
    } else {
        fetch_page(
            first.more.ok_or(MarketError::Expired)?,
            "Preview League",
            &q,
            instant,
            |_, _| Ok(f["page2"].clone()),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn complexity_rejection_is_not_an_empty_market() {
        assert_eq!(
            rejected(br#"{"error":{"message":"Query is too complex."}}"#),
            MarketError::TooComplex
        );
        assert_eq!(
            rejected(br#"{"error":{"message":"Unknown filter"}} "#),
            MarketError::InvalidRequest
        );
    }
    #[test]
    fn cursor_freezes_filter_and_page_order() {
        let total = fixture(1).unwrap();
        assert_eq!(
            (total.considered, total.available, total.total),
            (10, 12, 17)
        );
        assert_eq!(total.listings.len(), 3);
        assert!(total.listings[0].name.contains("Amber Coil"));
        assert!(
            total.listings[0]
                .details
                .iter()
                .any(|m| m == "+43% to Lightning Resistance")
        );
        let c = total.more.unwrap();
        let q = c.immutable.query.clone();
        let n = Instant::now();
        let called = Cell::new(0);
        let f = |_: &str, _: &[String]| {
            called.set(called.get() + 1);
            Ok(json!({"result":[]}))
        };
        for (league, query, t, want) in [
            ("Another League", q.clone(), n, MarketError::FiltersChanged),
            (
                "Preview League",
                json!({"changed":true}),
                n,
                MarketError::FiltersChanged,
            ),
            (
                "Preview League",
                q.clone(),
                n + CURSOR_AGE,
                MarketError::Expired,
            ),
        ] {
            assert_eq!(
                fetch_page(c.clone(), league, &query, t, f).unwrap_err(),
                want
            );
        }
        assert_eq!(called.get(), 0);
        let next = fixture(2).unwrap();
        assert_eq!(
            (next.considered, next.available, next.listings.len()),
            (12, 12, 2)
        );
        assert!(next.more.is_none());
        assert!(next.listings[0].name.contains("Haunted Knot"));
    }
    #[test]
    fn denial_throttle_and_provider_schema_are_not_empty_results() {
        assert_eq!(
            response_status(StatusCode::TOO_MANY_REQUESTS, Some("97"), false),
            Err(MarketError::Wait(97))
        );
        assert_eq!(
            response_status(StatusCode::FORBIDDEN, Some("3"), false),
            Err(MarketError::Blocked)
        );
        assert_eq!(
            response_status(StatusCode::FOUND, None, true),
            Err(MarketError::Blocked)
        );
        assert_eq!(
            response_status(StatusCode::GONE, None, true),
            Err(MarketError::Expired)
        );
        assert_eq!(
            response_status(StatusCode::BAD_REQUEST, None, false),
            Err(MarketError::InvalidRequest)
        );
        assert_eq!(
            response_status(StatusCode::SERVICE_UNAVAILABLE, None, false),
            Err(MarketError::Http(503))
        );
        assert_eq!(
            listing_page(&json!({"message":"maintenance"}), &[]),
            Err(MarketError::InvalidResponse)
        );
        let now = chrono::DateTime::parse_from_rfc2822("Mon, 14 Dec 2026 00:00:00 GMT")
            .unwrap()
            .to_utc();
        assert_eq!(delay(Some("Mon, 14 Dec 2026 00:01:03 GMT"), now), 63);
    }
    #[test]
    fn manual_fetch_failure_has_no_hidden_followup() {
        let seen = Cell::new(0);
        let available = fixture(1).unwrap().more.unwrap();
        let c = available.clone();
        let q = available.immutable.query.clone();
        assert_eq!(
            fetch_page(c, "Preview League", &q, Instant::now(), |id, ids| {
                assert_eq!(id, "example_search");
                assert_eq!(ids, ["row11", "row12"]);
                seen.set(seen.get() + 1);
                Err(MarketError::Wait(30))
            })
            .unwrap_err(),
            MarketError::Wait(30)
        );
        assert_eq!(seen.get(), 1);
    }
    #[test]
    fn typed_listing_options_preserve_provider_payload_and_guard_pagination() {
        let item = item("Item Class: Rings\nRarity: Rare\nSample Loop\nGold Ring").unwrap();
        let original = query(&item, &[], false, false).unwrap();
        let defaults = query_with_options(&item, &[], false, ListingOptions::default()).unwrap();
        assert_eq!(defaults["query"]["status"], original["query"]["status"]);
        assert_eq!(
            defaults["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],
            "nonunique"
        );
        let options = ListingOptions {
            status: ListingStatus::IncludeInPerson,
            currency: ListingCurrency::Divine,
            age: ListingAge::LastDay,
            collapse_seller: true,
        };
        let q = query_with_options(&item, &[], false, options).unwrap();
        let wire = provider_query(&q);
        assert_eq!(wire["query"]["status"]["option"], "available");
        assert_eq!(wire["sort"]["price"], "asc");
        assert!(wire.get("_listing_options").is_none());
        let first = fixture_request("Preview League", &q, None).unwrap();
        let trade = &wire["query"]["filters"]["trade_filters"]["filters"];
        assert_eq!(trade["price"]["option"], "divine");
        assert_eq!(trade["indexed"]["option"], "1day");
        assert_eq!(trade["collapse"]["option"], "true");
        assert!(first.listings.iter().all(|r| r.currency == "divine"));
        let first = fixture_request("Preview League", &defaults, None).unwrap();
        // No hidden page loads: a locally empty page retains its explicit More cursor.
        let cursor = first.more.unwrap();
        let options = ListingOptions {
            currency: ListingCurrency::Chaos,
            ..options
        };
        let changed = query_with_options(&item, &[], false, options).unwrap();
        assert_eq!(
            fixture_request("Preview League", &changed, Some(cursor)).unwrap_err(),
            MarketError::FiltersChanged,
        );
    }

    #[test]
    fn listing_metadata_is_validated_and_does_not_change_price_or_provider_order() {
        let source = json!({"result":[
            {"id":"a","listing":{"price":{"amount":42,"currency":"chaos"},"indexed":"2026-12-14T00:00:00Z"},
             "item":{"name":"Sample Ring"}},
            {"id":"b","listing":{"price":{"amount":1.25,"currency":"divine"},"indexed":"2026-12-14T00:03:00Z",
             "account":{"name":"Synthetic\u{202e}#0000\n"}},
             "item":{"name":"Sample Sword","ilvl":83,
                "requirements":[{"name":"Level","values":[["74",0]]},{"name":"Str","values":[["155",0]]}],
                "properties":[{"name":"Physical Damage","values":[["335–451",0]]},
                    {"name":"Cold Damage","values":[["35-53",0]]},
                    {"name":"Elemental Damage","values":[["35-53",0]]},
                    {"name":"Attacks per Second","values":[["1.38",0]]}]}}
        ]});
        let rows = listing_page(&source, &["b".into(), "a".into()]).unwrap();
        let sword = &rows[0];
        assert_eq!((sword.price, sword.currency.as_str()), (1.25, "divine"));
        assert_eq!(sword.total_dps, Some(603.06));
        assert_eq!(sword.required_level, Some(74));
        assert_eq!(sword.account.as_deref(), Some("Synthetic#0000"));
        assert!(!format!("{sword:?}").contains("Synthetic"));
        let now = DateTime::parse_from_rfc3339("2026-12-14T00:28:00Z")
            .unwrap()
            .to_utc();
        assert_eq!(sword.relative_age(now).as_deref(), Some("25m ago"));
        assert_eq!(rows[1].required_level, None);
        assert_eq!(rows[1].total_dps, None);
        let mut missing = sword.clone();
        missing.age.clear();
        assert_eq!(missing.relative_age(now), None);
    }

    #[test]
    fn fixture_ring_is_correctly_filtered() {
        let ring=item("Item Class: Rings\nRarity: Rare\nStorm Loop\nGold Ring\n--------\n+45% to Fire Resistance\n+45% to Cold Resistance\n+32% to Chaos Resistance").unwrap();
        let filters = ring["Mods"].as_array().unwrap();
        assert!(filters.iter().any(|m|m["Id"]=="pseudo.pseudo_total_elemental_resistance" && m["Roll"]==90.0));
        let q = query(
            &ring,
            &[json!({"Id":"pseudo.pseudo_total_elemental_resistance","Min":90,"Max":100})],
            false,
            false,
        )
        .unwrap();
        assert_eq!(q["query"]["stats"][0]["filters"][0]["value"]["min"], 90);
        assert!(link("Conquerors of Wraeclast", &q).unwrap().starts_with(
            "https://www.pathofexile.com/trade2/search/poe2/Conquerors%20of%20Wraeclast/"
        ));
    }
}
