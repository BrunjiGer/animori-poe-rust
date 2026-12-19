//! One active set at the existing tools.json keys, plus inactive named copies.
//! Old configurations load as "Default" without a migration write.
use super::{Prefs, Rule, expression, printed_lines};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct StoredRules {
    name: String,
    rules: Vec<Rule>,
    compact: bool,
}
pub(super) fn default_label() -> String {
    "Default".to_owned()
}

fn canonical(name: &str) -> Result<String, String> {
    if name.trim().is_empty()
        || name.trim() != name
        || name.chars().any(char::is_control)
        || name.encode_utf16().count() > 28
    {
        return Err("Enter a preset name of 1–28 characters.".into());
    }
    Ok(name.to_lowercase())
}
impl Prefs {
    pub fn rule_names(&self) -> Vec<&str> {
        let mut names = vec![self.rule_name.as_str()];
        names.extend(self.stored_rules.iter().map(|p| p.name.as_str()));
        names.sort_by_key(|n| n.to_lowercase());
        names
    }
    pub(super) fn check_sets(&self) -> Result<(), String> {
        if self.stored_rules.len() >= 12 {
            return Err("Keep at most 12 modifier presets.".into());
        }
        let mut names = std::collections::BTreeSet::new();
        for name in self.rule_names() {
            if !names.insert(canonical(name)?) {
                return Err("That preset name is in use.".into());
            }
        }
        for p in &self.stored_rules {
            if p.rules.len() > 48 {
                return Err("Keep at most 48 rules per preset.".into());
            }
            for rule in &p.rules {
                rule.validate()?;
            }
        }
        Ok(())
    }
    pub fn copy_rules(&mut self, name: &str) -> Result<(), String> {
        let key = canonical(name)?;
        if self.stored_rules.len() >= 11 {
            return Err("Keep at most 12 modifier presets.".into());
        }
        if self.rule_names().iter().any(|n| n.to_lowercase() == key) {
            return Err("That preset name is in use.".into());
        }
        self.stored_rules.push(StoredRules {
            name: std::mem::replace(&mut self.rule_name, name.into()),
            compact: self.compact,
            rules: self.rules.clone(),
        });
        Ok(())
    }
    pub fn activate_rules(&mut self, name: &str) -> Result<(), String> {
        if name == self.rule_name {
            return Ok(());
        }
        let next = self
            .stored_rules
            .iter_mut()
            .find(|p| p.name == name)
            .ok_or("Choose a saved preset.")?;
        std::mem::swap(&mut self.rule_name, &mut next.name);
        std::mem::swap(&mut self.rules, &mut next.rules);
        std::mem::swap(&mut self.compact, &mut next.compact);
        Ok(())
    }
    pub fn remove_rules(&mut self) -> Result<(), String> {
        if self.rule_name == "Default" {
            return Err("Use Reset to clear the Default preset.".into());
        }
        let old = self.rule_name.clone();
        self.activate_rules("Default")?;
        self.stored_rules.retain(|p| p.name != old);
        Ok(())
    }
}

/// Keep the last checked Waystone only in process memory. The selection is
/// built from actual printed lines, including mods absent from Trade.
pub fn hazard_lines(text: &str) -> Vec<&str> {
    if text.lines().any(|v| v.trim() == "Unidentified") {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for line in printed_lines(text) {
        if line.chars().any(|s| s.is_ascii_alphabetic()) && !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
}

/// {roll} is reserved for Waystone checks. Existing regex rules retain
/// their meaning. Expanded regexes still use the same compilation limits.
pub(super) fn hazard_pattern(pattern: &str) -> Result<regex::Regex, String> {
    if !pattern.contains("{roll}") || pattern.len() > 180 {
        return expression(pattern);
    }
    let expanded = pattern.replace(
        "{roll}",
        r"\d+(?:[.,]\d+)?(?:\([-+]?\d+(?:[.,]\d+)?-[-+]?\d+(?:[.,]\d+)?\))?",
    );
    super::compile_expression(&expanded)
}

pub fn append_hazard(draft: &str, line: &str, avoid: bool) -> Result<String, String> {
    // Bind literal punctuation. Numeric rolls may vary across stones.
    static ROLL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\d+(?:[.,]\d+)?(?:\([-+]?\d+(?:[.,]\d+)?-[-+]?\d+(?:[.,]\d+)?\))?")
            .unwrap()
    });
    let mut pattern = String::from("^");
    let mut at = 0;
    for n in ROLL.find_iter(line) {
        pattern.push_str(&regex::escape(&line[at..n.start()]));
        pattern.push_str("{roll}");
        at = n.end();
    }
    pattern.push_str(&regex::escape(&line[at..]));
    pattern.push('$');
    if line.is_empty() || !hazard_pattern(&pattern)?.is_match(line) {
        return Err("Enter a shorter hazard pattern manually.".into());
    }
    let tagged = format!("{}{pattern}", if avoid { "!" } else { "" });
    let mut found = false;
    let mut parts = Vec::new();
    for saved in draft.lines() {
        if saved.trim().strip_prefix('!').unwrap_or(saved.trim()) == pattern {
            if !found {
                parts.push(tagged.as_str());
            }
            found = true;
        } else {
            parts.push(saved);
        }
    }
    if !found {
        parts.push(&tagged);
    }
    let result = parts.join("\r\n");
    super::Build {
        name: "Draft".into(),
        lines: result.clone(),
    }
    .checks()?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_preferences_and_profiles_roundtrip() {
        let mut old = serde_json::to_value(Prefs::default()).unwrap();
        for key in ["rule_name", "stored_rules"] {
            old.as_object_mut().unwrap().remove(key);
        }
        let mut p: Prefs = serde_json::from_value(old).unwrap();
        p.rules.push(Rule {
            category: "weapon".into(),
            pattern: "=explicit.stat_210067635".into(),
            action: "Only".into(),
            minimum_roll: Some(10.),
            low: Some(90.),
            high: Some(110.),
        });
        p.compact = true;
        p.copy_rules("Mapper").unwrap();
        p.rules.clear();
        p.compact = false;
        assert!(p.copy_rules("DEFAULT").is_err());
        assert!(p.copy_rules("  ").is_err());
        let mut stored: Prefs = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        stored.validate().unwrap();
        stored.activate_rules("Default").unwrap();
        assert!(stored.compact && stored.rules[0].high == Some(110.));
        assert!(stored.remove_rules().is_err());
        stored.activate_rules("Mapper").unwrap();
        assert!(!stored.compact && stored.rules.is_empty());
        stored.remove_rules().unwrap();
        assert_eq!(stored.rule_names(), vec!["Default"]);
        assert_eq!(stored.rules[0].low, Some(90.));
    }
    #[test]
    fn printed_hazards_escape_text_and_follow_rolls() {
        let s = "Item Class: Waystones\nRarity: Rare\nDeath\n--------\nWaystone Tier: 15\n--------\n{ Prefix }\nMonsters gain 35(20-45)% damage (Fire + Cold)";
        let lines = hazard_lines(s);
        assert_eq!(lines.len(), 1);
        assert!(hazard_lines(&format!("{s}\nUnidentified")).is_empty());
        let v = append_hazard("", lines[0], false).unwrap();
        let v = append_hazard(&v, "Monsters gain 44% damage (Fire + Cold)", true).unwrap();
        assert_eq!(v.lines().count(), 1);
        assert!(v.contains("{roll}% damage"));
        let test = super::super::Build {
            name: "Ice".into(),
            lines: v,
        };
        assert!(test.check(s).unwrap().contains("AVOID"));
        assert!(
            test.check("Monsters gain 18.5% damage (Fire + Cold)")
                .unwrap()
                .contains("AVOID")
        );
        assert!(
            !test
                .check("Monsters gain 35% damage (Fire + Chaos)")
                .unwrap()
                .contains("AVOID")
        );
        assert!(append_hazard(&"test\n".repeat(24), "Damage from Hits", true).is_err());
    }
}
