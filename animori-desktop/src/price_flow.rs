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
    #[cfg(feature="review-search")]
    "Forgemarks",
    "Delirium",
    "Abyss",
    "Runes",
    "SoulCores",
    "Idols",
];
pub const RITUAL_FEEDS: &[&str] = &["Ritual", "Idols", "Currency", "Fragments", "UniqueArmours", "UniqueAccessories", "UniqueWeapons", "UniqueJewels", "UniqueCharms", "UniqueFlasks", "UniqueSanctumRelics", "UniqueTablets"];
// A board should not download entire unrelated categories before it can be priced.
pub fn ritual_categories(names:&[String])->Vec<&'static str>{
    let mut chosen=Vec::new();
    for n in names {
        if let Some(feed)=crate::unique_reference::category(n) {
            if !chosen.contains(&feed) {chosen.push(feed);}
        } else if n.starts_with("Idol of ") || n.ends_with(" Idol") {
            // The economy entry can say category "Ritual" but the quote
            // itself is returned by Idols. Do not substitute a similar name.
            if !chosen.contains(&"Idols") {chosen.push("Idols");}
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
#[test]
fn ritual_includes_exact_idols_even_alongside_uncategorized_currency(){
    let names=|rows:&[&str]|ritual_categories(&rows.iter().map(|s|s.to_string()).collect::<Vec<_>>());
    assert_eq!(names(&["Idol of the Sycophant","Wolf Idol","Omen of Gambling"]),["Idols","Ritual"]);
    for items in [["Sacred Bloom","Idol of the Sycophant"],["Idol of the Sycophant","Sacred Bloom"]] {
        assert_eq!(names(&items).iter().filter(|&&feed|feed=="Idols").count(),1);
    }
}
pub fn demand(s:&Read)->Vec<&'static str>{
    if let Read::Ritual(r)=s {return ritual_categories(&r.found)}
    if let Read::Recipes(lines,_)=s && !lines.iter().any(|l|{
        let (name,qty)=crate::prices::reward_parts(&l.text);
        qty.is_some() && name!="Random Currency"
    }) {return Vec::new()}
    let mut feeds=defaults(s).to_vec();
    #[cfg(feature="review-search")]
    if let Read::Stash(stash) = s {
        for feed in stash.names.iter().filter_map(|name| crate::loose_orbs::feed(name)) {
            if !feeds.contains(&feed) { feeds.push(feed); }
        }
    }
    if let Read::Text(lines)=s && lines.iter().any(|l|
        crate::expedition_prices::is_saga(crate::prices::reward_parts(&l.text).0)) {
        feeds.push("Ritual");
    }
    feeds
}
fn defaults(s: &Read) -> &'static [&'static str] {
    match s {
        Read::Ritual(_) => RITUAL_FEEDS,
        Read::Chart(chart)=>chart.items.feeds(),
        Read::Text(_) | Read::Recipes(_,_) => crate::expedition_prices::REWARD_FEEDS,
        Read::Stash(stash) => stash_feeds(&stash.tab),
    }
}
pub fn stash_feeds(name:&str)->&'static [&'static str]{
    match name {
            "Orbs" | "Stacks only (partial)" => &["Currency", "Fragments", "Runes", "Verisium",
                #[cfg(feature="review-search")] "Forgemarks"],
            "Essence" => &["Essences", "Currency"],
            "Delirium" => &["Delirium", "Fragments", "Currency"],
            "Breach" => &["Breach", "Fragments", "Currency"],
            "Ritual" => &["Ritual", "Fragments", "Currency"],
            "Abyss" => &["Abyss", "Ritual", "Fragments", "Currency"],
            "Expedition" => &["Expedition", "Verisium", "Currency", "Ritual", "Fragments"],
            "Tablets (visible page)" => &[],
            "Tablets" | "Fragments" => &[
                "Fragments",
                "Breach",
                "Delirium",
                "Ritual",
                "Abyss",
                "Currency",
            ],
            "Socketable Runen" | "Runes I" | "Socketable Runen 2" | "Runes II" => &["Runes", "Currency"],
            "Socketable Soul Cores" | "Soul Cores" => &["SoulCores", "Currency"],
            "Socketable Idole" | "Idols" => &["Idols", "Abyss", "Currency"],
            "Socketable 5" | "Other Augments" => &["Runes", "SoulCores", "Idols", "Abyss", "Currency"],
            _ => &["Currency"],
    }
}
pub fn read_count(s: &Read) -> usize {
    match s {
        Read::Ritual(r) => r.found.len(),
        Read::Stash(r) => r.names.len(),
        Read::Chart(c)=>c.visible,
        Read::Text(r) | Read::Recipes(r,_) => r.len(),
    }
}
pub fn read_kind(s: &Read) -> &'static str {
    match s {
        Read::Ritual(_) => "ritual",
        Read::Stash(_) => "stash",
        Read::Chart(_)=>"islands",
        Read::Text(_) => "expedition",
        Read::Recipes(..) => "runeshape",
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
