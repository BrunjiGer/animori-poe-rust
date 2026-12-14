use super::*;

#[derive(Debug, Clone)]
pub struct TierRow {
    pub id: String,
    pub label: String,
    pub sounds: Vec<String>,
    pub silent_blocks: usize,
    pub editable: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct TierSound {
    pub(super) package: String,
    label: String,
}

fn tier_id(comment: &str) -> Option<String> {
    let mut words = comment.split_whitespace();
    let first = words.next()?;
    let name = if first.eq_ignore_ascii_case("poe.ninja") {
        let kind = words.next()?;
        if !["unique", "currency"]
            .iter()
            .any(|s| kind.eq_ignore_ascii_case(s))
        {
            return None;
        }
        let id = words.next()?;
        if words.next().is_some() {
            return None;
        }
        format!("{kind} {id}")
    } else {
        let (key, label) = comment.trim().split_once(':')?;
        if !key.eq_ignore_ascii_case("tier") {
            return None;
        }
        label.trim().to_owned()
    };
    (!name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " -_+".contains(c)))
    .then_some(name)
}

fn blocks(text: &str) -> Vec<(String, usize, usize)> {
    let mut ranges: Vec<(String, usize, usize)> = Vec::new();
    let mut cur = None;
    let mut pending = None;
    for (i, line) in text.split_inclusive('\n').enumerate() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        let (cmd, comment) = trimmed.split_once('#').unwrap_or((trimmed, ""));
        match cmd.trim() {
            k @ ("Show" | "Hide" | "Minimal" | "Import") => {
                if let Some((id, start)) = cur.take() {
                    ranges.push((id, start, i));
                }
                if k == "Show" {
                    cur = tier_id(comment)
                        .or_else(|| pending.take())
                        .map(|id| (id, i));
                }
                pending = None;
            }
            "" if !comment.is_empty() => pending = tier_id(comment),
            "" => {}
            _ => pending = None,
        }
    }
    if let Some((id, start)) = cur {
        ranges.push((id, start, text.split_inclusive('\n').count()));
    }
    ranges
}

fn sound(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim_start();
    let (cmd, value) = trimmed.split_once(char::is_whitespace)?;
    if !matches!(
        cmd,
        "CustomAlertSound"
            | "CustomAlertSoundOptional"
            | "PlayAlertSound"
            | "PlayAlertSoundPositional"
    ) {
        return None;
    }
    let value = value.trim_start();
    let name = if let Some(rest) = value.strip_prefix('"') {
        rest.split_once('"')?.0
    } else {
        value.split_whitespace().next()?
    };
    if name.eq_ignore_ascii_case("none") {
        return None;
    }
    Some((cmd, name))
}

fn explicitly_silent(line: &str) -> bool {
    let mut words = line
        .split('#')
        .next()
        .unwrap_or_default()
        .split_whitespace();
    matches!(
        words.next(),
        Some(
            "PlayAlertSound"
                | "PlayAlertSoundPositional"
                | "CustomAlertSound"
                | "CustomAlertSoundOptional"
        )
    ) && words
        .next()
        .is_some_and(|w| w.trim_matches('"').eq_ignore_ascii_case("none"))
}

impl Input {
    pub fn tiers(&self) -> Vec<TierRow> {
        let Ok(text) = std::str::from_utf8(&self.bytes) else {
            return Vec::new();
        };
        let lines: Vec<_> = text.split_inclusive('\n').collect();
        let mut rows: Vec<TierRow> = Vec::new();
        for (label, a, b) in blocks(text) {
            let id = label.to_lowercase();
            let index = rows.iter().position(|r| r.id == id).unwrap_or_else(|| {
                rows.push(TierRow {
                    id,
                    label,
                    sounds: Vec::new(),
                    silent_blocks: 0,
                    editable: false,
                });
                rows.len() - 1
            });
            let body = &lines[a..b];
            if body.iter().any(|line| explicitly_silent(line)) {
                rows[index].silent_blocks += 1;
                continue;
            }
            rows[index].editable = true;
            if !body.iter().any(|line| sound(line).is_some()) {
                rows[index].silent_blocks += 1;
            }
            for (cmd, name) in body.iter().filter_map(|line| sound(line)) {
                let name = if cmd.starts_with("Play") {
                    format!("Built-in {name}")
                } else {
                    name.to_owned()
                };
                if !rows[index].sounds.contains(&name) {
                    rows[index].sounds.push(name);
                }
            }
        }
        rows
    }
}

fn preference_key(source: Option<&Path>, id: &str) -> String {
    match source {
        Some(path) => {
            let path = path.to_string_lossy();
            #[cfg(windows)]
            let path = path.to_lowercase();
            format!("{path}\0{id}")
        }
        None => id.to_owned(),
    }
}

impl Workspace {
    pub(super) fn render_with_tiers(&self, input: &Input) -> Result<Rendered> {
        let original = input.styled(&self.profile.sounds)?;
        if self.profile.tier_sounds.is_empty() {
            return Ok(original);
        }
        let rows = input.tiers();
        let mut lines: Vec<String> = original
            .text
            .split_inclusive('\n')
            .map(str::to_owned)
            .collect();
        for (label, a, b) in blocks(&original.text).into_iter().rev() {
            let id = label.to_lowercase();
            let choice_key = preference_key(input.source_path.as_deref(), &id);
            let Some(choice) = self.profile.tier_sounds.get(&choice_key) else {
                continue;
            };
            if lines[a..b].iter().any(|line| explicitly_silent(line)) {
                continue;
            }
            if rows.iter().any(|row| row.id == id && row.sounds.is_empty()) {
                let newline = if lines[a].ends_with("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                };
                // Keep Continue at the end of an active rule, as in the source.
                let insert = (a + 1..b)
                    .find(|&i| lines[i].split('#').next().unwrap_or_default().trim() == "Continue")
                    .unwrap_or_else(|| {
                        (a + 1..b)
                            .rev()
                            .find(|&i| {
                                !lines[i].trim().is_empty()
                                    && !lines[i].trim_start().starts_with('#')
                            })
                            .map_or(a + 1, |i| i + 1)
                    });
                let lead = if lines[insert - 1].ends_with('\n') {
                    ""
                } else {
                    newline
                };
                lines.insert(
                    insert,
                    format!(
                        "{lead}    CustomAlertSoundOptional \"{}\" 50{newline}",
                        choice.package
                    ),
                );
                continue;
            }
            let mut last_builtin = None;
            let mut custom = false;
            for i in a..b {
                let line = &lines[i];
                let Some((cmd, name)) = sound(line) else {
                    continue;
                };
                if cmd.starts_with("Custom") {
                    let before = line.find('"').context("Expected quoted sound path")? + 1;
                    let after = before + name.len();
                    lines[i] = format!("{}{}{}", &line[..before], choice.package, &line[after..]);
                    custom = true;
                } else {
                    last_builtin = Some(i);
                }
            }
            // Keep existing built-in audio as the fallback for the new optional file.
            if !custom && let Some(i) = last_builtin {
                let line = &lines[i];
                let newline = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
                let indent = &line[..line.len() - line.trim_start().len()];
                let volume = line
                    .split('#')
                    .next()
                    .unwrap_or_default()
                    .split_whitespace()
                    .nth(2)
                    .and_then(|v| v.parse::<u16>().ok())
                    .filter(|v| *v <= 300)
                    .unwrap_or(50);
                let lead = if line.ends_with('\n') { "" } else { newline };
                let inserted = format!(
                    "{lead}{indent}CustomAlertSoundOptional \"{}\" {volume}{newline}",
                    choice.package
                );
                lines.insert(i + 1, inserted);
            }
        }
        render(lines.concat().as_bytes(), &Preferences::default())
    }

    pub fn select_tier_sound(&mut self, input: &Input, id: &str, path: &Path) -> Result<String> {
        ensure!(
            input.tiers().iter().any(|r| r.id == id && r.editable),
            "Choose an editable tier in this filter"
        );
        let package = self.prepare_sound(path)?;
        let label = path
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("Local sound")
            .to_owned();
        let mut p = self.profile.clone();
        p.tier_sounds.insert(
            preference_key(input.source_path.as_deref(), id),
            TierSound {
                package,
                label: label.clone(),
            },
        );
        self.update(p)?;
        Ok(label)
    }

    pub fn reset_tier_sound(&mut self, id: &str) -> Result<()> {
        let mut p = self.profile.clone();
        let key = preference_key(self.source_path(), id);
        if p.tier_sounds.remove(&key).is_some() {
            self.update(p)?;
        }
        Ok(())
    }

    pub fn source_path(&self) -> Option<&Path> {
        self.profile.selected_source.as_deref()
    }

    pub fn remember_source(&mut self, input: &Input) -> Result<()> {
        let selected = input
            .source_path
            .as_ref()
            .context("Choose a local filter file")?;
        let checked = Input::local(selected)?;
        ensure!(
            checked.hash() == input.hash(),
            "Selected filter changed; choose it again"
        );
        let mut profile = self.profile.clone();
        profile.selected_source = Some(selected.clone());
        self.update(profile)
    }

    pub fn tier_sound(&self, id: &str) -> Option<&str> {
        let key = preference_key(self.source_path(), id);
        self.profile.tier_sounds.get(&key).map(|s| s.label.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RULES: &str = "# Hide # tier: Ignore\r\nShow # poe.ninja Unique A\r\n    Rarity Unique\r\n    CustomAlertSoundOptional \"Shared.wav\" 80 # keep\r\n    Continue\r\nShow # poe.ninja Currency A\r\n    CustomAlertSoundOptional \"Shared.wav\" 90\r\nShow # poe.ninja Unique A\r\n    Rarity Rare\r\nShow # $tier->guessed\r\n    PlayAlertSound 5 300\r\n";
    #[test]
    fn one_row_can_change_shared_sample_and_restore_without_touching_loot() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("dest");
        fs::create_dir(&target).unwrap();
        let mut ws = Workspace::open(dir.path()).unwrap();
        let input = Input {
            bytes: RULES.as_bytes().to_vec(),
            label: "sample".into(),
            version: None,
            source_path: None,
        };
        let rows = input.tiers();
        assert_eq!(
            rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["unique a", "currency a"]
        );
        let first = ws.install(&input, &target).unwrap();
        assert_eq!(fs::read(&first).unwrap(), RULES.as_bytes());
        let wav = dir.path().join("Tone.wav");
        fs::write(&wav, b"RIFF....WAVEtest").unwrap();
        ws.select_tier_sound(&input, "unique a", &wav).unwrap();
        assert_eq!(ws.tier_sound("unique a"), Some("Tone.wav"));
        ws.install(&input, &target).unwrap();
        let actual = fs::read_to_string(&first).unwrap();
        let hash = sha256(b"RIFF....WAVEtest");
        assert_eq!(
            actual,
            RULES.replacen("Shared.wav", &format!("AnimoriSounds/{hash}.wav"), 1)
        );
        assert!(target.join(format!("AnimoriSounds/{hash}.wav")).is_file());
        ws.rollback().unwrap();
        assert_eq!(fs::read(&first).unwrap(), RULES.as_bytes());
        ws.reset_tier_sound("unique a").unwrap();
        assert_eq!(ws.tier_sound("unique a"), None);
    }

    #[test]
    fn previously_silent_tier_choices_are_source_scoped_and_reversible() {
        let dir = tempfile::tempdir().unwrap();
        let file_a = dir.path().join("A.filter");
        let file_b = dir.path().join("B.filter");
        let dest = dir.path().join("Managed");
        fs::create_dir(&dest).unwrap();
        let original = "Show # tier: S\r\n    Rarity Rare\r\n    Continue # preserve terminal placement\r\nShow # tier: A\r\n    PlayAlertSound 4 50\r\n";
        fs::write(&file_a, original).unwrap();
        fs::write(&file_b, original).unwrap();
        let a = Input::local(&file_a).unwrap();
        let b = Input::local(&file_b).unwrap();
        let wave = dir.path().join("Tone.wav");
        fs::write(&wave, b"RIFF....WAVEtest").unwrap();
        let mut ws = Workspace::open(dir.path()).unwrap();
        ws.remember_source(&a).unwrap();
        ws.select_tier_sound(&a, "s", &wave).unwrap();
        assert_eq!(ws.tier_sound("s"), Some("Tone.wav"));
        let installed = ws.install(&a, &dest).unwrap();
        let hash = sha256(b"RIFF....WAVEtest");
        let expected = original.replace(
            "    Rarity Rare\r\n",
            &format!("    Rarity Rare\r\n    CustomAlertSoundOptional \"AnimoriSounds/{hash}.wav\" 50\r\n"),
        );
        assert_eq!(fs::read_to_string(installed).unwrap(), expected);
        ws.remember_source(&b).unwrap();
        assert_eq!(ws.tier_sound("s"), None);
        assert_eq!(ws.render_with_tiers(&b).unwrap().text, original);
        ws.remember_source(&a).unwrap();
        assert_eq!(ws.tier_sound("s"), Some("Tone.wav"));
        ws.reset_tier_sound("s").unwrap();
        assert_eq!(ws.render_with_tiers(&a).unwrap().text, original);
        assert_eq!(fs::read_to_string(file_a).unwrap(), original);
    }
    #[test]
    fn expressly_disabled_rules_cannot_be_overridden() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Source.filter");
        let wave = dir.path().join("Tone.wav");
        fs::write(&wave, b"RIFF....WAVEtest").unwrap();
        let original = "Show # tier: Silent\n    PlayAlertSound None\nShow # tier: Split\n    PlayAlertSound 1 80\nShow # tier: Split\n    PlayAlertSound None\n";
        fs::write(&file, original).unwrap();
        let input = Input::local(&file).unwrap();
        let rows = input.tiers();
        assert!(!rows[0].editable);
        assert!(rows[1].editable);
        assert_eq!(rows[1].silent_blocks, 1);
        let mut ws = Workspace::open(dir.path()).unwrap();
        ws.remember_source(&input).unwrap();
        assert!(ws.select_tier_sound(&input, "silent", &wave).is_err());
        ws.select_tier_sound(&input, "split", &wave).unwrap();
        let output = ws.render_with_tiers(&input).unwrap().text;
        assert_eq!(output.matches("PlayAlertSound None").count(), 2);
        assert_eq!(output.matches("AnimoriSounds/").count(), 1);
    }


}
