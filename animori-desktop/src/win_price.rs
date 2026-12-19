//! Single-column Price Check: item, selectable stats and the market in view.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::evaluate::Profile;

/// Rarity names and colors are independent from editable filter selection.
/// RGB literals are deliberately ink-friendly, never a trade-result verdict.
pub(super) fn item_rarity_accent(rarity: &str) -> u32 {
    match rarity.to_ascii_lowercase().split_whitespace().next() {
        Some("unique") => 0xffab72,
        Some("rare") => 0xf5d47d,
        Some("magic") => 0xa8bffa,
        Some("normal") => 0xe2dbc9,
        _ => 0xc1b7a7,
    }
}

#[test]
fn rarity_ink_only_accepts_the_authoritative_kind() {
    assert_eq!(item_rarity_accent("UNIQUE ITEM"), 0xffab72);
    assert_eq!(item_rarity_accent("RARE"), 0xf5d47d);
    assert_eq!(item_rarity_accent("Magic"), 0xa8bffa);
    assert_eq!(item_rarity_accent("Normal"), 0xe2dbc9);
    assert_eq!(item_rarity_accent("ITEM"), 0xc1b7a7);
}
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
pub(super) const PRICE_ORDER: i32 = 289;
pub(super) const PROFILE_FIRST: i32 = 290;
pub(super) const PROFILE_LAST: i32 = 293;
pub(super) const LISTED_ORDER: i32 = 294;
pub(super) const METRIC_ORDER: i32 = 295;
pub(super) const QUALITY_ORDER: i32 = 296;
pub(super) const RARITY: i32 = 297;
pub(super) const BASE_RARITY: i32 = 298;
pub(super) const BASE_SELECT: i32 = 299;
pub(super) const CULTIVATED: i32 = 332;
pub(super) const MODIFIABLE: i32 = 333;
pub(super) const CONNECT_ACCOUNT: i32 = 334;
pub(super) const MARKET_TRACK: i32 = 335;
pub(super) const CRITERIA_REVIEW: i32 = 336;
pub(super) const CLEAR_ITEM_FILTERS: i32 = 337;
pub(super) const NAME_BASE_TRADE: i32 = 338;
pub(super) const MARKET_SCROLL: u32 = WM_APP+81;


#[derive(Clone, Copy)]
enum Relax {
    Age(usize),
    Currency(usize),
    Modifier(usize),
}
#[derive(Clone, Copy)]
pub(super) struct Recovery {
    change: Relax,
    applied: bool,
}
pub(super) const SVALINN_SAMPLE: &str = "Item Class: Shields\nRarity: Unique\nSvalinn\nCrucible Tower Shield\n--------\nYou take 2% of damage from Blocked Hits";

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
    "Instant + trade",
    "Online sellers",
    "Any seller",
];
const AA: [&str; 7] = [
    "Any Time",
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
    gap: i32,
    range_badge: Option<String>,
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
        let mut inset=*d;
        if let Some(r) = item && r.gap>0 {
            let before=inset.rcItem.top;
            inset.rcItem.top += (f64::from(r.gap)*m.dpi).round() as i32;
            let mut gap=inset; gap.rcItem.bottom=inset.rcItem.top; gap.rcItem.top=before;
            price_ui::draw_tooltip(&gap,Some(&tooltip_ui::Line{text:"--".into(),index:None}), false,false,None,false,m.font,m.dpi);
        }
        price_ui::draw_tooltip(
            &inset,
            item.map(|r| &r.line),
            item.is_some_and(|r| r.enabled),
            item.is_some_and(|r| r.numeric),
            item.and_then(|r| r.range_badge.as_deref()),
            item.is_some_and(|r| r.editing),
            m.font,
            m.dpi,
        );
        tactile::ink(&inset,Some(d.itemID),item.is_some_and(|r|r.enabled),compact::PANEL);
    });
}

impl App {
    fn publish_mod_ink(&self) {
        let rows = self
            .tooltip
            .iter()
            .enumerate().map(|(n,line)| {
                let filter = line.index.and_then(|i| self.filters.get(i));
                ModInk {
                    gap:self.row_gap(n),
                    line: {
                        let mut ink = line.clone();
                        if let Some(i) = line.index {
                            let m = &self.item["Mods"][i];
                            if let Some(tier) = m["Tier"].as_u64().filter(|_| m["Upper"].is_null()) {
                                let side = m["Affix"].as_str().unwrap_or("T");
                                ink.text = format!("{side}{tier}  {}", ink.text);
                            } else if let (Some(lo),Some(roll),Some(hi))=(m["Lower"].as_f64(),m["Roll"].as_f64(),m["Upper"].as_f64())
                                && hi > lo && (lo..=hi).contains(&roll) {
                                let pct = 100. * (roll-lo)/(hi-lo);
                                let inverted = m["Id"].as_str().is_some_and(|id|self.profile.defaults(m,id,Some(roll),true).0.is_empty());
                                ink.text = format!("{:.0}%|{}", if inverted {100.-pct}else{pct},ink.text);
                            } else if m["Id"]=="pseudo.pseudo_total_attributes"
                                && let Some(pct)=self.attribute_percentile(m["Roll"].as_f64())
                            {
                                ink.text=format!("{pct:.0}%|{}",ink.text);
                            }
                        }
                        ink
                    },
                    enabled: filter.is_some_and(|f| f.enabled),
                    numeric: filter.is_some_and(|f| f.roll.is_some()),
                    range_badge: filter.filter(|f| f.enabled && f.roll.is_some())
                        .map(|f| compact::range_badge(&f.low, &f.high)),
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
    // Sum only known leaf rolls when they account for the complete aggregate.
    // The clipboard may not expose these ranges on other items; don't guess.
    fn attribute_percentile(&self,roll:Option<f64>)-> Option<f64> {
        let roll=roll?;
        let mods=self.item["Mods"].as_array()?;
        let mut limits=[0.0f64;3];
        let mut n=0;
        for row in mods.iter().filter(|m|m["Id"].as_str().is_some_and(|s|s.starts_with("explicit."))
            && m["Actual"].as_str().is_some_and(is_single_attribute)) {
            let lo=row["Lower"].as_f64()?;
            let v=row["Roll"].as_f64()?;
            let hi=row["Upper"].as_f64()?;
            if !(lo..=hi).contains(&v){return None;}
            limits[0]+=lo;limits[1]+=v;limits[2]+=hi;n+=1;
        }
        (n>=2&&(limits[1]-roll).abs()<0.0001&&limits[2]>limits[0])
            .then(||100.0*(roll-limits[0])/(limits[2]-limits[0]))
    }
    pub(super) unsafe fn build_price(&mut self, item: Value, full: &str) {
        self.item = item;
        self.raw_item = full.to_owned();
        if self.stone() { self.tools.last_waystone = self.raw_item.clone(); }
        self.rebuild_price(false);
    }

    pub(super) unsafe fn rebuild_price(&mut self, resume: bool) {
        self.card = Some(crate::parsed_card::build(&self.item, &self.raw_item));
        self.showing_raw = false;
        self.showing_criteria = false;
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
        // Resume only the last in-memory item and filters. Old offers and
        // unfinished requests are never presented as a fresh market response.
        if !resume {
            self.rarity_choice = None;
            self.sort_by = Default::default();
            self.high_first = false;
            self.preset_drafts = [None, None];
            self.profile = Profile::initial(&self.item, self.can_relax_base(), &self.raw_item);
            self.exact_base = self.profile == Profile::Craft || !self.can_relax_base();
            self.filters = self.default_price_filters();
        }
        self.clear_offers();
        self.sort_price_mods();

        self.resize(true);
        let w=compact::WIDTH;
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
            if let Some(choice) = self.item["SelectedUnique"].as_str() { show(pick, choice); }
        }
        self.c.selected_count = self.control("STATIC", "", 0, 2, 261, 148, 117, 17);
        self.c.fold = self.btn("Matched mods", FOLD, 19, 146, 123);
        self.place(self.c.fold, 19, 144, 119, 21);
        self.c.match_exact = self.btn("", PRESET_EXACT, 325, 0, 86);
        self.c.match_broad = self.btn("", PRESET_LOWER, 325, 0, 86);
        let b = self.btn("All mods", ALL_MODS, 136, 144, 84);
        self.place(b, 136, 144, 84, 21);
        self.place(self.c.selected_count, 219, 147, 58, 17);
        for (i, profile) in self.price_profiles().iter().enumerate() {
            self.btn(profile.name(), PROFILE_FIRST + i as i32, 20, 0, 100);
        }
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
        tactile::attach(self.c.tooltip,true);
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
        // Only a new item check can request its aggregate economy category.
        // Do not send the item name or displace a running/queued Alt+F scan.
        if !resume && !self.fixture && !self.pricing.is_loading()
        {
            if let Some(feeds)=self.price_reference_feeds(){
                self.request_prices(feeds,false);
            } else if let Some(feed)=self.current_unique_feed(){
                self.request_prices(&[feed],false);
            }
        }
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
        self.listing_preference = Some(saved);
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
            0xD | 0x100, // SS_OWNERDRAW | SS_NOTIFY
            compact::MARGIN,
            0,
            w - compact::MARGIN * 2,
            compact::HEADER_H,
        );
        SetWindowSubclass(self.c.offer_headers, Some(price_sort_click), 797, 0);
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
        let track=self.control("STATIC","",MARKET_TRACK,0x100,0,0,7,12);
        SetWindowLongW(track,GWL_EXSTYLE,GetWindowLongW(track,GWL_EXSTYLE)|WS_EX_TRANSPARENT as i32);
        SetWindowSubclass(track,Some(track_input),824,0);
        self.c.no_offers = self.label("Choose criteria, then search listings.", 30, 0, w - 62, 45);
        self.c.details = self.control(
            "EDIT",
            "",
            0,
            WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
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
            if self.fixture || self.settings.anonymous_listings {
                "Search listings"
            } else {
                "Enable browser search"
            },
            BCHECK,
            20,
            568,
            157,
        );
        self.place(search, 20, 568, 157, 31);
        self.c.more = self.btn("Next page", MORE_OFFERS, 184, 568, 94);
        self.place(self.c.more, 184, 568, 94, 31);
        let trade = self.btn("Trade in Animori", BOPEN, 285, 568, 136);
        self.place(trade, 285, 568, 136, 31);
        self.btn("Name + Base ↗", NAME_BASE_TRADE, 18, 0, 122);
        self.btn("0 item filters", CRITERIA_REVIEW, 24, 0, 242);
        self.btn("Clear item filters", CLEAR_ITEM_FILTERS, 308, 0, 138);
        self.btn("Advanced", PRICE_ADVANCED, 315, 0, 106);
        self.c.advanced_heading = self.label("ADVANCED FILTERS", 20, 0, 250, 23);
        self.c.age_caption = self.btn("Item rarity", RARITY, 20, 0, 211);
        self.update_rarity();
        self.btn("Item text", SHOW_DETAILS, 20, 0, 92);
        self.btn(if self.high_first { "Price: high to low" } else { "Price: low to high" },
            PRICE_ORDER, 235, 0, 186);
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
        self.build_rail();
        self.listing_combo(CULTIVATED, &["Any", "Yes", "No"], 0, 0, 119, 0);
        self.btn("Modifiable", MODIFIABLE, 0, 0, 100);
        let connect = self.btn("Connect PoE account", CONNECT_ACCOUNT, 0, 0, 120);
        EnableWindow(connect, 0);
        show(connect, "Connect PoE account (unavailable)");
        self.btn("", BASE_RARITY, 0, 0, 112);
        self.btn("", BASE_SELECT, 0, 0, 112);
        for (h,text) in [(self.c.range_min,"min"),(self.c.range_max,"max")] {
            SendMessageW(h,0x1501,1,super::w(text).as_ptr() as LPARAM);
        }
        self.layout_price();
        self.set_offer_visible(false);
        self.update_filter_count();
        self.publish_style();
        self.status(if resume {
            "Filters restored. Choose Trade in Animori."
        } else if self.fixture {
            "Preview fixtures · no market requests"
        } else if !self.settings.anonymous_listings {
            "Choose Trade in Animori. GGG may ask you to sign in."
        } else {
            "Enter opens the GGG site in Animori."
        });
        theme::redraw(self.root);
    }

    fn sort_price_mods(&mut self) {
        self.tooltip = self.card.as_ref().map(|card| {
            let old = tooltip_ui::lines(card, &self.item);

            let mut rows: Vec<_> = self.filters.iter().enumerate()
                .filter(|(i,_)| self.searchable_filter(*i))
                .filter(|(_,f)| !CONDITIONS.iter().any(|(_,p,_)| f.id.starts_with(p))
                    && !f.id.starts_with("misc_filters.mutated:"))

                .map(|(i, f)| {
                    let m = &self.item["Mods"][i];
                    let raw = if let Some(v) = f.roll {
                        match f.id.as_str() {
                            animori_market::TOTAL => format!("{v}% Total Elemental Resistance (sum)"),
                            "sum.elemental_attacks" => format!("{v} Avg. Elemental Damage to Attacks (sum)"),
                            "type_filters.ilvl" => format!("Item Level: {v}"),
                            "req_filters.lvl" => format!("Requires Level: {v}"),
                            "equipment_filters.rune_sockets" => format!("Rune Sockets: {v}"),
                            "type_filters.quality" => format!("Quality: +{v}%"),
                            "equipment_filters.dps" => format!("DPS: {v:.2}"),
                            "equipment_filters.pdps" => format!("Physical DPS: {v:.2}"),
                            "equipment_filters.edps" => format!("Elemental DPS: {v:.2}"),
                            "equipment_filters.crit" => format!("Critical Hit Chance: {v:.2}%"),
                            "equipment_filters.aps" => format!("Attacks per Second: {v:.2}"),
                            "pseudo.pseudo_total_attributes" => format!("+{v} total to Attributes"),
                            _ => old.iter().find(|l| l.index == Some(i)).map(|l| l.text.clone())
                                .or_else(|| m["Actual"].as_str().map(str::to_owned))
                                .unwrap_or_else(|| format!("{}: {v}", f.caption)),
                        }
                    } else {
                        old.iter().find(|l| l.index == Some(i)).map(|l| l.text.clone())
                            .or_else(|| m["Actual"].as_str().map(str::to_owned))
                            .unwrap_or_else(|| f.caption.clone())
                    };

                    let priority = if self.rare_gear() && f.id==animori_market::TOTAL {0}
                        else {Self::mod_priority(&f.id)};
                    let mut text=clean_mod_caption(&raw.replace('\n'," "));
                    if let Some((source, stat)) = f.id.split_once('.') && stat.starts_with("stat_")
                        && self.filters.iter().enumerate().any(|(n, other)| {
                            other.id != f.id && self.searchable_filter(n)
                                && other.id.split_once('.').is_some_and(|(_, h)| h == stat)
                        })
                    {
                        match source {
                            "implicit" => text.push_str(" · Implicit"),
                            "explicit" => text.push_str(" · Explicit"),
                            "fractured" => text.push_str(" · Fractured"),
                            "enchant" => text.push_str(" · Enchant"),
                            "rune" => text.push_str(" · Rune"),
                            "crafted" => text.push_str(" · Crafted"),
                            _ => {},
                        }
                    }
                    match f.id.split_once('.').map(|(_,hash)|hash) {
                        Some("stat_210067635") if !text.to_ascii_lowercase().contains("(local)") =>
                            text.push_str(" · Local"),
                        Some("stat_681332047") if !text.to_ascii_lowercase().contains("(global)") =>
                            text.push_str(" · Global"),
                        _ => (),
                    }
                    (priority, tooltip_ui::Line { text, index: Some(i) })
                }).collect();
            rows.sort_by_key(|(p,_)| *p);
            let mut displayed:Vec<_>=rows.into_iter().map(|(_,r)|r).collect();
            // Keep unfamiliar and ambiguous raw affixes readable, but
            // never create a checkbox/range or send an inferred stat ID.
            let mut recognized = std::collections::HashMap::<&str,usize>::new();
            for (i,mod_json) in self.item["Mods"].as_array().into_iter().flatten().enumerate() {
                if self.searchable_filter(i) && let Some(actual)=mod_json["Actual"].as_str() {
                    for line in actual.lines() { *recognized.entry(line.trim()).or_default()+=1; }
                }
            }
            for raw in &card.modifiers {
                if matches!(raw.as_str(),"Modifiable" | "Mirrored" | "Unidentified"
                    | "Not Cultivated Vaal Unique" | "Cultivated Vaal Unique") { continue; }
                // Identical rolled text can legitimately belong to an implicit and
                // an explicit. Account for each resolved source once; don't add a
                // fake read-only duplicate when both IDs are already present.
                if let Some(n)=recognized.get_mut(raw.trim()) && *n>0 {
                    *n-=1;
                    continue;
                }
                let reason=self.item["BlockedMods"].as_array().into_iter().flatten()
                    .find(|x|x["Actual"].as_str()==Some(raw.as_str()))
                    .and_then(|x|x["Reason"].as_str());
                let tag=match reason {
                    Some("ambiguous")=>"Ambiguous trade stat",
                    Some("unknown_class")=>"Item class needed",
                    Some("unverified_scope")=>"Unverified local/global stat",
                    Some("duplicate")=>"Duplicate trade ID",
                    Some("unknown_source")=>"Unknown modifier source",
                    Some("unverified_variant")=>"Unverified modifier wording",
                    _ if self.item["Unique"]==true && raw.starts_with("Grants Skill:") => "Skill, not a stat filter",
                    _ if self.item["Unique"]==true => "No verified trade stat",
                    _=>"Not searchable",
                };
                let text=format!("{} · {tag}",clean_mod_caption(raw));
                if !displayed.iter().any(|l|l.text==text && l.index.is_none()){
                    displayed.push(tooltip_ui::Line{text,index:None});
                }
            }
            displayed
        }).unwrap_or_default();
    }

    fn searchable_filter(&self,i:usize)->bool {
        self.filters.get(i).is_some_and(|f| self.filters.iter().filter(|other|other.id==f.id).count()==1)
    }

    pub(super) unsafe fn refresh_price_mod_order(&mut self) {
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

    unsafe fn update_rarity(&self) {
        let caption = self.rarity_choice.unwrap_or_else(|| {
            if self.item["Unique"] == true { "unique" }
            else if self.item["Normal"] == true { "normal" }
            else if self.profile != Profile::Craft { "nonunique" }
            else if self.item["Magic"] == true { "magic" }
            else { "rare" }
        });
        let gear = self.can_relax_base();
        let name = if gear || self.item["Unique"] == true { caption } else { "item default" };
        show(self.c.age_caption, &format!("Rarity: {name}{}", if gear { " ›" } else { "" }));
        EnableWindow(self.c.age_caption,gear as i32);
    }
    pub(super) unsafe fn pick_rarity(&mut self) {
        if !self.can_relax_base() {return;}
        let menu=CreatePopupMenu();
        if menu.is_null() {return;}
        let choices=[None,Some("normal"),Some("magic"),Some("rare"),Some("nonunique")];
        for (i,caption) in ["Profile default","Normal","Magic","Rare","Any non-unique"].iter().enumerate() {
            let checked = if choices[i] == self.rarity_choice { MF_CHECKED } else {0};
            AppendMenuW(menu,MF_STRING|checked,i+1,w(caption).as_ptr());
        }
        let mut r:RECT=std::mem::zeroed();
        GetWindowRect(if self.price_advanced{self.c.age_caption}else{GetDlgItem(self.root,BASE_RARITY)}, &mut r);
        let selected=TrackPopupMenu(menu,TPM_RETURNCMD|TPM_NONOTIFY,r.left,r.bottom,0,self.root,null()) as usize;
        DestroyMenu(menu);
        if let Some(&new)=selected.checked_sub(1).and_then(|i|choices.get(i)) && new!=self.rarity_choice {
            self.rarity_choice = new;
            self.update_rarity();
            self.layout_price();
            self.invalidate();
        }
    }

    pub(super) unsafe fn pick_unique(&mut self) {
        let choices = self.unique_candidates();
        if choices.is_empty() {return;}
        let menu = CreatePopupMenu();
        if menu.is_null() {return;}
        AppendMenuW(menu, MF_STRING, 1, w("Any unique on base").as_ptr());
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
        if name.is_some() { self.refresh_after_action(); }
    }

    unsafe fn set_unique_target(&mut self, name: Option<&str>) {
        let button = GetDlgItem(self.root, PICK_UNIQUE);
        self.item["SelectedUnique"] = json!(name);
        show(button, name.unwrap_or("Any unique on base >"));
        for f in &mut self.filters {
            if f.id == "misc_filters.identified:false" {
                f.enabled = false;
            }
        }
        self.update_filter_count();
        self.layout_price();
        self.invalidate();
    }

    pub(super) fn can_relax_base(&self) -> bool {
        (self.item["Rare"] == true || self.item["Normal"] == true)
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
            "Switch to Quick Price ›"
        } else {
            "Switch to Crafting Base ›"
        }
    }
    pub(super) fn rare_gear(&self) -> bool {
        self.item["Category"].as_str().is_some_and(|s|s.starts_with("accessory.")||s.starts_with("armour.")||s.starts_with("weapon.")) && self.item["Rare"] == true
            && self.item["Magic"] != true && self.item["Unidentified"] != true
            && self.profile != Profile::Craft
    }
    fn default_price_filters(&self) -> Vec<Filter> {
        let mut picks: Vec<Filter> = self.item["Mods"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let id = m["Id"].as_str()?;
                let caption = m["Caption"].as_str()?;
                let roll = m["Roll"].as_f64();
                let (low, high) = self.prefill(m, id, roll);
                let enabled = if self.profile == Profile::Craft {
                    Profile::base_mod(id)
                } else if self.item["Unique"] == true {
                    // Name + variant is the initial lookup. Don't silently
                    // combine it with an exact weapon DPS or every pseudo.
                    false
                } else {
                    m["Auto"] == true && !id.starts_with("misc_filters.identified:")
                        && !(self.rare_gear() && matches!(id,animori_market::TOTAL | "sum.elemental_attacks"))

                };
                Some(Filter {
                    id: id.into(),
                    caption: caption.into(),
                    roll,
                    low,
                    high,
                    enabled,
                    manual: false,
                })
            })
            .collect();
        if self.profile != Profile::Craft && self.item["Rare"] == true {
            let class = self.item["Category"].as_str().unwrap_or_default();
            if class.starts_with("flask.") {
                for f in &mut picks { f.enabled |= f.id.starts_with("explicit."); }
            } else if self.can_relax_base() {
                // Public descriptions mention a short set of salient mods.
                // This local priority is intentionally not sold as an ML score.
                let mut count = 0;
                for f in &mut picks {
                    if f.enabled && !f.id.starts_with("misc_filters.") {
                        count += 1;
                        f.enabled = count <= 3;
                    }
                }
                if count == 0 {
                    let mut explicit: Vec<_> = picks.iter_mut().enumerate()
                        .filter(|(_,f)| f.id.starts_with("explicit.") || f.id.starts_with("fractured."))
                        .collect();
                    explicit.sort_by_key(|(i,_)| self.item["Mods"][*i]["Tier"].as_u64().unwrap_or(u64::MAX));
                    for (_,f) in explicit.into_iter().take(3) { f.enabled=true; }
                }
            }
        }
        let class=self.raw_item.lines().find_map(|s|s.strip_prefix("Item Class:")).unwrap_or("");
        crate::toolkit::decide(&self.tools.prefs.rules,self.item["Category"].as_str().unwrap_or(""),class,&mut picks);
        let mut seen=std::collections::HashSet::new();
        let duplicates=picks.iter().filter_map(|f| (!seen.insert(f.id.clone())).then_some(f.id.clone())).collect::<std::collections::HashSet<_>>();
        for f in &mut picks {if duplicates.contains(&f.id){f.enabled=false;}}
        picks
    }
    fn prefill(&self, model: &Value, id: &str, value: Option<f64>) -> (String, String) {
        if self.rare_gear() && (matches!(id,animori_market::TOTAL | "sum.elemental_attacks") || animori_market::attack_component(id))
            && let Some(v)=value.filter(|v|v.is_finite()) {
            return (v.to_string(),String::new());
        }
        // A socket count is a discrete selection, independent of the
        // continuous percentage range chosen for ordinary stat rolls.
        if matches!(id,"equipment_filters.rune_sockets" | "equipment_filters.total_augment_sockets" | "misc_filters.gem_sockets")
            && let Some(v)=value.filter(|v|v.is_finite() && v.fract()==0.) {
            return (v.to_string(),v.to_string());
        }
        // Numeric, discrete effects on a named unique must not conflate 2 and 4.
        // Continuous rolls still follow the configured profile; the user can
        // always edit either bound. Option IDs already encode their own variant.
        if self.item["Unique"]==true && self.profile==Profile::Exact && !id.contains('|')
            && let Some(v)=value.filter(|v|v.is_finite()&&v.fract()==0.)
            && let Some(c)=model["Caption"].as_str().map(str::to_ascii_lowercase)
            && (c.contains("effect")||c.contains("level of all")||c.contains("number of")
                || matches!((model["Lower"].as_f64(),model["Upper"].as_f64()),(Some(lo),Some(hi)) if hi>lo&&hi-lo<=3.&&lo<=v&&v<=hi)){
            return (v.to_string(),v.to_string());
        }
        self.profile.defaults(model, id, value, self.item["Unique"] == true)
    }
    fn price_profiles(&self) -> &'static [Profile] {
        if self.filters.iter().all(|f| CONDITIONS.iter().any(|(_,prefix,_)| f.id.starts_with(prefix))) {
            &[]
        } else if self.item["Unique"] == true {
            &[Profile::Exact, Profile::Broad]
        } else {
            Profile::options(&self.item, self.can_relax_base())
        }
    }
    pub(super) unsafe fn toggle_item_preset(&mut self) {
        if !self.can_relax_base() { return; }
        let p = if self.profile == Profile::Craft {
            self.preset_drafts[0].as_ref().map_or(Profile::Quick, |(_, p)| *p)
        } else { Profile::Craft };
        self.switch_price_profile(p);
    }
    pub(super) unsafe fn select_price_profile(&mut self, id: i32) {
        if let Some(&p) = self.price_profiles().get((id - PROFILE_FIRST) as usize) {
            self.switch_price_profile(p);
        }
    }
    unsafe fn switch_price_profile(&mut self, next: Profile) {
        if next == self.profile {return;}
        self.save_range_fields();
        self.range_edit = None;
        let craft = self.profile == Profile::Craft;
        let to_craft = next == Profile::Craft;
        if craft != to_craft {
            self.preset_drafts[usize::from(craft)] = Some((self.filters.clone(), self.profile));
            self.exact_base = to_craft || !self.can_relax_base();
            if let Some((saved, previous)) = self.preset_drafts[usize::from(to_craft)].take() {
                self.profile = previous;
                self.filters = saved;
            } else {
                self.profile = next;
                self.filters = self.default_price_filters();
            }
        }
        // Preserve selected and hand-tuned bounds when moving between
        // profiles. Only re-scale untouched suggested numbers.
        if self.profile != next {
            for (i, f) in self.filters.iter_mut().enumerate() {
                let model = &self.item["Mods"][i];
                let unique = self.item["Unique"] == true;
                let old = self.profile.defaults(model, &f.id, f.roll, unique);
                if (f.low.as_str(), f.high.as_str()) == (old.0.as_str(), old.1.as_str()) {
                    (f.low, f.high) = next.defaults(model, &f.id, f.roll, unique);
                }
            }
            self.profile = next;
        }
        if craft != to_craft { self.rarity_choice = None; }
        self.update_rarity();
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
        self.rarity_choice = None;
        self.update_rarity();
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

    fn mod_priority(id:&str) -> usize {
        match id {
            "type_filters.ilvl"=>0,
            "req_filters.lvl"=>1,
            "equipment_filters.rune_sockets"=>2,
            "type_filters.quality"=>3,
            "equipment_filters.dps"=>4,
            "equipment_filters.pdps"=>5,
            "equipment_filters.edps"=>6,
            "equipment_filters.crit"=>7,
            "equipment_filters.aps"=>8,
            _ if id.starts_with("equipment_filters.")=>9,
            _ if id.starts_with("implicit.") || id.starts_with("rune.") =>10,
            _ if id.starts_with("explicit.") || id.starts_with("fractured.") || id.starts_with("enchant.")=>11,
            _ if id.starts_with("pseudo.") || id.starts_with("sum.") =>12,
            _=>13
        }
    }
    fn row_group(&self, row:usize) -> usize {
        let Some(f)=self.tooltip.get(row).and_then(|l|l.index).and_then(|i|self.filters.get(i)) else{return 7};
        match Self::mod_priority(&f.id) {0|1=>1, 2=>2, 3..=9=>3, 10 if f.id.starts_with("rune.")=>4, 10=>5, _=>6}
    }
    fn row_gap(&self,row:usize) -> i32 {
        if row == 0 { return 0; }
        let group = self.row_group(row);
        if self.row_group(row-1) == group { 0 } else {
            match group {2=>4,3=>6,4=>11,5=>17,_=>16}
        }
    }
    fn row_size(&self,row:usize) -> i32 {
        self.row_gap(row) + if self.tooltip[row].text.chars().count()>55 {34}else{compact::MOD_ROW}
    }
    fn cultivated_index(&self)->Option<usize>{self.filters.iter().position(|f| f.id.starts_with("misc_filters.mutated:"))}
    pub(super) fn gear_condition(&self)->Option<&'static str>{
        self.condition_index(CORRUPTION).map(|_| {
            if self.item["Corrupted"]==true { "Corrupted" }
            else if self.condition_index(MIRRORING).is_some() {"Mirrored"}
            else {"Modifiable"}
        })
    }
    pub(super) fn has_cultivated(&self)->bool {self.cultivated_index().is_some()}
    pub(super) fn price_shape(&self) -> (i32,i32) {
        let visible = self.compact_count();
        let h=if visible>=10 {compact::HEIGHT} else if visible>=6 {981} else {865};
        (if self.show_rail(){compact::WIDTH+compact::RAIL}else{compact::WIDTH}, h)
    }
    pub(super) fn show_rail(&self) -> bool {
        self.filters.iter().any(|f|f.roll.is_some()) || self.can_relax_base() || self.has_cultivated()
    }
    pub(super) fn mod_origin(&self)->i32 {
        compact::MOD_Y + if self.can_relax_base() || !self.unique_candidates().is_empty()
            || self.price_reference_feeds().is_some() || self.unique_index_note().is_some() {24} else {0}
    }

    pub(super) fn unique_index_note(&self) -> Option<String> {
        use market::UniqueIndex;
        match market::unique_index(&self.item) {
            UniqueIndex::Untradeable => Some("Item marked untradeable · no trade search".into()),
            UniqueIndex::Unverified => Some("Exact pair not in saved catalog · try Name + Base".into()),
            UniqueIndex::Indexed => {
                let missing = self.tooltip.iter().filter(|r| r.index.is_none()
                    && !r.text.ends_with(" · Skill, not a stat filter")).count();
                (missing != 0).then(|| format!(
                    "{missing} line{} lack{} verified filters · try Name + Base",
                    if missing == 1 {""} else {"s"}, if missing == 1 {"s"} else {""}
                ))
            }
            UniqueIndex::Other => None,
        }
    }
    unsafe fn update_rail(&self) {
        let mut slots=Vec::new();
        let mut current=None;
        let top=self.mod_top();
        let mut y=self.sp(self.mod_origin());
        for row in top..(top+self.mod_visible_count()).min(self.tooltip.len()) {
            if let Some(i)=self.tooltip[row].index {
                let logical=y+self.sp(self.row_gap(row));
                if self.range_edit==Some(i) {current=Some(logical);}
                slots.push((i,logical));
            }
            y+=self.sp(self.row_size(row));
        }
        let on=self.show_rail();
        self.layout_rail(&slots,on);
        for (h,x) in [(self.c.range_min,475),(self.c.range_max,538)] {
            if let Some(y)=current {MoveWindow(h,self.sp(x),y+self.sp(1),self.sp(58),self.sp(18),1);}
            ShowWindow(h,if current.is_some(){SW_SHOWNA}else{SW_HIDE});
        }
    }
    pub(super) unsafe fn layout_price(&self) {
        self.layout_price_at(None);
    }

    unsafe fn layout_price_at(&self,wanted:Option<usize>) {
        let w=compact::WIDTH;
        let list=self.c.tooltip;
        let rows=self.mod_visible_count();
        let initial=wanted.unwrap_or_else(||self.mod_top()).min(self.tooltip.len().saturating_sub(rows));
        let top=match self.editing_mod_row(){Some(row) if row<initial||row>=initial+rows=>row.saturating_sub(rows.saturating_sub(1)),_=>initial};
        let place=|start:usize| {
            let h=(start..(start+rows).min(self.tooltip.len())).map(|i|self.sp(self.row_size(i))).sum::<i32>();
            MoveWindow(list,self.sp(compact::MARGIN),self.sp(self.mod_origin()),self.sp(w-compact::MARGIN*2),h,1);
            h
        };
        let mut height=place(top);
        if self.mod_top()!=top {SendMessageW(list, LB_SETTOPINDEX,top,0);}
        // Windows may move LB_GETTOPINDEX to keep the last item visible
        // during resize. Reconcile the actual top and variable row heights.
        for _ in 0..3 {
            let actual=self.mod_top();
            let size=(actual..(actual+rows).min(self.tooltip.len())).map(|i|self.sp(self.row_size(i))).sum::<i32>();
            if size==height {break;}
            height=place(actual);
            SendMessageW(list,LB_SETTOPINDEX,actual,0);
        }
        self.publish_mod_ink();
        ShowWindow(list, if self.folded_mods || height==0 {SW_HIDE}else{SW_SHOWNA});
        let l=self.price_layout();
        let (desired,_)=self.price_shape();
        let ww=self.sp(desired);
        let hh=self.sp(self.view_size.1);
        if let Some(r)=crate::window_surface::root_rect(self.root) && r.right-r.left!=ww {
            let x=self.price_work_area.map(|a|r.left.min(a.right-ww).max(a.left)).unwrap_or(r.left);
            SetWindowPos(self.root,null_mut(),x,r.top,ww,hh,SWP_NOZORDER|SWP_NOACTIVATE);
        }
        let body=CreateRectRgn(0,0,self.sp(w),hh);
        let header=CreateRectRgn(self.sp(w),0,ww,self.sp(39));
        CombineRgn(body,body,header,RGN_OR);
        DeleteObject(header);
        if self.show_rail() {
            let rail=CreateRectRgn(self.sp(w),self.sp(138),ww,self.sp(l.card_bottom-35));
            CombineRgn(body,body,rail,RGN_OR);
            DeleteObject(rail);
        }
        if SetWindowRgn(self.root,body,1)==0{DeleteObject(body);}
        for field in [self.c.range_caption,self.c.range_min_label,self.c.range_max_label,self.c.range_done,self.c.match_exact,self.c.match_broad,self.c.offer_status,self.c.estimate,self.c.fold,self.c.selected_count] {
            ShowWindow(field,SW_HIDE);
        }
        self.update_rail();
        let rarity=GetDlgItem(self.root,BASE_RARITY);
        let kind=self.rarity_choice.unwrap_or(if self.item["Magic"]==true{"magic"}else if self.item["Rare"]==true{"rare"}else{"normal"});
        self.place(rarity,475,156,122,20);
        show(rarity,&format!("{}{}                ⌄",kind[0..1].to_uppercase(),&kind[1..]));
        ShowWindow(rarity,if self.can_relax_base(){SW_SHOWNA}else{SW_HIDE});
        let select=GetDlgItem(self.root,BASE_SELECT);
        self.place(select,150,156,170,20);
        show(select,&format!("Item Rarity: {}{}",&kind[0..1].to_uppercase(),&kind[1..]));
        ShowWindow(select,if self.can_relax_base(){SW_SHOWNA}else{SW_HIDE});
        if !self.unique_candidates().is_empty(){self.place(GetDlgItem(self.root,PICK_UNIQUE),106,155,260,23);}
        self.place(GetDlgItem(self.root,PIN),266,8,24,24);
        self.place(GetDlgItem(self.root,BCLOSE),428,8,23,24);
        self.place(GetDlgItem(self.root,PRICE_ADVANCED),395,8,26,24);
        self.place(GetDlgItem(self.root,CRITERIA_REVIEW),22,139,242,18);
        self.place(GetDlgItem(self.root,CLEAR_ITEM_FILTERS),329,139,119,18);
        self.show_criteria_count();
        let connect=GetDlgItem(self.root,CONNECT_ACCOUNT);
        self.place(connect,474,4,110,30);
        ShowWindow(connect, if self.show_rail(){SW_SHOWNA}else{SW_HIDE});
        self.place(GetDlgItem(self.root,ALL_MODS),105,l.hidden+2,260,23);
        self.place(GetDlgItem(self.root,MODS_UP),393,l.hidden+2,23,23);
        self.place(GetDlgItem(self.root,MODS_DOWN),417,l.hidden+2,23,23);
        let mutated=GetDlgItem(self.root,CULTIVATED);
        self.place(mutated,475,l.condition,122,99);
        if let Some(i)=self.cultivated_index() {
            let actual = self.item["Mods"][i]["Id"].as_str().is_some_and(|id|id.ends_with(":true"));
            let value = usize::from(self.filters[i].id.ends_with(":true") != actual)+1;
            SendMessageW(mutated,CB_SETCURSEL,if self.filters[i].enabled { value }else{0},0);
            ShowWindow(mutated,SW_SHOWNA);
        } else {ShowWindow(mutated,SW_HIDE);}
        let modifiable=GetDlgItem(self.root,MODIFIABLE);
        if let Some(label)=self.gear_condition() {
            self.place(modifiable,176,l.condition+if self.has_cultivated(){25}else{0},118,22);
            show(modifiable,label);
            ShowWindow(modifiable,SW_SHOWNA);
        } else {ShowWindow(modifiable,SW_HIDE);}
        self.place(self.c.currency,18,l.controls,139,159);
        self.place(self.c.purchase,164,l.controls,144,159);
        self.place(self.c.listed,315,l.controls,137,208);
        let options=self.price_profiles();
        for (i,profile) in options.iter().enumerate(){
            let c=GetDlgItem(self.root,PROFILE_FIRST+i as i32);
            let edges=if options.len()==3{[30,166,304,440,440]}else{[107,241,361,361,361]};
            self.place(c,edges[i],l.profile+5,edges[i+1]-edges[i]-5,24);
            show(c,&format!("{} {}",if *profile==self.profile{"◈"}else{"◇"},profile.name()));
        }
        self.place(self.c.more,18,self.view_size.1-25,94,24);
        self.place(self.c.status,116,self.view_size.1-21,334,19);
        let open=GetDlgItem(self.root,BOPEN);
        let fallback=GetDlgItem(self.root,NAME_BASE_TRADE);
        let index=market::unique_index(&self.item);
        let with_identity = matches!(index, market::UniqueIndex::Indexed | market::UniqueIndex::Unverified);
        let regular = index.blocks_regular_search().is_none();
        EnableWindow(open, regular as i32);
        EnableWindow(GetDlgItem(self.root,BCHECK), regular as i32);
        self.place(open,102,l.source,262,26);
        self.place(fallback,18,l.source,122,26);
        ShowWindow(fallback, if with_identity { SW_SHOWNA } else { SW_HIDE });
        let check=GetDlgItem(self.root,BCHECK);
        if (self.fixture || self.settings.anonymous_listings) && !self.offer_opt_in_pending {
            self.place(check,389,l.source,63,26);
        } else {
            self.place(check,292,l.source,160,26);
            self.place(open,46,l.source,240,26);
        }
        if with_identity {
            // Keep both explicit browser actions compact on the same foot
            // line: one keeps item filters, one uses the exact pair only.
            if index == market::UniqueIndex::Unverified {
                self.place(fallback,18,l.source,247,26);
            }
            let compact_link = !((self.fixture || self.settings.anonymous_listings) && !self.offer_opt_in_pending);
            self.place(open,145,l.source,if compact_link {141}else{228},26);
        }
        ShowWindow(open, if index == market::UniqueIndex::Unverified { SW_HIDE } else { SW_SHOWNA });
        // Advanced takes over the ledger region; offer rows/scroll stay intact.
        for (h, x, y, width, height) in [
            (self.c.advanced_heading, 20, l.header, 220, 25),
            (self.c.age_caption, 25, l.table + 3, 212, 23),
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
            (GetDlgItem(self.root, PRICE_ORDER), 235, l.table + 72, 186, 26),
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
        let row_px = self.sp(compact::OFFER_H).max(1);
        self.place(
            self.c.table,
            compact::MARGIN,
            l.table,
            w - compact::MARGIN * 2 - 6,
            l.table_height(),
        );
        self.place(
            self.c.details,
            compact::MARGIN,
            l.table,
            w - compact::MARGIN * 2 - 6,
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
        let reserve=0;
        let rows = ((self.sp(l.table_height()-reserve) - edge) / row_px).max(1);
        ShowWindow(self.c.status, if self.offers.is_empty() || self.cursor.is_some() || self.recovery.is_some(){SW_SHOWNA}else{SW_HIDE});
        // Place the actual Win32 border around complete rows, not a trailing sliver.
        for h in [self.c.table, self.c.details] {
            SetWindowPos(
                h,
                null_mut(),
                0,
                0,
                self.sp(w - compact::MARGIN * 2-6),
                rows * row_px + edge,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let track=GetDlgItem(self.root,MARKET_TRACK);
        self.place(track,446,l.table,7,l.table_height().max(1));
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

    fn count_in_budget(&self, max: usize, start: usize, limit: i32)->usize {
        let mut sum=0;
        (start..self.tooltip.len().min(start+max)).take_while(|&i| {
            sum += self.row_size(i); sum <= limit
        }).count()
    }
    fn compact_count(&self) -> usize {
        let available=self.tooltip.len();
        self.count_in_budget(available.min(if self.tools.prefs.compact {4} else {compact::COMPACT_MODS}), 0, 340)
    }
    fn mod_visible_count(&self) -> usize {
        if self.folded_mods {return 0;}
        if self.all_mods && !self.price_advanced {
            self.count_in_budget(compact::EXPANDED_MODS, 0, 399)
        } else {self.compact_count()}
    }

    pub(super) fn price_layout(&self) -> compact::Layout {
        let rows=self.mod_visible_count();
        let top=if self.c.tooltip.is_null(){0}else{unsafe{self.mod_top()}}.min(self.tooltip.len().saturating_sub(rows));
        let total=(top..top+rows).map(|i|self.row_size(i)).sum();
        compact::Layout::evaluate(self.mod_origin(),total,self.tooltip.len()>self.compact_count(),self.has_cultivated(),self.gear_condition().is_some(),!self.price_profiles().is_empty(),self.view_size.1)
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
        // Resize the viewport *for* the destination slice before setting
        // LB_SETTOPINDEX so Win32 does not clamp to the old page geometry.
        self.layout_price_at(Some(view));
        InvalidateRect(self.c.tooltip, null(), 1);
    }

    unsafe fn update_mod_navigation(&self) {
        let n = self.tooltip.len();
        let rows = self.mod_visible_count();
        let top = self.mod_top();
        let visible = self.all_mods && rows != 0 && n > rows;
        let b = GetDlgItem(self.root, ALL_MODS);
        let capacity=self.compact_count();
        show(b,&if self.all_mods && !self.folded_mods { "↕ Collapse Hidden Mods".to_owned() }
            else {format!("⌄ Show {} Hidden Mods",n.saturating_sub(capacity))});
        ShowWindow(b, if n>capacity{SW_SHOWNA}else{SW_HIDE});
        for field in [self.c.fold,self.c.selected_count] {ShowWindow(field,SW_HIDE);}
        EnableWindow(b,(n>capacity) as i32);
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
        self.set_mod_top(0);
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
        let last=self.tooltip.len()-1;
        let target = match key {
            VK_HOME => 0,
            VK_END => last,
            VK_UP => base.saturating_sub(1),
            VK_DOWN => base.saturating_add(1),
            VK_PRIOR => base.saturating_sub(count),
            VK_NEXT => base.saturating_add(count),
            _ => return,
        }
        .min(last);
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
                == (self.sp(self.price_shape().0),self.sp(self.view_size.1)),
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
                    >= if self.all_mods {3}else{4},
            "Unexpected clipped offer row in {}px viewport (row={}px)",
            list.bottom,
            row
        );
        let visible_style = |h| GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0;
        for h in [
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
            visible_style(self.c.currency) && visible_style(self.c.purchase) && visible_style(self.c.listed),
            "Primary market controls must stay in view"
        );
        let index=market::unique_index(&self.item);
        let default_trade = GetDlgItem(self.root, BOPEN);
        let fallback = GetDlgItem(self.root, NAME_BASE_TRADE);
        let trade = if index == market::UniqueIndex::Unverified { fallback } else { default_trade };
        ensure!(inside(trade) && visible_style(trade)
            && (IsWindowEnabled(trade) != 0) == (index != market::UniqueIndex::Untradeable),
            "The official trade action must be available on the primary footer");
        let search = crate::window_surface::root_rect(GetDlgItem(self.root, BCHECK)).context("search action")?;
        let page = crate::window_surface::root_rect(self.c.more).context("page action")?;
        let open = crate::window_surface::root_rect(trade).context("official trade action")?;
        if index == market::UniqueIndex::Indexed {
            ensure!(inside(fallback) && visible_style(fallback)
                && crate::window_surface::root_rect(fallback).is_some_and(|r| r.top == open.top && r.right < open.left),
                "Name + Base needs its own reachable, non-overlapping browser action");
        }
        ensure!(search.top == open.top && page.top > open.bottom &&
            open.right < search.left, "Search and official trade link must share a row; paging is below the ledger");
        if self.price_advanced {
            ensure!(
                !visible_style(self.c.table) && !visible_style(self.c.details),
                "Advanced must not redraw across the ledger"
            );
        }
        for id in super::rail::visible_ids() {
            let h=GetDlgItem(self.root,id);
            anyhow::ensure!(inside(h),"Visible Min/Max field {id} was outside its work area");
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
                r.top >= 0 && r.bottom <= end && r.bottom - r.top == self.sp(self.row_size(row)),
                "The modified row must be fully visible next to the rail"
            );
            let range =
                crate::window_surface::root_rect(self.c.range_min).context("range anchor")?;
            let list =
                crate::window_surface::root_rect(self.c.tooltip).context("mod list anchor")?;
            ensure!(
                (range.top - list.top - r.top - self.sp(self.row_gap(row)+1)).abs() <= 4 && range.left >= list.right,
                "Range editors must sit directly across from their selected modifier"
            );
        }
        let region = CreateRectRgn(0, 0, 1, 1);
        ensure!(!region.is_null());
        let present = GetWindowRgn(self.root, region);
        let body = PtInRegion(region, self.sp(300), self.sp(65)) != 0;
        let sidebar = PtInRegion(region,self.sp(compact::WIDTH+5),self.sp(self.mod_origin()+10)) != 0;
        let cut = PtInRegion(region,self.sp(compact::WIDTH+5),self.sp(89)) == 0;
        DeleteObject(region);
        ensure!(present != 0 && cut && body && (self.show_rail()==sidebar),
                "Price frame or range rail geometry invalid");
        println!(
            "Compact Price {}×{}, {} full offer slots; inline={}; work={}×{}; dpi={:.6}",
            root.right - root.left,
            root.bottom - root.top,
            full,
            self.range_edit.is_some(),
            work.right - work.left,
            work.bottom - work.top,
            self.dpi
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

    fn currency_stack(&self) -> Option<(u32, u32)> {
        if self.item["Currency"] != true { return None; }
        compact::stack_size(&self.raw_item)
    }

    fn lineage_name(&self) -> Option<&str> {
        if self.item["Category"] != "gem.supportgem" || self.item["Unidentified"] == true {
            return None;
        }
        // A supported item's full title is a candidate; only membership by
        // full name in the Lineage feed confirms an estimate for that gem.
        let name = self.item["Name"].as_str().or_else(|| self.item["Base"].as_str())?;
        (!name.is_empty() && !name.starts_with("Uncut ")).then_some(name)
    }

    pub(super) fn current_unique_feed(&self)->Option<&'static str>{
        let (name,_,_)=crate::unique_reference::identity(&self.item)?;
        crate::unique_reference::category(name)
    }
    pub(super) fn price_reference_feeds(&self) -> Option<&'static [&'static str]> {
        if self.lineage_name().is_some() {
            Some(&[crate::prices::LINEAGE_FEED])
        } else if self.currency_stack().is_some() {
            Some(&["Currency"])
        } else {
            None
        }
    }

    pub(super) unsafe fn update_price_reference(&self) {
        show(self.c.estimate, if self.fixture { "SAMPLE LISTINGS" } else { "LIVE ON TRADE" });
        if let Some(name) = self.lineage_name() {
            let now = chrono::Utc::now();
            let note = match self.book.lineage_quote(name, self.settings.league(), now) {
                Some((value, age)) => {
                    let source = if self.fixture { "Sample poe.ninja estimate" } else { "poe.ninja cache" };
                    format!("Lineage · {source} ~{value} · checked {age}m ago")
                }
                None if self.pricing.is_loading() => "Checking poe.ninja Lineage prices…".to_owned(),
                None if self.pricing.state(Instant::now()).is_some() => "poe.ninja Lineage estimate unavailable".to_owned(),
                None => "No exact recent poe.ninja Lineage estimate".to_owned(),
            };
            show(self.c.inspector_note, &note);
            InvalidateRect(self.root, null(), 0);
            return;
        }
        let Some((amount, capacity)) = self.currency_stack() else { return; };
        let name = self.item["Name"].as_str()
            .or_else(|| self.item["Base"].as_str()).unwrap_or_default();
        // A league-wide price table is not an offer. Keep it in the item
        // header, never in the ledger of actual asks (which can differ).
        let label = format!("Stack {amount}/{capacity}");
        let note = if let Some(q) = self.fresh_book()
            .and_then(|b| b.quote(name, chrono::Utc::now()))
            .filter(|q| q.fresh && (q.value * f64::from(amount)).is_finite()) {
            let unit = self.book.format(q.value, &self.settings.price_unit);
            let total = self.book.format(q.value * f64::from(amount), &self.settings.price_unit);
            let source = if self.fixture { "Sample" } else { "poe.ninja cache" };
            if amount == 1 {
                format!("{label} · {source} ~{unit} each · {}m", q.age_minutes)
            } else {
                format!("{label} · {source} ~{unit} each · ~{total} total · {}m", q.age_minutes)
            }
        } else if self.pricing.is_loading() {
            format!("{label} · Checking poe.ninja…")
        } else {
            format!("{label} · No recent poe.ninja estimate")
        };
        show(self.c.inspector_note, &note);
        InvalidateRect(self.root, null(), 0);
    }

    unsafe fn fill_tooltip(&self) {
        let h = self.c.tooltip;
        for (i, line) in self.tooltip.iter().enumerate() {
            SendMessageW(h, LB_ADDSTRING, 0, w(&line.text).as_ptr() as isize);
            SendMessageW(h, LB_SETITEMHEIGHT, i, self.sp(self.row_size(i)) as isize);
        }
    }

    pub(super) unsafe fn local_filters(&self) -> Result<Vec<Value>, String> {
        self.filters
            .iter()
            .enumerate()
            .filter(|(i, f)| f.enabled && self.searchable_filter(*i))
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
                if f.roll.is_some() && lo.is_none() && hi.is_none() && numeric_property(&f.id) {
                    return Err(format!("Enter a minimum or maximum for {}. Blank properties are not presence filters.",f.caption));
                }
                Ok(json!({"Id":f.id,"Min":lo,"Max":hi}))
            })
            .collect()
    }

    // Replace only an unchanged automatic duplicate. If the player has
    // chosen or edited both life predicates, keep both as requested.
    pub(super) fn note_manual_filter(&mut self, index: usize) -> bool {
        // A precise selection in the elemental group must be sufficient
        // on its own. Keep deliberate edits and do not turn automatic life,
        // resistance or sum prefills into additional hard constraints.
        if self.rare_gear() && self.filters.get(index).is_some_and(|f| f.enabled
            && (matches!(f.id.as_str(),animori_market::TOTAL | "sum.elemental_attacks")
                || animori_market::attack_component(&f.id))) {
            for (i,other) in self.filters.iter_mut().enumerate() {
                if i!=index && !other.manual { other.enabled=false; }
            }
        }
        let Some(f)=self.filters.get_mut(index) else {return false;};
        f.manual = true;
        if !f.enabled || f.id != "explicit.stat_3299347043" || f.low.is_empty() || !f.high.is_empty() {
            return false;
        }
        let low=f.low.clone();
        let roll=f.roll;
        for total in &mut self.filters {
            if total.enabled && !total.manual && total.id=="pseudo.pseudo_total_life"
                && total.low==low && total.high.is_empty() && total.roll==roll {
                total.enabled=false;
                return true;
            }
        }
        false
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
        self.note_manual_filter(index);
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
        let aggregate = self.rare_gear() &&
            matches!(self.filters[index].id.as_str(),animori_market::TOTAL | "sum.elemental_attacks");
        let f = &mut self.filters[index];
        let numeric = f.roll.is_some();
        if edit_only && !numeric {
            return;
        }
        let replaced = if !edit_only {
            f.enabled = !f.enabled || (aggregate && !f.manual);
            self.note_manual_filter(index)
        } else { false };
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
        if (changed || !edit_only) && (self.market.is_some() || self.offer_window.is_some() || self.recovery.is_some()) {
            self.invalidate();
        } else if changed || !edit_only {
            self.refresh_comparison_matches();
        }
        if aggregate && !edit_only && self.filters[index].enabled {
            match self.current_trade_link() {
                Ok(_) => self.status("Sum selected. Live listings on Trade only."),
                Err(e) => self.status(&e),
            }
        }
        if replaced {
            show(self.c.no_offers,"Your explicit Life filter replaces the preset Total Life.");
            self.status("Using your explicit Life selection. Total Life can be selected separately.");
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
        show(self.c.match_exact, "Set exact ›");
        show(self.c.match_broad, "Broaden ›");
    }

    pub(super) unsafe fn preset(&mut self, id: i32) {
        self.save_range_fields();
        if id == PRESET_CLEAR {
            for f in &mut self.filters {
                f.enabled = false;
            }
            self.range_edit = None;
        } else {
            let target = if id == PRESET_LOWER { Profile::Broad } else { Profile::Exact };
            // The flap action only changes the row being edited.
            if let Some(i) = self.range_edit {
                let f = &mut self.filters[i];
                (f.low, f.high) = target.defaults(&self.item["Mods"][i], &f.id, f.roll, self.item["Unique"] == true);
                self.read_range(i);
                self.update_filter_count();
                self.invalidate();
                return;
            }
            self.profile = target;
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

    pub(super) unsafe fn clear_item_filters(&mut self) {
        // Clear explicit choices, including hidden criteria and hand-edited
        // limits. Leave the item identity and three market controls intact.
        self.range_edit=None;
        self.rarity_choice=None;
        self.preset_drafts=[None,None];
        let defaults=self.filters.iter().enumerate()
            .map(|(i,f)| {
                let model=&self.item["Mods"][i];
                let id=model["Id"].as_str().unwrap_or(&f.id).to_owned();
                let bounds=self.prefill(model,&id,f.roll);
                (id,bounds)
            }).collect::<Vec<_>>();
        for (f,(id,(lo,hi))) in self.filters.iter_mut().zip(defaults) {
            f.id=id;
            f.low=lo;
            f.high=hi;
            f.enabled=false;
            f.manual=false;
        }
        self.update_rarity();
        self.update_filter_count();
        self.layout_price();
        self.invalidate();
    }

    pub(super) unsafe fn visible_item_filters(&self) -> Vec<usize> {
        let start=self.mod_top();
        self.tooltip.iter().skip(start).take(self.mod_visible_count())
            .filter_map(|l|l.index).collect()
    }

    unsafe fn item_filter_counts(&self)->(usize,usize){
        let rows=self.visible_item_filters();
        let mut n=0;
        let mut hidden=0;
        for (i,f) in self.filters.iter().enumerate().filter(|(_,f)| f.enabled){
            n+=1;
            if !rows.contains(&i) && !(f.id.starts_with("misc_filters.mutated:") || f.id.starts_with("misc_filters.corrupted:")) {
                hidden+=1;
            }
        }
        (n+usize::from(self.rarity_choice.is_some()),hidden)
    }

    unsafe fn show_criteria_count(&self){
        let (n,hidden)=self.item_filter_counts();
        let visible=GetDlgItem(self.root,CRITERIA_REVIEW);
        let clear=GetDlgItem(self.root,CLEAR_ITEM_FILTERS);
        let tag=if hidden>0{format!(" · {hidden} hidden")}else{String::new()};
        show(visible,&format!("{n} active item filter{}{tag}  ›",if n==1{""}else{"s"}));
        EnableWindow(clear,(n>0 || self.range_edit.is_some()) as i32);
    }

    unsafe fn criteria_text(&self) -> String {
        let mut rows=Vec::new();
        let pick=self.item["SelectedUnique"].as_str().or_else(||self.item["Name"].as_str());
        let base=self.item["Base"].as_str();
        let category=self.item["Category"].as_str();
        let bracket=|v:Option<&str>|v.unwrap_or("—").to_owned();
        if let Some(name)=pick.filter(|_|self.item["Unique"]==true) {
            rows.push(format!("Unique: {name}"));
        }
        if self.exact_base && let Some(base)=base{
            rows.push(format!("Base: {base}"));
        } else if let Some(cat)=category{
            rows.push(format!("Category: {cat}"));
        }
        let q=self.current_query();
        if let Ok(q)=&q && let Some(r)=q["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"].as_str() {
            rows.push(format!("Rarity: {r}"));
        }
        if self.item["Unidentified"]==true && pick.is_none(){
            rows.push("Unrevealed item: current search is by base, not by name.".into());
        }
        if let Some(note)=self.unique_index_note() {
            rows.push(note);
        }
        if matches!(market::unique_index(&self.item), market::UniqueIndex::Indexed | market::UniqueIndex::Unverified) {
            rows.push("Name + Base opens the official site with this exact pair and the market options. It leaves these item filters unchanged.".into());
        }
        rows.push(format!("Market: {} · {} · {}",
            window_text(self.c.currency),window_text(self.c.purchase),window_text(self.c.listed)));
        rows.push(String::new());
        let visible=self.visible_item_filters();
        for (i,f) in self.filters.iter().enumerate().filter(|(_,f)|f.enabled) {
            let source=self.tooltip.iter().find(|l|l.index==Some(i)).map(|s|s.text.as_str()).unwrap_or(f.caption.as_str());
            let is_cultivated=f.id.starts_with("misc_filters.mutated:");
            let is_corrupted=f.id.starts_with("misc_filters.corrupted:");
            let is_state=is_cultivated || is_corrupted || f.id.starts_with("misc_filters.identified:") || f.id.starts_with("misc_filters.mirrored:");
            let note=if visible.contains(&i)||is_corrupted||is_cultivated{""}else{" (hidden in the item panel)"};
            if is_state {
                let label=if is_cultivated{"Cultivated Vaal Unique"}
                    else if is_corrupted{"Corrupted"}
                    else if f.id.starts_with("misc_filters.identified:"){"Identified"}
                    else{"Mirrored"};
                rows.push(format!("{label}: {}{note}",if f.id.ends_with(":true"){"Yes"}else{"No"}));
            } else if f.roll.is_some(){
                let active=if self.range_edit==Some(i){(window_text(self.c.range_min),window_text(self.c.range_max))}else{(f.low.clone(),f.high.clone())};
                let blank = if active.0.trim().is_empty() && active.1.trim().is_empty() {
                    if numeric_property(&f.id) {"   (enter a limit)"}else{"   (presence only)"}
                } else {""};
                rows.push(format!("{source}{note}\r\n    Min {}   |   Max {}{blank}",bracket((!active.0.is_empty()).then_some(active.0.as_str())),bracket((!active.1.is_empty()).then_some(active.1.as_str()))));
            } else {
                rows.push(format!("{source}: present{note}"));
            }
        }
        if !self.filters.iter().any(|f|f.enabled){
            rows.push("No extra item filters. Item identity and market selections still apply.".into());
        }
        if let Err(e)=q{rows.push(format!("\r\nSearch paused: {e}"));}
        rows.join("\r\n")
    }
    pub(super) unsafe fn toggle_criteria_review(&mut self) {
        let on=!self.showing_criteria;
        if self.price_advanced && on {self.toggle_price_advanced();}
        if self.range_edit.is_some(){self.close_range();}
        self.hide_offer_peek();
        self.showing_raw=false;
        self.full_offer=None;
        self.showing_criteria=on;
        self.paint_card_text();
        if !self.fixture && GetForegroundWindow()==self.root && self.showing_criteria {
            SetFocus(self.c.details);
        }
    }

    pub(super) unsafe fn update_filter_count(&self) {
        let n = self.tooltip.len();
        let count = self
            .tooltip
            .iter()
            .filter(|row| row.index.is_some_and(|i| self.filters[i].enabled))
            .count();
        self.update_condition_buttons();
        self.publish_style();
        InvalidateRect(GetDlgItem(self.root,MODIFIABLE),null(),1);
        show(self.c.selected_count, &format!("{count}/{n}"));
        self.show_criteria_count();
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

    pub(super) unsafe fn set_cultivated(&mut self) {
        let Some(i)=self.cultivated_index() else{return;};
        let h=GetDlgItem(self.root,CULTIVATED);
        let n=SendMessageW(h,CB_GETCURSEL,0,0);
        let base=self.item["Mods"][i]["Id"].as_str().is_some_and(|id|id.ends_with(":true"));
        let actual=if n==2 {!base}else{base};
        let f=&mut self.filters[i];
        let id=format!("misc_filters.mutated:{actual}");
        if f.id==id && f.enabled==(n>0) {return;}
        f.id=id;
        f.enabled=n>0;
        self.update_filter_count();
        self.invalidate();
    }

    pub(super) fn flag_visible_label(&self)->Option<(&str,bool)> {
        let i=self.cultivated_index()?;
        Some((self.item["Mods"][i]["Caption"].as_str()?,self.filters[i].enabled))
    }

    pub(super) fn condition_on(&self)->bool {
        self.condition_index(CORRUPTION).is_some_and(|i|self.filters[i].enabled)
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
        self.hide_offer_peek();
        self.price_advanced = !self.price_advanced;
        if self.price_advanced {
            self.full_offer = None;
            self.showing_raw = false;
        }
        self.advanced_caption();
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
        self.showing_criteria = false;
        self.showing_raw = !self.showing_raw;
        self.paint_card_text();
    }

    unsafe fn paint_card_text(&self) {
        let offer = self.full_offer.and_then(|i| self.offers.get(i));
        let check=self.stone()&&offer.is_none()&&!self.showing_raw&&!self.showing_criteria&&!self.price_advanced&&self.offers.is_empty();
        let normal = !check && offer.is_none() && !self.showing_raw && !self.showing_criteria && !self.price_advanced;
        let detail = !normal && !self.price_advanced;
        let track=GetDlgItem(self.root,MARKET_TRACK);
        let mut ledger:RECT=std::mem::zeroed();
        GetClientRect(self.c.table,&mut ledger);
        let slots=ledger.bottom/self.sp(compact::OFFER_H).max(1);
        ShowWindow(track,if normal && self.offer_rows.len()>slots as usize {SW_SHOWNA}else{SW_HIDE});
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
        if check {
            let b=&self.tools.prefs.builds[self.tools.prefs.active];
            let text=b.check(&self.raw_item).unwrap_or_else(|e|format!("Checks unavailable: {e}"));
            show(self.c.details,&text);
            show(self.c.preview_name, "WAYSTONE WARNINGS");
            ShowWindow(self.c.offer_details,SW_HIDE);
        } else if let Some(row) = offer {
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
        } else if self.showing_criteria {
            show(self.c.details,&self.criteria_text());
            show(self.c.preview_name,"ACTIVE SEARCH CRITERIA");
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
        self.hide_offer_peek();
        let Some(row) = self.offer_row_at(LB_GETCURSEL) else {
            return;
        };
        self.full_offer = if toggle && self.full_offer == Some(row.offer) {
            None
        } else {
            Some(row.offer)
        };
        self.showing_raw = false;
        self.showing_criteria = false;
        self.paint_card_text();
        if !self.fixture && self.full_offer.is_some() && GetForegroundWindow() == self.root {
            SetFocus(self.c.details);
        }
    }

    pub(super) unsafe fn close_price_preview(&mut self) {
        self.full_offer = None;
        self.showing_raw = false;
        self.showing_criteria = false;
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
        if self.close_pinned_offer() {
            return;
        }
        if self.price_advanced {
            self.toggle_price_advanced();
        } else if self.full_offer.is_some() || self.showing_raw || self.showing_criteria {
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
        self.layout_price();
        self.sync_page_button();
        if !show_rows && let Some(error) = &self.offer_error {
            show(self.c.no_offers, &error.to_string());
        } else if !show_rows {
            show(self.c.no_offers, if market::unique_index(&self.item) == market::UniqueIndex::Untradeable {
                "The copied tooltip marks this item untradeable."
            } else if market::unique_index(&self.item) == market::UniqueIndex::Unverified {
                "Try the exact name and base on PoE Trade. This pair is not in the saved catalog."
            } else if !self.fixture {
                "Choose filters and open Trade in Animori. The official site may require sign-in."
            } else if !self.tooltip.is_empty() {
                "Choose criteria and run a search."
            } else if self.item["Unidentified"] == true {
                if self.unique_candidates().is_empty() {
                    "Compare the base. The exact item is unknown."
                } else if self.item["SelectedUnique"].is_string() {
                    "Search the selected unique on this base."
                } else { "Search the base or choose a unique above." }
            } else if self.item["Unique"] == true {
                "Compare this unique. No matching stat filters."
            } else if self.currency_stack().is_some() {
                "Search listings for individual asks, not a bulk exchange."
            } else if self.can_relax_base() {
                "No matching stats. Choose Crafting Base."
            } else { "Search by item type." });
        }
        theme::redraw(self.root);
    }

    unsafe fn advanced_caption(&self) {
        let extra = CONDITIONS.iter().filter(|(id, _, _)| {
            self.condition_index(*id).is_some_and(|i| self.filters[i].enabled)
        }).count() + usize::from(self.collapse_seller) + usize::from(self.rarity_choice.is_some());
        let text = if self.price_advanced { "Back to lots".to_owned() }
            else if extra == 0 { "Advanced".to_owned() }
            else { format!("Advanced ({extra})") };
        show(GetDlgItem(self.root, PRICE_ADVANCED), &text);
    }

    pub(super) unsafe fn display_order(&self) {
        show(GetDlgItem(self.root, PRICE_ORDER), if self.sort_by == crate::evaluate::SortBy::Price && self.high_first {
            "Price: high to low"
        } else { "Price: low to high" });
        InvalidateRect(self.c.offer_headers, null(), 1);
    }

    pub(super) unsafe fn toggle_price_order(&mut self, key: crate::evaluate::SortBy) {
        if self.price_advanced { self.toggle_price_advanced(); }
        self.high_first = if self.sort_by == key { !self.high_first } else { key != crate::evaluate::SortBy::Price };
        self.sort_by = key;
        self.invalidate_results();
        self.display_order();
        self.refresh_after_action();
    }

    // A real zero-hit response can suggest one visible, reversible change.
    // Never expand seller mode, item identity or corruption without consent.
    pub(super) unsafe fn suggest_relaxation(&mut self) {
        let age = SendMessageW(self.c.listed, CB_GETCURSEL, 0, 0);
        let currency = SendMessageW(self.c.currency, CB_GETCURSEL, 0, 0);
        let picked: Vec<_> = self.tooltip.iter().filter_map(|t| t.index)
            .filter(|&i| self.filters[i].enabled).collect();
        let (change, message) = if age > 0 {
            (Relax::Age(age as usize), format!("Clear the limit: {}.", AA[age as usize]))
        } else if currency > 0 {
            (Relax::Currency(currency as usize), "Include all currencies.".into())
        } else if let Some(&i) = picked.last().filter(|_| picked.len() > 1) {
            let label = self.tooltip.iter().find(|t| t.index == Some(i)).unwrap();
            // Do not suggest changing a criterion whose name will be clipped.
            if label.text.chars().count() > 39 { return; }
            (Relax::Modifier(i), format!("Remove: {}", label.text))
        } else { return; };
        self.recovery = Some(Recovery { change, applied: false });
        show(self.c.no_offers, &format!("No matches. Broaden one filter?\r\n{message}"));
        self.sync_page_button();
    }

    pub(super) unsafe fn change_one_filter(&mut self) {
        let Some(action) = self.recovery else { return };
        if self.price_advanced || self.market.is_some() { return; }
        self.range_edit = None;
        let restored = action.applied;
        match action.change {
            Relax::Currency(old) | Relax::Age(old) => {
                let combo = if matches!(action.change, Relax::Age(_)) { self.c.listed } else { self.c.currency };
                SendMessageW(combo, CB_SETCURSEL, if restored { old } else { 0 }, 0);
                self.listing_preference = Some(self.listing_options());
            }
            Relax::Modifier(i) => {
                self.filters[i].enabled = restored;
                self.update_filter_count();
            }
        }
        self.layout_price();
        self.invalidate();
        if restored {
            self.status("Filter restored. No search sent.");
        } else {
            self.recovery = Some(Recovery { applied: true, ..action });
            self.sync_page_button();
            show(self.c.no_offers, "One filter relaxed. Search again or undo.");
            self.status("No search sent. Select Search listings to apply.");
        }
    }

    pub(super) unsafe fn sync_page_button(&self) {
        self.advanced_caption();
        if !self.offer_opt_in_pending && (self.fixture || self.settings.anonymous_listings) {
            show(GetDlgItem(self.root, BCHECK), if !self.fixture{"Browser"}else if self.offer_window.is_some() {"Refresh"} else {"Search listings"});
        }
        let page = (self.cursor.is_some() || self.recovery.is_some()) && !self.price_advanced;
        show(self.c.more, match self.recovery {
            Some(Recovery { applied: true, .. }) => "Undo",
            Some(_) => "Broaden",
            None => "Next page",
        });
        ShowWindow(self.c.more, if page { SW_SHOWNA } else { SW_HIDE });
        EnableWindow(self.c.more, (page && self.market.is_none()) as i32);
    }

    pub(super) unsafe fn verify_sword(&mut self) -> anyhow::Result<()> {
        use anyhow::{ensure, Context};
        ensure!(self.fixture && self.can_relax_base() && !self.exact_base);
        self.command(PRESET_CLEAR, 0);
        for (id, floor) in [("equipment_filters.dps", "600"),
                            ("explicit.stat_1509134228", "150"),
                            ("explicit.stat_1940865751", "60")] {
            let index = self.filters.iter().position(|f| f.id == id).context("Sword criteria missing")?;
            let row = self.tooltip.iter().position(|r| r.index == Some(index)).context("Hidden sword criterion")?;
            self.toggle_tooltip(row, false);
            self.toggle_tooltip(row, true);
            show(self.c.range_min, floor);
            show(self.c.range_max, "");
            self.command(CLOSE_RANGE, 0);
        }
        SendMessageW(self.c.currency, CB_SETCURSEL, 1, 0);
        self.command(CURRENCY, CBN_SELCHANGE as usize);
        self.clear_offers(); // Switch from generic transport to the synthetic sword page.
        let q = self.current_query().map_err(anyhow::Error::msg)?;
        let filters = &q["query"]["filters"];
        ensure!(q["query"]["status"]["option"] == "securable");
        ensure!(filters["trade_filters"]["filters"]["price"]["option"] == "divine");
        ensure!(filters["equipment_filters"]["filters"]["dps"]["min"].as_f64() == Some(600.0), "DPS floor");
        let stats = q["query"]["stats"][0]["filters"].as_array().context("Physical mods missing")?;
        for (id, floor) in [("explicit.stat_1509134228", 150.0), ("explicit.stat_1940865751", 60.0)] {
            ensure!(stats.iter().any(|s| s["id"] == id && s["value"]["min"].as_f64() == Some(floor)
                && s["value"].get("max").is_none()), "Min-only criterion {id}");
        }
        ensure!(self.market.is_none(), "Typing must not submit requests");
        let listings = (0..8).map(|i| market::Listing {
            name: format!("Sample {} · Ancestral Sword", i + 1),
            price: [50., 55., 60., 72., 80., 82., 95., 100.][i],
            currency: "divine".into(),
            age: (chrono::Utc::now() - chrono::Duration::minutes(5 + 11 * i as i64)).to_rfc3339(),
            account: Some(format!("Seller{:02}", i + 1)),
            seller_state: Some(market::SellerState::Online),
            required_level: Some(65),
            total_dps: Some(632. + 15.8 * i as f64),
            details: vec![format!("Physical Damage: {}-{}", 300+i*5, 500+i*15),
                "Attacks per Second: 1.58".into(), "180% increased Physical Damage".into(),
                "Adds 50 to 70 Physical Damage".into()],
        }).collect();
        self.add_offer_page(market::Results {
            total: 8, available: 8, considered: 8, listings, ..Default::default()
        });
        self.set_mod_top(0);
        self.show_selected_offer(false);
        ensure!(window_text(self.c.details).contains("Adds 50 to 70 Physical Damage"));
        self.price_escape();
        ensure!(self.current_query().map_err(anyhow::Error::msg)? == q);
        self.verify_compact_geometry()
    }

    pub(super) unsafe fn verify_stack(&mut self) -> anyhow::Result<()> {
        use anyhow::ensure;
        ensure!(self.fixture);
        use windows_sys::Win32::UI::WindowsAndMessaging::WS_VISIBLE;
        for h in [self.c.fold, self.c.selected_count, GetDlgItem(self.root, ALL_MODS)] {
            ensure!(GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE == 0, "Empty mod list is not an action");
        }
        let original = std::mem::take(&mut self.book);
        let now = chrono::Utc::now();
        self.book.league = self.settings.league().into();
        self.book.source_at = Some(now);
        self.book.exchange(&json!({"core":{"primary":"chaos","rates":{}},
            "items":[{"id":"chance","name":"Orb of Chance"}],
            "lines":[{"id":"chance","primaryValue":2}]})).map_err(anyhow::Error::msg)?;
        self.update_price_reference();
        let summary = window_text(self.c.inspector_note);
        ensure!(summary.contains("7/20") && summary.contains("2.00 c each") && summary.contains("14.00 c total"),
            "Invalid price per unit or stack: {summary}");
        ensure!(self.current_query().map_err(anyhow::Error::msg)?["query"]["type"] == "Orb of Chance");
        ensure!(self.market.is_none() && self.offers.is_empty());
        self.book.source_at = Some(now - chrono::Duration::minutes(99));
        self.update_price_reference();
        ensure!(window_text(self.c.inspector_note).contains("No recent"));
        self.book.source_at = Some(now);
        self.book.league = "Other".into();
        self.update_price_reference();
        ensure!(window_text(self.c.inspector_note).contains("No recent"));
        self.book.league = self.settings.league().into();
        self.update_price_reference();
        self.book = original;
        Ok(())
    }

    pub(super) unsafe fn verify_lineage(&mut self, scene: &str) -> anyhow::Result<()> {
        use anyhow::ensure;
        use crate::{price_flow::{Decision, Request}, prices::{Book, LINEAGE_FEED, Refresh}};
        ensure!(self.fixture);
        let now = chrono::Utc::now();
        let league = self.settings.league().to_owned();
        let known = scene == "price-lineage";
        let unrelated = scene == "price-lineage-unrelated";
        let expected: Option<&[&str]> = if unrelated { None } else { Some(&[LINEAGE_FEED]) };
        ensure!(self.price_reference_feeds() == expected);
        let query_before = self.current_query().map_err(anyhow::Error::msg)?;
        if known { ensure!(query_before["query"]["type"] == "Doedre's Undoing", "{query_before}"); }
        let request = Request { league: league.clone(), feeds: vec![LINEAGE_FEED], manual: false };
        ensure!(self.pricing.request(&request, Instant::now()) == Decision::Start);
        self.update_price_reference();
        if !unrelated {
            ensure!(window_text(self.c.inspector_note) == "Checking poe.ninja Lineage prices…");
        }
        let mut fixture = Book { league: league.clone(), ..Book::default() };
        // A representative documented response and example values; the
        // window always labels this offline proof as Sample.
        let wire = json!({
            "core":{"primary":"divine","rates":{"chaos":27.36}},
            "items":[{"id":"sample-doedre","name":"Doedre's Undoing"},
                     {"id":"sample-morrigan","name":"Mórrigan's Insight"}],
            "lines":[{"id":"sample-doedre","primaryValue":2.64},
                     {"id":"sample-morrigan","primaryValue":9.8}]
        });
        crate::prices::apply_feed(&mut fixture, LINEAGE_FEED, 200, None, Some(&wire), now)
            .map_err(anyhow::Error::msg)?;
        let (tx, rx) = mpsc::channel();
        self.prices_update = Some(PriceJob { req: request, rx });
        tx.send(Refresh { book: fixture, updated: 1, retained: 0, failures: Vec::new() })?;
        self.receive_book();
        let persisted = self.store.book()?;
        ensure!(persisted.lineage_quote("Doedre's Undoing", &league, now) == Some(("2.64 div".into(), 0)),
            "A Lineage-only fetch must populate the exact same-league cache");
        let note = window_text(self.c.inspector_note);
        if known {
            ensure!(note.contains("Sample poe.ninja estimate ~2.64 div"), "{note}");
            self.book.feeds.get_mut(LINEAGE_FEED).unwrap().checked_at = Some(now - chrono::Duration::minutes(90));
            self.update_price_reference();
            ensure!(window_text(self.c.inspector_note) == "No exact recent poe.ninja Lineage estimate");
            self.book = persisted;
            self.book.league = "Another league".into();
            self.update_price_reference();
            ensure!(window_text(self.c.inspector_note) == "No exact recent poe.ninja Lineage estimate");
            self.book.league = league;
            self.update_price_reference();
            ensure!(window_text(self.c.inspector_note).contains("~2.64 div"));
        } else if unrelated {
            ensure!(!note.contains("poe.ninja") && self.price_reference_feeds().is_none(), "{note}");
        } else {
            ensure!(note == "No exact recent poe.ninja Lineage estimate", "{note}");
        }
        ensure!(self.mod_origin() >= 174 || unrelated);
        ensure!(self.offers.is_empty() && self.market.is_none());
        ensure!(self.current_query().map_err(anyhow::Error::msg)? == query_before);
        ensure!(window_text(self.c.estimate) == "SAMPLE LISTINGS");
        println!("Lineage venue: {scene}; {}; direct-search query and listings unchanged", window_text(self.c.inspector_note));
        self.verify_compact_geometry()
    }

    pub(super) unsafe fn verify_astramentis(&mut self) -> anyhow::Result<()> {
        use anyhow::{Context, ensure};
        ensure!(self.fixture);
        let checks = [
            ("implicit.stat_1379411836", 5., "Implicit"),
            ("explicit.stat_1379411836", 63., "Explicit"),
            ("pseudo.pseudo_total_attributes", 204., "204 total to Attributes"),
        ];
        for (id, exact, label) in checks {
            let index = self.filters.iter().position(|f| f.id == id).with_context(|| format!("Missing {id}"))?;
            ensure!(self.filters[index].roll == Some(exact));
            let row = self.tooltip.iter().position(|row| row.index == Some(index)).with_context(|| format!("Hidden {id}"))?;
            ensure!(self.tooltip[row].text.contains(label), "{:?}", self.tooltip[row].text);
            if !self.filters[index].enabled { self.toggle_tooltip(row, false); }
            let query = self.current_query().map_err(anyhow::Error::msg)?;
            ensure!(query["query"]["stats"][0]["filters"].as_array().is_some_and(|filters|
                filters.iter().any(|f| f["id"] == id && f["value"]["min"].as_f64() == Some(exact)
                    && f["value"].get("max").is_none())
                && !filters.iter().any(|f| f["id"] == "explicit.stat_2897413282")), "{query}");
        }
        let q = self.current_query().map_err(anyhow::Error::msg)?;
        ensure!(q["query"]["name"] == "Astramentis" && q["query"]["type"] == "Stellar Amulet", "{q}");
        ensure!(self.market.is_none() && !self.tooltip.iter().any(|r| r.index.is_none() && r.text.contains("+63")));
        println!("Astramentis exact native query: {q}");
        self.verify_compact_geometry()
    }

    pub(super) unsafe fn verify_unique_spirit_identity(&mut self, scene: &str) -> anyhow::Result<()> {
        use anyhow::{Context, ensure};
        ensure!(self.fixture);
        let (wanted, unwanted, value) = match scene {
            "price-unique-font-spirit" => ("explicit.stat_3984865854", "explicit.stat_1416406066", 45.),
            "price-unique-idol-spirit" => ("explicit.stat_1416406066", "explicit.stat_3984865854", 13.),
            _ => {
                ensure!(!self.filters.iter().any(|f| matches!(f.id.as_str(), "explicit.stat_3984865854" | "explicit.stat_1416406066")));
                ensure!(self.tooltip.iter().any(|r| r.index.is_none() && r.text.contains("increased Spirit")),
                    "Unknown proof must preserve the raw row");
                return self.verify_compact_geometry();
            }
        };
        let index = self.filters.iter().position(|f| f.id == wanted).with_context(|| format!("Missing {wanted}"))?;
        ensure!(self.filters[index].roll == Some(value));
        let row = self.tooltip.iter().position(|row| row.index == Some(index)).with_context(|| format!("Hidden {wanted}"))?;
        if !self.filters[index].enabled { self.toggle_tooltip(row, false); }
        let q = self.current_query().map_err(anyhow::Error::msg)?;
        let stats = q["query"]["stats"][0]["filters"].as_array().context("No filter query")?;
        ensure!(stats.iter().any(|m| m["id"] == wanted && m["value"]["min"].as_f64() == Some(value))
            && !stats.iter().any(|m| m["id"] == unwanted), "{q}");
        ensure!(self.market.is_none());
        println!("Verified scoped unique Spirit query: {q}");
        self.verify_compact_geometry()
    }

    pub(super) unsafe fn verify_snakepit(&mut self) -> anyhow::Result<()> {
        use anyhow::{ensure, Context};
        ensure!(self.fixture);
        for (id, caption, min) in [
            ("explicit.stat_3647242059", "Left ring slot: Projectiles from Spells cannot Chain", None),
            ("explicit.stat_1555918911", "Right ring slot: Projectiles from Spells Chain 1 times", Some(1.)),
        ] {
            let i = self.filters.iter().position(|f| f.id == id).with_context(|| format!("Missing {id}"))?;
            let row = self.tooltip.iter().position(|r| r.index == Some(i) && r.text.contains(caption))
                .with_context(|| format!("Preserve full slot caption {caption}"))?;
            if !self.filters[i].enabled { self.toggle_tooltip(row, false); }
            let q = self.current_query().map_err(anyhow::Error::msg)?;
            let stats = q["query"]["stats"][0]["filters"].as_array().context("No filter query")?;
            ensure!(stats.iter().any(|m| m["id"] == id && m["value"]["min"].as_f64() == min), "{q}");
        }
        let q = self.current_query().map_err(anyhow::Error::msg)?;
        println!("Verified Snakepit slot-specific query: {q}");
        self.verify_compact_geometry()
    }

    pub(super) unsafe fn verify_current_unique_proof(&mut self, scene: &str) -> anyhow::Result<()> {
        use anyhow::{ensure, Context};
        ensure!(self.fixture);
        let (wanted, min, fixed) = match scene {
            "price-unique-aegis" => ("explicit.stat_1574714713", 2., Some("over 4 seconds")),
            "price-unique-agnar" => ("explicit.stat_518292764", 7., None),
            "price-unique-aegis-unverified" => {
                ensure!(!self.filters.iter().any(|f| f.id == "explicit.stat_1574714713"));
                ensure!(self.tooltip.iter().any(|x| x.index.is_none()
                    && x.text.contains("over 7 seconds") && x.text.contains("Unverified")));
                return self.verify_compact_geometry();
            }
            _ => anyhow::bail!("Unknown unique proof scene"),
        };
        let i = self.filters.iter().position(|f| f.id == wanted)
            .with_context(|| format!("Missing verified current unique filter {wanted}"))?;
        ensure!(self.filters[i].roll == Some(min));
        let row = self.tooltip.iter().position(|r| r.index == Some(i) && fixed.is_none_or(|s| r.text.contains(s)))
            .context("Verified modifier missing on screen")?;
        if !self.filters[i].enabled { self.toggle_tooltip(row, false); }
        let q = self.current_query().map_err(anyhow::Error::msg)?;
        ensure!(q["query"]["stats"][0]["filters"].as_array().is_some_and(|filters|
            filters.iter().any(|f| f["id"] == wanted && f["value"]["min"].as_f64() == Some(min)
                && f["value"].get("max").is_none())), "{q}");
        ensure!(self.market.is_none());
        println!("Verified current unique proof ({scene}): {q}");
        self.verify_compact_geometry()
    }

    pub(super) unsafe fn verify_unique_browser_fallback(&mut self, scene: &str) -> anyhow::Result<()> {
        use anyhow::{ensure,Context};
        use market::UniqueIndex;
        let index = market::unique_index(&self.item);
        let fallback=GetDlgItem(self.root,NAME_BASE_TRADE);
        let search=GetDlgItem(self.root,BCHECK);
        let open=GetDlgItem(self.root,BOPEN);
        let shown=|h|GetWindowLongW(h,GWL_STYLE) as u32 & WS_VISIBLE != 0;
        ensure!(self.fixture);
        if scene == "price-unique-untradeable" {
            ensure!(index==UniqueIndex::Untradeable && !shown(fallback)
                && IsWindowEnabled(search)==0 && IsWindowEnabled(open)==0);
            ensure!(self.current_query().is_err() && self.unique_browser_link().is_err());
            let attempts=self.fixture_attempts;
            self.command(BCHECK,0);
            ensure!(self.fixture_attempts==attempts && self.market.is_none());
            return self.verify_compact_geometry();
        }
        let prior = if scene == "price-unique-new-exact-pair" {
            ensure!(index==UniqueIndex::Unverified && !shown(open) && IsWindowEnabled(search)==0);
            ensure!(self.current_query().is_err() && self.current_trade_link().is_err());
            let attempts=self.fixture_attempts;
            self.command(BCHECK,0);
            ensure!(self.fixture_attempts==attempts);
            None
        } else {
            ensure!(index==UniqueIndex::Indexed && shown(open));
            let id="explicit.stat_2905515354";
            let i=self.filters.iter().position(|f|f.id==id).context("Svalinn stat fixture unavailable")?;
            let row=self.tooltip.iter().position(|r|r.index==Some(i)).context("Svalinn stat omitted")?;
            if !self.filters[i].enabled { self.toggle_tooltip(row,false); }
            ensure!(self.tooltip.iter().any(|r|r.index.is_none()&&r.text.contains("unverified property")));
            ensure!(self.unique_index_note().is_some());
            Some(self.current_query().map_err(anyhow::Error::msg)?)
        };
        ensure!(shown(fallback) && IsWindowEnabled(fallback)!=0);
        SendMessageW(self.c.currency,CB_SETCURSEL,1,0);
        SendMessageW(self.c.listed,CB_SETCURSEL,1,0);
        let q = market::unique_browser_query(&self.item,self.listing_options()).map_err(anyhow::Error::msg)?;
        let base=match scene {
            "price-unique-runemastered-name-base"=>"Runemastered Crucible Tower Shield",
            "price-unique-new-exact-pair"=>"Unverified Tower Shield",
            _=>"Crucible Tower Shield",
        };
        ensure!(q["query"]["name"]=="Svalinn" && q["query"]["type"]==base);
        ensure!(q["query"]["stats"][0]["filters"].as_array().is_some_and(Vec::is_empty));
        ensure!(q["query"]["filters"]["trade_filters"]["filters"]["price"]["option"]=="divine"
            && q["query"]["filters"]["trade_filters"]["filters"]["indexed"]["option"]=="1day");
        let before_link=self.current_trade_link().ok();
        let attempts=self.fixture_attempts;
        let url=self.unique_browser_link().map_err(anyhow::Error::msg)?;
        ensure!(url.starts_with("https://pathofexile2.com/trade/search/poe2/"));
        self.command(NAME_BASE_TRADE,0); // Native command path, no ShellExecute in fixture.
        ensure!(self.market.is_none() && self.fixture_attempts==attempts);
        ensure!(window_text(self.c.status).contains("browser not opened"));
        ensure!(before_link==self.current_trade_link().ok(), "Fallback changed the filtered browser link");
        if let Some(prior)=prior {
            let current=self.current_query().map_err(anyhow::Error::msg)?;
            ensure!(prior["query"]["stats"]==current["query"]["stats"] && current["query"]["type"]==base);
            ensure!(url!=self.current_trade_link().map_err(anyhow::Error::msg)?);
        }
        println!("Verified namesake-safe browser fallback ({scene}): {q}");
        self.verify_compact_geometry()
    }

    pub(super) unsafe fn verify_penance_mods(&mut self) -> anyhow::Result<()> {
        use anyhow::{ensure,Context};
        ensure!(self.fixture && market::unique_index(&self.item)==market::UniqueIndex::Indexed);
        let expected=[
            ("explicit.stat_1509134228",Some(275.)),
            ("explicit.stat_3759663284",Some(40.)),
            ("explicit.stat_210067635",Some(-25.)),
            ("explicit.stat_3379340589",Some(12.)),
            ("explicit.stat_1482706356",None),
            ("explicit.stat_2256799691",Some(1.)),
        ];
        for (id,roll) in expected {
            let i=self.filters.iter().position(|f|f.id==id).with_context(|| format!("Missing Penance {id}"))?;
            ensure!(self.filters[i].roll==roll, "Wrong Penance {id} roll {:?}", self.filters[i].roll);
            let row=self.tooltip.iter().position(|l|l.index==Some(i)).context("Missing native row")?;
            if !self.filters[i].enabled { self.toggle_tooltip(row,false); }
        }
        let q=self.current_query().map_err(anyhow::Error::msg)?;
        let active=q["query"]["stats"][0]["filters"].as_array().context("No Penance query")?;
        for (id,roll) in expected {
            ensure!(active.iter().any(|f|f["id"]==id && f["value"]["min"].as_f64()==roll),"{q}");
        }
        ensure!(active.len()==expected.len() && !active.iter().any(|f|f["id"]=="explicit.stat_681332047"));
        println!("Penance verified exact own-mod browser query: {q}");
        self.verify_compact_geometry()
    }

    pub(super) unsafe fn verify_svalinn(&mut self) -> anyhow::Result<()> {
        use anyhow::{Context, ensure};
        ensure!(self.fixture);
        let row = self.tooltip.iter().position(|row| row.text.contains("Blocked Hits")).context("Missing Svalinn row")?;
        let index = self.tooltip[row].index.context("No Svalinn edit index")?;
        if !self.filters[index].enabled { self.toggle_tooltip(row, false); }
        let q = self.current_query().map_err(anyhow::Error::msg)?;
        let mods = q["query"]["stats"][0]["filters"].as_array().context("No selected mods")?;
        ensure!(mods.iter().any(|m| m["id"] == self.filters[index].id && m["value"]["min"].is_null()
            && m["value"]["max"].as_f64()==Some(2.0)), "Svalinn must allow 2% or lower");
        ensure!(self.range_edit.is_none() && self.market.is_none(), "Row toggling must not open range or submit");
        Ok(())
    }

    pub(super) unsafe fn verify_price_recovery(&mut self) -> anyhow::Result<()> {
        use anyhow::ensure;
        ensure!(self.fixture);
        let query = |app: &Self| app.current_query().map_err(anyhow::Error::msg);
        let empty = |app: &mut Self| {
            app.clear_offers();
            app.add_offer_page(market::Results::default());
        };
        for failure in [market::MarketError::Blocked, market::MarketError::Wait(30),
            market::MarketError::Network, market::MarketError::TooComplex] {
            self.clear_offers();
            let (tx, rx) = mpsc::channel();
            self.market = Some(rx);
            self.mark_offer_progress(false);
            ensure!(window_text(self.c.offer_status) == "Searching…");
            tx.send(Err(failure)).unwrap();
            self.add_listing_results();
            ensure!(self.market.is_none() && self.recovery.is_none()
                && window_text(self.c.offer_status) == "Search unavailable");
        }
        for expected in ["Clear the limit", "Include all currencies", "Remove:"] {
            let before = query(self)?;
            empty(self);
            ensure!(window_text(self.c.no_offers).contains(expected), "Missing {expected}: {}", window_text(self.c.no_offers));
            ensure!(window_text(self.c.more) == "Broaden");
            self.command(MORE_OFFERS, 0);
            let after = query(self)?;
            ensure!(before != after && before["query"]["status"] == after["query"]["status"]);
            ensure!(self.market.is_none() && self.offers.is_empty() && window_text(self.c.more) == "Undo");
            self.command(MORE_OFFERS, 0);
            ensure!(query(self)? == before && self.market.is_none() && self.recovery.is_none());
            empty(self);
            self.command(MORE_OFFERS, 0);
        }
        let consent = self.settings.anonymous_listings;
        self.settings.anonymous_listings = true;
        self.command(PRICE_ORDER, 0);
        ensure!(!self.offers.is_empty(), "Sorting must query the current filters");
        self.clear_offers();
        let sorted = query(self)?;
        ensure!(sorted["sort"]["price"] == "desc" && self.market.is_none());
        self.settings.anonymous_listings = false;
        ensure!(self.price_accelerator(false) && self.offers.is_empty() && !self.settings.anonymous_listings);
        self.settings.anonymous_listings = true;
        ensure!(self.price_accelerator(true) && self.offers.is_empty());
        ensure!(self.price_accelerator(false) && !self.offers.is_empty());
        self.settings.anonymous_listings = consent;
        self.command(UI_MODE, 0);
        self.tray_action(tray::LAST_PRICE);
        ensure!(matches!(self.mode, Mode::Price) && self.offers.is_empty() && self.cursor.is_none()
            && self.market.is_none() && query(self)? == sorted, "Last Price Check must restore filters but not stale asks");
        self.verify_compact_geometry()?;
        self.command(PRESET_CLEAR, 0);
        empty(self);
        ensure!(self.recovery.is_none(), "No meaningless zero-mod rare search");
        self.item_view(market::item(SVALINN_SAMPLE).map_err(anyhow::Error::msg)?, SVALINN_SAMPLE);
        self.verify_svalinn()?;
        empty(self);
        ensure!(self.recovery.is_none(), "Never loosen the only selected mod");
        Ok(())
    }

    pub(super) unsafe fn long_offer_fixture(&mut self, scrolled: bool) -> anyhow::Result<()> {
        anyhow::ensure!(self.fixture);
        self.clear_offers();
        let combo = GetDlgItem(self.root, CURRENCY);
        SendMessageW(combo, CB_SETCURSEL, 2, 0);
        let options = self.listing_options();
        anyhow::ensure!(matches!(options.currency, market::ListingCurrency::Exalted));
        let source = (0..22)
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
                ].into_iter().chain((0..45).map(|i|format!("Scroll proof text {}", i+1))).collect(),
            })
            .collect::<Vec<_>>();
        self.add_offer_page(market::Results {
            total: 22,
            available: 22,
            considered: 22,
            listings: source,
            ..Default::default()
        });
        let list = self.c.table;
        anyhow::ensure!(SendMessageW(list, LB_GETCOUNT, 0, 0) == 22);
        if scrolled {
            let track=GetDlgItem(self.root,MARKET_TRACK);
            let mut tr:RECT=std::mem::zeroed();
            anyhow::ensure!(GetClientRect(track,&mut tr)!=0 && tr.bottom>20);
            let at=((tr.bottom-2) as isize)<<16|2;
            SendMessageW(track,WM_LBUTTONDOWN,1,at);
            SendMessageW(track,WM_LBUTTONUP,0,at);
            let mut event:MSG=std::mem::zeroed();
            let mut dispatched=0;
            while PeekMessageW(&mut event,self.root,MARKET_SCROLL,MARKET_SCROLL,PM_REMOVE)!=0 {
                anyhow::ensure!(event.lParam==track as LPARAM);
                // The isolated fixture holds App; use precisely the handler
                // that the production message loop dispatches.
                self.market_track_scroll(event.wParam,track);
                dispatched+=1;
            }
            // The enclosing render proof reveals the window later; test the
            // track's dispatch now and the wheel in the visible fixture.
            anyhow::ensure!(dispatched==2 && SendMessageW(list,LB_GETTOPINDEX,0,0)>0,"Offer track lost pointer input");
            SendMessageW(list,LB_SETTOPINDEX,0,0);
        }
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
            SendMessageW(list, LB_GETCOUNT, 0, 0) == 22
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
                if y >= bounds.bottom || y<bounds.top {
                    return 0;
                }
                let m = if x >= r.right - theme::price_scale_px(37) {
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
unsafe extern "system" fn price_sort_click(
    h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(price_sort_click), id);
    } else if msg == WM_LBUTTONUP {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let x = (lp as i16 as i32) * 400 / r.right.max(1);
        let command = match x {
            0..100 => PRICE_ORDER,
            100..149 => METRIC_ORDER,
            149..206 => QUALITY_ORDER,
            313..400 => LISTED_ORDER,
            _ => return 0,
        };
        PostMessageW(GetParent(h), WM_COMMAND, command as usize, h as LPARAM);
        return 0;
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
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
            let mut rect: RECT = std::mem::zeroed();
            GetClientRect(h, &mut rect);
            let hit = if (0..rect.right * 27 / 400).contains(&(lp as i16 as i32)) {
                super::offer_peek::offer_at(h, lp)
            } else { None };
            PostMessageW(GetParent(h), OFFER_HOVER, hit.unwrap_or(usize::MAX), h as LPARAM);
        }
        0x02A3 | WM_MOUSEWHEEL | WM_VSCROLL | WM_KEYDOWN if msg != WM_KEYDOWN || (wp != VK_RETURN as usize && wp != VK_SPACE as usize) => {
            PostMessageW(GetParent(h), OFFER_HOVER, usize::MAX, h as LPARAM);
        }
        WM_LBUTTONUP => {
            if let Some(hit) = super::offer_peek::offer_at(h, lp) {
                PostMessageW(GetParent(h), OFFER_PREVIEW, hit, h as LPARAM);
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

pub(super) const ORO_SAMPLE: &str = "Item Class: Two Hand Swords\nRarity: Unique\nOro's Sacrifice\nTwilight Longsword\n--------\nFire Damage: 259-357\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.46\n--------\nRequires Level: 54\nRune Sockets: 1\nItem Level: 79\n--------\nGrants Skill: Level 18 Infernal Step\nBejewelled\n--------\nNo Physical Damage\nAdds 259 to 357 Fire Damage\n17% increased Attack Speed\nHits with this Weapon always Ignite targets that are on Full Life\nGain 12% of Damage as Extra Fire Damage per Sacrificial Flame\nGain 1 Frenzy Charge every 1 second while at maximum Sacrificial Flame\nNot Cultivated Vaal Unique\nModifiable";

impl App {
    pub(super) unsafe fn unidentified_diamond_fixture(&mut self) -> anyhow::Result<()> {
        anyhow::ensure!(self.unique_candidates().len() >= 8);
        let q = self.current_query().map_err(anyhow::Error::msg)?;
        anyhow::ensure!(q["query"]["filters"]["misc_filters"]["filters"]["identified"].is_null());
        self.command(IDENTIFICATION, 0);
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
        let asp = self.tooltip.iter().position(|m|m.index.is_some_and(|i|
            self.filters[i].id=="explicit.stat_210067635" && self.filters[i].roll==Some(17.)))
            .ok_or_else(|| anyhow::anyhow!("Local attack speed not filterable"))?;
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
                .find(|v| v["id"] == "explicit.stat_709508406")
                .map(|v| v["value"].clone())
        };
        let e = stat(&exact).ok_or_else(|| anyhow::anyhow!("Expected exact fire affix"))?;
        anyhow::ensure!(
            e["min"].as_f64() == Some(308.0) && e["max"].is_null(),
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
                .is_some_and(|f| f.iter().any(|v| v["id"] == "explicit.stat_210067635"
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
        self.clear_offers(); // The following custom fixture provides named sword offers.
        anyhow::ensure!(matches!(
            self.listing_options().currency,
            market::ListingCurrency::Exalted
        ));
        if opened {
            let mut items = Vec::new();
            for i in 0..8 {
                items.push(market::Listing {
                    name: "Oro's Sacrifice · Twilight Longsword".into(),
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
                        "Grants Skill: Level 18 Infernal Step".into(),
                        "Hits with this Weapon always Ignite targets that are on Full Life".into(),
                        "Gain 12% of Damage as Extra Fire Damage per Sacrificial Flame".into(),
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
            ensure!(height == (now..now+expected_rows).map(|i|a.sp(a.row_size(i))).sum::<i32>());
            ensure!(now + expected_rows <= count);
            for i in now..now + expected_rows {
                ensure!(
                    SendMessageW(list, LB_GETITEMRECT, i, &mut r as *mut RECT as isize)
                        != LB_ERR as isize
                );
                ensure!(r.top >= 0 && r.bottom <= height);
                ensure!(!a.tooltip[i].text.is_empty() && (a.tooltip[i].index.is_some()
                    || [" · Not searchable"," · No verified trade stat"," · Ambiguous trade stat"," · Item class needed",
                        " · Unverified local/global stat"," · Duplicate trade ID"," · Unknown modifier source"]
                        .iter().any(|r|a.tooltip[i].text.ends_with(*r))));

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
    // Hidden cards now deliberately stay outside the wheel viewport until
    // Show Hidden Mods is chosen. Exercise the expanded list in that state.
    APP.with(|a| {
        let mut slot=a.borrow_mut();
        let g=slot.as_mut().unwrap();
        if g.tooltip.len()>g.compact_count() {g.expand_mods();}
    });
    let rows = APP.with(|a| a.borrow().as_ref().unwrap().mod_visible_count());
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
    inspect(n-rows,rows)?;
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
    let changed_rows = APP.with(|a| {
        let a=a.borrow();
        let g=a.as_ref().unwrap();
        g.mod_visible_count()
    });
    // The Show/Collapse control intentionally returns to the first row.
    // Count the real height-budgeted full rows, not the theoretical cap.
    inspect(0, changed_rows)?;
    let scroll_limit=n-changed_rows;
    wheel(-120)?;
    inspect(scroll_limit.min(2),changed_rows)?;
    wheel(120)?;
    inspect(0,changed_rows)?;
    let expanded=rows.max(changed_rows);
    ensure!(
        SendMessageW(offer_control, LB_GETCOUNT, 0, 0) == offer_count,
        "Changing visible mods must not discard loaded offers"
    );
    println!(
        "Real repeated mod wheel/keyboard at both bounds, {} checked mod rows, {} expanded rows, aligned range rail and signed values verified",
        n, expanded
    );
    Ok(())
}

fn is_single_attribute(raw: &str)->bool {
    let low=clean_mod_caption(raw).to_ascii_lowercase();
    ["to strength","to dexterity","to intelligence"].iter().any(|suffix|low.ends_with(suffix) && !low.contains(" per ") && !low.contains("increased"))
}
fn clean_mod_caption(text:&str)->String {
    let mut out=String::with_capacity(text.len());
    let mut rest=text;
    while let Some((a,b))=rest.split_once('(') {
        let Some((between,tail))=b.split_once(')') else {break;};
        if matches!(between,"augmented"|"rune"|"implicit"|"fractured") {
            out.push_str(a.trim_end());
        } else if between.contains('-') && between.chars().all(|c| c.is_ascii_digit()||c=='.'||c=='-'||c==' '){
            out.push_str(a);
        } else {
            out.push_str(a); out.push('(');out.push_str(between);out.push(')');
        }
        rest=tail;
    }
    out.push_str(rest);
    out.trim().to_owned()
}

unsafe extern "system" fn track_input(h:HWND,msg:u32,wp:WPARAM,lp:LPARAM,id:usize,_:usize)->LRESULT {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture,SetCapture,ReleaseCapture};
    if msg==WM_NCDESTROY {RemoveWindowSubclass(h,Some(track_input),id);}
    if msg==WM_PAINT || msg==WM_PRINTCLIENT || msg==WM_ERASEBKGND {
        if msg==WM_PAINT {
            let mut ps:PAINTSTRUCT=std::mem::zeroed();
            BeginPaint(h,&mut ps);EndPaint(h,&ps);
        }
        return 1; // Painted by the shared ledger underlay.
    }
    if matches!(msg,WM_LBUTTONDOWN|WM_LBUTTONUP) || (msg==WM_MOUSEMOVE && GetCapture()==h) {
        if msg==WM_LBUTTONDOWN{SetCapture(h);}
        let mut r:RECT=std::mem::zeroed();
        GetClientRect(h,&mut r);
        let y=(lp>>16) as i16 as i32;
        let unit=(10000*y.clamp(0,r.bottom.max(1))/r.bottom.max(1)) as usize;
        PostMessageW(GetParent(h),MARKET_SCROLL,unit,h as LPARAM);
        if msg==WM_LBUTTONUP{ReleaseCapture();}
        return 0;
    }
    DefSubclassProc(h,msg,wp,lp)
}
impl App {
    pub(super) unsafe fn market_track_scroll(&mut self,p:usize,h:HWND) {
        if h!=GetDlgItem(self.root,MARKET_TRACK) || GetWindowLongW(h,GWL_STYLE) as u32 & WS_VISIBLE == 0{return;}
        let mut ledger:RECT=std::mem::zeroed();
        GetClientRect(self.c.table,&mut ledger);
        let slots=(ledger.bottom/self.sp(compact::OFFER_H).max(1)) as usize;
        let max=self.offer_rows.len().saturating_sub(slots);
        let next=(p.min(10000)*max+5000)/10000;
        SendMessageW(self.c.table,LB_SETTOPINDEX,next,0);
        self.hide_offer_peek();
        InvalidateRect(self.root,null(),0);
    }
}

fn numeric_property(id:&str)->bool {
    ["type_filters.","equipment_filters.","req_filters.","map_filters.","misc_filters."]
        .iter().any(|section| id.starts_with(section)) && !id.contains(':')
}
