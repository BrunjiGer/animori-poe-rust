//! One Price Check column. Geometry in 96 DPI units; Win32 placement converts
//! it to the current work area's effective scale.
// Native Evaluate dimensions taken from the public II examples, in DIP.
pub const WIDTH: i32 = 470;
pub const RAIL: i32 = 136;
pub const HEIGHT: i32 = 1047;
pub const MARGIN: i32 = 18;
pub const MOD_Y: i32 = 157;
pub const MOD_ROW: i32 = 21;
pub const COMPACT_MODS: usize = 15;
pub const EXPANDED_MODS: usize = 17;
pub const NIGHT: u32 = 0x171314;
pub const PANEL: u32 = 0xeedfc8;
pub const PAPER: u32 = 0xeedfc8;
pub const HEADER_H: i32 = 24;
pub const OFFER_H: i32 = 24;

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub mod_height: i32,
    pub hidden: i32,
    pub condition: i32,
    pub profile: i32,
    pub card_bottom: i32,
    pub estimate: i32,
    pub source: i32,
    pub controls: i32,
    pub sheet: i32,
    pub header: i32,
    pub table: i32,
    pub bottom: i32,
}
impl Layout {
    pub fn evaluate(top: i32, rows: i32, hidden: bool, mutated: bool, modifiable: bool, profile: bool, height: i32) -> Self {
        let hide = top + rows + 3;
        let condition = hide + if hidden {30} else {5};
        let profile_y = condition + if mutated {25} else {0} + if modifiable {25} else {0} + 1;
        let card_bottom = profile_y + if profile {33} else {8};
        let estimate = card_bottom + 11;
        let source = estimate + 63;
        let controls = source + 32;
        let sheet = controls + 36;
        let header = sheet + 28;
        let table = header + HEADER_H;
        Self {mod_height: rows, hidden: hide, condition, profile: profile_y, card_bottom, estimate, source, controls, sheet, header, table, bottom: height - 28 }
    }
    pub fn table_height(self) -> i32 {
        self.bottom - self.table
    }
}

/// Only trust the explicit current/max pair, never an item level or icon.
pub fn stack_size(raw: &str) -> Option<(u32, u32)> {
    let mut rows = raw.lines().filter_map(|line| line.trim().strip_prefix("Stack Size:"));
    let (n, max) = rows.next()?.split_once('/')?;
    let (n, max) = (n.trim().parse::<u32>().ok()?, max.trim().parse::<u32>().ok()?);
    (n > 0 && n <= max && rows.next().is_none()).then_some((n, max))
}

#[test]
fn stack_current_is_not_capacity_or_arbitrary_tooltip_text() {
    assert_eq!(stack_size("Item Level: 84\r\nStack Size: 7/20\r\n--------"), Some((7, 20)));
    assert_eq!(stack_size("Stack Size: 1 / 5000"), Some((1, 5000)));
    for raw in ["Stack Size: 0/10", "Stack Size: -1/10", "Stack Size: 25/20",
                "Stack Size: 10", "Stack Size: 1/20\nStack Size: 4/20", "+1 to maximum Stack Size: 2/20"] {
        assert_eq!(stack_size(raw), None);
    }
}

pub fn bound(text: &str) -> Result<Option<f64>, ()> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && x.abs() <= 1e9)
        .map(Some)
        .ok_or(())
}

/// Read the actual selected search bounds without opening the editor.
/// Never round thresholds or truncate numbers to fit the compact action.
pub fn range_badge(low: &str, high: &str) -> String {
    let label = match (bound(low), bound(high)) {
        (Ok(None), Ok(None)) => "Any".into(),
        (Ok(None), Ok(Some(b))) => format!("≤{b}"),
        (Ok(Some(a)), Ok(None)) => format!("≥{a}"),
        (Ok(Some(a)), Ok(Some(b))) if a == b => format!("={a}"),
        (Ok(Some(a)), Ok(Some(b))) if a < b => format!("{a}–{b}"),
        _ => "Fix".into(),
    };
    if label.chars().count() <= 6 { format!("{label} ›") } else { "Range ›".into() }
}

#[test]
fn badge_distinguishes_lower_is_better_exact_and_broad_filters() {
    assert_eq!(range_badge("", "2"), "≤2 ›");
    assert_eq!(range_badge("60", ""), "≥60 ›");
    assert_eq!(range_badge("1,25", "1.25"), "=1.25 ›");
    assert_eq!(range_badge("85", "100"), "85–100 ›");
    assert_eq!(range_badge("85", "10"), "Fix ›");
    assert_eq!(range_badge("", ""), "Any ›");
    assert_eq!(range_badge("125.35", "234"), "Range ›");
}

pub fn short_property(label: &str) -> Option<String> {
    let (stat, value) = label.split_once(':')?;
    let value = value.trim();
    let key = match stat.trim() {
        "Total DPS" => "DPS",
        "Attacks per Second" => "APS",
        "Critical Hit Chance" => "Crit",
        "Requires Level" => "Req",
        "Item Level" => "iLvl",
        "Armour" => "Armour",
        "Evasion Rating" => "Evasion",
        "Energy Shield" => "ES",
        "Stack Size" => "Stack",
        _ => return None,
    };
    Some(format!("{key} {value}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn official_reference_geometry_is_stable() {
        let sable = Layout::evaluate(157, 323, true, true, true, true, HEIGHT);
        let simple = Layout::evaluate(157, 100, false, false, true, true, 855);
        assert_eq!((sable.hidden,sable.controls,sable.header,sable.table),(483,703,767,791));
        assert_eq!(simple.table_height()/OFFER_H,12);
        assert!(sable.table_height() >= 6*OFFER_H);
    }
    #[test]
    fn numeric_draft_rejects_infinite_and_supports_empty_and_decimal() {
        assert_eq!(bound(""), Ok(None));
        assert_eq!(bound("−8"), Err(()));
        assert_eq!(bound("-8,25"), Ok(Some(-8.25)));
        assert_eq!(bound("nan"), Err(()));
        assert_eq!(bound("1e12"), Err(()));
    }
}
