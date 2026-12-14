//! One Price Check column. Geometry in 96 DPI units; Win32 placement converts
//! it to the current work area's effective scale.
pub const WIDTH: i32 = 441;
pub const HEIGHT: i32 = 623;
pub const MARGIN: i32 = 20;
pub const MOD_Y: i32 = 167;
pub const MOD_ROW: i32 = 29;
pub const COMPACT_MODS: usize = 3;
pub const EXPANDED_MODS: usize = 6;
pub const EDIT_MODS: usize = 2;
pub const FLAP: i32 = 84;
pub const NIGHT: u32 = 0x141416;
pub const FLAP_RED: u32 = 0x712126;
pub const PAPER: u32 = 0xf1e5d0;
pub const RED: u32 = 0xb0232d;
pub const HEADER_H: i32 = 25;
pub const TABLE_BOTTOM: i32 = 545;
pub const OFFER_H: i32 = 31;

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub mod_height: i32,
    pub source: i32,
    pub controls: i32,
    pub header: i32,
    pub table: i32,
}
impl Layout {
    #[cfg(test)]
    pub fn new(folded: bool, editing: bool) -> Self {
        Self::with_rows(
            folded,
            editing,
            if editing { EDIT_MODS } else { COMPACT_MODS } as i32,
        )
    }
    pub fn with_rows(folded: bool, editing: bool, rows: i32) -> Self {
        let mod_height = if folded {
            0
        } else {
            MOD_ROW * rows.clamp(0, EXPANDED_MODS as i32)
        };
        let controls = MOD_Y + mod_height + if editing { FLAP } else { 0 } + 22;
        let source = controls + 40;
        let header = source + 22;
        let table = header + HEADER_H;
        Self {
            mod_height,
            source,
            controls,
            header,
            table,
        }
    }
    pub fn table_height(self) -> i32 {
        TABLE_BOTTOM - self.table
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
    fn supports_four_rows_even_while_editing_and_more_after_fold() {
        let idle = Layout::new(false, false);
        let inline = Layout::new(false, true);
        let folded = Layout::new(true, false);
        assert!(idle.table_height() / OFFER_H >= 4);
        assert!(
            Layout::with_rows(false, false, EXPANDED_MODS as i32).table_height() / OFFER_H >= 3
        );
        assert!(inline.table_height() / OFFER_H >= 4);
        assert!(folded.table_height() > idle.table_height());
        assert!(TABLE_BOTTOM < HEIGHT);
        assert_eq!(
            Layout::with_rows(false, true, 1).controls,
            inline.controls - MOD_ROW
        );
        for scale in [1., 1.25, 1.5] {
            assert!((WIDTH as f64 * scale).round() <= 1920.);
            assert!((HEIGHT as f64 * scale).round() <= 1040.);
        }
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
