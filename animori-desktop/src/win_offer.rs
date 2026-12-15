//! Non-activating comparison owned solely by the Evaluate window. The eye
//! previews the existing row, never touches selection or issues a request.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::evaluate;

pub(super) unsafe fn offer_at(table: HWND, lp: LPARAM) -> Option<usize> {
    let raw = SendMessageW(table, LB_ITEMFROMPOINT, 0, lp) as usize;
    if raw >> 16 != 0 {
        return None;
    }
    let mut rect: RECT = std::mem::zeroed();
    if SendMessageW(table, LB_GETITEMRECT, raw, &mut rect as *mut _ as LPARAM) == LB_ERR as isize {
        return None;
    }
    // LB_ITEMFROMPOINT returns the *nearest* item in an empty section.
    (rect.top..rect.bottom)
        .contains(&((lp >> 16) as i16 as i32))
        .then_some(raw)
}

// Prefer outside the offer window; a narrow monitor may require a
// pass-through overlap. Keep the hovered eye and its click path exposed.
fn peek_rect(work: RECT, root: RECT, eye: POINT, width: i32, height: i32, gap: i32) -> RECT {
    let right = root.right + gap;
    let left = root.left - width - gap;
    let x = if right + width <= work.right {
        right
    } else if left >= work.left {
        left
    } else if eye.x + gap + width <= work.right {
        eye.x + gap
    } else if eye.x - gap - width >= work.left {
        eye.x - gap - width
    } else {
        (eye.x + gap).clamp(work.left, work.right - width)
    };
    let mut y = (eye.y - gap).clamp(work.top, work.bottom - height);
    if x <= eye.x && eye.x < x + width {
        if eye.y - gap - height >= work.top {
            y = eye.y - gap - height;
        } else if eye.y + gap + height <= work.bottom {
            y = eye.y + gap;
        }
    }
    RECT {
        left: x,
        right: x + width,
        top: y,
        bottom: y + height,
    }
}

const PEEK_SUBCLASS: usize = 833;
const PEEK_STATE_PROP: [u16; 17] = [
    65, 110, 105, 109, 111, 114, 105, 80, 101, 101, 107, 83, 116, 97, 116, 101, 0
]; // AnimoriPeekState

#[derive(Default)]
struct PeekCard {
    pinned: bool,
    dpi: f64,
    compare_rarity: String,
    matched: Vec<usize>,
    detail_lines: Vec<(usize, usize)>,
    scroll: i32,
    scroll_max: i32,
}

unsafe fn peek_state(h: HWND) -> Option<*mut PeekCard> {
    // GetWindowSubclass is absent in some common-controls deployments
    // without the v6 manifest; a private Win32 property is available there too.
    let data = GetPropW(h, PEEK_STATE_PROP.as_ptr()) as *mut PeekCard;
    (!data.is_null()).then_some(data)
}

fn selected_details(listing: &market::Listing, active: &[&str]) -> Vec<usize> {
    let mut group = "";
    let mut resolved = Vec::new();
    for (i, line) in listing.details.iter().enumerate() {
        if group_heading(line) {
            group = line;
        } else if let Some(id) = market::listing_mod_trade_id(group, line)
            && active.contains(&id.as_str())
        {
            resolved.push((i, id));
        }
    }
    resolved
        .iter()
        .filter_map(|(i, id)| {
            (resolved.iter().filter(|(_, other)| other == id).count() == 1).then_some(*i)
        })
        .collect()
}

impl App {
    pub(super) fn comparable_prices(&self) -> Option<Vec<f64>> {
        evaluate::normalized(&self.book, &self.offers, self.settings.league())
    }

    pub(super) unsafe fn hide_offer_peek(&mut self) {
        if let Some((popup, _)) = self.offer_peek.take()
            && GetWindow(popup, GW_OWNER) == self.root
        {
            DestroyWindow(popup);
        }
    }

    pub(super) unsafe fn comparison_pinned(&self) -> bool {
        self.offer_peek
            .and_then(|(h, _)| peek_state(h))
            .is_some_and(|state| (*state).pinned)
    }

    pub(super) unsafe fn comparison_matches(&self) -> Vec<String> {
        let Some((h, _)) = self.offer_peek else {
            return Vec::new();
        };
        let Some(state) = peek_state(h) else {
            return Vec::new();
        };
        let text = window_text(h);
        text.lines()
            .enumerate()
            .filter(|(i, _)| (*state).matched.contains(i))
            .map(|(_, row)| row.to_owned())
            .collect()
    }

    // A change of selected filters updates verified accents in place and
    // preserves a pinned card's scroll. It never touches the market.
    pub(super) unsafe fn refresh_comparison_matches(&mut self) {
        let Some((h, i)) = self.offer_peek else {
            return;
        };
        let Some(state) = peek_state(h) else { return };
        let Some(listing) = self
            .offer_rows
            .get(i)
            .and_then(|r| self.offers.get(r.offer))
        else {
            self.hide_offer_peek();
            return;
        };
        let active: Vec<_> = self
            .filters
            .iter()
            .filter(|f| f.enabled)
            .map(|f| f.id.as_str())
            .collect();
        let selected = selected_details(listing, &active);
        let next: Vec<_> = (*state)
            .detail_lines
            .iter()
            .filter_map(|(detail, body)| selected.contains(detail).then_some(*body))
            .collect();
        if next != (*state).matched {
            (*state).matched = next;
            InvalidateRect(h, null(), 0);
        }
    }

    pub(super) unsafe fn peek_offer(&mut self, index: usize) {
        if self
            .offer_peek
            .is_some_and(|(h, i)| peek_state(h).is_some_and(|state| (*state).pinned || i == index))
        {
            return;
        }
        self.build_peek(index, false);
    }

    pub(super) unsafe fn close_pinned_offer(&mut self) -> bool {
        if self
            .offer_peek
            .is_some_and(|(h, _)| peek_state(h).is_some_and(|s| (*s).pinned))
        {
            self.hide_offer_peek();
            return true;
        }
        false
    }

    pub(super) unsafe fn pin_offer(&mut self, index: usize) -> bool {
        if self
            .offer_peek
            .is_some_and(|(h, i)| i == index && peek_state(h).is_some_and(|s| (*s).pinned))
        {
            self.hide_offer_peek();
            return true;
        }
        self.build_peek(index, true);
        self.offer_peek
            .is_some_and(|(h, i)| i == index && peek_state(h).is_some_and(|s| (*s).pinned))
    }

    unsafe fn build_peek(&mut self, index: usize, pinned: bool) {
        self.hide_offer_peek();
        if self.full_offer.is_some()
            || self.price_advanced
            || self.showing_raw
            || self.showing_criteria
            || (!self.fixture && (!self.price_presented || IsWindowVisible(self.c.table) == 0))
        {
            return;
        }
        let Some(row) = self.offer_rows.get(index) else {
            return;
        };
        let Some(item) = self.offers.get(row.offer) else {
            return;
        };
        let rarity = market::listing_rarity(item).unwrap_or("Unknown");
        let mut body = vec![
            item.name.clone(),
            format!(
                "{} {}   /   {}",
                item.price,
                item.currency,
                if self.fixture {
                    "Sample listed ask"
                } else {
                    "Listed ask"
                }
            ),
        ];
        if let Some(prices) = self.comparable_prices()
            && let Some(unit) = evaluate::common_value(&self.offers, &prices, row.offer)
        {
            body.push(format!("{}   /   poe.ninja, recent rate", unit));
        }
        // Mirror the inspected item's scan order. Grouped requirements
        // and sockets remain readable without taking a line per attribute.
        let mut placed = vec![false; item.details.len()];
        if market::listing_rarity(item).is_some() && !placed.is_empty() {
            placed[0] = true;
        }
        let mut push_property = |body: &mut Vec<String>, key: &str| {
            if let Some((i, line)) = item.details.iter().enumerate()
                .find(|(_, s)| s.get(..key.len()).is_some_and(|part| part.eq_ignore_ascii_case(key)))
            {
                body.push(format!("{key}{}", &line[key.len()..]));
                placed[i] = true;
            }
        };
        push_property(&mut body, "Item Level:");
        push_property(&mut body, "Base type:");
        // Requirements and socketed items are encoded as named groups.
        let mut take_group = |heading: &str, should_take: fn(&str) -> bool| {
            let Some(from) = item.details.iter().position(|s| s == heading) else { return Vec::new(); };
            let mut values = Vec::new();
            for (i, line) in item.details.iter().enumerate().skip(from + 1) {
                if !should_take(line) || values.len() == 6 { break; }
                values.push(line.as_str());
                placed[i] = true;
            }
            if !values.is_empty() { placed[from] = true; }
            values
        };
        let req = take_group("Requirements:", |s| {
            ["Requires Level:","Str:","Dex:","Int:"].iter().any(|p| s.starts_with(p))
        });
        if !req.is_empty() {
            body.push(req.join("  ·  "));
        } else if let Some(level)=item.required_level
            && !item.details.iter().any(|s|s.starts_with("Requires Level:"))
        {
            body.push(format!("Requires Level: {level}"));
        }
        if let Some((i,sockets))=item.details.iter().enumerate().find(|(_,s)|
            s.starts_with("Rune Sockets:")||s.starts_with("Sockets:"))
        {
            body.push(sockets.clone());
            placed[i] = true;
        }
        if let Some((i,quality))=item.details.iter().enumerate().find(|(_,s)|s.starts_with("Quality:")) {
            body.push(quality.clone());
            placed[i] = true;
        }
        if let Some(dps) = item.total_dps {
            body.push(format!("Total DPS: {dps:.2}"));
        }
        if let Some(pdps) = market::listing_physical_dps(item) {
            body.push(format!("Physical DPS: {pdps:.2}"));
        }
        let active: Vec<&str> = self
            .filters
            .iter()
            .filter(|f| f.enabled)
            .map(|f| f.id.as_str())
            .collect();
        let details = selected_details(item, &active);
        let mut matched = Vec::new();
        let mut detail_lines = Vec::new();
        for (i, line) in item.details.iter().enumerate() {
            if placed[i] { continue; }
            if details.contains(&i) {
                matched.push(body.len());
            }
            detail_lines.push((i, body.len()));
            body.push(line.clone());
        }
        if item.details.is_empty() {
            body.push("Modifier details not supplied by trade.".into());
        }
        let text = body.join("\n");
        let mut state = PeekCard {
            pinned,
            dpi: self.dpi,
            compare_rarity: rarity.into(),
            matched,
            detail_lines,
            ..PeekCard::default()
        };
        let Some(root) = crate::window_surface::root_rect(self.root) else {
            return;
        };
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(
            MonitorFromWindow(self.root, MONITOR_DEFAULTTONEAREST),
            &mut mi,
        ) == 0
        {
            return;
        }
        let work = self.price_work_area.unwrap_or(mi.rcWork);
        let gap = self.sp(14);
        let mut row_rect: RECT = std::mem::zeroed();
        if SendMessageW(
            self.c.table,
            LB_GETITEMRECT,
            index,
            &mut row_rect as *mut _ as LPARAM,
        ) == LB_ERR as isize
        {
            return;
        }
        let mut eye = POINT {
            x: self.sp(14),
            y: (row_rect.top + row_rect.bottom) / 2,
        };
        if ClientToScreen(self.c.table, &mut eye) == 0 {
            return;
        }
        let available_width = work.right - work.left;
        let available_height = work.bottom - work.top;
        if available_width < self.sp(155) || available_height < self.sp(90) {
            return;
        }
        let preferred = self.sp(360).min(available_width);
        let side = (work.right - root.right - gap).max(root.left - work.left - gap);
        let width = if side >= self.sp(260) {
            preferred.min(side)
        } else {
            // Reserve enough lateral space around the eye whenever possible.
            let eye_side = (work.right - eye.x - gap).max(eye.x - work.left - gap);
            if eye_side >= self.sp(220) {
                preferred.min(eye_side)
            } else {
                preferred
            }
        };
        let dc = GetDC(self.root);
        if dc.is_null() {
            return;
        }
        let natural = paint_card(dc, width, &text, &mut state, None);
        ReleaseDC(self.root, dc);
        let height = natural.max(self.sp(105)).min(available_height);
        let mut surface = peek_rect(work, root, eye, width, height, gap);
        // When truly adjacent, top-align as a second item card alongside the
        // evaluated item. Only the narrow-viewport fallback stays row-anchored.
        if surface.left >= root.right || surface.right <= root.left {
            surface.top = (root.top + self.sp(40)).clamp(work.top, work.bottom - height);
            surface.bottom = surface.top + height;
        }
        let popup = CreateWindowExW(
            WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW
                | WS_EX_TOPMOST
                | if pinned { 0 } else { WS_EX_TRANSPARENT },
            w("STATIC").as_ptr(),
            w(&text).as_ptr(),
            WS_POPUP | 0x80,
            surface.left,
            surface.top,
            width,
            height,
            self.root,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if popup.is_null() {
            return;
        }
        let raw = Box::into_raw(Box::new(state));
        if SetPropW(popup, PEEK_STATE_PROP.as_ptr(), raw.cast()) == 0 {
            drop(Box::from_raw(raw));
            DestroyWindow(popup);
            return;
        }
        if SetWindowSubclass(popup, Some(peek_proc), PEEK_SUBCLASS, raw as usize) == 0 {
            RemovePropW(popup, PEEK_STATE_PROP.as_ptr());
            drop(Box::from_raw(raw));
            DestroyWindow(popup);
            return;
        }
        self.offer_peek = Some((popup, index));
        if !self.fixture {
            ShowWindow(popup, SW_SHOWNOACTIVATE);
        }
    }

    pub(super) unsafe fn verify_hover(&mut self, keep: bool) -> anyhow::Result<()> {
        use anyhow::ensure;
        ensure!(self.fixture && self.offers.len() == 8);
        let original = self.current_query().map_err(anyhow::Error::msg)?;
        let before = SendMessageW(self.c.table, LB_GETCURSEL, 0, 0);
        let top = SendMessageW(self.c.table, LB_GETTOPINDEX, 0, 0);
        let mut event: MSG = std::mem::zeroed();
        for i in [0, 2] {
            let lp = (((self.sp(crate::compact_price::OFFER_H) * i + self.sp(12)) as isize) << 16)
                | self.sp(15) as isize;
            SendMessageW(self.c.table, WM_MOUSEMOVE, 0, lp);
            ensure!(PeekMessageW(&mut event, self.root, OFFER_HOVER, OFFER_HOVER, PM_REMOVE) != 0);
            ensure!(event.wParam == i as usize && event.lParam == self.c.table as LPARAM);
            self.peek_offer(event.wParam);
            let (popup, _) = self
                .offer_peek
                .ok_or_else(|| anyhow::anyhow!("Missing popup"))?;
            ensure!(window_text(popup).contains(&format!("Sample {}", i + 1)));
            ensure!(window_text(popup).contains("Adds 50 to 70 Physical Damage"));
            ensure!(GetWindowLongW(popup, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE != 0);
            let root = crate::window_surface::root_rect(self.root).unwrap();
            let tip = crate::window_surface::root_rect(popup).unwrap();
            ensure!(tip.left >= root.right || tip.right <= root.left);
        }
        ensure!(
            self.current_query().map_err(anyhow::Error::msg)? == original
                && SendMessageW(self.c.table, LB_GETCURSEL, 0, 0) == before
                && SendMessageW(self.c.table, LB_GETTOPINDEX, 0, 0) == top
                && self.full_offer.is_none()
                && self.market.is_none()
        );
        if !keep {
            ensure!(self.pin_offer(2));
            let pinned = self.offer_peek.unwrap().0;
            self.peek_offer(usize::MAX);
            self.peek_offer(0);
            ensure!(
                self.offer_peek == Some((pinned, 2))
                    && GetWindowLongW(pinned, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT == 0
            );
            ensure!(self.close_pinned_offer() && self.offer_peek.is_none());
            self.peek_offer(2);
            let sample =
                "Wrapped affix with deliberately long text and multiple words ".repeat(150);
            let surface = self.offer_peek.unwrap().0;
            let dc = GetDC(surface);
            ensure!(!dc.is_null());
            let mut sample_card = PeekCard {
                dpi: self.dpi,
                ..Default::default()
            };
            let single = paint_card(dc, self.sp(300), "Item\n1 exalted", &mut sample_card, None);
            let long = paint_card(
                dc,
                self.sp(300),
                &format!("Item\nExplicit:\n{sample}"),
                &mut sample_card,
                None,
            );
            ReleaseDC(surface, dc);
            ensure!(long > single + self.sp(300));
            SendMessageW(self.c.table, 0x02A3, 0, 0);
            ensure!(PeekMessageW(&mut event, self.root, OFFER_HOVER, OFFER_HOVER, PM_REMOVE) != 0);
            self.peek_offer(event.wParam);
            ensure!(self.offer_peek.is_none());
        }
        Ok(())
    }
    /// Starts at the production item parser and uses the command handlers,
    /// real HWNDs and transport boundary. Never focuses or reads a game.
    pub(super) unsafe fn verify_overlay_actions(&mut self) -> anyhow::Result<()> {
        use anyhow::{Context, ensure};
        use evaluate::Profile;
        use price_view::*;
        let load = |app: &mut Self, raw: &str| -> anyhow::Result<()> {
            app.item_view(market::item(raw).map_err(anyhow::Error::msg)?, raw);
            app.price_presented_search();
            Ok(())
        };
        let query = |app: &Self| app.current_query().map_err(anyhow::Error::msg);
        ensure!(self.fixture && self.fixture_attempts == 0);
        self.settings.anonymous_listings = false;
        load(self, SVALINN_SAMPLE)?;
        ensure!(self.price_accelerator(false) && self.fixture_attempts == 0);
        self.settings.anonymous_listings = true;
        load(self, SVALINN_SAMPLE)?;
        ensure!(self.fixture_attempts == 1 && query(self)?["query"]["name"] == "Svalinn");
        self.verify_svalinn()?;
        ensure!(
            self.fixture_attempts == 1 && self.offers.is_empty(),
            "Selecting a mod auto-submitted"
        );
        ensure!(self.price_accelerator(false) && self.fixture_attempts == 2);
        ensure!(self.price_accelerator(true) && self.fixture_attempts == 2);
        SendMessageW(self.c.currency, CB_SETCURSEL, 1, 0);
        self.command(CURRENCY, CBN_SELCHANGE as usize);
        self.command(CURRENCY, CBN_CLOSEUP as usize);
        ensure!(
            self.fixture_attempts == 3
                && !self.offers.is_empty()
                && self.offers.iter().all(|r| r.currency == "divine")
        );
        let prior = self.current_trade_link().map_err(anyhow::Error::msg)?;
        self.command(LISTED_ORDER, 0);
        ensure!(query(self)?["sort"] == json!({"indexed":"desc"}) && self.fixture_attempts == 4);
        self.command(PRICE_ORDER, 0);
        ensure!(query(self)?["sort"] == json!({"price":"asc"}) && self.fixture_attempts == 5);
        self.command(PRICE_ORDER, 0);
        ensure!(query(self)?["sort"] == json!({"price":"desc"}) && self.fixture_attempts == 6);
        SendMessageW(self.c.purchase, CB_SETCURSEL, 1, 0);
        self.command(PURCHASE, CBN_SELCHANGE as usize);
        let q = query(self)?;
        ensure!(
            q["sort"] == json!({"price":"asc"}) && q["query"]["status"]["option"] == "available"
        );
        ensure!(self.fixture_attempts == 6 && self.offers.is_empty());
        let updated = self.current_trade_link().map_err(anyhow::Error::msg)?;
        ensure!(
            prior != updated
                && updated
                    == market::link(self.settings.league(), &q).map_err(anyhow::Error::msg)?
        );
        self.command(BCHECK, 0);
        ensure!(self.fixture_attempts == 7);
        load(
            self,
            "Item Class: Jewels\nRarity: Unique\nDiamond\n--------\nUnidentified",
        )?;
        self.unidentified_diamond_fixture()?;
        ensure!(self.fixture_attempts == 7);
        let rare = "Item Class: Rings\nRarity: Rare\nStorm Loop\nGold Ring\n--------\nItem Level: 83\n--------\n{ Prefix Modifier (Tier: 2) }\n+96(91-100) to maximum Life\n{ Suffix Modifier (Tier: 1) }\n+38(36-40)% to Cold Resistance\n--------\n";
        load(self, rare)?;
        ensure!(self.fixture_attempts == 7 && self.profile == Profile::Quick);
        ensure!(
            self.item["Mods"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["Affix"] == "S" && m["Tier"] == 1)
        );
        let row = self
            .tooltip
            .iter()
            .position(|s| {
                s.index
                    .is_some_and(|i| self.filters[i].id == "pseudo.pseudo_total_life")
            })
            .context("life not indexed")?;
        self.toggle_tooltip(row, true);
        show(self.c.range_min, "88");
        show(self.c.range_max, "120");
        self.command(CLOSE_RANGE, 0);
        let exact = query(self)?;
        self.command(PROFILE_FIRST + 2, 0);
        ensure!(
            self.profile == Profile::Broad
                && query(self)?["query"]["stats"][0]["filters"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|f| f["value"]["min"] == 88 && f["value"]["max"] == 120)
        );
        self.command(PROFILE_FIRST, 0);
        let base = query(self)?;
        ensure!(
            base["query"]["type"] == "Gold Ring"
                && base["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"]
                    == "rare"
        );
        ensure!(
            base["query"]["stats"][0]["filters"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        self.command(PROFILE_FIRST + 1, 0);
        ensure!(
            self.profile == Profile::Quick && exact == query(self)? && self.fixture_attempts == 7
        );
        load(
            self,
            "Item Class: Rings\nRarity: Magic\nGold Ring\n--------\nItem Level: 83\n--------\n+30 to maximum Life",
        )?;
        self.command(PROFILE_FIRST, 0);
        ensure!(
            query(self)?["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"]
                == "magic"
        );
        load(
            self,
            "Item Class: Uncut Gems\nRarity: Currency\nUncut Skill Gem\n--------\nLevel: 19",
        )?;
        ensure!(self.fixture_attempts == 8);
        load(
            self,
            "Item Class: Stackable Currency\nRarity: Currency\nOrb of Chance\n--------\nStack Size: 7/20",
        )?;
        ensure!(self.fixture_attempts == 9);
        load(self, rare)?;
        self.command(PROFILE_FIRST + 2, 0);
        self.command(ALL_MODS, 0);
        ensure!(self.fixture_attempts == 9);
        println!(
            "Evaluate: 9 expected fixture requests; 0 duplicates; opt-in, Enter, sort, changed quote, signed ranges, identity, profiles, handoff verified."
        );
        Ok(())
    }

    pub(super) unsafe fn verify_crafting_profile(&mut self) -> anyhow::Result<()> {
        use anyhow::ensure;
        ensure!(self.fixture && self.profile == evaluate::Profile::Craft);
        let query = self.current_query().map_err(anyhow::Error::msg)?;
        let f = &query["query"]["filters"];
        ensure!(
            query["query"]["type"] == "Massive Mitts",
            "Missed base: {query}"
        );
        ensure!(
            f["type_filters"]["filters"]["rarity"]["option"] == "normal"
                && f["type_filters"]["filters"]["ilvl"]["min"] == 83
                && f["equipment_filters"]["filters"]["rune_sockets"]["min"] == 2
                && f["equipment_filters"]["filters"]["ar"].is_null(),
            "Crafting criteria mismatch: {query}"
        );
        Ok(())
    }
}

// Measure and paint with the same width/font. A permanent footer is
// reserved before painting even when the item exceeds the work area.
fn hover_footer(truncated: bool) -> &'static str {
    if truncated {
        "More below · click eye for full item"
    } else {
        "Click eye to open full item"
    }
}

fn group_heading(line: &str) -> bool {
    line.ends_with(':') && line.chars().count() <= 36
}

unsafe fn paint_card(
    dc: HDC,
    width: i32,
    text: &str,
    state: &mut PeekCard,
    clip: Option<i32>,
) -> i32 {
    if dc.is_null() {
        return 0;
    }
    let p = |v: i32| (f64::from(v) * state.dpi).round() as i32;
    let saved = SaveDC(dc);
    let body = price_ui::editorial_font(p(14), FW_NORMAL as i32, "Segoe UI", false);
    let heading = price_ui::editorial_font(p(12), FW_BOLD as i32, "Segoe UI", false);
    let title = price_ui::editorial_font(p(20), FW_BOLD as i32, "Impact", true);
    let rarity = price_view::item_rarity_accent(&state.compare_rarity);
    let inset = p(14);
    let header = p(65);
    let footer = p(29);
    let bottom = clip.map_or(i32::MAX, |h| h - footer);
    let mut y = header + p(7);
    let flags = DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL | DT_CENTER;
    SetBkMode(dc, TRANSPARENT as i32);
    if let Some(height) = clip {
        price_ui::fill(
            dc,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
            0x52443a,
        );
        price_ui::fill(
            dc,
            RECT {
                left: 1,
                top: 1,
                right: width - 1,
                bottom: height - 1,
            },
            0xeedfc8,
        );
        price_ui::fill(
            dc,
            RECT {
                left: 1,
                top: 1,
                right: width - 1,
                bottom: header,
            },
            0x2c2120,
        );
        price_ui::fill(
            dc,
            RECT {
                left: 1,
                top: 1,
                right: width - 1,
                bottom: p(3),
            },
            0xac242a,
        );
        SelectObject(dc, title);
        SetTextColor(dc, price_ui::rgb(rarity));
        let mut rect = RECT {
            left: inset,
            top: p(11),
            right: width - inset - p(20),
            bottom: p(36),
        };
        DrawTextW(
            dc,
            w(text
                .lines()
                .next()
                .unwrap_or("Unknown item")
                .split(" · ")
                .next()
                .unwrap_or("Unknown item"))
            .as_ptr(),
            -1,
            &mut rect,
            DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(dc, heading);
        SetTextColor(dc, price_ui::rgb(0xc1b7a7));
        let (_, base) = text
            .lines()
            .next()
            .and_then(|t| t.split_once(" · "))
            .unwrap_or(("", ""));
        let mut sub = RECT {
            left: inset,
            top: p(32),
            right: width - inset,
            bottom: p(49),
        };
        if !base.is_empty() {
            DrawTextW(
                dc,
                w(base).as_ptr(),
                -1,
                &mut sub,
                DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
        let mut label = RECT {
            left: inset,
            top: p(48),
            right: width - inset,
            bottom: header,
        };
        DrawTextW(
            dc,
            w(&format!("{}  ·  {}",
                state.compare_rarity.to_uppercase(),
                if state.pinned { "LISTED ITEM · PINNED" } else { "LISTED ITEM" }))
            .as_ptr(),
            -1,
            &mut label,
            DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX,
        );
        if state.pinned {
            let mut x = RECT {
                left: width - p(34),
                top: p(8),
                right: width - p(4),
                bottom: p(34),
            };
            DrawTextW(
                dc,
                w("×").as_ptr(),
                -1,
                &mut x,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }
    let body_dc = SaveDC(dc);
    if clip.is_some() {
        IntersectClipRect(dc, 1, header, width - 1, bottom);
    }
    let scroll = if state.pinned { state.scroll } else { 0 };
    for (i, line) in text.lines().enumerate().skip(1) {
        let group = group_heading(line);
        let matched = state.matched.contains(&i);
        if group {
            y += p(3);
        }
        SelectObject(dc, if group || matched { heading } else { body });
        let mut r = RECT {
            left: inset,
            top: y - scroll,
            right: width - inset,
            bottom: y - scroll,
        };
        let shown = line;
        DrawTextW(dc, w(&shown).as_ptr(), -1, &mut r, flags | DT_CALCRECT);
        let next = r.bottom + scroll + p(2);
        let within = r.bottom >= header && r.top < bottom;
        if clip.is_some() && within {
            // In hover mode do not paint a partial affix. The permanent
            // footer tells the user how to inspect it without truncation.
            if state.pinned || r.bottom <= bottom {
                if group {
                    price_ui::fill(
                        dc,
                        RECT {
                            left: inset,
                            top: r.top - p(3),
                            right: width - inset,
                            bottom: r.top - p(2),
                        },
                        0xb6a092,
                    );
                } else if matched {
                    let wide: Vec<_> = line.encode_utf16().collect();
                    let mut extent: SIZE = std::mem::zeroed();
                    GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut extent);
                    let band_width = (extent.cx + p(22)).clamp(p(20), (width - 2 * (inset + p(15))).max(p(20)));
                    let left = (width - band_width) / 2;
                    price_ui::fill(
                        dc,
                        RECT {
                            left,
                            top: r.top - 1,
                            right: left + band_width,
                            bottom: r.bottom + 1,
                        },
                        price_ui::ITEM_SELECTION,
                    );
                    let mx = width - inset - p(8);
                    let my = (r.top + r.bottom) / 2;
                    let d = p(3).max(2);
                    price_ui::polygon(dc, &[(mx,my-d),(mx+d,my),(mx,my+d),(mx-d,my)], price_ui::ITEM_MARK);
                }
                SetTextColor(
                    dc,
                    price_ui::rgb(if group {
                        0x715e52
                    } else if matched {
                        price_ui::ITEM_INK
                    } else {
                        price_ui::ITEM_QUIET
                    }),
                );
                let mut paint = RECT {
                    right: width - inset,
                    bottom: r.bottom + 1,
                    ..r
                };
                DrawTextW(dc, w(&shown).as_ptr(), -1, &mut paint, flags);
            }
        }
        y = next;
    }
    RestoreDC(dc, body_dc);
    if let Some(height) = clip {
        state.scroll_max = (y - bottom).max(0);
        let mut f = RECT {
            left: 1,
            top: height - footer,
            right: width - 1,
            bottom: height - 1,
        };
        price_ui::fill(dc, f, 0x2a2221);
        SelectObject(dc, heading);
        SetTextColor(dc, price_ui::rgb(0xefe5d0));
        let label = if state.pinned && state.scroll_max > 0 {
            "↑  Scroll for more  ↓"
        } else if state.pinned {
            "Pinned · × to close"
        } else {
            hover_footer(state.scroll_max > 0)
        };
        DrawTextW(
            dc,
            w(label).as_ptr(),
            -1,
            &mut f,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        if state.pinned && state.scroll_max > 0 {
            let lane = (bottom - header).max(1);
            let thumb = (lane * lane / (lane + state.scroll_max)).max(p(10));
            let top = header + (lane - thumb) * state.scroll / state.scroll_max.max(1);
            price_ui::fill(
                dc,
                RECT {
                    left: width - p(5),
                    top,
                    right: width - 1,
                    bottom: top + thumb,
                },
                0x8c7567,
            );
        }
    }
    RestoreDC(dc, saved);
    DeleteObject(title);
    DeleteObject(body);
    DeleteObject(heading);
    y + footer
}

#[cfg(test)]
mod hover_tests {
    use super::*;
    #[test]
    fn row_peek_stays_inside_work_area_and_away_from_eye_at_each_scale() {
        for dpi in [1., 1.25, 1.5] {
            let sp = |dips: i32| (f64::from(dips) * dpi).round() as i32;
            let work = RECT {
                left: -800,
                top: 100,
                right: 224,
                bottom: 940,
            };
            let centered = RECT {
                left: -530,
                top: 130,
                right: 100,
                bottom: 900,
            };
            let eye = POINT { x: -512, y: 883 };
            let r = peek_rect(work, centered, eye, sp(285), sp(420), sp(14));
            assert!(
                r.left >= work.left
                    && r.right <= work.right
                    && r.top >= work.top
                    && r.bottom <= work.bottom
            );
            assert!(r.left > eye.x || r.right <= eye.x || r.bottom <= eye.y || r.top > eye.y);
            let edge = RECT {
                left: -230,
                top: 130,
                right: 224,
                bottom: 900,
            };
            let r = peek_rect(
                work,
                edge,
                POINT { x: -211, y: 883 },
                sp(285),
                sp(420),
                sp(14),
            );
            assert!(r.right < edge.left && r.bottom <= work.bottom);
        }
    }
    #[test]
    fn sable_only_highlights_one_verified_roll_per_trade_id_and_kind() {
        let ph =
            market::listing_mod_trade_id("Explicit", "268% increased Physical Damage").unwrap();
        let ml =
            market::listing_mod_trade_id("Explicit", "+3 to Level of all Melee Skills").unwrap();
        let mut row = market::Listing {
            name: "Sable Edge · Covetous Blade".into(),
            details: [
                "Implicit:",
                "36% increased Physical Damage",
                "Explicit:",
                "277% increased Physical Damage",
                "+3 to Level of all Melee Skills",
                "This unrecognized mod stays plain.",
            ]
            .map(str::to_string)
            .to_vec(),
            ..Default::default()
        };
        assert_eq!(selected_details(&row, &[ph.as_str(), ml.as_str()]), [3, 4]);
        row.details.push("280% increased Physical Damage".into());
        assert_eq!(selected_details(&row, &[ph.as_str(), ml.as_str()]), [4]);
    }

    #[test]
    fn footer_distinguishes_truncation_and_group_syntax() {
        assert!(hover_footer(true).starts_with("More below"));
        assert!(hover_footer(true).contains("click eye"));
        assert!(group_heading("Requirements:"));
        assert!(group_heading("Mutated:"));
        assert!(!group_heading("Item Level: 82"));
        assert!(!group_heading("Modifier details not supplied by trade."));
    }
}

unsafe extern "system" fn peek_proc(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let state = data as *mut PeekCard;
    match msg {
        WM_ERASEBKGND | WM_PAINT | WM_PRINTCLIENT | WM_PRINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = if msg == WM_PAINT {
                BeginPaint(h, &mut ps)
            } else {
                wp as HDC
            };
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            let card_text = window_text(h); // WM_GETTEXT can reenter the subclass.
            paint_card(dc, r.right, &card_text, &mut *state, Some(r.bottom));
            if msg == WM_PAINT {
                EndPaint(h, &ps);
            }
            return 1;
        }
        WM_NCHITTEST if !(*state).pinned => return HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_MOUSEWHEEL if (*state).pinned => {
            let state = &mut *state;
            let delta = ((wp >> 16) as i16 as i32).signum();
            let step = (48.0 * state.dpi).round() as i32;
            state.scroll = (state.scroll - delta * step).clamp(0, state.scroll_max);
            InvalidateRect(h, null(), 0);
            return 0;
        }
        WM_LBUTTONUP if (*state).pinned => {
            let x = lp as i16 as i32;
            let y = (lp >> 16) as i16 as i32;
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            let state = &mut *state;
            let sp = |n: i32| (f64::from(n) * state.dpi).round() as i32;
            if y < sp(35) && x > r.right - sp(34) {
                // Post so Box teardown cannot run while this callback has
                // a live reference to its own model.
                PostMessageW(h, WM_CLOSE, 0, 0);
            } else if y > r.bottom - sp(29) && state.scroll_max > 0 {
                let dir = if x < r.right / 2 { -1 } else { 1 };
                state.scroll = (state.scroll + dir * sp(100)).clamp(0, state.scroll_max);
                InvalidateRect(h, null(), 0);
            } else if x >= r.right - sp(8) && y >= sp(65) && state.scroll_max > 0 {
                let lane = (r.bottom - sp(94)).max(1);
                state.scroll = ((y - sp(65)) * state.scroll_max / lane).clamp(0, state.scroll_max);
                InvalidateRect(h, null(), 0);
            }
            return 0;
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(peek_proc), id);
            RemovePropW(h, PEEK_STATE_PROP.as_ptr());
            drop(Box::from_raw(data as *mut PeekCard));
        }
        _ => {}
    }
    DefSubclassProc(h, msg, wp, lp)
}
