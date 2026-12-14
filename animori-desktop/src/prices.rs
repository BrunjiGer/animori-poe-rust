use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Book {
    pub league: String,
    pub source_at: Option<DateTime<Utc>>,
    pub index: HashMap<String, (String, f64)>,
    pub chaos_per_divine: f64,
    #[serde(default)]
    pub ex_per_chaos: f64,
    #[serde(default)]
    pub feeds: HashMap<String, Feed>,
    #[serde(default)]
    pub legacy_at: Option<DateTime<Utc>>,
}
impl Book {
    pub fn format(&self, chaos: f64, unit: &str) -> String {
        let (value, suffix) = if self.chaos_per_divine > 0.0 && chaos >= self.chaos_per_divine {
            (chaos / self.chaos_per_divine, "div")
        } else if unit == "ex" && self.ex_per_chaos > 0.0 {
            (chaos * self.ex_per_chaos, "ex")
        } else {
            (chaos, "c")
        };
        if value > 0.0 && value < 0.01 {
            format!("<0.01 {suffix}")
        } else {
            format!("{value:.2} {suffix}")
        }
    }
    pub fn get(&self, s: &str) -> Option<(&str, f64)> {
        self.index.get(&key(s)).map(|(name, v)| (name.as_str(), *v))
    }
    pub fn exchange(&mut self, response: &Value) -> Result<(), String> {
        let primary = response["core"]["primary"]
            .as_str()
            .ok_or("Price data has no reference currency")?;
        let rate = |want: &str| {
            if want == primary {
                1.0
            } else {
                response["core"]["rates"][want].as_f64().unwrap_or(0.0)
            }
        };
        let scale = rate("chaos");
        if scale <= 0.0 || !scale.is_finite() {
            return Err("Chaos exchange rate unavailable".into());
        }
        let divine = rate("divine");
        if self.chaos_per_divine <= 0.0 && divine > 0.0 {
            self.chaos_per_divine = scale / divine;
        }
        if self.ex_per_chaos <= 0.0 {
            self.ex_per_chaos = rate("exalted") / scale;
        }
        let names: HashMap<_, _> = response["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| Some((i["id"].as_str()?, i["name"].as_str()?)))
            .collect();
        for row in response["lines"].as_array().into_iter().flatten() {
            let Some(name) = row["id"].as_str().and_then(|id| names.get(&id)) else {
                continue;
            };
            if let Some(v) = row["primaryValue"]
                .as_f64()
                .map(|v| v * scale)
                .filter(|v| *v > 0.0 && v.is_finite())
            {
                self.index.insert(key(name), ((*name).into(), v));
            }
        }
        Ok(())
    }
}
fn key(s: &str) -> String {
    s.trim()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
pub struct Reward {
    pub name: String,
    pub count: u32,
    pub count_known: bool,
    pub price: Option<f64>,
}
pub fn reward_lines(lines: &[String], book: &Book) -> Vec<Reward> {
    let mut out = Vec::new();
    for line in lines {
        let text = line.trim();
        let (mut count, mut name, mut counted) = (1, text, false);
        if let Some((head, tail)) = text.split_once(' ') {
            if let Some(n) = head
                .strip_suffix(['x', 'X', '×'])
                .and_then(|c| {
                    if matches!(c, "l" | "I" | "i" | "|") {
                        Some(1)
                    } else {
                        c.parse::<u32>().ok()
                    }
                })
                .filter(|n| (1..=10000).contains(n))
            {
                count = n;
                counted = true;
                name = tail;
            }
        }
        if let Some((name, value)) = book.get(name) {
            out.push(Reward {
                name: name.into(),
                count,
                count_known: counted,
                price: Some(value * count as f64),
            });
        } else if counted {
            out.push(Reward {
                name: name.into(),
                count,
                count_known: true,
                price: None,
            });
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn exact_rows_and_total() {
        let mut book = Book::default();
        book.exchange(&json!({"core":{"primary":"divine","rates":{"chaos":80}},"items":[{"id":"ex","name":"Exalted Orb"}],"lines":[{"id":"ex","primaryValue":0.05}]})).unwrap();
        let got = reward_lines(
            &[
                "3x Exalted Orb".into(),
                "5x Unknown Orb".into(),
                "lx Exalted Orb".into(),
                "Exalted Orb".into(),
                "2× Exalted Orb".into(),
            ],
            &book,
        );
        assert_eq!(got.len(), 5);
        assert_eq!(got[2].price, Some(4.0));
        assert!(got[2].count_known);
        assert!(!got[3].count_known);
        assert_eq!(got[4].price, Some(8.0));
        assert_eq!(book.format(0.0003, "chaos"), "<0.01 c");
        assert_eq!(got[0].price, Some(12.0));
        assert_eq!(got[1].price, None);
    }
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Feed {
    pub checked_at: Option<DateTime<Utc>>,
    pub etag: Option<String>,
    pub index: HashMap<String, (String, f64)>,
}
pub struct Quote<'a> {
    pub name: &'a str,
    pub value: f64,
    pub age_minutes: i64,
    pub fresh: bool,
}
#[derive(Debug)]
pub struct Failure {
    pub feed: &'static str,
    pub status: Option<u16>,
    pub retry_after: Option<u64>,
    pub message: String,
}
pub struct Refresh {
    pub book: Book,
    pub updated: usize,
    pub retained: usize,
    pub failures: Vec<Failure>,
}
fn age(now: DateTime<Utc>, at: DateTime<Utc>) -> Option<i64> {
    let minutes = now.signed_duration_since(at).num_minutes();
    (minutes >= -5).then_some(minutes.max(0))
}
impl Book {
    pub fn missing(
        &self,
        league: &str,
        feeds: &[&'static str],
        now: DateTime<Utc>,
    ) -> Vec<&'static str> {
        feeds
            .iter()
            .copied()
            .filter(|name| {
                self.league != league
                    || self
                        .feeds
                        .get(*name)
                        .and_then(|f| f.checked_at)
                        .and_then(|t| age(now, t))
                        .is_none_or(|m| m >= 90)
            })
            .collect()
    }
    pub fn quote(&self, name: &str, now: DateTime<Utc>) -> Option<Quote<'_>> {
        let k = key(name);
        let row = self
            .feeds
            .values()
            .filter_map(|f| Some((f.index.get(&k)?, age(now, f.checked_at?)?)))
            .min_by_key(|((name, _), mins)| (*mins, name.as_str()))
            .or_else(|| {
                // A .5 aggregate stays usable until specifically replaced, but
                // revalidating another feed never resets the legacy quote's age.
                Some((
                    self.index.get(&k)?,
                    age(
                        now,
                        self.legacy_at.or_else(|| {
                            self.feeds.is_empty().then_some(self.source_at).flatten()
                        })?,
                    )?,
                ))
            })?;
        (row.1 <= 360 && row.0.1.is_finite() && row.0.1 > 0.0).then_some(Quote {
            name: &row.0.0,
            value: row.0.1,
            age_minutes: row.1,
            fresh: row.1 < 90,
        })
    }
}
pub const UNIQUE_FEEDS: &[&str] = &[
    "UniqueArmours", "UniqueAccessories", "UniqueWeapons", "UniqueJewels",
    "UniqueCharms", "UniqueFlasks", "UniqueSanctumRelics", "UniqueTablets",
];
const BASE_UNIQUE_PREFIX: &str = "unique-baseline:";
impl Book {
    pub fn ritual_quote(&self, name: &str, now: DateTime<Utc>) -> Option<(Quote<'_>, bool)> {
        self.quote(name, now).map(|q| (q, false)).or_else(|| {
            self.quote(&format!("{BASE_UNIQUE_PREFIX}{}", key(name)), now).map(|q| (q, true))
        })
    }
    fn unique_overview(&mut self, response: &Value) -> Result<(), String> {
        use std::collections::HashSet;
        let core = &response["core"];
        let scale = match core["primary"].as_str() {
            Some("chaos") => 1.0,
            Some(_) => core["rates"]["chaos"].as_f64().unwrap_or(0.0),
            _ => 0.0,
        };
        if !scale.is_finite() || scale <= 0.0 { return Err("Unique prices have no Chaos conversion.".into()); }
        let mut seen = HashSet::new();
        let mut ambiguous = HashSet::new();
        let rows = response["lines"].as_array().ok_or("Invalid unique price response shape")?;
        for row in rows {
            let Some((name, base)) = row["name"].as_str().zip(row["baseType"].as_str()) else { continue; };
            let name = name.trim();
            let base = base.trim().to_ascii_lowercase();
            if name.is_empty() || base.is_empty() || row["corrupted"].as_bool() != Some(false)
                || base.starts_with("runeforged ") || base.starts_with("runemastered ")
                || base.starts_with("replica ") {
                continue;
            }
            let k = format!("{BASE_UNIQUE_PREFIX}{}", key(name));
            if !seen.insert(k.clone()) || !matches!(&row["variant"], Value::Null)
                && !row["variant"].as_str().is_some_and(|v| v.trim().is_empty()) {
                ambiguous.insert(k);
                continue;
            }
            if let Some(v) = row["primaryValue"].as_f64().map(|v| v * scale)
                .filter(|v| v.is_finite() && *v > 0.0 && row["listingCount"].as_u64().is_some_and(|n| n > 0)) {
                self.index.insert(k, (name.into(), v));
            }
        }
        self.index.retain(|k, _| !ambiguous.contains(k));
        Ok(())
    }
}

fn apply_feed(
    book: &mut Book,
    feed: &'static str,
    status: u16,
    etag: Option<String>,
    data: Option<&Value>,
    now: DateTime<Utc>,
) -> Result<(), String> {
    if status == 304 {
        let cached = book
            .feeds
            .get_mut(feed)
            .filter(|f| f.etag.is_some() && !f.index.is_empty())
            .ok_or("304 without usable cached feed")?;
        cached.checked_at = Some(now);
        if let Some(tag) = etag {
            cached.etag = Some(tag);
        }
    } else {
        let mut incoming = Book::default();
        let data = data.ok_or("No document")?;
        if UNIQUE_FEEDS.contains(&feed) {
            incoming.unique_overview(data)?;
        } else {
            if !data["items"].is_array() || !data["lines"].is_array() {
            return Err("Invalid economy response shape".into());
        }
            incoming.exchange(data)?;
        }
        if incoming.index.is_empty() {
            return Err("No usable quotes in feed".into());
        }
        if book.feeds.is_empty() {
            book.legacy_at = book.source_at;
        }
        if let Some(old) = book.feeds.get(feed) {
            for k in old.index.keys() {
                book.index.remove(k);
            }
        }
        if feed == "Currency" || book.chaos_per_divine <= 0.0 {
            if incoming.chaos_per_divine.is_finite() && incoming.chaos_per_divine > 0.0 {
                book.chaos_per_divine = incoming.chaos_per_divine;
            }
            if incoming.ex_per_chaos.is_finite() && incoming.ex_per_chaos > 0.0 {
                book.ex_per_chaos = incoming.ex_per_chaos;
            }
        }
        book.feeds.insert(
            feed.into(),
            Feed {
                checked_at: Some(now),
                etag,
                index: incoming.index,
            },
        );
        let mut feeds: Vec<_> = book.feeds.iter().collect();
        feeds.sort_by_key(|(name, _)| *name);
        for (_, f) in feeds {
            book.index.extend(f.index.clone());
        }
    }
    book.source_at = Some(now);
    Ok(())
}
fn retry_after(s: Option<&str>, now: DateTime<Utc>) -> u64 {
    s.and_then(|s| {
        s.parse::<u64>().ok().or_else(|| {
            Some(
                DateTime::parse_from_rfc2822(s)
                    .ok()?
                    .signed_duration_since(now)
                    .num_seconds()
                    .max(0) as u64,
            )
        })
    })
    .unwrap_or(120)
    .clamp(5, 86400)
}
pub fn refresh(league: &str, previous: &Book, feeds: &[&'static str]) -> Refresh {
    use reqwest::{blocking::Client, header};
    use std::{io::Read, time::Duration};
    let mut result = Refresh {
        book: if previous.league == league {
            previous.clone()
        } else {
            Book {
                league: league.into(),
                ..Book::default()
            }
        },
        updated: 0,
        retained: 0,
        failures: Vec::new(),
    };
    let client = Client::builder()
        .timeout(Duration::from_secs(7))
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .user_agent("AnimoriPoe/1.9-native (local economy preview)")
        .build();
    for (i, &feed) in feeds.iter().enumerate() {
        let failure = |status, retry_after, message: &str| Failure {
            feed,
            status,
            retry_after,
            message: message.into(),
        };
        let outcome = (|| -> Result<(), Failure> {
            let c = client
                .as_ref()
                .map_err(|_| failure(None, None, "Could not initialize economy client"))?;
            if league.is_empty() || league.len() > 150 || league.trim() != league {
                return Err(failure(None, None, "Select a valid league"));
            }
            let endpoint = if UNIQUE_FEEDS.contains(&feed) {
                "https://poe.ninja/poe2/api/economy/stash/current/item/overview"
            } else {
                "https://poe.ninja/poe2/api/economy/exchange/current/overview"
            };
            let mut req = c
                .get(endpoint)
                .query(&[("league", league), ("type", feed)]);
            if let Some(tag) = result
                .book
                .feeds
                .get(feed)
                .and_then(|f| f.etag.as_deref())
                .filter(|s| s.len() <= 180)
            {
                if let Ok(h) = header::HeaderValue::from_str(tag) {
                    req = req.header(header::IF_NONE_MATCH, h);
                }
            }
            let r = req.send().map_err(|e| {
                failure(
                    None,
                    None,
                    if e.is_timeout() {
                        "Economy request timed out"
                    } else {
                        "Could not reach poe.ninja"
                    },
                )
            })?;
            let status = r.status().as_u16();
            let now = Utc::now();
            let tag = r
                .headers()
                .get(header::ETAG)
                .and_then(|s| s.to_str().ok())
                .filter(|v| v.len() <= 180)
                .map(str::to_owned);
            let payload = match status {
                304 => None,
                200 => {
                    let mut b = Vec::new();
                    r.take(2_097_153)
                        .read_to_end(&mut b)
                        .map_err(|_| failure(Some(status), None, "Incomplete economy response"))?;
                    if b.len() > 2_097_152 {
                        return Err(failure(
                            Some(status),
                            None,
                            "Economy response exceeded limit",
                        ));
                    }
                    Some(serde_json::from_slice(&b).map_err(|_| {
                        failure(Some(status), None, "Economy response was not JSON")
                    })?)
                }
                401 | 403 => {
                    return Err(failure(
                        Some(status),
                        None,
                        "poe.ninja refused access; no retry",
                    ));
                }
                429 => {
                    return Err(failure(
                        Some(status),
                        Some(retry_after(
                            r.headers()
                                .get(header::RETRY_AFTER)
                                .and_then(|v| v.to_str().ok()),
                            now,
                        )),
                        "poe.ninja requested a cooldown",
                    ));
                }
                _ => return Err(failure(Some(status), None, "Economy category unavailable")),
            };
            apply_feed(&mut result.book, feed, status, tag, payload.as_ref(), now)
                .map_err(|e| failure(Some(status), None, &e))
        })();
        match outcome {
            Ok(()) => result.updated += 1,
            Err(e) => {
                let stop = matches!(e.status, Some(401 | 403 | 429)) || e.status.is_none();
                result.failures.push(e);
                if stop {
                    break;
                }
            }
        }
        if i + 1 < feeds.len() {
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    result.retained = feeds
        .iter()
        .filter(|name| {
            result
                .book
                .feeds
                .get(**name)
                .is_some_and(|f| !f.index.is_empty())
                && result.failures.iter().any(|e| e.feed == **name)
        })
        .count();
    result
}
#[cfg(test)]
mod feed_tests {
    use super::*;
    #[test]
    fn a_partial_refresh_does_not_promote_another_feeds_or_legacy_age() {
        let now = Utc::now();
        let mut b = Book {
            league: "L".into(),
            source_at: Some(now - chrono::Duration::minutes(100)),
            ..Book::default()
        };
        b.index
            .insert("legacy orb".into(), ("Legacy Orb".into(), 8.0));
        let data = serde_json::json!({"core":{"primary":"chaos","rates":{}},"items":[{"id":"a","name":"Quoted Omen"}],"lines":[{"id":"a","primaryValue":3}]});
        apply_feed(&mut b, "Ritual", 200, None, Some(&data), now).unwrap();
        assert_eq!(b.quote("Legacy Orb", now).unwrap().age_minutes, 100);
        assert!(!b.quote("Legacy Orb", now).unwrap().fresh);
        assert!(b.quote("Quoted Omen", now).unwrap().fresh);
        assert!(
            apply_feed(
                &mut b,
                "Expedition",
                200,
                None,
                Some(&serde_json::json!({})),
                now
            )
            .is_err()
        );
        assert_eq!(
            b.missing("L", &["Ritual", "Expedition"], now),
            vec!["Expedition"]
        );
        assert_eq!(b.quote("Quoted Omen", now).unwrap().value, 3.0);
    }
    #[test]
    fn validation_preserves_old_and_conditional_time() {
        let t = Utc::now();
        let data = serde_json::json!({"core":{"primary":"chaos","rates":{}},"items":[{"id":"a","name":"Orb"}],"lines":[{"id":"a","primaryValue":5}]});
        let mut b = Book {
            league: "L".into(),
            ..Book::default()
        };
        assert!(apply_feed(&mut b, "Other", 304, None, None, t).is_err());
        apply_feed(&mut b, "Currency", 200, Some("tag".into()), Some(&data), t).unwrap();
        assert!(
            apply_feed(
                &mut b,
                "Currency",
                200,
                None,
                Some(&serde_json::json!({})),
                t
            )
            .is_err()
        );
        apply_feed(
            &mut b,
            "Currency",
            304,
            None,
            None,
            t + chrono::Duration::minutes(100),
        )
        .unwrap();
        assert_eq!(
            b.quote("Orb", t + chrono::Duration::minutes(105))
                .unwrap()
                .value,
            5.0
        );
        assert!(
            b.quote("Orb", t + chrono::Duration::minutes(105))
                .unwrap()
                .fresh
        );
        assert_eq!(
            b.missing(
                "L",
                &["Currency", "Ritual"],
                t + chrono::Duration::minutes(105)
            ),
            vec!["Ritual"]
        );
        assert!(
            !b.quote("Orb", t + chrono::Duration::minutes(195))
                .unwrap()
                .fresh
        );
        assert_eq!(retry_after(Some("46"), t), 46);
    }
}

#[cfg(test)]
mod ritual_unique_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_ritual_sees_unambiguous_ordinary_baseline() {
        let now = Utc::now();
        let mut book = Book::default();
        let row = |name: &str, base: &str, value: f64, variant: Value| json!({
           "name": name, "baseType": base, "variant": variant, "primaryValue": value,
           "listingCount": 1, "corrupted": false
        });
        let mut corrupted = row("Corrupted", "Bracers", 30.0, Value::Null);
        corrupted["corrupted"] = json!(true);
        let data = json!({"core":{"primary":"divine","rates":{"chaos":20}},"lines":[
            row("Aurseize","Runemastered Layered Gauntlets",5.0,Value::Null),
            row("Aurseize","Layered Gauntlets",0.15,Value::Null),
            row("Ambiguous","Walkers",2.0,Value::Null),
            row("Ambiguous","Greaves",40.0,Value::Null),
            row("Variant","Diamond",40.0,json!("+1 Skills")),
            corrupted
        ]});
        apply_feed(&mut book, "UniqueArmours", 200, None, Some(&data), now).unwrap();
        let (q, baseline) = book.ritual_quote("Aurseize", now).unwrap();
        assert!(baseline && q.value == 3.0 && q.fresh);
        assert!(book.quote("Aurseize", now).is_none());
        for name in ["Ambiguous","Variant","Corrupted","Nothing"] {
            assert!(book.ritual_quote(name, now).is_none(), "{name}");
        }
    }
}
