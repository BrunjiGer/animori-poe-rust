//! Review tools use only clipboard text entered by the player and the local price book.
mod presets;
mod history_view;
pub use presets::{append_hazard, hazard_lines};
use crate::prices::Book;
use chrono::{DateTime, Utc};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub category: String,
    pub pattern: String,
    pub action: String,
    pub minimum_roll: Option<f64>,
    pub low: Option<f64>,
    pub high: Option<f64>,
}
fn expression(pattern: &str) -> Result<Regex, String> {
    if pattern.trim().is_empty() || pattern.len() > 180 {
        return Err("Use a pattern of 1–180 bytes.".into());
    }
    compile_expression(pattern)
}
fn compile_expression(pattern: &str) -> Result<Regex, String> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .size_limit(512 * 1024)
        .build()
        .map_err(|_| "Invalid or too complex pattern. Check parentheses and escapes.".into())
}
pub fn optional(s: &str) -> Result<Option<f64>, String> {
    if s.trim().is_empty() {
        return Ok(None);
    }
    let v = s
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| "Enter a number or leave this field blank.")?;
    if !v.is_finite() || v.abs() > 1e9 {
        return Err("Number out of range.".into());
    }
    Ok(Some(v))
}
impl Rule {
    pub fn validate(&self) -> Result<(), String> {
        if self.category.trim().is_empty() || self.category.len() > 80 {
            return Err("Choose a category or *.".into());
        }
        if !matches!(self.action.as_str(), "Select" | "Skip" | "Only") {
            return Err("Unknown selection action.".into());
        }
        if self.high.zip(self.low).is_some_and(|(hi, lo)| hi < lo)
            || [self.low, self.high]
                .into_iter()
                .flatten()
                .any(|n| !(0.0..=1000.0).contains(&n))
            || self
                .minimum_roll
                .is_some_and(|v| !v.is_finite() || v.abs() > 1e9)
        {
            return Err("Use ordered 0–1000% bounds and a finite threshold.".into());
        }
        self.matcher()?;
        Ok(())
    }
    fn matcher(&self) -> Result<Regex, String> {
        if let Some(id) = self.pattern.strip_prefix('=') {
            if id.trim().is_empty() {
                return Err("Enter an exact stat ID after =.".into());
            }
            expression(&format!("^{}$", regex::escape(id)))
        } else {
            expression(&self.pattern)
        }
    }
    fn applies(&self, category: &str, class: &str) -> bool {
        let scope = self.category.trim().to_ascii_lowercase();
        scope == "*"
            || scope == category
            || scope.eq_ignore_ascii_case(class.trim())
            || category
                .strip_prefix(&scope)
                .is_some_and(|s| s.starts_with('.'))
    }
}
/// The editor and the evaluator must use the same set of parsed stat rows.
/// Property fields (item level, quality, etc.) keep their own profile defaults.
pub fn rule_target(id: &str) -> bool {
    matches!(id, "sum.elemental_local" | "sum.elemental_attacks")
        || id.starts_with("pseudo.")
        || id.split_once('.').is_some_and(|(kind, key)| {
            key.starts_with("stat_") && matches!(kind, "explicit" | "implicit" | "rune" |
                "crafted" | "enchant" | "desecrated" | "fractured" | "sanctum" | "skill" | "corrupted")
        })
}
// Percentages apply to the printed roll. Signed rolls must remain ordered.
pub fn decide(rules: &[Rule], category: &str, class: &str, mods: &mut [crate::win::Filter]) {
    let compiled: Vec<_> = rules
        .iter()
        .filter(|r| r.applies(category, class))
        .filter_map(|r| Some((r, r.matcher().ok()?)))
        .collect();
    let only = compiled.iter().any(|(r, _)| r.action == "Only");
    for f in mods {
        if !rule_target(&f.id) {
            continue;
        }
        if only {
            f.enabled = false;
        }
        let Some((r, _)) = compiled.iter().rev().find(|(r, re)| {
            (if r.pattern.starts_with('=') {
                re.is_match(&f.id)
            } else {
                re.is_match(&f.caption)
            }) && r
                .minimum_roll
                .is_none_or(|min| f.roll.is_some_and(|n| n >= min))
        }) else {
            continue;
        };
        f.enabled = r.action != "Skip";
        if !f.enabled {
            continue;
        }
        if let Some(roll) = f.roll.filter(|x| x.is_finite()) {
            let mut lo = r.low.map(|v| roll * v / 100.);
            let mut hi = r.high.map(|v| roll * v / 100.);
            if roll < 0. {
                std::mem::swap(&mut lo, &mut hi);
            }
            if lo.is_some() || hi.is_some() {
                let fmt = |n: Option<f64>| {
                    n.map(|x| ((x * 1000.).round() / 1000.).to_string())
                        .unwrap_or_default()
                };
                f.low = fmt(lo);
                f.high = fmt(hi);
            }
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Build {
    pub name: String,
    pub lines: String,
}
// A Waystone can contain hazards missing from the Trade catalogue. Keep the
// printed lines, including advanced items, without matching affix names,
// property rows, flavour instructions or the generated name of the Waystone.
fn printed_lines(text: &str) -> impl Iterator<Item=&str> {
    let lines = text.lines().map(str::trim).filter(|s| !s.is_empty()).take(300);
    let structured = lines.clone().take(2).any(|line|
        line.starts_with("Item Class:") || line.starts_with("Rarity:"));
    let mut header = structured;
    lines.filter(move |&line| {
        if line.starts_with("--------") {
            header=false;
            return false;
        }
        !header && !matches!(line, "Corrupted" | "Unidentified" | "Mirrored" | "Unmodifiable")
            && !(line.starts_with('{') && line.ends_with('}'))
            && !["Item Class:", "Rarity:", "Item Level:", "Waystone Tier:", "Map Tier:",
                "Waystone Drop Chance:", "Quality:", "Item Rarity:", "Item Quantity:", "Monster Pack Size:",
                "Requirements:", "Level:", "Place into ", "Place this ", "Travel to ", "Can be used "]
                .iter().any(|prefix| line.starts_with(prefix))
    })
}
impl Build {
    fn checks(&self) -> Result<Vec<(bool, Regex)>, String> {
        if self.name.trim().is_empty() || self.name.len() > 40 || self.lines.len() > 4000 {
            return Err("Enter a build name and up to 4,000 bytes of checks.".into());
        }
        let rules: Vec<_> = self
            .lines
            .lines()
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .collect();
        if rules.len() > 24 {
            return Err("Keep at most 24 checks per build.".into());
        }
        rules
            .into_iter()
            .enumerate()
            .map(|(i, s)| {
                let (stop, re) = if let Some(v) = s.strip_prefix('!') {
                    (true, v.trim())
                } else {
                    (false, s)
                };
                Ok((
                    stop,
                    presets::hazard_pattern(re).map_err(|e| format!("Check {}: {e}", i + 1))?,
                ))
            })
            .collect()
    }
    pub fn check(&self, text: &str) -> Result<String, String> {
        let checks = self.checks()?;
        if text.lines().any(|s|s.trim()=="Unidentified") {
            return Ok(format!("WAYSTONE  /  {}  ·  Unidentified. Hidden modifiers cannot be checked.",self.name));
        }
        let mut hits = Vec::new();
        let mut printed=0;
        for line in printed_lines(text) {
            printed+=1;
            let hit = checks
                .iter()
                .filter(|(_, expr)| expr.is_match(line))
                .map(|(stop, _)| *stop)
                .max();
            if let Some(avoid) = hit {
                hits.push((avoid, line))
            }
        }
        hits.sort_by_key(|(a, _)| !*a);
        let mut out = format!("WAYSTONE  /  {}  ·  {} flagged", self.name, hits.len());
        if printed==0 || checks.is_empty() {
            let why=if printed==0 {"No readable modifiers."} else {"No checks configured."};
            return Ok(format!("WAYSTONE  /  {}  ·  {why} Check manually.",self.name));
        }
        if hits.is_empty() {
            out.push_str("\r\nNo configured matches. Check unlisted mods.")
        }
        for (stop, line) in hits {
            out.push_str(&format!(
                "\r\n{}   {}",
                if stop { "AVOID" } else { "WATCH" },
                line
            ))
        }
        Ok(out)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finder {
    pub name: String,
    pub key: String,
    pub query: String,
}
impl Finder {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.len() > 48
            || self.query.trim().is_empty()
            || self.query.encode_utf16().count() > 50
            || self.query.chars().any(char::is_control)
        {
            return Err("Use a name and one search line up to 50 characters.".into());
        }
        if self.query.matches('"').count() % 2 != 0 {
            return Err("Unclosed quote in stash search.".into());
        }
        for (i, expr) in self.query.split('"').enumerate() {
            if i % 2 == 1 {
                expression(expr)?;
            }
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(default="presets::default_label")]
    pub rule_name: String,
    #[serde(default)]
    stored_rules: Vec<presets::StoredRules>,
    pub compact: bool,
    pub rules: Vec<Rule>,
    pub builds: Vec<Build>,
    pub active: usize,
    pub finds: Vec<Finder>,
}
impl Default for Prefs {
    fn default() -> Self {
        Self{rule_name:presets::default_label(),stored_rules:Vec::new(),compact:false,rules:vec![],active:0,
  builds:vec![
   Build{name:"General".into(),lines:"!less Recovery Rate of Life\n!Marked for Death\nCritical Hit Chance\nDamage as Extra Chaos\nCursed with".into()},
   Build{name:"Energy shield".into(),lines:"!less Recovery Rate.*Energy Shield\n!Damage as Extra Chaos\nTemporal Chains\nCritical Hit Chance".into()},
   Build{name:"Flask sustain".into(),lines:"!reduced Flask Charges\n!less Recovery Rate\nElemental Weakness\nDamage as Extra".into()}],
  finds:vec![Finder{name:"Waystones".into(),key:"".into(),query:"Waystone".into()},Finder{name:"Jewels".into(),key:"".into(),query:"\"emerald|sapphire|ruby|diamond\"".into()}]
 }
    }
}
impl Prefs {
    pub fn validate(&self) -> Result<(), String> {
        self.check_sets()?;
        if self.rules.len() > 48
            || self.builds.len() > 12
            || self.active >= self.builds.len()
            || self.finds.len() > 12
        {
            return Err("Limit reached: 48 rules, 12 builds, 12 searches. Keep one build.".into());
        }
        for r in &self.rules {
            r.validate()?;
        }
        for b in &self.builds {
            b.checks()?;
        }
        for f in &self.finds {
            f.validate()?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub tab: String,
    pub name: String,
    pub qty: u32,
    pub unit: Option<f64>,
}
pub fn parse(text: &str) -> Result<Vec<Entry>, String> {
    if text.len() > 180000 {
        return Err("Import exceeds 180 KB.".into());
    }
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let v: Vec<_> = line
            .split(if line.contains('\t') { '\t' } else { '|' })
            .map(str::trim)
            .collect();
        let bad = || {
            format!(
                "Line {}: use Tab | Item name | Count | Optional unit chaos.",
                n + 1
            )
        };
        if !(3..=4).contains(&v.len())
            || v[0].is_empty()
            || v[0].len() > 42
            || v[1].is_empty()
            || v[1].len() > 120
            || v.iter().any(|s| s.chars().any(char::is_control))
        {
            return Err(bad());
        }
        let qty = v[2]
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=1_000_000).contains(n))
            .ok_or_else(bad)?;
        let unit = optional(v.get(3).unwrap_or(&"")).map_err(|_| bad())?;
        if unit.is_some_and(|v| v <= 0.) {
            return Err(bad());
        }
        out.push(Entry {
            tab: v[0].to_owned(),
            name: v[1].to_owned(),
            qty,
            unit,
        });
    }
    if out.is_empty() || out.len() > 1200 {
        return Err("Paste 1 to 1,200 item rows.".into());
    }
    if out
        .iter()
        .map(|e| e.tab.as_str())
        .collect::<BTreeSet<_>>()
        .len()
        > 80
    {
        return Err("Use at most 80 tabs.".into());
    }
    Ok(out)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PriceRow {
    pub item: Entry,
    pub price: Option<f64>,
    pub source: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub at: DateTime<Utc>,
    pub league: String,
    pub tabs: BTreeSet<String>,
    pub rows: Vec<PriceRow>,
    pub total: f64,
    pub excluded: usize,
    #[serde(default)]
    pub exchange:Option<(f64,f64)>,
    #[serde(default)]
    pub unread:Vec<String>,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct History {
    pub snapshots: Vec<Snapshot>,
}
impl History {
    pub fn add(&mut self, s: Snapshot) {
        self.snapshots.insert(0, s);
        self.snapshots.truncate(40)
    }
    pub fn prior(&self, s: &Snapshot) -> Option<&Snapshot> {
        self.snapshots
            .iter()
            .find(|prev| prev.league == s.league && prev.tabs == s.tabs && prev.at < s.at)
    }
}
impl Snapshot {
    pub fn calculate(
        league: &str,
        entries: &[Entry],
        include: &BTreeSet<String>,
        book: &Book,
        at: DateTime<Utc>,
    ) -> Result<Self, String> {
        if include.is_empty() {
            return Err("Select one or more stash tabs.".into());
        }
        let mut s = Self {
            league: league.into(),
            at,
            tabs: include.clone(),
            total: 0.,
            excluded: 0,
            unread:Vec::new(),
            exchange:(book.league==league&&book.chaos_per_divine.is_finite()&&book.chaos_per_divine>0.
                &&book.ex_per_chaos.is_finite()&&book.ex_per_chaos>0.&&book.feeds.get("Currency")
                .and_then(|f|f.checked_at).is_some_and(|t|(0..90).contains(&(at-t).num_minutes())))
                .then_some((book.chaos_per_divine,book.ex_per_chaos)),
            rows: Vec::new(),
        };
        for e in entries.iter().filter(|e| include.contains(&e.tab)) {
            let (price, source) = if let Some(unit) = e.unit.filter(|u|u.is_finite()&&*u>0.) {
                (Some(unit), "manual".into())
            } else if book.league != league {
                (None, "no league cache".into())
            } else if let Some(q) = book.stash_quote(&e.name, at).filter(|q|
                q.name.trim().eq_ignore_ascii_case(e.name.trim())) {
                // The unique baseline used by Ritual is not evidence for a
                // particular stash variant. Require an exact positive quote,
                // even for reference currencies. Convert those at the same
                // rate as the subtotal to avoid a rounded reverse conversion.
                if !q.value.is_finite() || q.value<=0. { (None, "invalid price".into()) } else if q.fresh {
                    let price = match (q.name, s.exchange) {
                        ("Chaos Orb", _) => 1.,
                        ("Divine Orb", Some((div, _))) => div,
                        ("Exalted Orb", Some((_, ex))) if ex.recip().is_finite() => ex.recip(),
                        _ => q.value,
                    };
                    (Some(price), format!("poe.ninja estimate · {}m", q.age_minutes))
                } else {
                    (None, format!("stale · {}m", q.age_minutes))
                }
            } else {
                (None, "unknown / expired".into())
            };
            if let Some(u) = price {
                s.total += u * e.qty as f64;
            } else {
                s.excluded += 1;
            }
            s.rows.push(PriceRow {
                item: e.clone(),
                price,
                source,
            });
        }
        if s.rows.is_empty() {
            return Err("No rows for these tabs. Re-read the import.".into());
        }
        Ok(s)
    }
    pub fn report(&self, history: &History) -> String {
        let amount = if self.excluded == self.rows.len() {
            "Unknown".into()
        } else {
            format!("{:.2}c known", self.total)
        };
        let delta = match history.prior(self) {
            Some(prev) if prev.excluded == 0 && self.excluded == 0 && self.unread.is_empty() && prev.unread.is_empty() => {
                format!("  /  {:+.2}c vs previous", self.total - prev.total)
            }
            _ => String::new(),
        };
        let mut out = format!(
            "{amount}{delta}\r\n{} · {} UTC\r\n{} excluded (no price) · {} unread\r\n",
            self.league,
            self.at.format("%d %b %H:%M:%S"),
            self.excluded, self.unread.len()
        );
        let units=self.rows.iter().map(|r|r.item.qty as u64).sum::<u64>();
        out.push_str(&format!("{} units identified\r\n",units));
        if self.excluded < self.rows.len(){
            if let Some((div,ex))=self.exchange {
                out.push_str(&format!("Known subtotal ~{:.2} div / {:.2} ex\r\n",self.total/div,self.total*ex));
            }else{out.push_str("Fresh div/ex conversion unavailable\r\n");}
        }
        if !self.unread.is_empty(){out.push_str(&self.unread.join("\r\n"));out.push_str("\r\n");}
        for r in self.rows.iter().filter(|r|r.price.is_none()){
            out.push_str(&format!("Excluded · {} × {} ({})\r\n",r.item.qty,r.item.name,r.source));
        }
        let mut sets: BTreeMap<&str, Vec<&PriceRow>> = Default::default();
        for r in &self.rows {
            sets.entry(&r.item.tab).or_default().push(r)
        }
        for (tab, rows) in sets {
            let subtotal: f64 = rows
                .iter()
                .filter_map(|r| Some(r.price? * r.item.qty as f64))
                .sum();
            let label = if rows.iter().any(|r| r.price.is_some()) {
                format!("{subtotal:.2}c known")
            } else {
                "unknown".into()
            };
            out.push_str(&format!("\r\n[ {tab} ]   {label}\r\n"));
            for r in rows.into_iter().filter(|r|r.price.is_some()) {
                let value = r
                    .price
                    .map(|v| {
                        let unit = format!("{v:.7}");
                        let unit = unit.trim_end_matches('0').trim_end_matches('.');
                        let sum = v * r.item.qty as f64;
                        let value = if sum < 0.005 { "<0.01".to_string() } else { format!("{sum:.2}") };
                        let unit = if unit=="0" {"<0.0000001"} else {unit};
                        format!("{unit}c each   {value}c")
                    })
                    .unwrap_or_else(|| "—".into());
                out.push_str(&format!(
                    "{} × {}   {value}\r\n    {}\r\n",
                    r.item.qty, r.item.name, r.source
                ))
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::Filter;
    fn stat(name: &str, id: &str, roll: Option<f64>) -> Filter {
        Filter {
            id: id.into(),
            caption: name.into(),
            roll,
            low: "".into(),
            high: "".into(),
            enabled: true,
            manual: false,
        }
    }
    fn rule(scope: &str, p: &str, mode: &str) -> Rule {
        Rule {
            category: scope.into(),
            pattern: p.into(),
            action: mode.into(),
            minimum_roll: None,
            low: Some(90.),
            high: Some(110.),
        }
    }
    #[test]
    fn class_then_id_then_threshold_and_manual_override() {
        let mut speed = rule("weapon", "attack speed", "Only");
        speed.minimum_roll = Some(10.);
        let mut f = [
            stat(
                "15% increased Attack Speed",
                "explicit.stat_210067635",
                Some(15.),
            ),
            stat("Attack Speed", "explicit.stat_681332047", Some(8.)),
            stat("Other", "rune.stat_23", Some(2.)),
        ];
        decide(&[speed], "weapon.onesword", "", &mut f);
        assert_eq!(f.each_ref().map(|f| f.enabled), [true, false, false]);
        assert_eq!((&*f[0].low, &*f[0].high), ("13.5", "16.5"));
        decide(
            &[rule("gloves", "Attack Speed", "Skip")],
            "armour.gloves",
            "Gloves",
            &mut f,
        );
        assert!(!f[0].enabled);
        decide(
            &[
                rule("weapon", "Attack Speed", "Select"),
                rule("weapon", "=explicit.stat_681332047", "Skip"),
            ],
            "weapon.onesword",
            "",
            &mut f,
        );
        assert!(f[0].enabled && !f[1].enabled);
        f[0].low = "12".into();
        f[0].manual = true;
        assert_eq!(f[0].low, "12");
    }
    #[test]
    fn rule_scope_and_aggregates_follow_the_final_order() {
        let input = [
            stat("Fire Resistance", "explicit.stat_3372524247", Some(40.)),
            stat("Total Elemental Resistance", animori_market::TOTAL, Some(120.)),
            stat("Added damage", "sum.elemental_attacks", Some(20.)),
            stat("Weapon damage", "sum.elemental_local", Some(30.)),
            stat("Item Level", "misc_filters.ilvl", Some(82.)),
        ];
        let mut f = input.clone();
        for slot in &mut f { slot.enabled = true; }
        let mut a = rule("Accessory", "=sum.elemental_attacks", "Only");
        let b = rule("Rings", "added damage", "Skip");
        decide(&[a.clone(), b.clone()], "accessory.ring", " Rings ", &mut f);
        assert_eq!(f.each_ref().map(|m|m.enabled), [false,false,false,false,true]);
        decide(&[b,a.clone()], "accessory.ring", "Rings", &mut f);
        assert_eq!(f.each_ref().map(|m|m.enabled), [false,false,true,false,true]);
        assert_eq!((f[2].low.as_str(),f[2].high.as_str()), ("18","22"));
        a.minimum_roll=Some(21.);
        decide(&[a.clone()],"accessory.ring","Rings",&mut f);
        assert!(!f[2].enabled);
        a.minimum_roll=Some(20.);
        decide(&[a.clone()],"accessorybox.ring","Other",&mut f);
        assert!(!f[2].enabled);
        decide(&[a],"accessory.ring","Rings",&mut f);
        assert!(f[2].enabled);
    }
    #[test]
    fn waystone_headers_and_annotations_are_not_hazards() {
        let b=Build{name:"No regen".into(),lines:"!doom|tier|rarity|place|unknown hazard|corrupted\nhazard|charges".into()};
        let raw="Item Class: Waystones\r\nRarity: Rare\r\nDoom of Charges\r\nWaystone (Tier 15)\r\n--------\r\nWaystone Tier: 15\r\nItem Rarity: +20%\r\n--------\r\nItem Level: 82\r\n--------\r\n{ Prefix Modifier \"Doom\" (Tier: 2) }\r\nMonsters gain Charges\r\nPlayers suffer unknown hazard (implicit)\r\n--------\r\nCorrupted\r\n--------\r\nPlace into the Map Device.";
        let check=b.check(raw).unwrap();
        assert_eq!(check.lines().skip(1).collect::<Vec<_>>(),["AVOID   Players suffer unknown hazard (implicit)", "WATCH   Monsters gain Charges"]);
        assert!(b.check("Rarity: Magic\nDoom (Tier 1)\n--------\nWaystone Tier: 1\n--------\nMonsters gain Charges").unwrap().contains("1 flagged"));
        assert!(b.check("Item Class: Waystones\nRarity: Rare\nDoom\n--------\nItem Level: 80\n--------\nUnidentified").unwrap().contains("Unidentified"));
    }
    #[test]
    fn signed_two_sided_roll_and_unrolled_option() {
        let mut f = [
            stat("-10 resistance", "explicit.stat_19", Some(-10.)),
            stat("Greater Vitae", "explicit.stat_2541588780|7", None),
        ];
        decide(
            &[
                rule("*", "resistance", "Select"),
                rule("*", "=explicit.stat_2541588780|7", "Select"),
            ],
            "jewel",
            "",
            &mut f,
        );
        assert_eq!((&*f[0].low, &*f[0].high), ("-11", "-9"));
        assert!(f[1].enabled && f[1].low.is_empty() && f[1].high.is_empty());
        let mut r = rule("boots", "life", "Select");
        r.low = Some(120.);
        assert!(r.validate().is_err());
        assert!(optional("nan").is_err());
        assert!(optional("1e100").is_err());
    }
    #[test]
    fn waystone_matching_is_build_dependent_and_not_a_guarantee() {
        let builds = Prefs::default().builds;
        let text =
            "Players gain 60% reduced Flask Charges\nMonsters deal 38% of Damage as Extra Chaos";
        let flask = builds[2].check(text).unwrap();
        let es = builds[1].check(text).unwrap();
        assert!(flask.contains("AVOID   Players") && flask.contains("WATCH   Monsters"));
        assert!(es.contains("AVOID   Monsters") && !es.contains("Players"));
        assert!(
            builds[1]
                .check("unmapped")
                .unwrap()
                .contains("No configured matches")
        );
        assert!(
            Build {
                name: "X".into(),
                lines: "!(".into()
            }
            .check(text)
            .is_err()
        )
    }
    #[test]
    fn stash_import_requires_explicit_valid_quantities_and_unit() {
        for bad in [
            "",
            "A|B|-1",
            "A|B|1|NaN",
            "A|B|2|0",
            "A|B|1.2",
            "A|B|1000001",
            "A|B|2|3|4",
            "A||4",
            "A|B|3\nbad",
        ] {
            assert!(parse(bad).is_err(), "{bad}")
        }
        assert_eq!(parse("A\tOrb\t3\t1,5").unwrap()[0].unit, Some(1.5));
        let f = Finder {
            name: "Trial".into(),
            key: "".into(),
            query: "\"[\"".into(),
        };
        assert!(f.validate().is_err());
        assert!(
            Finder {
                query: "a".repeat(51),
                ..f
            }
            .validate()
            .is_err()
        )
    }
    #[cfg(feature="review-search")]
    #[test]
    fn free_stack_requires_the_same_league_feed_and_current_exact_item() {
        let now = Utc::now();
        let mut b = Book { league: "L".into(), ..Book::default() };
        let doc = serde_json::json!({
            "core":{"primary":"chaos"},
            "items":[{"name":"Sanguar Resin", "category":"Forgemarks",
                "id":"crimson-copper","detailsId":"sanguar-resin"}],
            "lines":[{"id":"crimson-copper","primaryValue":2.5}]
        });
        b.index.insert("sanguar resin".into(),("Sanguar Resin".into(),99.));
        b.source_at = Some(now);
        let entries = parse("Orbs|Sanguar Resin|4\nOrbs|Sanguar Oil|2").unwrap();
        let tabs=BTreeSet::from(["Orbs".to_owned()]);
        let score = |b:&Book,l:&str,t| Snapshot::calculate(l,&entries,&tabs,b,t).unwrap();
        assert_eq!(score(&b,"L",now).excluded,2);
        crate::prices::apply_feed(&mut b,"Forgemarks",200,None,Some(&doc),now).unwrap();
        let s = score(&b,"L",now);
        assert_eq!((s.total,s.excluded),(10.,1));
        assert_eq!(score(&b,"M",now).excluded,2);
        assert_eq!(score(&b,"L",now+chrono::Duration::minutes(90)).excluded,2);
        let row=b.feeds.remove("Forgemarks").unwrap();
        b.feeds.insert("Currency".into(),row);
        assert_eq!(score(&b,"L",now).excluded,2);
    }
    #[test]
    fn prices_cannot_cross_leagues_or_expiration_and_missing_is_not_zero() {
        let now = Utc::now();
        let mut book = Book {
            league: "L".into(),
            source_at: Some(now),
            ..Book::default()
        };
        book.index
            .insert("divine orb".into(), ("Divine Orb".into(), 15.));
        let entries = parse("A|Divine Orb|2\nB|Manual|1|1.25\nC|Mystery|4").unwrap();
        let tabs = BTreeSet::from(["A".to_string(), "C".to_string()]);
        let score = |l: &str, t| Snapshot::calculate(l, &entries, &tabs, &book, t).unwrap();
        let current = score("L", now);
        assert_eq!(
            (current.total, current.excluded, current.rows.len()),
            (30., 1, 2)
        );
        let old = score("L", now + chrono::Duration::minutes(90));
        assert!(old.report(&History::default()).contains("Unknown"));
        assert!(old.rows[0].source.contains("stale"));
        assert_eq!(score("M", now).excluded, 2);
        assert_eq!(score("L", now + chrono::Duration::minutes(400)).excluded, 2);
        assert!(Snapshot::calculate("L", &entries, &Default::default(), &book, now).is_err())
    }
    #[test]
    fn wealth_prices_exact_rows_without_round_trips_or_unique_baselines() {
        let now=Utc::now();
        let mut book=Book {league:"L".into(),chaos_per_divine:25.,ex_per_chaos:10.,..Book::default()};
        let mut feed=crate::prices::Feed::default();
        feed.checked_at=Some(now);
        for (name,unit) in [("Chaos Orb",0.99993),("Exalted Orb",0.10003),("Divine Orb",24.999),("Greater Exalted Orb",1.51),("Verisium",0.002435)] {
            feed.index.insert(name.to_lowercase(),(name.into(),unit));
        }
        feed.index.insert("unique-baseline:unknown variant".into(),("Unknown Variant".into(),999.));
        book.feeds.insert("Currency".into(),feed);
        #[cfg(feature = "review-search")]
        {
            // The stale Currency copy above must never supply this metal.
            assert!(book.stash_quote("Verisium",now).is_none());
            let mut metals=crate::prices::Feed::default();
            metals.checked_at=Some(now);
            metals.index.insert("verisium".into(), ("Verisium".into(),0.002435));
            book.feeds.insert("Verisium".into(), metals);
        }
        let entries=parse("A|Chaos Orb|785\nA|Exalted Orb|10\nA|Divine Orb|1\nA|Greater Exalted Orb|1\nA|Verisium|2362\nA|Unknown Variant|1\nA|Chaos Orb|3|2").unwrap();
        let mut snap=Snapshot::calculate("L",&entries,&["A".into()].into(),&book,now).unwrap();
        assert_eq!(snap.excluded,1);
        assert!(snap.rows[5].price.is_none());
        assert!((snap.total-(785.+1.+25.+1.51+2362.*0.002435+6.)).abs()<1e-8);
        snap.unread.push("Flexible slot".into());
        let report=snap.report(&History::default());
        assert!(report.contains("1 excluded (no price) · 1 unread") && report.contains("0.002435c each") && report.contains("1c each   785.00c"));
    }
    #[test]
    fn immutable_history_has_bounded_same_league_same_selection_deltas() {
        let tabs = BTreeSet::from(["A".into()]);
        let now = Utc::now();
        let mut h = History::default();
        for i in 1..=41 {
            let s = Snapshot::calculate(
                "L",
                &parse(&format!("A|Exalted Orb|{i}|1.5")).unwrap(),
                &tabs,
                &Book::default(),
                now + chrono::Duration::seconds(i),
            )
            .unwrap();
            if i > 1 {
                assert!(s.report(&h).contains("+1.50c"))
            }
            h.add(s)
        }
        assert_eq!(h.snapshots.len(), 40);
        let mut other = h.snapshots[0].clone();
        other.league = "M".into();
        assert!(h.prior(&other).is_none());
        other.league = "L".into();
        other.tabs.insert("B".into());
        assert!(h.prior(&other).is_none())
    }
}
