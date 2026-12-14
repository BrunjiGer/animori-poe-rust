//! Single-column Price Check: item, selectable stats and the market in view.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::{
    compact_price as compact,
    tooltip_ui::{self, TOOLTIP_ID},
};
pub(super) const CURRENCY: i32 = 265;
pub(super) const PURCHASE: i32 = 266;
pub(super) const LISTED: i32 = 267;
pub(super) const HEADERS: i32 = 268;
pub(super) const FOLD: i32 = 270;
pub(super) const MINIMUM: i32 = 271;
pub(super) const MAXIMUM: i32 = 272;
pub(super) const CLOSE_RANGE: i32 = 273;
pub(super) const PRICE_ESCAPE: u32 = WM_APP + 74;
pub(super) const EDIT_TOOLTIP: u32 = WM_APP + 75;
pub(super) const MOD_SCROLL: u32 = WM_APP + 76;
pub(super) const MOD_NAV: u32 = WM_APP + 77;
pub(super) const ALL_MODS: i32 = 277;
pub(super) const MODS_UP: i32 = 278;
pub(super) const MODS_DOWN: i32 = 279;
pub(super) const SELLERS: i32 = 280;
pub(super) const ITEM_PRESET: i32 = 281;
pub(super) const PIN: i32 = 282;
pub(super) const RESET_PRICE: i32 = 283;
pub(super) const PRICE_ADVANCED: i32 = 284;
pub(super) const CORRUPTION: i32 = 285;
pub(super) const IDENTIFICATION: i32 = 286;
pub(super) const MIRRORING: i32 = 287;

pub(super) const PICK_UNIQUE: i32 = 288;
const CONDITIONS: [(i32, &str, &str); 3] = [
    (CORRUPTION, "misc_filters.corrupted:", "Corruption"),
    (IDENTIFICATION, "misc_filters.identified:", "Identification"),
    (MIRRORING, "misc_filters.mirrored:", "Mirrored"),
];
const CC: [&str; 5] = [
    "Any currency",
    "Divine Orb",
    "Exalted Orb",
    "Chaos Orb",
    "Ex or Divine",
];
const PP: [&str; 4] = [
    "Instant Buyout",
    "Instant + in-person",
    "Online sellers",
    "Any seller",
];
const AA: [&str; 7] = [
    "Any time",
    "Last day",
    "Last 3 days",
    "Last week",
    "Last 2 weeks",
    "Last month",
    "Last 2 mo.",
];

struct ModInk {
    line: tooltip_ui::Line,
    enabled: bool,
    numeric: bool,
    editing: bool,
}
#[derive(Default)]
struct ModPalette {
    window: HWND,
    font: HFONT,
    dpi: f64,
    rows: Vec<ModInk>,
}
thread_local! {
    static MOD_INK: RefCell<ModPalette> = RefCell::new(ModPalette::default());
    static MOD_PAINT_PROBE: Cell<Option<u32>> = const { Cell::new(None) };
}
pub(super) unsafe fn draw_mod_ink(d: &DRAWITEMSTRUCT) {
    MOD_INK.with(|model| {
        let m = model.borrow();
        if m.window != d.hwndItem {
            price_ui::fill(d.hDC, d.rcItem, compact::NIGHT);
            return;
        }
        let item = m.rows.get(d.itemID as usize);
        if item.is_some() {
            MOD_PAINT_PROBE.with(|capture| {
                if let Some(count) = capture.get() {
                    capture.set(Some(count + 1));
                }
            });
        }
        price_ui::draw_tooltip(
            d,
            item.map(|r| &r.line),
            item.is_some_and(|r| r.enabled),
            item.is_some_and(|r| r.numeric),
            item.is_some_and(|r| r.editing),
            m.font,
            m.dpi,
        );
    });
}

impl App {
    fn publish_mod_ink(&self) {
        let rows = self
            .tooltip
            .iter()
            .map(|line| {
                let filter = line.index.and_then(|i| self.filters.get(i));
                ModInk {
                    line: line.clone(),
                    enabled: filter.is_some_and(|f| f.enabled),
                    numeric: filter.is_some_and(|f| f.roll.is_some()),
                    editing: line.index.is_some() && line.index == self.range_edit,
                }
            })
            .collect();
        MOD_INK.with(|m| {
            *m.borrow_mut() = ModPalette {
                window: self.c.tooltip,
                font: self.font,
                dpi: self.dpi,
                rows,
            }
        });
    }
    pub(super) unsafe fn build_price(&mut self, item: Value, full: &str) {
        self.item = item;
        self.raw_item = full.to_owned();
        self.card = Some(crate::parsed_card::build(&self.item, full));
        self.showing_raw = false;
        self.full_offer = None;
        self.expanded_body = false;
        self.range_edit = None;
        self.folded_mods = false;
        self.price_advanced = false;
        self.all_mods = false;
        self.mode = Mode::Price;
        self.price_generation = self.price_generation.wrapping_add(1);
        self.price_presented = false;
        self.price_focused = false;
        self.price_placement = None;
        self.price_work_area = None;
        self.offer_opt_in_pending = false;
        self.pinned_price = false;
        KillTimer(self.root, PIN_WATCH);
        self.preset_drafts = [None, None];
        self.exact_base = !self.can_relax_base();
        // Exact identity and stat-roll tolerance are separate controls.
        self.broad = true;
        self.clear_offers();
        self.filters = self.default_price_filters();
        self.sort_price_mods();

        let (w, _) = self.resize(true);
        self.reset("PRICE CHECK");
        show(self.root, "Animori Poe Native | Price Check");
        ShowWindow(self.c.heading, SW_HIDE); // vector masthead painted by the parent
        self.place(self.c.status, 21, 546, w - 42, 18);
        let pin = self.btn("Pin", PIN, w - 99, 17, 44);
        self.place(pin, w - 99, 9, 44, 24);
        let b = self.btn("×", BCLOSE, w - 43, 17, 27);
        self.place(b, w - 43, 16, 27, 23);
        let base = self
            .card
            .as_ref()
            .map(|c| c.subtitle.clone())
            .unwrap_or_default();
        self.c.inspector_base = self.control("STATIC", &base, 0, 1, 20, 100, w - 40, 19);
        let summary = self
            .card
            .as_ref()
            .map(|c| {
                c.properties
                    .iter()
                    .filter_map(|s| compact::short_property(s))
                    .take(4)
                    .collect::<Vec<_>>()
                    .join("  ·  ")
            })
            .unwrap_or_default();
        self.c.inspector_note = self.control("STATIC", &summary, 0, 1, 21, 118, w - 42, 20);
        // Parent paints this line using the shared editorial type scale.
        ShowWindow(self.c.inspector_note, SW_HIDE);
        ShowWindow(self.c.inspector_base, SW_HIDE);
        if !self.unique_candidates().is_empty() {
            let pick = self.btn("Choose unique >", PICK_UNIQUE, 242, 111, 179);
            self.place(pick, 242, 111, 179, 24);
        }
        self.c.selected_count = self.control("STATIC", "", 0, 2, 261, 148, 117, 17);
        self.c.fold = self.btn("Matched mods", FOLD, 19, 146, 123);
        self.place(self.c.fold, 19, 144, 119, 21);
        self.c.match_exact = self.btn("", PRESET_EXACT, 325, 0, 86);
        self.c.match_broad = self.btn("", PRESET_LOWER, 325, 0, 86);
        let b = self.btn("All mods", ALL_MODS, 136, 144, 84);
        self.place(b, 136, 144, 84, 21);
        self.place(self.c.selected_count, 244, 148, 132, 17);
        let up = self.btn("↑", MODS_UP, 382, 144, 18);
        let down = self.btn("↓", MODS_DOWN, 403, 144, 18);
        self.place(up, 382, 144, 18, 21);
        self.place(down, 403, 144, 18, 21);
        self.paint_match_mode();

        self.c.tooltip = self.control(
            "LISTBOX",
            "",
            TOOLTIP_ID,
            WS_TABSTOP
                | LBS_NOTIFY as u32
                | LBS_HASSTRINGS as u32
                | LBS_OWNERDRAWVARIABLE as u32
                | LBS_NOINTEGRALHEIGHT as u32,
            compact::MARGIN,
            compact::MOD_Y,
            w - compact::MARGIN * 2,
            compact::MOD_ROW * 2,
        );
        SetWindowSubclass(self.c.tooltip, Some(tooltip_click), 795, 0);
        self.publish_mod_ink();
        self.fill_tooltip();

        self.c.range_caption = self.control("STATIC", "", 0, 0x4080, 24, 0, 221, 23);
        self.c.range_min_label = self.label("Min", 36, 0, 28, 22);
        self.c.range_max_label = self.label("Max", 370, 0, 28, 22);
        self.c.range_min = self.control(
            "EDIT",
            "",
            MINIMUM,
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            288,
            0,
            70,
            23,
        );
        self.c.range_max = self.control(
            "EDIT",
            "",
            MAXIMUM,
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            406,
            0,
            70,
            23,
        );
        SendMessageW(self.c.range_min, EM_SETLIMITTEXT, 32, 0);
        SendMessageW(self.c.range_max, EM_SETLIMITTEXT, 32, 0);
        self.c.range_done = self.btn("Done", CLOSE_RANGE, 485, 0, 58);

        self.c.offer_status = self.control("STATIC", "", 0, 2 | 0x4000, 0, 0, 150, 19);
        self.c.estimate = self.control("STATIC", "", 0, 0x4080, 0, 0, 190, 19);
        show(self.c.offer_status, "Asking prices");
        self.update_price_reference();
        let saved = self
            .listing_preference
            .unwrap_or_else(|| market::ListingOptions {
                status: if self.settings.trade_in_person {
                    market::ListingStatus::IncludeInPerson
                } else {
                    market::ListingStatus::InstantBuyout
                },
                ..Default::default()
            });
        self.collapse_seller = saved.collapse_seller;
        self.c.currency = self.listing_combo(
            CURRENCY,
            &CC,
            20,
            0,
            120,
            match saved.currency {
                market::ListingCurrency::Any => 0,
                market::ListingCurrency::Divine => 1,
                market::ListingCurrency::Exalted => 2,
                market::ListingCurrency::Chaos => 3,
                market::ListingCurrency::ExaltedDivine => 4,
            },
        );
        self.c.purchase = self.listing_combo(
            PURCHASE,
            &PP,
            144,
            0,
            152,
            match saved.status {
                market::ListingStatus::InstantBuyout => 0,
                market::ListingStatus::IncludeInPerson => 1,
                market::ListingStatus::Online => 2,
                market::ListingStatus::Any => 3,
            },
        );
        self.c.listed = self.listing_combo(
            LISTED,
            &AA,
            300,
            0,
            121,
            match saved.age {
                market::ListingAge::AnyTime => 0,
                market::ListingAge::LastDay => 1,
                market::ListingAge::LastThreeDays => 2,
                market::ListingAge::LastWeek => 3,
                market::ListingAge::LastTwoWeeks => 4,
                market::ListingAge::LastMonth => 5,
                market::ListingAge::LastTwoMonths => 6,
            },
        );
        self.c.offer_headers = self.control(
            "STATIC",
            "",
            HEADERS,
            0xD,
            compact::MARGIN,
            0,
            w - compact::MARGIN * 2,
            compact::HEADER_H,
        );
        self.c.table = self.control(
            "LISTBOX",
            "",
            price_ui::OFFER_ID,
            WS_TABSTOP
                | LBS_NOTIFY as u32
                | LBS_OWNERDRAWVARIABLE as u32
                | LBS_HASSTRINGS as u32
                | LBS_NOINTEGRALHEIGHT as u32,
            compact::MARGIN,
            0,
            w - compact::MARGIN * 2,
            70,
        );
        SetWindowSubclass(self.c.table, Some(offer_click), 796, 0);
        theme::scroll_list(self.c.table);
        self.c.no_offers = self.label("Choose criteria, then search listings.", 30, 0, w - 62, 45);
        self.c.details = self.control(
            "EDIT",
            "",
            0,
            WS_TABSTOP
                | WS_BORDER
                | ES_MULTILINE as u32
                | ES_AUTOVSCROLL as u32
                | ES_READONLY as u32,
            compact::MARGIN,
            0,
            w - compact::MARGIN * 2,
            70,
        );
        self.c.preview_name = self.control("STATIC", "", 0, 0x4080, 22, 0, w - 136, 22);
        self.c.offer_details = self.btn("Back · Esc", OFFER_DETAILS, w - 113, 0, 95);
        let search = self.btn(
            if self.fixture { "Search listings" } else { "Market not bundled" },
            BCHECK,
            20,
            568,
            157,
        );
        self.place(search, 20, 568, 157, 31);
        self.c.more = self.btn("Next page", MORE_OFFERS, 184, 568, 94);
        self.place(self.c.more, 184, 568, 94, 31);
        let trade = self.btn("Open trade site", BOPEN, 285, 568, 136);
        self.place(trade, 285, 568, 136, 31);
        self.btn("Advanced", PRICE_ADVANCED, 315, 0, 106);
        self.c.advanced_heading = self.label("ADVANCED FILTERS", 20, 0, 250, 23);
        self.c.age_caption = self.label("Listed within", 20, 0, 100, 24);
        self.btn("Item text", SHOW_DETAILS, 20, 0, 92);
        self.btn("Clear mods", PRESET_CLEAR, 20, 0, 96);
        self.btn("Reset mods", RESET_PRICE, 20, 0, 96);
        let sellers = self.btn(
            if self.collapse_seller {
                "One per seller"
            } else {
                "Every seller"
            },
            SELLERS,
            117,
            601,
            94,
        );
        self.place(sellers, 240, 0, 180, 26);
        let mode = self.btn(self.item_preset_text(), ITEM_PRESET, 20, 0, 195);
        EnableWindow(mode, self.can_relax_base() as i32);
        for (id, _, label) in CONDITIONS {
            let h = self.btn(label, id, 20, 0, 125);
            EnableWindow(h, self.condition_index(id).is_some() as i32);
        }
        self.update_condition_buttons();

        self.layout_price();
        self.set_offer_visible(false);
        self.update_filter_count();
        self.publish_style();
        self.status(if self.fixture {
            "Preview fixtures · no market requests"
        } else {
            "Source build. Advanced opens official trade; no in-app live requests."
        });
        theme::redraw(self.root);
    }

    fn sort_price_mods(&mut self) {
        self.tooltip = self
            .card
            .as_ref()
            .map(|card| {
                let old = tooltip_ui::lines(card, &self.item);
                let mut rows: Vec<_> = self
                    .filters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| {
                        !CONDITIONS
                            .iter()
                            .any(|(_, prefix, _)| f.id.starts_with(prefix))
                    })
                    .map(|(i, f)| {
                        let l = old.iter().find(|l| l.index == Some(i));
                        let raw = l.map(|l| l.text.clone()).unwrap_or_else(|| match f.roll {
                            Some(value) => format!("{}: {}", f.caption, value),
                            None => f.caption.clone(),
                        });
                        let pseudo = f.id.starts_with("pseudo.") || f.id.starts_with("sum.");
                        let aggregate = matches!(
                            f.id.as_str(),
                            "equipment_filters.dps"
                                | "equipment_filters.pdps"
                                | "equipment_filters.edps"
                        );
                        let primary = !self.exact_base && f.enabled && (pseudo || aggregate);
                        let crafted = self.exact_base
                            && self.can_relax_base()
                            && (f.id == "type_filters.ilvl"
                                || f.id.starts_with("implicit.")
                                || f.id.starts_with("fractured."));
                        let priority = if primary || crafted {
                            0
                        } else if f.id.starts_with("explicit.")
                            || f.id.starts_with("implicit.")
                            || f.id.starts_with("rune.")
                            || f.id.starts_with("enchant.")
                        {
                            1
                        } else if pseudo {
                            2
                        } else {
                            3
                        };
                        (
                            (priority, !f.enabled),
                            tooltip_ui::Line {
                                text: raw,
                                index: Some(i),
                            },
                        )
                    })
                    .collect();
                rows.sort_by_key(|(p, _)| *p);
                rows.into_iter().map(|(_, r)| r).collect()
            })
            .unwrap_or_default();
    }

    unsafe fn refresh_price_mod_order(&mut self) {
        self.sort_price_mods();
        self.publish_mod_ink();
        SendMessageW(self.c.tooltip, LB_RESETCONTENT, 0, 0);
        self.fill_tooltip();
    }

    fn unique_candidates(&self) -> Vec<&'static str> {
        if self.item["Unique"] != true || self.item["Unidentified"] != true || self.item["Name"].is_string() {
            return Vec::new();
        }
        self.item["Base"].as_str()
            .map(animori_market::unique_names_for_base)
            .unwrap_or_default()
    }

    pub(super) unsafe fn pick_unique(&mut self) {
        let choices = self.unique_candidates();
        if choices.is_empty() {return;}
        let menu = CreatePopupMenu();
        if menu.is_null() {return;}
        AppendMenuW(menu, MF_STRING, 1, w("Any unidentified unique").as_ptr());
        for (i, name) in choices.iter().enumerate() {
            AppendMenuW(menu, MF_STRING, i+2, w(name).as_ptr());
        }
        let button = GetDlgItem(self.root, PICK_UNIQUE);
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(button, &mut r);
        let selected = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, r.left, r.bottom, 0, self.root, null()) as usize;
        DestroyMenu(menu);
        if selected == 0 {return;}
        let name = selected.checked_sub(2).and_then(|i| choices.get(i)).copied();
        self.set_unique_target(name);
    }

    unsafe fn set_unique_target(&mut self, name: Option<&str>) {
        let button = GetDlgItem(self.root, PICK_UNIQUE);
        self.item["SelectedUnique"] = json!(name);
        show(button, name.unwrap_or("Any unidentified unique >"));
        for f in &mut self.filters {
            if f.id == "misc_filters.identified:false" {
                f.enabled = name.is_none();
            }
        }
        self.update_filter_count();
        self.invalidate();
    }

    fn can_relax_base(&self) -> bool {
        self.item["Rare"] == true
            && self.item["Unique"] != true
            && self.item["Unidentified"] != true
            && !matches!(
                self.item["Category"].as_str(),
                None | Some(
                    "map.waystone"
                        | "map.tablet"
                        | "map.logbook"
                        | "flask.charm"
                        | "flask.life"
                        | "flask.mana"
                )
            )
    }
    fn item_preset_text(&self) -> &'static str {
        if !self.can_relax_base() {
            "Exact identity"
        } else if self.exact_base {
            "Base item ›"
        } else {
            "Pseudo / type ›"
        }
    }
    fn default_price_filters(&self) -> Vec<Filter> {
        self.item["Mods"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let id = m["Id"].as_str()?;
                let caption = m["Caption"].as_str()?;
                let roll = m["Roll"].as_f64();
                let base = self.exact_base && self.can_relax_base();
                let (low, high) = self.prefill(m, id, roll);
                let enabled = if base {
                    id == "type_filters.ilvl"
                        || id.starts_with("implicit.")
                        || id.starts_with("fractured.")
                        || id.starts_with("misc_filters.corrupted:")
                        || id.starts_with("misc_filters.identified:")
                        || id.starts_with("misc_filters.mirrored:")
                        || (id.starts_with("explicit.")
                            && m["Tier"].as_u64().is_some_and(|tier| tier <= 2)
                            && self.item["Mods"].as_array().is_some_and(|mods| {
                                mods.iter()
                                    .filter(|r| {
                                        r["Id"].as_str().is_some_and(|x| x.starts_with("explicit."))
                                    })
                                    .count()
                                    < 5
                            }))
                } else {
                    m["Auto"] == true
                        && !(self.item["Unique"] == true && id.starts_with("misc_filters.corrupted:"))
                        && !(self.item["SelectedUnique"].is_string() && id == "misc_filters.identified:false")
                };
                Some(Filter {
                    id: id.into(),
                    caption: caption.into(),
                    roll,
                    low,
                    high,
                    enabled,
                })
            })
            .collect()
    }
    fn prefill(&self, model: &Value, id: &str, value: Option<f64>) -> (String, String) {
        let base = self.exact_base && self.can_relax_base();
        tooltip_ui::market_bounds(
            id,
            value,
            self.broad,
            base,
            self.item["Unique"] == true,
            (model["Lower"].as_f64(), model["Upper"].as_f64()),
        )
    }
    pub(super) unsafe fn toggle_item_preset(&mut self) {
        if !self.can_relax_base() {
            return;
        }
        self.save_range_fields();
        self.range_edit = None;
        self.preset_drafts[usize::from(self.exact_base)] = Some((self.filters.clone(), self.broad));
        self.exact_base = !self.exact_base;
        if let Some((saved, broad)) = self.preset_drafts[usize::from(self.exact_base)].take() {
            self.broad = broad;
            self.filters = saved;
        } else {
            self.broad = true;
            self.filters = self.default_price_filters();
        }
        self.refresh_price_mod_order();
        show(GetDlgItem(self.root, ITEM_PRESET), self.item_preset_text());
        self.paint_match_mode();
        self.update_filter_count();
        self.layout_price();
        self.set_mod_top(0);
        self.invalidate();
    }
    pub(super) unsafe fn reset_price_criteria(&mut self) {
        self.range_edit = None;
        self.preset_drafts = [None, None];
        self.broad = true;
        self.filters = self.default_price_filters();
        self.refresh_price_mod_order();
        self.paint_match_mode();
        self.update_filter_count();
        self.layout_price();
        self.set_mod_top(0);
        self.invalidate();
    }
    pub(super) unsafe fn toggle_price_pin(&mut self) {
        self.pinned_price = !self.pinned_price;
        show(
            GetDlgItem(self.root, PIN),
            if self.pinned_price { "Unpin" } else { "Pin" },
        );
        if self.pinned_price && !self.fixture {
            SetTimer(self.root, PIN_WATCH, 250, None);
        } else {
            KillTimer(self.root, PIN_WATCH);
        }
    }

    pub(super) unsafe fn layout_price(&self) {
        let l = self.price_layout();
        let w = self.view_size.0;
        let editor = self.range_edit.is_some() && !self.folded_mods;
        let list = self.c.tooltip;
        let edit_row = self.editing_mod_row();
        self.publish_mod_ink();
        let previous_top = self.mod_top();
        let height = self.sp(compact::MOD_ROW) * (l.mod_height / compact::MOD_ROW);
        MoveWindow(
            list,
            self.sp(compact::MARGIN),
            self.sp(compact::MOD_Y),
            self.sp(w - compact::MARGIN * 2),
            height,
            1,
        );
        if let Some(row) = edit_row {
            SendMessageW(list, LB_SETTOPINDEX, row.saturating_sub(1), 0);
        } else if l.mod_height > 0 {
            self.set_mod_top(previous_top);
        }
        ShowWindow(list, if self.folded_mods || height == 0 { SW_HIDE } else { SW_SHOWNA });
        let top = self.flap_top();
        for (h, x, y, wide, tall) in [
            (self.c.range_caption, 31, 17, 278, 21),
            (self.c.range_min_label, 36, 41, 27, 23),
            (self.c.range_min, 68, 40, 67, 26),
            (self.c.range_max_label, 157, 41, 29, 23),
            (self.c.range_max, 188, 40, 65, 26),
            (self.c.range_done, 350, 40, 59, 26),
            (self.c.match_exact, 324, 17, 86, 21),
            (self.c.match_broad, 324, 17, 86, 21),
        ] {
            if let Some(top) = top {
                self.place(h, x, top + y, wide, tall);
                SetWindowPos(
                    h,
                    HWND_TOP,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
                );
            }
            let visible = editor
                && top.is_some()
                && (h != self.c.match_exact || self.broad)
                && (h != self.c.match_broad || !self.broad);
            ShowWindow(h, if visible { SW_SHOWNA } else { SW_HIDE });
        }
        self.place(self.c.offer_status, 158, l.source, 262, 19);
        self.place(self.c.estimate, 20, l.source, 138, 19);
        for h in [self.c.estimate, self.c.offer_status] {
            ShowWindow(
                h,
                if self.price_advanced {
                    SW_HIDE
                } else {
                    SW_SHOWNA
                },
            );
        }
        self.place(self.c.currency, 20, l.controls, 123, 159);
        self.place(self.c.purchase, 148, l.controls, 159, 159);
        self.place(
            GetDlgItem(self.root, PRICE_ADVANCED),
            316,
            l.controls,
            105,
            26,
        );
        // Advanced takes over the ledger region; offer rows/scroll stay intact.
        for (h, x, y, width, height) in [
            (self.c.advanced_heading, 20, l.header, 220, 25),
            (self.c.age_caption, 25, l.table + 3, 86, 23),
            (self.c.listed, 112, l.table + 3, 132, 159),
            (GetDlgItem(self.root, SELLERS), 253, l.table + 3, 163, 26),
            (
                GetDlgItem(self.root, ITEM_PRESET),
                20,
                l.table + 36,
                196,
                26,
            ),
            (
                GetDlgItem(self.root, PRESET_CLEAR),
                235,
                l.table + 36,
                90,
                26,
            ),
            (
                GetDlgItem(self.root, RESET_PRICE),
                331,
                l.table + 36,
                90,
                26,
            ),
            (
                GetDlgItem(self.root, SHOW_DETAILS),
                20,
                l.table + 72,
                196,
                26,
            ),
            (
                GetDlgItem(self.root, CORRUPTION),
                20,
                l.table + 105,
                128,
                26,
            ),
            (
                GetDlgItem(self.root, IDENTIFICATION),
                156,
                l.table + 105,
                128,
                26,
            ),
            (
                GetDlgItem(self.root, MIRRORING),
                292,
                l.table + 105,
                129,
                26,
            ),
        ] {
            self.place(h, x, y, width, height);
            ShowWindow(
                h,
                if self.price_advanced {
                    SW_SHOWNA
                } else {
                    SW_HIDE
                },
            );
        }
        self.place(
            self.c.offer_headers,
            compact::MARGIN,
            l.header,
            w - compact::MARGIN * 2,
            compact::HEADER_H,
        );
        let row_px = self.sp(compact::OFFER_H);
        self.place(
            self.c.table,
            compact::MARGIN,
            l.table,
            w - compact::MARGIN * 2,
            l.table_height(),
        );
        self.place(
            self.c.details,
            compact::MARGIN,
            l.table,
            w - compact::MARGIN * 2,
            l.table_height(),
        );
        let mut client: RECT = std::mem::zeroed();
        let mut outer: RECT = std::mem::zeroed();
        let edge = if GetWindowRect(self.c.table, &mut outer) != 0
            && GetClientRect(self.c.table, &mut client) != 0
        {
            (outer.bottom - outer.top - client.bottom).clamp(0, 12)
        } else {
            2
        };
        let rows = ((self.sp(l.table_height()) - edge) / row_px).max(1);
        // Place the actual Win32 border around complete rows, not a trailing sliver.
        for h in [self.c.table, self.c.details] {
            SetWindowPos(
                h,
                null_mut(),
                0,
                0,
                self.sp(w - compact::MARGIN * 2),
                rows * row_px + edge,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        self.place(self.c.no_offers, 30, l.table + 16, w - 60, 40);
        self.place(self.c.preview_name, 24, l.header + 2, w - 153, 21);
        self.place(self.c.offer_details, w - 119, l.header, 102, 23);
        self.paint_card_text();
        self.update_mod_navigation();
        theme::redraw(self.root);
    }

    pub(super) fn editing_mod_row(&self) -> Option<usize> {
        let index = self.range_edit?;
        self.tooltip.iter().position(|row| row.index == Some(index))
    }

    fn mod_visible_count(&self) -> usize {
        if self.folded_mods {
            return 0;
        }
        let capacity = match self.editing_mod_row() {
            Some(0) => 1,
            Some(_) => compact::EDIT_MODS,
            None if self.all_mods && !self.price_advanced => compact::EXPANDED_MODS,
            None => compact::COMPACT_MODS,
        };
        self.tooltip.len().min(capacity)
    }

    pub(super) fn price_layout(&self) -> compact::Layout {
        compact::Layout::with_rows(
            self.folded_mods,
            self.editing_mod_row().is_some(),
            self.mod_visible_count() as i32,
        )
    }

    pub(super) fn flap_top(&self) -> Option<i32> {
        self.editing_mod_row()?;
        Some(compact::MOD_Y + self.price_layout().mod_height)
    }

    unsafe fn mod_top(&self) -> usize {
        SendMessageW(self.c.tooltip, LB_GETTOPINDEX, 0, 0).max(0) as usize
    }

    unsafe fn set_mod_top(&self, wanted: usize) {
        let max = self
            .tooltip
            .len()
            .saturating_sub(self.mod_visible_count().max(1));
        let view = wanted.min(max);
        if self.mod_top() != view {
            SendMessageW(self.c.tooltip, LB_SETTOPINDEX, view, 0);
        }
        // LB_SETTOPINDEX may synchronously paint or shift cached pixels.
        // Keep an asynchronous repaint after the handler's model changes, too.
        InvalidateRect(self.c.tooltip, null(), 1);
        self.update_mod_navigation();
    }

    unsafe fn update_mod_navigation(&self) {
        let n = self.tooltip.len();
        let rows = self.mod_visible_count();
        let top = self.mod_top();
        let visible = self.all_mods && rows != 0 && n > rows;
        let b = GetDlgItem(self.root, ALL_MODS);
        show(
            b,
            &if self.all_mods && !self.folded_mods {
                format!("Compact ({n})")
            } else {
                format!("All mods ({n})")
            },
        );
        EnableWindow(b, (n > compact::COMPACT_MODS) as i32);
        for (id, on) in [(MODS_UP, top > 0), (MODS_DOWN, top + rows < n)] {
            let h = GetDlgItem(self.root, id);
            ShowWindow(h, if visible { SW_SHOWNA } else { SW_HIDE });
            EnableWindow(h, on as i32);
        }
    }

    pub(super) unsafe fn expand_mods(&mut self) {
        let changed = self.save_range_fields();
        self.range_edit = None;
        if self.folded_mods {
            self.folded_mods = false;
            self.all_mods = true;
        } else {
            self.all_mods = !self.all_mods;
        }
        self.layout_price();
        self.update_filter_count();
        if changed {
            self.invalidate();
        }
    }

    pub(super) unsafe fn scroll_mods(&mut self, delta: isize) {
        if self.folded_mods || self.tooltip.is_empty() {
            return;
        }
        if self.range_edit.is_some() {
            self.close_range();
        }
        self.set_mod_top(self.mod_top().saturating_add_signed(delta));
    }

    pub(super) unsafe fn navigate_mods(&mut self, key: u16) {
        if self.folded_mods || self.tooltip.is_empty() {
            return;
        }
        if self.range_edit.is_some() {
            self.close_range();
        }
        let list = self.c.tooltip;
        let top = self.mod_top();
        let count = self.mod_visible_count();
        let selected = SendMessageW(list, LB_GETCURSEL, 0, 0);
        let base = if selected < top as isize || selected >= (top + count) as isize {
            top
        } else {
            selected as usize
        };
        let target = match key {
            VK_HOME => 0,
            VK_END => self.tooltip.len() - 1,
            VK_UP => base.saturating_sub(1),
            VK_DOWN => base.saturating_add(1),
            VK_PRIOR => base.saturating_sub(count),
            VK_NEXT => base.saturating_add(count),
            _ => return,
        }
        .min(self.tooltip.len() - 1);
        SendMessageW(list, LB_SETCURSEL, target, 0);
        self.set_mod_top(if target < top {
            target
        } else if target >= top + count {
            target + 1 - count
        } else {
            top
        });
    }

    /// Runs in the app's disposable Windows window, not in a synthetic renderer model.
    pub(super) unsafe fn verify_compact_geometry(&self) -> anyhow::Result<()> {
        use anyhow::{Context, ensure};
        let root = crate::window_surface::root_rect(self.root).context("compact root rectangle")?;
        let work = self.price_work_area.context("compact work area")?;
        ensure!(
            root.left >= work.left
                && root.top >= work.top
                && root.right <= work.right
                && root.bottom <= work.bottom,
            "Price Check exceeded its supported work area"
        );
        ensure!(
            (root.right - root.left, root.bottom - root.top)
                == (self.sp(compact::WIDTH), self.sp(compact::HEIGHT)),
            "Price Check drifted from compact nominal dimensions"
        );
        let inside = |h: HWND| unsafe {
            let visible = GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0;
            !visible
                || crate::window_surface::root_rect(h).is_some_and(|r| {
                    r.left >= root.left
                        && r.top >= root.top
                        && r.right <= root.right
                        && r.bottom <= root.bottom
                })
        };
        for h in [
            self.c.tooltip,
            self.c.range_min,
            self.c.range_max,
            self.c.range_done,
            self.c.currency,
            self.c.purchase,
            self.c.listed,
            self.c.table,
            self.c.details,
            self.c.offer_details,
            self.c.status,
        ] {
            ensure!(
                inside(h),
                "A Price Check child {} left compact window: {:?} vs {:?}", GetDlgCtrlID(h),crate::window_surface::root_rect(h).map(|r|(r.left,r.top,r.right,r.bottom)),(root.left,root.top,root.right,root.bottom)
            );
        }
        let mut list: RECT = std::mem::zeroed();
        GetClientRect(self.c.table, &mut list);
        let row = self.sp(compact::OFFER_H);
        let full = list.bottom / row;
        ensure!(
            list.bottom % row == 0
                && full
                    >= if self.all_mods && self.range_edit.is_none() {
                        3
                    } else {
                        4
                    },
            "Unexpected clipped offer row in {}px viewport (row={}px)",
            list.bottom,
            row
        );
        let visible_style = |h| GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0;
        for h in [
            self.c.listed,
            self.c.advanced_heading,
            self.c.age_caption,
            GetDlgItem(self.root, SELLERS),
            GetDlgItem(self.root, ITEM_PRESET),
            GetDlgItem(self.root, PRESET_CLEAR),
            GetDlgItem(self.root, RESET_PRICE),
            GetDlgItem(self.root, SHOW_DETAILS),
            GetDlgItem(self.root, CORRUPTION),
            GetDlgItem(self.root, IDENTIFICATION),
            GetDlgItem(self.root, MIRRORING),
        ] {
            ensure!(
                visible_style(h) == self.price_advanced,
                "Advanced switches leaked onto the primary view"
            );
        }
        ensure!(
            visible_style(self.c.currency) && visible_style(self.c.purchase),
            "Primary market controls must stay in view"
        );
        let trade = GetDlgItem(self.root, BOPEN);
        ensure!(inside(trade) && visible_style(trade) && IsWindowEnabled(trade) != 0
            && window_text(trade) == "Open trade site",
            "The official trade action must be available on the primary footer");
        let search = crate::window_surface::root_rect(GetDlgItem(self.root, BCHECK)).context("search action")?;
        let page = crate::window_surface::root_rect(self.c.more).context("page action")?;
        let open = crate::window_surface::root_rect(trade).context("official trade action")?;
        ensure!(search.top == page.top && page.top == open.top &&
            search.right < page.left && page.right < open.left,
            "Search, paging and official trade buttons must not overlap");
        if self.price_advanced {
            ensure!(
                !visible_style(self.c.table) && !visible_style(self.c.details),
                "Advanced must not redraw across the ledger"
            );
        }
        let inline = (
            GetWindowLongW(self.c.range_min, GWL_STYLE) as u32 & WS_VISIBLE != 0,
            GetWindowLongW(self.c.range_max, GWL_STYLE) as u32 & WS_VISIBLE != 0,
        );
        ensure!(
            inline == (self.range_edit.is_some(), self.range_edit.is_some()),
            "Single inline range did not follow its selection"
        );
        if let Some(row) = self.editing_mod_row() {
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(self.c.tooltip, &mut r);
            let end = r.bottom;
            SendMessageW(
                self.c.tooltip,
                LB_GETITEMRECT,
                row,
                &mut r as *mut RECT as LPARAM,
            );
            ensure!(
                r.top >= 0 && r.bottom <= end && r.bottom - r.top == self.sp(compact::MOD_ROW),
                "The modified row must be fully visible just above the flap"
            );
            let range =
                crate::window_surface::root_rect(self.c.range_min).context("range anchor")?;
            let list =
                crate::window_surface::root_rect(self.c.tooltip).context("mod list anchor")?;
            ensure!(
                (range.top - list.top - r.top - self.sp(compact::MOD_ROW) - self.sp(40)).abs() <= 2,
                "Range editor is not directly below its selected modifier"
            );
        }
        let region = CreateRectRgn(0, 0, 1, 1);
        ensure!(!region.is_null());
        let present = GetWindowRgn(self.root, region);
        let cut = PtInRegion(region, root.right - root.left - 2, 2) == 0;
        let body = PtInRegion(region, root.right - root.left - 2, self.sp(65)) != 0;
        DeleteObject(region);
        ensure!(
            present != 0 && cut && body,
            "The price surface has no actual clipped top-right corner"
        );
        println!(
            "Compact Price {}×{}, {} full offer slots; inline={}; work={}×{}",
            root.right - root.left,
            root.bottom - root.top,
            full,
            self.range_edit.is_some(),
            work.right - work.left,
            work.bottom - work.top
        );
        Ok(())
    }

    unsafe fn listing_combo(
        &mut self,
        id: i32,
        options: &[&str],
        x: i32,
        y: i32,
        width: i32,
        selected: usize,
    ) -> HWND {
        let combo = self.control(
            "COMBOBOX",
            "",
            id,
            WS_TABSTOP
                | WS_VSCROLL
                | CBS_DROPDOWNLIST as u32
                | CBS_OWNERDRAWFIXED as u32
                | CBS_HASSTRINGS as u32,
            x,
            y,
            width,
            159,
        );
        SendMessageW(combo, CB_SETITEMHEIGHT, usize::MAX, self.sp(26) as isize);
        SendMessageW(combo, CB_SETITEMHEIGHT, 0, self.sp(25) as isize);
        for c in options {
            SendMessageW(combo, CB_ADDSTRING, 0, w(c).as_ptr() as isize);
        }
        SendMessageW(combo, CB_SETCURSEL, selected, 0);
        combo
    }

    pub(super) unsafe fn listing_options(&self) -> market::ListingOptions {
        use market::{ListingAge, ListingCurrency, ListingOptions, ListingStatus};
        let index = |h| SendMessageW(h, CB_GETCURSEL, 0, 0);
        ListingOptions {
            status: match index(self.c.purchase) {
                1 => ListingStatus::IncludeInPerson,
                2 => ListingStatus::Online,
                3 => ListingStatus::Any,
                _ => ListingStatus::InstantBuyout,
            },
            currency: match index(self.c.currency) {
                1 => ListingCurrency::Divine,
                2 => ListingCurrency::Exalted,
                3 => ListingCurrency::Chaos,
                4 => ListingCurrency::ExaltedDivine,
                _ => ListingCurrency::Any,
            },
            age: match index(self.c.listed) {
                1 => ListingAge::LastDay,
                2 => ListingAge::LastThreeDays,
                3 => ListingAge::LastWeek,
                4 => ListingAge::LastTwoWeeks,
                5 => ListingAge::LastMonth,
                6 => ListingAge::LastTwoMonths,
                _ => ListingAge::AnyTime,
            },
            collapse_seller: self.collapse_seller,
        }
    }

    pub(super) unsafe fn toggle_sellers(&mut self) {
        self.collapse_seller = !self.collapse_seller;
        self.listing_preference = Some(self.listing_options());
        show(
            GetDlgItem(self.root, SELLERS),
            if self.collapse_seller {
                "One per seller"
            } else {
                "Every seller"
            },
        );
        self.invalidate();
    }

    pub(super) unsafe fn update_price_reference(&self) {
        let amount = if self.item["Currency"] == true && self.raw_item.contains("Stack Size:") {
            let name = self.item["Name"]
                .as_str()
                .or_else(|| self.item["Base"].as_str())
                .unwrap_or_default();
            self.fresh_book()
                .and_then(|b| b.quote(name, chrono::Utc::now()))
                .filter(|q| q.fresh)
                .map(|q| {
                    format!(
                        "poe.ninja estimate: {} per item",
                        self.book.format(q.value, &self.settings.price_unit)
                    )
                })
        } else {
            None
        };
        show(
            self.c.estimate,
            &amount.unwrap_or_else(|| "LIVE LISTINGS".into()),
        );
    }

    unsafe fn fill_tooltip(&self) {
        let h = self.c.tooltip;
        for (i, line) in self.tooltip.iter().enumerate() {
            SendMessageW(h, LB_ADDSTRING, 0, w(&line.text).as_ptr() as isize);
            SendMessageW(h, LB_SETITEMHEIGHT, i, self.sp(compact::MOD_ROW) as isize);
        }
    }

    pub(super) unsafe fn local_filters(&self) -> Result<Vec<Value>, String> {
        self.filters
            .iter()
            .enumerate()
            .filter(|(_, f)| f.enabled)
            .map(|(i, f)| {
                let (low, high) = if self.range_edit == Some(i) {
                    (window_text(self.c.range_min), window_text(self.c.range_max))
                } else {
                    (f.low.clone(), f.high.clone())
                };
                let lo =
                    compact::bound(&low).map_err(|_| format!("Invalid minimum: {}", f.caption))?;
                let hi =
                    compact::bound(&high).map_err(|_| format!("Invalid maximum: {}", f.caption))?;
                if matches!((lo,hi),(Some(a),Some(b)) if a>b) {
                    return Err(format!("Minimum exceeds maximum: {}", f.caption));
                }
                Ok(json!({"Id":f.id,"Min":lo,"Max":hi}))
            })
            .collect()
    }

    pub(super) unsafe fn save_range_fields(&mut self) -> bool {
        let Some(index) = self.range_edit else {
            return false;
        };
        let Some(f) = self.filters.get_mut(index) else {
            return false;
        };
        let low = window_text(self.c.range_min);
        let high = window_text(self.c.range_max);
        if f.low == low && f.high == high {
            return false;
        }
        f.low = low;
        f.high = high;
        f.enabled = true;
        self.update_filter_count();
        true
    }

    unsafe fn read_range(&self, index: usize) {
        let Some(f) = self.filters.get(index) else {
            return;
        };
        let title = self
            .tooltip
            .iter()
            .find(|line| line.index == Some(index))
            .map(|line| line.text.as_str())
            .unwrap_or(&f.caption);
        show(self.c.range_caption, &title.to_uppercase());
        show(self.c.range_min, &f.low);
        show(self.c.range_max, &f.high);
    }

    pub(super) unsafe fn close_range(&mut self) {
        let changed = self.save_range_fields();
        self.range_edit = None;
        self.layout_price();
        if changed {
            self.invalidate();
        }
    }

    pub(super) unsafe fn toggle_tooltip(&mut self, row: usize, edit_only: bool) {
        let Some(index) = self.tooltip.get(row).and_then(|x| x.index) else {
            return;
        };
        if index >= self.filters.len() {
            return;
        }
        let changed = self.save_range_fields();
        let f = &mut self.filters[index];
        let numeric = f.roll.is_some();
        if edit_only && !numeric {
            return;
        }
        if !edit_only {
            f.enabled = !f.enabled;
        }
        let enable_editor = numeric && edit_only;
        let old = self.range_edit;
        self.range_edit = enable_editor.then_some(index);
        if let Some(index) = self.range_edit
            && old != Some(index)
        {
            self.read_range(index);
        }
        self.layout_price();
        self.update_filter_count();
        if (changed || !edit_only) && (self.market.is_some() || self.offer_window.is_some()) {
            self.invalidate();
        }
        if edit_only
            && self.range_edit.is_some()
            && !self.fixture
            && GetForegroundWindow() == self.root
        {
            SetFocus(self.c.range_min);
            SendMessageW(self.c.range_min, EM_SETSEL, 0, -1);
        }
    }

    pub(super) unsafe fn toggle_mods(&mut self) {
        let changed = self.save_range_fields();
        self.range_edit = None;
        self.folded_mods = !self.folded_mods;
        self.update_filter_count();
        self.layout_price();
        if changed {
            self.invalidate();
        }
    }

    unsafe fn paint_match_mode(&self) {
        // The label describes the current mode; click toggles the whole preset.
        show(
            self.c.match_exact,
            if self.exact_base && self.can_relax_base() {
                "Base −2% ›"
            } else {
                "Broad −10% ›"
            },
        );
        show(self.c.match_broad, "Exact ›");
    }

    pub(super) unsafe fn preset(&mut self, id: i32) {
        self.save_range_fields();
        if id == PRESET_CLEAR {
            for f in &mut self.filters {
                f.enabled = false;
            }
            self.range_edit = None;
        } else {
            self.broad = id == PRESET_LOWER;
            let bounds = self
                .filters
                .iter()
                .enumerate()
                .map(|(i, f)| self.prefill(&self.item["Mods"][i], &f.id, f.roll))
                .collect::<Vec<_>>();
            for (f, (lo, hi)) in self.filters.iter_mut().zip(bounds) {
                f.low = lo;
                f.high = hi;
            }
        }
        if let Some(i) = self.range_edit {
            self.read_range(i);
        }
        self.paint_match_mode();
        self.update_filter_count();
        self.layout_price();
        self.invalidate();
    }

    pub(super) unsafe fn update_filter_count(&self) {
        let n = self.tooltip.len();
        let count = self
            .tooltip
            .iter()
            .filter(|row| row.index.is_some_and(|i| self.filters[i].enabled))
            .count();
        self.update_condition_buttons();
        show(self.c.selected_count, &format!("{count}/{n} selected"));
        self.publish_mod_ink();
        self.update_mod_navigation();
        show(
            self.c.fold,
            if self.folded_mods {
                "MATCHED MODS ›"
            } else {
                "MATCHED MODS"
            },
        );
        InvalidateRect(self.c.tooltip, null(), 0);
    }

    fn condition_index(&self, id: i32) -> Option<usize> {
        let (_, prefix, _) = CONDITIONS
            .iter()
            .find(|(candidate, _, _)| *candidate == id)?;
        self.filters.iter().position(|f| f.id.starts_with(prefix))
    }

    unsafe fn update_condition_buttons(&self) {
        for (id, _, label) in CONDITIONS {
            let h = GetDlgItem(self.root, id);
            if h.is_null() {
                continue;
            }
            if let Some(index) = self.condition_index(id) {
                EnableWindow(h, 1);
                let f = &self.filters[index];
                let concise = match (id, f.enabled, f.id.ends_with(":true")) {
                    (CORRUPTION, true, true) => "Corrupted only",
                    (CORRUPTION, true, false) => "Uncorrupted only",
                    (IDENTIFICATION, true, true) => "Identified only",
                    (IDENTIFICATION, true, false) => "Unidentified only",
                    (MIRRORING, true, true) => "Mirrored only",
                    (MIRRORING, true, false) => "Not mirrored",
                    (CORRUPTION, false, _) => "Any corruption",
                    (IDENTIFICATION, false, _) => "Any identification",
                    (MIRRORING, false, _) => "Any mirror status",
                    _ => label,
                };
                show(h, concise);
            } else {
                EnableWindow(h, 0);
                show(h, label);
            }
        }
    }

    pub(super) unsafe fn toggle_condition(&mut self, id: i32) {
        if let Some(index) = self.condition_index(id) {
            self.filters[index].enabled = !self.filters[index].enabled;
            self.update_condition_buttons();
            self.invalidate();
        }
    }

    pub(super) unsafe fn toggle_price_advanced(&mut self) {
        if !self.price_advanced && self.range_edit.is_some() {
            self.close_range();
        }
        self.price_advanced = !self.price_advanced;
        if self.price_advanced {
            self.full_offer = None;
            self.showing_raw = false;
        }
        show(
            GetDlgItem(self.root, PRICE_ADVANCED),
            if self.price_advanced {
                "Back to lots"
            } else {
                "Advanced"
            },
        );
        self.layout_price();
        self.sync_page_button();
        if !self.fixture && GetForegroundWindow() == self.root {
            SetFocus(GetDlgItem(self.root, PRICE_ADVANCED));
        }
    }

    pub(super) unsafe fn toggle_raw(&mut self) {
        if self.price_advanced {
            self.toggle_price_advanced();
        }
        self.full_offer.take();
        self.showing_raw = !self.showing_raw;
        self.paint_card_text();
    }

    unsafe fn paint_card_text(&self) {
        let offer = self.full_offer.and_then(|i| self.offers.get(i));
        let normal = offer.is_none() && !self.showing_raw && !self.price_advanced;
        let detail = !normal && !self.price_advanced;
        for h in [self.c.table, self.c.offer_headers] {
            ShowWindow(h, if normal { SW_SHOWNA } else { SW_HIDE });
        }
        for h in [self.c.details, self.c.preview_name, self.c.offer_details] {
            ShowWindow(h, if detail { SW_SHOWNA } else { SW_HIDE });
        }
        ShowWindow(
            self.c.no_offers,
            if normal && self.offers.is_empty() {
                SW_SHOWNA
            } else {
                SW_HIDE
            },
        );
        if let Some(row) = offer {
            let mut lines = vec![
                format!("{} {}  •  Listed ask", row.price, row.currency),
                String::new(),
            ];
            if let Some(state) = row.seller_state {
                lines.push(format!("Seller: {}", state.caption()));
            }
            if let Some(level) = row.required_level
                && !row.details.iter().any(|s| s.starts_with("Requires Level:"))
            {
                lines.push(format!("Requires Level: {level}"));
            }
            if let Some(dps) = row.total_dps {
                lines.push(format!("Total DPS: {dps:.1}"));
            }
            lines.extend(row.details.iter().cloned());
            if row.details.is_empty() {
                lines.push("No other listing details were supplied.".into());
            }
            show(self.c.details, &lines.join("\r\n"));
            show(self.c.preview_name, &row.name);
        } else if self.showing_raw {
            show(
                self.c.details,
                &self.raw_item.lines().collect::<Vec<_>>().join("\r\n"),
            );
            show(self.c.preview_name, "COPIED ITEM");
        }
        show(
            GetDlgItem(self.root, SHOW_DETAILS),
            if self.showing_raw {
                "Back to offers"
            } else {
                "Item text"
            },
        );
        InvalidateRect(self.root, null(), 0);
    }

    pub(super) unsafe fn show_selected_offer(&mut self, toggle: bool) {
        let Some(row) = self.offer_row_at(LB_GETCURSEL) else {
            return;
        };
        self.full_offer = if toggle && self.full_offer == Some(row.offer) {
            None
        } else {
            Some(row.offer)
        };
        self.showing_raw = false;
        self.paint_card_text();
        if !self.fixture && self.full_offer.is_some() && GetForegroundWindow() == self.root {
            SetFocus(self.c.details);
        }
    }

    pub(super) unsafe fn close_price_preview(&mut self) {
        self.full_offer = None;
        self.showing_raw = false;
        self.paint_card_text();
        if !self.fixture && GetForegroundWindow() == self.root {
            SetFocus(self.c.table);
        }
    }

    pub(super) unsafe fn clear_full_offer(&mut self) {
        if self.full_offer.take().is_some() {
            self.paint_card_text();
        }
    }

    pub(super) unsafe fn price_escape(&mut self) {
        if self.price_advanced {
            self.toggle_price_advanced();
        } else if self.full_offer.is_some() || self.showing_raw {
            self.close_price_preview();
        } else if self.range_edit.is_some() {
            self.close_range();
            if !self.fixture && GetForegroundWindow() == self.root {
                SetFocus(self.c.tooltip);
            }
        } else {
            PostMessageW(self.root, WM_CLOSE, 0, 0);
        }
    }

    pub(super) unsafe fn set_offer_visible(&mut self, show_rows: bool) {
        self.expanded_body = show_rows;
        self.paint_card_text();
        self.sync_page_button();
        if !show_rows {
            show(self.c.no_offers, "Choose criteria and run a search.");
        }
        theme::redraw(self.root);
    }

    pub(super) unsafe fn sync_page_button(&self) {
        let page = self.cursor.is_some() && !self.price_advanced;
        ShowWindow(self.c.more, if page { SW_SHOWNA } else { SW_HIDE });
        EnableWindow(self.c.more, page as i32);
    }

    pub(super) unsafe fn long_offer_fixture(&mut self, scrolled: bool) -> anyhow::Result<()> {
        anyhow::ensure!(self.fixture);
        self.clear_offers();
        let combo = GetDlgItem(self.root, CURRENCY);
        SendMessageW(combo, CB_SETCURSEL, 2, 0);
        let options = self.listing_options();
        anyhow::ensure!(matches!(options.currency, market::ListingCurrency::Exalted));
        let source = (0..13)
            .map(|i| market::Listing {
                name: format!("Preview {} · Ancestral Sword", char::from(b'A' + i as u8)),
                price: 72.0 + i as f64 * 17.0,
                currency: "exalted".into(),
                age: (chrono::Utc::now() - chrono::Duration::minutes(i * 11 + 5)).to_rfc3339(),
                account: Some(format!("SampleSeller{:02}", i + 1)),
                seller_state: match i % 3 {
                    0 => Some(market::SellerState::Online),
                    1 => Some(market::SellerState::Away),
                    _ => None,
                },
                required_level: Some(65),
                total_dps: Some(633.3 + i as f64 * 22.1),
                details: vec![
                    "Item Level: 81".into(),
                    "Physical Damage: 269–508".into(),
                    "Fire Damage: 51–87".into(),
                    "Attacks per Second: 1.54".into(),
                    "186% increased Physical Damage".into(),
                    "Adds 33 to 61 Physical Damage".into(),
                    "36% increased Attack Speed".into(),
                    "+28 to Strength".into(),
                    "36% increased Critical Damage Bonus".into(),
                    "+4 to Level of all Melee Skills".into(),
                    "Anoint: Example".into(),
                ],
            })
            .collect::<Vec<_>>();
        self.add_offer_page(market::Results {
            total: 13,
            available: 13,
            considered: 13,
            listings: source,
            ..Default::default()
        });
        let list = self.c.table;
        anyhow::ensure!(SendMessageW(list, LB_GETCOUNT, 0, 0) == 13);
        let bounds = |i| -> anyhow::Result<RECT> {
            let mut r: RECT = std::mem::zeroed();
            anyhow::ensure!(
                SendMessageW(list, LB_GETITEMRECT, i, (&mut r as *mut RECT) as LPARAM)
                    != LB_ERR as isize
            );
            Ok(r)
        };
        let before = bounds(1)?;
        let trade_before = self.current_trade_link().map_err(anyhow::Error::msg)?;
        // Click an actual row (including its eye) through the production
        // subclass, without generating input on the user's desktop.
        let click = |i| -> anyhow::Result<()> {
            let p = bounds(i)?;
            let lp = (p.left + 15) as isize | ((((p.top + p.bottom) / 2) as isize) << 16);
            SendMessageW(list, WM_LBUTTONDOWN, 1, lp);
            SendMessageW(list, WM_LBUTTONUP, 0, lp);
            Ok(())
        };
        click(0)?;
        // The harness holds App for this block; exercise the actual row action too.
        self.show_selected_offer(false);
        anyhow::ensure!(
            self.full_offer == Some(0) && window_text(self.c.details).contains("Anoint: Example")
        );
        let trade = GetDlgItem(self.root, BOPEN);
        anyhow::ensure!(GetWindowLongW(trade, GWL_STYLE) as u32 & WS_VISIBLE != 0
            && IsWindowEnabled(trade) != 0
            && trade_before == self.current_trade_link().map_err(anyhow::Error::msg)?,
            "Listing detail lost or changed the official trade link");
        for _ in 0..3 {
            SendMessageW(
                self.c.details,
                WM_MOUSEWHEEL,
                ((-120_i16 as u16) as usize) << 16,
                0,
            );
        }
        anyhow::ensure!(
            SendMessageW(self.c.details, EM_GETFIRSTVISIBLELINE, 0, 0) > 0,
            "The full listing must scroll independently"
        );
        SendMessageW(self.c.details, EM_LINESCROLL, 0, -40);
        anyhow::ensure!(
            SendMessageW(list, LB_GETCOUNT, 0, 0) == 13
                && before.top == bounds(1)?.top
                && before.bottom == bounds(1)?.bottom
        );
        if scrolled {
            for _ in 0..3 {
                SendMessageW(list, WM_MOUSEWHEEL, ((-120_i16 as u16) as usize) << 16, 0);
            }
            let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0);
            anyhow::ensure!(
                top > 0,
                "Mouse wheel did not advance the real listing table."
            );
            click(top as usize)?;
        } else {
            click(2)?;
        }
        self.show_selected_offer(false);
        anyhow::ensure!(
            self.full_offer.is_some_and(|i| i > 0),
            "Second offer did not open in place"
        );
        let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0);
        self.price_escape();
        anyhow::ensure!(
            self.full_offer.is_none()
                && SendMessageW(list, LB_GETTOPINDEX, 0, 0) == top
                && GetWindowLongW(list, GWL_STYLE) as u32 & WS_VISIBLE != 0
        );
        self.show_selected_offer(false);
        Ok(())
    }
}

unsafe extern "system" fn tooltip_click(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match msg {
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(tooltip_click), id);
        }
        WM_MOUSEWHEEL => {
            let direction = ((wp >> 16) as u16 as i16).signum() as isize;
            PostMessageW(
                GetParent(h),
                MOD_SCROLL,
                (-direction * 2) as usize,
                h as LPARAM,
            );
            return 0;
        }
        WM_KEYDOWN
            if [VK_UP, VK_DOWN, VK_HOME, VK_END, VK_PRIOR, VK_NEXT].contains(&(wp as u16)) =>
        {
            PostMessageW(GetParent(h), MOD_NAV, wp, h as LPARAM);
            return 0;
        }
        WM_LBUTTONUP => {
            let hit = SendMessageW(h, LB_ITEMFROMPOINT, 0, lp) as usize;
            if hit >> 16 == 0 {
                let mut r: RECT = std::mem::zeroed();
                GetClientRect(h, &mut r);
                let x = (lp as i16) as i32;
                let y = ((lp >> 16) as i16) as i32;
                let mut bounds: RECT = std::mem::zeroed();
                SendMessageW(
                    h,
                    LB_GETITEMRECT,
                    hit & 65535,
                    &mut bounds as *mut RECT as LPARAM,
                );
                let row_px = theme::price_scale_px(compact::MOD_ROW);
                if y >= bounds.top + row_px {
                    return 0;
                }
                let m = if x >= price_ui::mod_range_x(r.right) {
                    EDIT_TOOLTIP
                } else {
                    tooltip_ui::TOGGLE_TOOLTIP
                };
                PostMessageW(GetParent(h), m, hit & 65535, h as LPARAM);
            }
        }
        WM_KEYDOWN if wp == VK_RETURN as usize || wp == VK_SPACE as usize => {
            let row = SendMessageW(h, LB_GETCURSEL, 0, 0);
            if row >= 0 {
                let m = if wp == VK_RETURN as usize {
                    EDIT_TOOLTIP
                } else {
                    tooltip_ui::TOGGLE_TOOLTIP
                };
                PostMessageW(GetParent(h), m, row as usize, h as LPARAM);
            }
            return 0;
        }
        _ => {}
    }
    DefSubclassProc(h, msg, wp, lp)
}
unsafe extern "system" fn offer_click(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match msg {
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(offer_click), id);
        }
        WM_LBUTTONUP => {
            let hit = SendMessageW(h, LB_ITEMFROMPOINT, 0, lp) as usize;
            if hit >> 16 == 0 {
                PostMessageW(GetParent(h), OFFER_PREVIEW, hit & 65535, h as LPARAM);
            }
        }
        WM_KEYDOWN if wp == VK_RETURN as usize || wp == VK_SPACE as usize => {
            let row = SendMessageW(h, LB_GETCURSEL, 0, 0);
            if row >= 0 {
                PostMessageW(GetParent(h), OFFER_PREVIEW, row as usize, h as LPARAM);
            }
            return 0;
        }
        _ => {}
    }
    DefSubclassProc(h, msg, wp, lp)
}

pub(super) const ORO_SAMPLE: &str = "Item Class: Two Hand Swords\nRarity: Unique\nDemo Carver\nTwilight Longsword\n--------\nFire Damage: 259-357\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.46\n--------\nRequires Level: 54\nRune Sockets: 1\nItem Level: 79\n--------\nGrants Skill: Level 18 Flame Step\nBejewelled\n--------\nNo Physical Damage\nAdds 259 to 357 Fire Damage\n17% increased Attack Speed\nHits with this Weapon always Ignite targets that are on Full Life\nGain 12% of Damage as Extra Fire Damage per Flame Stack\nGain 1 Frenzy Charge every 1 second while at maximum Flame Stack\nNot enhanced\nModifiable";

impl App {
    pub(super) unsafe fn unidentified_diamond_fixture(&mut self) -> anyhow::Result<()> {
        anyhow::ensure!(self.unique_candidates().len() >= 8);
        let q = self.current_query().map_err(anyhow::Error::msg)?;
        anyhow::ensure!(q["query"]["filters"]["misc_filters"]["filters"]["identified"]["option"]=="false");
        anyhow::ensure!(q["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"]=="unique");
        self.set_unique_target(Some("Megalomaniac"));
        let q = self.current_query().map_err(anyhow::Error::msg)?;
        anyhow::ensure!(q["query"]["name"]=="Megalomaniac");
        anyhow::ensure!(q["query"]["type"]=="Diamond");
        anyhow::ensure!(q["query"]["filters"]["misc_filters"]["filters"]["identified"].is_null());
        self.set_unique_target(None);
        anyhow::ensure!(self.current_query().map_err(anyhow::Error::msg)?["query"]["name"].is_null());
        Ok(())
    }

    pub(super) unsafe fn oro_fixture(&mut self, opened: bool) -> anyhow::Result<()> {
        anyhow::ensure!(self.fixture, "Fixture mode only");
        let visible_mod = |text: &str| {
            self.tooltip
                .iter()
                .position(|l| l.text == text && l.index.is_some())
        };
        let flat = visible_mod("Adds 259 to 357 Fire Damage")
            .ok_or_else(|| anyhow::anyhow!("Flat fire not filterable"))?;
        let asp = visible_mod("17% increased Attack Speed")
            .ok_or_else(|| anyhow::anyhow!("Attack speed not filterable"))?;
        let (fi, ai) = (
            self.tooltip[flat].index.unwrap(),
            self.tooltip[asp].index.unwrap(),
        );
        let shot = |g: &App, i: usize| {
            let list = g.c.tooltip;
            let mut rc: RECT = std::mem::zeroed();
            SendMessageW(list, LB_SETTOPINDEX, i, 0);
            SendMessageW(list, LB_GETITEMRECT, i, (&mut rc as *mut RECT) as LPARAM);
            let lp =
                (rc.left + 39) as isize | (((rc.top + g.sp(compact::MOD_ROW) / 2) as isize) << 16);
            SendMessageW(list, WM_LBUTTONDOWN, 1, lp);
            SendMessageW(list, WM_LBUTTONUP, 0, lp);
            let mut event: MSG = std::mem::zeroed();
            PeekMessageW(
                &mut event,
                g.root,
                tooltip_ui::TOGGLE_TOOLTIP,
                tooltip_ui::TOGGLE_TOOLTIP,
                PM_REMOVE,
            );
            (event.wParam == i && event.lParam == list as LPARAM).then_some(event.wParam)
        };
        self.toggle_tooltip(
            shot(self, flat).ok_or_else(|| anyhow::anyhow!("Tooltip hit didn't dispatch"))?,
            false,
        );
        self.verify_compact_geometry()?;
        self.toggle_tooltip(
            shot(self, asp).ok_or_else(|| anyhow::anyhow!("Second tooltip hit didn't dispatch"))?,
            false,
        );
        anyhow::ensure!(
            self.filters[fi].enabled && self.filters[ai].enabled && self.range_edit.is_none()
        );
        self.verify_compact_geometry()?;
        self.command(PRESET_EXACT, 0);
        let exact = self.current_query().map_err(anyhow::Error::msg)?;
        let stat = |q: &Value| {
            q["query"]["stats"][0]["filters"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| v["id"] == "explicit.demo_firedps")
                .map(|v| v["value"].clone())
        };
        let e = stat(&exact).ok_or_else(|| anyhow::anyhow!("Expected exact fire affix"))?;
        anyhow::ensure!(
            e["min"].as_f64() == Some(308.0) && e["max"].as_f64() == Some(308.0),
            "Exact bounds: {e}"
        );
        self.command(PRESET_LOWER, 0);
        let broad = self.current_query().map_err(anyhow::Error::msg)?;
        let b = stat(&broad).ok_or_else(|| anyhow::anyhow!("Expected broad fire affix"))?;
        anyhow::ensure!(
            b["min"].as_f64() == Some(277.2) && b["max"].is_null(),
            "Broad bounds: {b}"
        );
        self.toggle_tooltip(asp, true);
        // Editing only the chosen row must leave the previous checked affix intact.
        show(self.c.range_min, "15.9");
        show(self.c.range_max, "18");
        let edited = self.current_query().map_err(anyhow::Error::msg)?;
        anyhow::ensure!(
            edited["query"]["stats"][0]["filters"]
                .as_array()
                .is_some_and(|f| f.iter().any(|v| v["id"] == "explicit.demo_asp"
                    && v["value"]["min"].as_f64() == Some(15.9)
                    && v["value"]["max"].as_f64() == Some(18.0)))
        );
        anyhow::ensure!(stat(&edited).is_some_and(|v| v["min"].as_f64() == Some(277.2)));
        SendMessageW(self.c.range_done, BM_CLICK, 0, 0);
        // The fixture holds APP borrowed; dispatch the same command handler.
        self.command(CLOSE_RANGE, 0);
        let finished = self.current_query().map_err(anyhow::Error::msg)?;
        anyhow::ensure!(finished == edited, "Done must retain the typed bounds");
        self.toggle_tooltip(asp, true);
        SendMessageW(
            self.c.tooltip,
            WM_MOUSEWHEEL,
            ((-120_i16 as u16) as usize) << 16,
            0,
        );
        let mut msg: MSG = std::mem::zeroed();
        anyhow::ensure!(PeekMessageW(&mut msg, self.root, MOD_SCROLL, MOD_SCROLL, PM_REMOVE) != 0);
        self.scroll_mods(msg.wParam as isize);
        anyhow::ensure!(
            self.range_edit.is_none()
                && GetWindowLongW(self.c.range_min, GWL_STYLE) as u32 & WS_VISIBLE == 0
        );
        self.command(FOLD, 0);
        anyhow::ensure!(
            self.folded_mods && GetWindowLongW(self.c.tooltip, GWL_STYLE) as u32 & WS_VISIBLE == 0
        );
        self.command(FOLD, 0);
        anyhow::ensure!(
            !self.folded_mods && GetWindowLongW(self.c.tooltip, GWL_STYLE) as u32 & WS_VISIBLE != 0
        );
        // An exact unique remains the same identity even with broader rolls.
        anyhow::ensure!(
            exact["query"]["name"] == broad["query"]["name"] && !broad["query"]["name"].is_null()
        );
        self.command(PRESET_EXACT, 0);
        SendMessageW(self.c.tooltip, LB_SETTOPINDEX, 0, 0);
        SendMessageW(self.c.currency, CB_SETCURSEL, 2, 0);
        self.command(CURRENCY, CBN_SELCHANGE as usize);
        anyhow::ensure!(matches!(
            self.listing_options().currency,
            market::ListingCurrency::Exalted
        ));
        if opened {
            let mut items = Vec::new();
            for i in 0..8 {
                items.push(market::Listing {
                    name: "Demo Carver · Twilight Longsword".into(),
                    price: 20.0 + i as f64 * 1.5,
                    currency: "exalted".into(),
                    required_level: Some(54),
                    total_dps: Some(452.0 + ((i + 3) % 5) as f64 * 3.4),
                    age: (chrono::Utc::now() - chrono::Duration::minutes(i * 3 + 2)).to_rfc3339(),
                    account: Some(format!("ExampleSeller{:02}", i + 1)),
                    seller_state: match i % 3 {
                        0 => Some(market::SellerState::Online),
                        1 => Some(market::SellerState::Away),
                        _ => None,
                    },
                    details: vec![
                        "Twilight Longsword".into(),
                        "Requires Level: 54".into(),
                        "Fire Damage: 267–375".into(),
                        "Attacks per Second: 1.51".into(),
                        "Grants Skill: Level 18 Flame Step".into(),
                        "Hits with this Weapon always Ignite targets that are on Full Life".into(),
                        "Gain 12% of Damage as Extra Fire Damage per Flame Stack".into(),
                    ],
                });
            }
            self.add_offer_page(market::Results {
                total: 8,
                available: 8,
                considered: 8,
                listings: items,
                ..Default::default()
            });
        }
        Ok(())
    }
}

/// Visible-only input QA. No overlay hooks or global OS input; the current thread
/// is attached to the disposable desktop and routes only app-owned HWND events.
pub(super) unsafe fn prove_mod_wheel(root: HWND, rare: bool) -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    ensure!(crate::visible_probe::is_private() && IsWindowVisible(root) != 0);
    let list = GetDlgItem(root, TOOLTIP_ID);
    let inspect = |top: usize, expected_rows: usize| -> anyhow::Result<()> {
        APP.with(|slot| {
            let m = slot.borrow();
            let a = m.as_ref().context("Price Check")?;
            let count = a.tooltip.len();
            let now = a.mod_top();
            ensure!(now == top, "Unexpected top row {now}; expected {top}");
            ensure!(IsWindowVisible(list) != 0, "Matched mods HWND hidden");
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(list, &mut r);
            let height = r.bottom;
            ensure!(height == a.sp(compact::MOD_ROW) * expected_rows as i32);
            ensure!(now + expected_rows <= count);
            for i in now..now + expected_rows {
                ensure!(
                    SendMessageW(list, LB_GETITEMRECT, i, &mut r as *mut RECT as isize)
                        != LB_ERR as isize
                );
                ensure!(r.top >= 0 && r.bottom <= height);
                ensure!(a.tooltip[i].index.is_some() && !a.tooltip[i].text.is_empty());
            }
            a.verify_compact_geometry()
        })
    };
    let drain = |message: u32| -> anyhow::Result<()> {
        let mut m: MSG = std::mem::zeroed();
        ensure!(
            PeekMessageW(&mut m, root, message, message, PM_REMOVE) != 0,
            "Missing native input message {message}"
        );
        DispatchMessageW(&m);
        Ok(())
    };
    let wheel = |n: i16| -> anyhow::Result<()> {
        MOD_PAINT_PROBE.with(|v| v.set(Some(0)));
        SendMessageW(list, WM_MOUSEWHEEL, ((n as u16) as usize) << 16, 0);
        drain(MOD_SCROLL)?;
        // Only process Win32's already-invalidated list region; no parent
        // redraw that could disguise the failure until the next interaction.
        UpdateWindow(list);
        let drawn = MOD_PAINT_PROBE.with(|v| v.replace(None)).unwrap_or(0);
        ensure!(drawn > 0, "A real wheel step left the mod window blank");
        Ok(())
    };
    let offer_control = GetDlgItem(root, price_ui::OFFER_ID);
    let offer_count = SendMessageW(offer_control, LB_GETCOUNT, 0, 0);
    ensure!(offer_count > 0, "Missing test listings");
    let n = SendMessageW(list, LB_GETCOUNT, 0, 0) as usize;
    ensure!(
        n >= if rare { 8 } else { 5 },
        "Wrong fixture; found only {n} mods"
    );
    let rows = compact::COMPACT_MODS.min(n);
    inspect(0, rows)?;
    // Walk both boundaries multiple times; never allow a blank final page.
    for i in 1..=n {
        wheel(-120)?;
        inspect((2 * i).min(n - rows), rows)?;
    }
    for i in 1..=n {
        wheel(120)?;
        inspect((n - rows).saturating_sub(2 * i), rows)?;
    }
    SendMessageW(list, WM_KEYDOWN, VK_END as usize, 0);
    drain(MOD_NAV)?;
    inspect(n - rows, rows)?;
    let range_row = APP
        .with(|a| {
            let a = a.borrow();
            let g = a.as_ref().unwrap();
            (n - rows..n).rev().find(|&i| {
                g.tooltip[i]
                    .index
                    .is_some_and(|j| g.filters[j].roll.is_some())
            })
        })
        .context("numeric modifier toward list end")?;
    // Open Range by clicking inside the actual list's right-side column.
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(list, &mut r);
    let x = r.right - 8;
    SendMessageW(
        list,
        LB_GETITEMRECT,
        range_row,
        &mut r as *mut RECT as isize,
    );
    let pos = (x as isize) | ((r.top + (r.bottom - r.top) / 2) as isize) << 16;
    SendMessageW(list, WM_LBUTTONDOWN, 1, pos);
    SendMessageW(list, WM_LBUTTONUP, 0, pos);
    drain(EDIT_TOOLTIP)?;
    inspect(range_row - 1, 2)?;
    let min = GetDlgItem(root, MINIMUM);
    let max = GetDlgItem(root, MAXIMUM);
    let (original_min, original_max) = (window_text(min), window_text(max));
    APP.with(|a| -> anyhow::Result<()> {
        let mut a = a.borrow_mut();
        let g = a.as_mut().unwrap();
        let index = g.range_edit.unwrap();
        ensure!(g.editing_mod_row() == Some(range_row));
        let saved = g.filters[index].clone();
        // Suppress the fixture's own EN_CHANGE from simulating a real query change.
        show(min, "-1.25");
        show(max, "2.5");
        g.save_range_fields();
        let f = g.filters[index].id.clone();
        let list = g.local_filters().map_err(anyhow::Error::msg)?;
        ensure!(list.iter().any(|v| v["Id"] == f
            && v["Min"].as_f64() == Some(-1.25)
            && v["Max"].as_f64() == Some(2.5)));
        // Restore the test edit so we can check that scrolling and expanding
        // never discard already fetched offers when no real edit was committed.
        g.filters[index] = saved;
        show(min, &original_min);
        show(max, &original_max);
        Ok(())
    })?;
    SendMessageW(
        root,
        WM_COMMAND,
        CLOSE_RANGE as usize,
        GetDlgItem(root, CLOSE_RANGE) as isize,
    );
    ensure!(IsWindowVisible(min) == 0 && IsWindowVisible(max) == 0);
    inspect(n - rows, rows)?;
    SendMessageW(
        root,
        WM_COMMAND,
        ALL_MODS as usize,
        GetDlgItem(root, ALL_MODS) as isize,
    );
    let expanded = compact::EXPANDED_MODS.min(n);
    inspect(n - expanded, expanded)?;
    wheel(120)?;
    wheel(-120)?;
    inspect(n - expanded, expanded)?;
    ensure!(
        SendMessageW(offer_control, LB_GETCOUNT, 0, 0) == offer_count,
        "Changing visible mods must not discard loaded offers"
    );
    println!(
        "Real repeated mod wheel/keyboard at both bounds, {} checked mod rows, {} expanded rows, exact late flap and signed values verified",
        n, expanded
    );
    Ok(())
}
