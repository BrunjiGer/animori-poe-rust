//! One user-driven pricing worker. A cache reply is separate from a game
//! read; it can only reprice an already captured snapshot by ID/geometry.
use crate::scan::Read;
use std::time::{Duration, Instant};

pub const MANUAL: &[&str] = &[
    "Currency",
    "Ritual",
    "Expedition",
    "Breach",
    "Essences",
    "Fragments",
    "Verisium",
    "Delirium",
    "Abyss",
    "Runes",
    "SoulCores",
    "Idols",
];
pub const RITUAL_FEEDS: &[&str] = &["Ritual", "Currency", "Fragments", "UniqueArmours", "UniqueAccessories", "UniqueWeapons", "UniqueJewels", "UniqueCharms", "UniqueFlasks", "UniqueSanctumRelics", "UniqueTablets"];
// A board should not download entire unrelated categories before it can be priced.
pub fn ritual_categories(names:&[String])->Vec<&'static str>{
    use std::{collections::HashMap,sync::LazyLock};
    static FEEDS:LazyLock<HashMap<String,String>>=LazyLock::new(||
        serde_json::from_str(include_str!("unique_categories.json")).expect("checked public category keys"));
    let mut chosen=Vec::new();
    for n in names {
        if let Some(feed)=FEEDS.get(n) {
            if let Some(&key)=crate::prices::UNIQUE_FEEDS.iter().find(|v|**v==feed.as_str()) {
                if !chosen.contains(&key) {chosen.push(key);}
            }
        } else if n.starts_with("Omen of ") {
            if !chosen.contains(&"Ritual") {chosen.push("Ritual");}
        } else {
            // A previously unseen name can belong to any current feed.
            return RITUAL_FEEDS.to_vec();
        }
    }
    chosen
}
#[test]
fn board_only_requests_distinct_relevant_categories(){
    let rows=["Forsaken Bangle","Ming's Heart","Aurseize","Grip of Winter","Omen of Greater Exaltation"];
    assert_eq!(ritual_categories(&rows.map(str::to_owned)),["UniqueCharms","UniqueAccessories","UniqueArmours","Ritual"]);
    assert!(ritual_categories(&[]).is_empty());
    assert_eq!(ritual_categories(&["Pale Sovereign's Demand".into()]),["UniqueJewels"]);
}
pub fn demand(s:&Read)->Vec<&'static str>{
    if let Read::Ritual(r)=s {return ritual_categories(&r.found)}
    defaults(s).to_vec()
}
fn defaults(s: &Read) -> &'static [&'static str] {
    match s {
        Read::Ritual(_) => RITUAL_FEEDS,
        Read::Text(_) => &["Expedition", "Verisium", "Currency"],
        Read::Stash(stash) => match stash.tab.as_str() {
            "Orbs" => &["Currency", "Fragments", "Runes", "Verisium"],
            "Essence" => &["Essences", "Currency"],
            "Delirium" => &["Delirium", "Fragments", "Currency"],
            "Breach" => &["Breach", "Fragments", "Currency"],
            "Ritual" => &["Ritual", "Fragments", "Currency"],
            "Abyss" => &["Abyss", "Ritual", "Fragments", "Currency"],
            "Expedition" => &["Expedition", "Verisium", "Currency", "Ritual", "Fragments"],
            "Tablets" => &[
                "Fragments",
                "Breach",
                "Delirium",
                "Ritual",
                "Abyss",
                "Currency",
            ],
            "Socketable Runen" | "Socketable Runen 2" => &["Runes", "Currency"],
            "Socketable Soul Cores" => &["SoulCores", "Currency"],
            "Socketable Idole" => &["Idols", "Abyss", "Currency"],
            "Socketable 5" => &["Runes", "SoulCores", "Idols", "Abyss", "Currency"],
            _ => &["Currency"],
        },
    }
}
pub fn read_count(s: &Read) -> usize {
    match s {
        Read::Ritual(r) => r.found.len(),
        Read::Stash(r) => r.names.len(),
        Read::Text(r) => r.len(),
    }
}
pub fn read_kind(s: &Read) -> &'static str {
    match s {
        Read::Ritual(_) => "ritual",
        Read::Stash(_) => "stash",
        Read::Text(_) => "expedition",
    }
}
#[derive(Debug, Clone)]
pub struct Request {
    pub league: String,
    pub feeds: Vec<&'static str>,
    pub manual: bool,
}
#[derive(Default)]
pub struct Flow {
    busy: bool,
    queued: Option<Request>,
    cool: Option<(Instant, String)>,
}
#[derive(Debug, PartialEq)]
pub enum Decision {
    Start,
    Queued,
    Backoff(String),
}
impl Flow {
    pub fn request(&mut self, request: &Request, now: Instant) -> Decision {
        if let Some((t, status)) = &self.cool {
            if let Some(wait) = t.checked_duration_since(now).filter(|d| !d.is_zero()) {
                return Decision::Backoff(format!(
                    "{status} Next manual request in {}s.",
                    wait.as_secs() + 1
                ));
            }
        }
        self.cool = None;
        if self.busy {
            // Coalesce only explicit manual actions, last scope wins. Worker
            // completion will check cache coverage again before any queued call.
            self.queued = Some(request.clone());
            return Decision::Queued;
        }
        self.busy = true;
        Decision::Start
    }
    pub fn complete(
        &mut self,
        backoff: Option<(Duration, String)>,
        now: Instant,
    ) -> Option<Request> {
        self.busy = false;
        if let Some((delay, status)) = backoff {
            self.cool = Some((now + delay, status));
            self.queued.take();
            None
        } else {
            self.cool = None;
            self.queued.take()
        }
    }
    pub fn is_loading(&self) -> bool { self.busy }
    pub fn state(&self, now: Instant) -> Option<&str> {
        if self.busy {
            Some("Checking prices…")
        } else {
            self.cool
                .as_ref()
                .filter(|(t, _)| *t > now)
                .map(|(_, s)| s.as_str())
        }
    }
    pub fn cancel_demand(&mut self) {
        self.queued = None;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn user_requests_coalesce_one_worker_and_respect_backoff() {
        let mut f = Flow::default();
        let now = Instant::now();
        let req = |name| Request {
            league: "Fixture".into(),
            feeds: vec![name],
            manual: false,
        };
        assert_eq!(f.request(&req("Currency"), now), Decision::Start);
        assert_eq!(f.request(&req("Ritual"), now), Decision::Queued);
        assert_eq!(f.request(&req("Breach"), now), Decision::Queued);
        assert_eq!(f.complete(None, now).unwrap().feeds, vec!["Breach"]);
        assert_eq!(f.request(&req("Breach"), now), Decision::Start);
        assert_eq!(f.request(&req("Abyss"), now), Decision::Queued);
        assert!(
            f.complete(
                Some((Duration::from_secs(90), "Price source is busy.".into())),
                now
            )
            .is_none()
        );
        assert!(matches!(
            f.request(&req("Currency"), now + Duration::from_secs(89)),
            Decision::Backoff(_)
        ));
        assert_eq!(
            f.request(&req("Currency"), now + Duration::from_secs(91)),
            Decision::Start
        );
    }
}
