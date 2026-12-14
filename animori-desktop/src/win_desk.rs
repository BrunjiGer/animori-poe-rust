//! Render/control glue for the existing Ink desktop. Game logic, scanner,
//! search, persistence and tray remain in their own modules.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::desk_ink::{self, Section};

const PAPER: u32 = 0xf0e2ce;
const INK: u32 = 0x231b18;
const MUTED: u32 = 0x64534a;

#[derive(Default)]
pub(super) struct Sheet {
    pub title: String,
    pub rows: Vec<RewardRow>,
    pub when: Option<chrono::DateTime<chrono::Utc>>,
    pub caption: String,
    pub is_fixture: bool,
}
pub(super) struct RewardRow {
    pub name: String,
    pub qty: Option<u32>,
    pub price: Option<f64>,
    pub stale: Option<i64>,
}
impl RewardRow {
    fn stack(&self) -> Option<f64> {
        Some(self.price? * self.qty? as f64)
    }
    fn display(&self, price: f64, book: &crate::prices::Book, unit: &str) -> String {
        let base = book.format(price, unit);
        match self.stale {
            Some(m) => format!("~{base} ({m}m)"),
            None => base,
        }
    }
    fn order(&self) -> Option<f64> {
        self.stack().or(self.price)
    }
}
impl Sheet {
    pub fn sample() -> Self {
        Self {
            title: "EXPEDITION".into(),
            when: chrono::DateTime::from_timestamp(1_797_266_040, 0),
            is_fixture: true,
            caption: "SAMPLE DATA   /   no game scan or live quotes".into(),
            rows: [
                ("Exalted Orb", Some(3), Some(2.4)),
                ("Adaptive Alloy", Some(5), Some(0.6)),
                ("Chaos Orb", Some(2), Some(1.0)),
                ("Ancient Collarbone", Some(1), None),
            ]
            .into_iter()
            .map(|(name, qty, price)| RewardRow {
                name: name.into(),
                qty,
                price,
                stale: None,
            })
            .collect(),
        }
    }
}
pub(super) fn rgb(hex: u32) -> u32 {
    ((hex & 0xff0000) >> 16) | (hex & 0xff00) | ((hex & 0xff) << 16)
}
pub(super) unsafe fn brush(dc: HDC, fg: u32, bg: u32) -> isize {
    SetBkColor(dc, rgb(bg));
    SetTextColor(dc, rgb(fg));
    SetDCBrushColor(dc, rgb(bg));
    GetStockObject(DC_BRUSH) as isize
}
pub(super) unsafe fn literal(dc: HDC, font: HFONT, s: &str, mut r: RECT, fg: u32, flags: u32) {
    if s.is_empty() {
        return;
    }
    let utf: Vec<u16> = s.encode_utf16().collect();
    let before = SelectObject(dc, font as HGDIOBJ);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, rgb(fg));
    DrawTextW(
        dc,
        utf.as_ptr(),
        utf.len() as i32,
        &mut r,
        DT_NOPREFIX | flags,
    );
    SelectObject(dc, before);
}
pub(super) unsafe fn font_at(px: i32, weight: i32, face: &str) -> HFONT {
    CreateFontW(
        -px,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        w(face).as_ptr(),
    )
}
impl App {
    pub(super) fn sp(&self, px: i32) -> i32 {
        (px as f64 * self.dpi).round() as i32
    }
    pub(super) unsafe fn place(&self, h: HWND, x: i32, y: i32, cx: i32, cy: i32) {
        MoveWindow(h, self.sp(x), self.sp(y), self.sp(cx), self.sp(cy), 1);
    }
    pub(super) unsafe fn rescale_font(&mut self, next: f64) {
        if (self.dpi - next).abs() < 0.001 {
            return;
        }
        self.dpi = next;
        let new = font_at(self.sp(14), FW_NORMAL as i32, "Segoe UI");
        if !new.is_null() {
            for &h in &self.c.children {
                SendMessageW(h, WM_SETFONT, new as usize, 0);
            }
            let old = self.font;
            self.font = new;
            if !old.is_null() {
                DeleteObject(old);
            }
        }
    }
    pub(super) unsafe fn plain_reset(&mut self, caption: &str) {
        self.publish_style();
        for h in self.c.children.drain(..) {
            DestroyWindow(h);
        }
        self.c = Controls::default();
        show(self.root, caption);
    }
    pub(super) unsafe fn panel_nav(&mut self, settings: bool) {
        self.btn(crate::filter_workspace::SOUND_PACK, filter_panel::F_NAV, 369, 9, 132);
        self.btn("Loot Ledger", UI_MODE, 510, 9, 110);
        self.btn("Farm Journal", BTN_MODE, 634, 9, 110);
        self.btn("Settings", BSETTINGS, 758, 9, 100);
        self.btn("Exit", BQUIT, 871, 9, 50);
        self.btn("−", BMIN, 930, 9, 28);
        self.btn("×", BCLOSE, 963, 9, 28);
        let _ = settings;
    }
    pub(super) fn meets_price_floor(&self, total: f64) -> bool {
        let floor = self.settings.overlay_floor;
        let factor = if self.settings.overlay_floor_unit == "ex" {
            self.book.ex_per_chaos
        } else {
            1.0
        };
        !floor.is_finite() || floor <= 0.0 || factor <= 0.0 || total * factor >= floor
    }
    pub(super) fn fresh_book(&self) -> Option<&crate::prices::Book> {
        if self.book.league == self.settings.league()
            && self.book.source_at.is_some_and(|t| {
                let d = chrono::Utc::now().signed_duration_since(t);
                d.num_minutes() >= -5 && d.num_minutes() < 90
            })
        {
            Some(&self.book)
        } else {
            None
        }
    }
    fn below_floor(&self, r: &RewardRow) -> bool {
        let Some(value) = r.order() else {
            return false;
        };
        let floor = self.settings.overlay_floor;
        if !floor.is_finite() || floor <= 0.0 {
            return false;
        }
        let factor = if self.settings.overlay_floor_unit == "ex" {
            self.book.ex_per_chaos
        } else {
            1.0
        };
        factor > 0.0 && value * factor < floor
    }
    pub(super) unsafe fn build_home(&mut self) {
        KillTimer(self.root, STATUS_TIMER);
        self.mode = Mode::Home;
        self.clear_offers();
        self.resize(false);
        self.plain_reset("Animori Poe Native | Loot Ledger");
        self.panel_nav(false);
        self.c.table = self.control(
            "LISTBOX",
            "",
            HOME_ROWS,
            WS_VISIBLE
                | WS_VSCROLL
                | WS_TABSTOP
                | LBS_OWNERDRAWFIXED as u32
                | LBS_HASSTRINGS as u32
                | LBS_NOINTEGRALHEIGHT as u32,
            41,
            432,
            925,
            149,
        );
        SendMessageW(self.c.table, LB_SETITEMHEIGHT, 0, self.sp(35) as isize);
        self.c.status = self.label("", 42, 608, 590, 42);
        self.btn("Refresh prices", BREFRESH, 743, 602, 112);
        self.label(
            &format!("Price check  {}", self.settings.item_check_key),
            865,
            605,
            133,
            23,
        );
        self.label(
            &format!("Scan window  {}", self.settings.toggle_key),
            865,
            633,
            133,
            24,
        );
        self.refresh_sheet();
        InvalidateRect(self.root, null(), 1);
    }
    unsafe fn refresh_sheet(&mut self) {
        self.visible_rewards = self
            .sheet
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !self.below_floor(r))
            .map(|(i, _)| i)
            .collect();
        SendMessageW(self.c.table, LB_RESETCONTENT, 0, 0);
        for &i in &self.visible_rewards {
            let r = &self.sheet.rows[i];
            let each = r
                .price
                .map(|n| r.display(n, &self.book, &self.settings.price_unit))
                .unwrap_or("No quote".into());
            self.table_add(&format!("{}: {each}", r.name));
        }
        if self.visible_rewards.is_empty() {
            self.table_add(if self.sheet.when.is_some() {"No priceable rewards in the latest scan."}else{"No scan yet. Open Ritual, Expedition or a supported stash tab and press the scan hotkey."});
        }
        let text = if !self.sheet.caption.is_empty() {
            self.sheet.caption.clone()
        } else if self.fresh_book().is_none() {
            "Alt+F loads prices on the first recognized scan. You can also refresh here.".into()
        } else {
            format!("One manual snapshot per press. Farm Journal: Ctrl+Alt+P.")
        };
        self.status(&text);
        InvalidateRect(self.root, null(), 1);
    }
    pub(super) unsafe fn remember_scan(&mut self, result: &Result<crate::scan::Read, String>) {
        match result {
            Ok(read) => self.remember_scan_read(read, chrono::Utc::now()),
            Err(e) => {
                self.sheet.caption = e.clone();
                if matches!(self.mode, Mode::Home) {
                    self.refresh_sheet();
                }
            }
        }
    }
    pub(super) unsafe fn remember_scan_read(
        &mut self,
        read: &crate::scan::Read,
        stamp: chrono::DateTime<chrono::Utc>,
    ) {
        use crate::scan::Read;
        let now = chrono::Utc::now();
        let fallback = crate::prices::Book::default();
        let book = if self.book.league == self.settings.league() {
            &self.book
        } else {
            &fallback
        };
        let make = |name: String, qty: Option<u32>| {
            let quote = book.quote(&name, now);
            RewardRow {
                name,
                qty,
                price: quote.as_ref().map(|q| q.value),
                stale: quote.filter(|q| !q.fresh).map(|q| q.age_minutes),
            }
        };
        let (title, mut rows, message) = match read {
            Read::Ritual(s) => (
                String::from("RITUAL"),
                s.found
                    .iter()
                                        .map(|n| {
                        let mut row = make(n.clone(), None);
                        if let Some((q, true)) = book.ritual_quote(n, now) {
                            row.name = format!("{n} (base estimate)");
                            row.price = Some(q.value);
                            row.stale = (!q.fresh).then_some(q.age_minutes);
                        }
                        row
                    })
                    .collect::<Vec<_>>(),
                if s.placement.is_some() {
                    "Ritual · unit prices, no Tribute estimate."
                } else if !s.found.is_empty() {
                    "Only part of the Ritual grid could be verified. Confirmed rewards below; no on-screen labels."
                } else {
                    "Ritual grid not verified. Open Favours fully, move tooltips away, and press the scan key again."
                },
            ),
            Read::Stash(s) => (
                format!("{} STASH", s.tab.to_ascii_uppercase()),
                s.names
                    .iter()
                                        .map(|n| make(n.clone(), None))
                    .collect::<Vec<_>>(),
                "Stash · unit prices; no inferred stack size.",
            ),
            Read::Text(lines) => (
                String::from("EXPEDITION"),
                crate::prices::reward_lines(
                    &lines.iter().map(|x| x.text.clone()).collect::<Vec<_>>(),
                    book,
                )
                .into_iter()
                .map(|r| make(r.name, r.count_known.then_some(r.count)))
                .collect::<Vec<_>>(),
                "Expedition · totals only where a quantity was read.",
            ),
        };
        rows.sort_by(|a, b| match (a.order(), b.order()) {
            (Some(x), Some(y)) => y.total_cmp(&x),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        });
        let suffix = self.pricing.state(Instant::now()).unwrap_or(
            if rows.iter().all(|r| r.price.is_none()) {
                "No quote for these rewards in the current feeds."
            } else {
                ""
            },
        );
        let age = rows.iter().filter_map(|r| r.stale).max();
        let stale = age
            .map(|m| format!(" Cached estimates up to {m}m old."))
            .unwrap_or_default();
        self.sheet = Sheet {
            title,
            rows,
            when: Some(stamp),
            caption: format!("{message} {suffix}{stale}"),
            is_fixture: false,
        };
        if matches!(self.mode, Mode::Home) {
            self.refresh_sheet();
        }
    }

    pub(super) unsafe fn build_settings(&mut self) {
        KillTimer(self.root, STATUS_TIMER);
        self.clear_offers();
        self.mode = Mode::Settings;
        self.resize(false);
        self.plain_reset("Animori Poe Native | Settings");
        self.panel_nav(true);
        self.label("League", 51, 343, 128, 24);
        self.c.a = self.combo(
            self.settings.league().to_owned(),
            &["Conquerors of Wraeclast", "Standard", "Hardcore"],
            true,
            234,
            336,
            246,
        );
        self.label("Prices in", 51, 383, 128, 24);
        self.c.exact = self.combo(
            self.settings.price_unit.clone(),
            &["chaos", "ex"],
            false,
            365,
            376,
            115,
        );
        self.label("Hide prices below", 51, 423, 153, 24);
        self.c.floor = self.edit(&self.settings.overlay_floor.to_string(), 323, 416, 57);
        self.c.floor_unit = self.combo(
            self.settings.overlay_floor_unit.clone(),
            &["chaos", "ex"],
            false,
            385,
            416,
            95,
        );
        self.label("In-person trades", 51, 463, 153, 25);
        self.c.person = self.check(1044, self.settings.trade_in_person, 461, 461);
        self.label("Scan window", 527, 343, 155, 24);
        self.c.d = self.edit(&self.settings.toggle_key.clone(), 786, 336, 166);
        self.label("Price check", 527, 383, 155, 24);
        self.c.b = self.edit(&self.settings.item_check_key.clone(), 786, 376, 166);
        SetWindowSubclass(self.c.b, Some(shortcut_field), 1, 0);
        SetWindowSubclass(self.c.d, Some(shortcut_field), 1, 0);
        self.label("Start with Windows", 527, 423, 161, 24);
        let startup = !self.fixture && crate::install::current_is_installed();
        let state = startup.then(crate::install::startup_configured).transpose();
        self.c.startup = self.check(
            STARTUP_TOGGLE,
            state.as_ref().ok().and_then(|v| *v).unwrap_or(false),
            938,
            421,
        );
        EnableWindow(self.c.startup, (startup && state.is_ok()) as i32);
        self.label("F5: Send /hideout", 527, 463, 155, 24);
        self.c.hideout = self.check(1042, self.settings.hideout_shortcut, 938, 461);
        self.label(
            "Manual capture only. Each scan reads one frame.",
            42,
            555,
            566,
            24,
        );
        self.c.status = self.label(
            if !self.settings_valid {
                "Settings could not be read; old file will be kept."
            } else {
                ""
            },
            42,
            584,
            580,
            28,
        );
        // The source’s Advanced button stays visible; it reveals only supported local controls.
        self.btn(
            if self.advanced {
                "Hide advanced"
            } else {
                "Advanced settings"
            },
            BADVANCED,
            644,
            568,
            149,
        );
        self.btn("Save settings", BSAVE, 812, 568, 151);
        if self.advanced {
            self.btn("Refresh poe.ninja", BREFRESH, 42, 612, 152);
            if !self.fixture && crate::public_release::installed_launcher().is_some() {
                self.btn("Check for updates", UPDATE_PUBLIC, 222, 612, 162);
                self.btn("Restore prior version", ROLLBACK_PUBLIC, 410, 612, 172);
            }
        }
        self.label(
            "Native preview · signed GitHub updates not enabled",
            565,
            626,
            400,
            25,
        );
        InvalidateRect(self.root, null(), 1);
    }
    unsafe fn combo(
        &mut self,
        value: String,
        choices: &[&str],
        editable: bool,
        x: i32,
        y: i32,
        cx: i32,
    ) -> HWND {
        let h = self.control(
            "COMBOBOX",
            "",
            0,
            WS_TABSTOP
                | WS_VSCROLL
                | if editable {
                    CBS_DROPDOWN as u32
                } else {
                    CBS_DROPDOWNLIST as u32
                },
            x,
            y,
            cx,
            135,
        );
        for (i, choice) in choices.iter().enumerate() {
            SendMessageW(h, CB_ADDSTRING, 0, w(choice).as_ptr() as isize);
            if *choice == value {
                SendMessageW(h, CB_SETCURSEL, i, 0);
            }
        }
        if editable {
            show(h, &value);
        } else if SendMessageW(h, CB_GETCURSEL, 0, 0) == CB_ERR as isize {
            SendMessageW(h, CB_SETCURSEL, 0, 0);
        }
        h
    }
    unsafe fn check(&mut self, id: i32, on: bool, x: i32, y: i32) -> HWND {
        let h = self.control(
            "BUTTON",
            "",
            id,
            BS_AUTOCHECKBOX as u32 | WS_TABSTOP,
            x,
            y,
            23,
            23,
        );
        SendMessageW(h, BM_SETCHECK, if on { BST_CHECKED as usize } else { 0 }, 0);
        h
    }
    pub(super) unsafe fn build_farm(&mut self) {
        self.mode = Mode::Farm;
        self.clear_offers();
        self.resize(false);
        self.plain_reset("Animori Poe Native | Farm Journal");
        let active = self.ledger.active.clone();
        let name = active
            .as_ref()
            .map(|r| r.mechanic.as_str())
            .unwrap_or("Ritual");
        self.label(
            &format!("FARM JOURNAL   /   {}", self.settings.league()),
            20,
            27,
            380,
            22,
        );
        self.btn("Home", UI_MODE, 450, 10, 80);
        self.c.farm_time = self.label("", 388, 74, 127, 26);
        self.farm_timer();
        SetTimer(self.root, STATUS_TIMER, 1000, None);
        self.c.a = self.combo(
            name.to_owned(),
            &["Ritual", "Expedition", "Breach", "Other"],
            true,
            20,
            165,
            510,
        );
        self.label("Entry fee + supplies (Chaos)", 20, 207, 415, 20);
        self.c.b = self.edit(
            &active
                .as_ref()
                .map(|r| r.cost.to_string())
                .unwrap_or_else(|| "0".into()),
            20,
            229,
            508,
        );
        self.label(
            "Add a quoted item from poe.ninja: exact name × quantity",
            20,
            271,
            510,
            20,
        );
        self.c.reward_name = self.edit("", 20, 291, 300);
        self.c.reward_qty = self.edit("1", 326, 291, 50);
        self.btn("Add to loot", BQUOTE, 384, 289, 108);
        self.label("Loot kept · estimate (Chaos)", 20, 385, 395, 20);
        self.c.c = self.edit("", 20, 407, 509);
        self.label("Sales received (Chaos, optional)", 20, 449, 395, 20);
        self.c.d = self.edit("", 20, 470, 509);
        EnableWindow(self.c.reward_name, active.is_some() as i32);
        EnableWindow(self.c.reward_qty, active.is_some() as i32);
        self.btn(
            if active.is_some() {
                "FINISH RUN"
            } else {
                "START RUN"
            },
            BSAVE,
            20,
            510,
            510,
        );
        let league = active
            .as_ref()
            .map(|r| r.league.as_str())
            .unwrap_or(self.settings.league());
        let data = self.ledger.metrics(league, name);
        let mean = (data.count > 0).then(|| data.estimate / data.count as f64);
        let positive = self
            .ledger
            .runs
            .iter()
            .filter(|r| {
                r.entry.league == league
                    && r.entry.mechanic.eq_ignore_ascii_case(name)
                    && r.profit() >= 0.0
            })
            .count();
        let repr = |n: Option<f64>| n.map(|x| format!("{x:+.1}c")).unwrap_or("—".into());
        self.label(
            &format!(
                "Estimated · {} runs · Mean {} · Median {}",
                data.count,
                repr(mean),
                repr(data.median)
            ),
            20,
            550,
            510,
            20,
        );
        self.label(
            &format!(
                "Rate {} · break-even runs {positive}/{}",
                data.chaos_hour
                    .map(|n| format!("{n:.1} c/h"))
                    .unwrap_or("—".into()),
                data.count
            ),
            20,
            573,
            510,
            20,
        );
        self.label(
            &format!(
                "Recorded cash net {:+.1}c · {}/{} runs have sales entered",
                data.sold_net, data.sold_count, data.count
            ),
            20,
            596,
            510,
            20,
        );
        self.c.table = self.control(
            "LISTBOX",
            "",
            FARM_ROWS,
            WS_VSCROLL
                | WS_TABSTOP
                | LBS_OWNERDRAWFIXED as u32
                | LBS_HASSTRINGS as u32
                | LBS_NOTIFY as u32
                | LBS_NOINTEGRALHEIGHT as u32,
            20,
            644,
            510,
            121,
        );
        SendMessageW(self.c.table, LB_SETITEMHEIGHT, 0, self.sp(22) as isize);
        for r in self.ledger.runs.iter().rev() {
            self.table_add(&format!(
                "{}: {} ({:+.1} chaos)",
                r.end.format("%H:%M"),
                r.entry.mechanic,
                r.profit()
            ));
        }
        self.c.sale_edit = self.edit("", 20, 774, 94);
        self.btn("Update sales for this run", BADD, 122, 771, 195);
        self.c.status = self.label(
            if self.ledger_valid {
                ""
            } else {
                "Journal file unreadable. Old file kept."
            },
            20,
            341,
            512,
            37,
        );
        InvalidateRect(self.root, null(), 1);
    }
    pub(super) unsafe fn farm_timer(&self) {
        if self.c.farm_time.is_null() {
            return;
        }
        let secs = self
            .ledger
            .active
            .as_ref()
            .map(|a| {
                chrono::Utc::now()
                    .signed_duration_since(a.start)
                    .num_seconds()
                    .max(0)
            })
            .unwrap_or_default();
        let secs_s = format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60);
        show(self.c.farm_time, &secs_s);
    }
    pub(super) unsafe fn farm_quote(&mut self) {
        if self.ledger.active.is_none() {
            self.status("Start a run before adding loot.");
            return;
        }
        let Some(book) = self.fresh_book() else {
            self.status("Refresh poe.ninja prices from Loot Ledger first.");
            return;
        };
        let name = window_text(self.c.reward_name);
        let q = window_text(self.c.reward_qty)
            .parse::<u32>()
            .ok()
            .filter(|x| (1..=10000).contains(x));
        let Some(qt) = book.quote(&name, chrono::Utc::now()).filter(|q| q.fresh) else {
            self.status("No fresh quote for that exact name.");
            return;
        };
        let (name, unit) = (qt.name, qt.value);
        let Some(q) = q else {
            self.status("Enter a whole quantity between 1 and 10,000.");
            return;
        };
        let current = window_text(self.c.c);
        let old = if current.trim().is_empty() {
            0.0
        } else if let Some(n) = checked_number(&current) {
            n
        } else {
            self.status("Correct the manual loot estimate first.");
            return;
        };
        let value = unit * q as f64;
        show(self.c.c, &format!("{:.4}", old + value));
        self.status(&format!("{name} × {q} = {value:.2}c (poe.ninja estimate)"));
    }
    pub(super) fn paint_section(&self) -> Option<Section> {
        match self.mode {
            Mode::Home => Some(Section::Home),
            Mode::Settings => Some(Section::Settings),
            Mode::Filters => Some(Section::Filters),
            Mode::Farm => Some(Section::Farm),
            _ => None,
        }
    }
    pub(super) unsafe fn paint_desktop(&self, dc: HDC) {
        let Some(kind) = self.paint_section() else {
            return;
        };
        match self.mode {
            Mode::Home => {
                let top = self
                    .visible_rewards
                    .first()
                    .and_then(|i| self.sheet.rows.get(*i));
                let label = top.map(|r| r.name.as_str()).unwrap_or("TOP STACK");
                let value = top
                    .and_then(|r| {
                        r.stack()
                            .map(|p| r.display(p, &self.book, &self.settings.price_unit))
                    })
                    .unwrap_or("—".into());
                desk_ink::paint(
                    self.root,
                    dc,
                    kind,
                    &if self.sheet.title.is_empty() {
                        "NO SCAN YET".into()
                    } else {
                        format!("{}   /   LATEST SCAN", self.sheet.title)
                    },
                    label,
                    &value,
                );
                for (s, x, z) in [
                    ("Rank", 45, 44),
                    ("Reward", 100, 500),
                    ("Qty", 641, 74),
                    ("Per item", 751, 107),
                    ("Per stack", 889, 105),
                ] {
                    let r = RECT {
                        left: self.sp(x),
                        top: self.sp(407),
                        right: self.sp(x + z),
                        bottom: self.sp(431),
                    };
                    literal(dc, self.font, s, r, MUTED, DT_SINGLELINE | DT_VCENTER);
                }
                let title = if self.sheet.is_fixture {
                    "Fixture scan".into()
                } else {
                    self.sheet
                        .when
                        .map(|t| format!("poe.ninja · Scanned {} UTC", t.format("%H:%M")))
                        .unwrap_or("Waiting for a manual scan".into())
                };
                literal(
                    dc,
                    self.font,
                    &title,
                    RECT {
                        left: self.sp(605),
                        top: self.sp(378),
                        right: self.sp(963),
                        bottom: self.sp(407),
                    },
                    MUTED,
                    DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
                );
                literal(
                    dc,
                    self.font,
                    &format!(
                        "{} rewards · {}",
                        self.visible_rewards.len(),
                        self.settings.price_unit
                    ),
                    RECT {
                        left: self.sp(184),
                        top: self.sp(378),
                        right: self.sp(510),
                        bottom: self.sp(407),
                    },
                    MUTED,
                    DT_VCENTER | DT_SINGLELINE,
                );
            }
            Mode::Filters => {
                desk_ink::paint(self.root, dc, kind, &self.filter_ui.context(), "", "")
            }
            Mode::Settings => desk_ink::paint(
                self.root,
                dc,
                kind,
                "PREFERENCES   /   01",
                "Scan window",
                &self.settings.toggle_key,
            ),
            Mode::Farm => {
                let state = self
                    .ledger
                    .active
                    .as_ref()
                    .map(|a| format!("IN PROGRESS · {}", a.mechanic.to_ascii_uppercase()))
                    .unwrap_or("READY TO RUN".into());
                desk_ink::paint(self.root, dc, kind, "", &state, "");
                for (s, x, width) in [
                    ("Time", 25, 54),
                    ("Min", 80, 42),
                    ("Cost", 123, 58),
                    ("Loot est.", 182, 75),
                    ("Est. profit", 257, 80),
                    ("Sales", 339, 67),
                    ("Cash net", 407, 112),
                ] {
                    literal(
                        dc,
                        self.font,
                        s,
                        RECT {
                            left: self.sp(x),
                            top: self.sp(618),
                            right: self.sp(x + width),
                            bottom: self.sp(643),
                        },
                        MUTED,
                        DT_SINGLELINE | DT_VCENTER,
                    );
                }
            }
            _ => (),
        }
    }
    pub(super) unsafe fn draw_sheet_row(&self, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let i = d.itemID as usize;
        let col = if i == 0 && !self.visible_rewards.is_empty() {
            0xe8d5bf
        } else {
            PAPER
        };
        price_ui::fill(d.hDC, r, col);
        price_ui::fill(
            d.hDC,
            RECT {
                top: r.bottom - 1,
                ..r
            },
            0xb4a28e,
        );
        let txt = |s: &str, x: i32, cx: i32, more: u32| {
            literal(
                d.hDC,
                self.font,
                s,
                RECT {
                    left: r.left + self.sp(x),
                    top: r.top + 1,
                    right: r.left + self.sp(x + cx),
                    bottom: r.bottom - 1,
                },
                INK,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | more,
            );
        };
        if let Some(row) = self
            .visible_rewards
            .get(i)
            .and_then(|i| self.sheet.rows.get(*i))
        {
            txt(&format!("{:02}", i + 1), 5, 45, 0);
            txt(&row.name, 58, 510, 0);
            txt(
                &row.qty.map(|v| v.to_string()).unwrap_or("—".into()),
                600,
                36,
                DT_RIGHT,
            );
            txt(
                &row.price
                    .map(|n| row.display(n, &self.book, &self.settings.price_unit))
                    .unwrap_or("—".into()),
                694,
                88,
                DT_RIGHT,
            );
            txt(
                &row.stack()
                    .map(|n| row.display(n, &self.book, &self.settings.price_unit))
                    .unwrap_or(if row.price.is_none() {
                        "No quote".into()
                    } else {
                        "—".into()
                    }),
                827,
                86,
                DT_RIGHT,
            );
        } else if i == 0 {
            txt(
                if self.sheet.when.is_some() {
                    "No priced rows in this scan."
                } else {
                    "No scan yet. Open Ritual, Expedition or a supported stash tab and press the scan hotkey."
                },
                19,
                820,
                0,
            );
        }
    }
    pub(super) unsafe fn draw_farm_row(&self, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let col = if d.itemState & ODS_SELECTED != 0 {
            0xdcbba6
        } else {
            0xe8d9c3
        };
        price_ui::fill(d.hDC, r, col);
        let Some(record) = self.ledger.runs.iter().rev().nth(d.itemID as usize) else {
            return;
        };
        let rate = record
            .end
            .signed_duration_since(record.entry.start)
            .num_minutes();
        let fields = [
            (record.end.format("%H:%M").to_string(), 5, 54),
            (rate.to_string(), 60, 40),
            (format!("{:.1}", record.entry.cost), 102, 58),
            (format!("{:.1}", record.loot), 161, 73),
            (format!("{:+.1}", record.profit()), 237, 79),
            (
                record.sold.map(|s| format!("{s:.1}")).unwrap_or("—".into()),
                319,
                65,
            ),
            (
                record
                    .cash()
                    .map(|s| format!("{s:+.1}"))
                    .unwrap_or("—".into()),
                387,
                92,
            ),
        ];
        for (s, x, z) in fields {
            literal(
                d.hDC,
                self.font,
                &s,
                RECT {
                    left: r.left + self.sp(x),
                    top: r.top,
                    right: r.left + self.sp(x + z),
                    bottom: r.bottom,
                },
                INK,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
    }
}

impl App {
    pub(super) unsafe fn paint_price(&self, dc:HDC) {
        use crate::compact_price as paper;
        let (w,h)=self.view_size;
        let l=self.price_layout();
        let f=|x:i32,y:i32,wide:i32,tall:i32|RECT{
            left:self.sp(x),top:self.sp(y),right:self.sp(x+wide),bottom:self.sp(y+tall)
        };
        let poly=|shape:&[(i32,i32)],color:u32| {
            let points:Vec<_>=shape.iter().map(|&(x,y)|(self.sp(x),self.sp(y))).collect();
            price_ui::polygon(dc,&points,color);
        };
        price_ui::fill(dc,f(0,0,w,h),paper::NIGHT);
        poly(&[(0,6),(413,0),(393,35),(0,44)],paper::FLAP_RED);
        poly(&[(14,8),(184,5),(172,34),(12,38)],paper::RED);
        poly(&[(178,6),(192,6),(183,33),(168,35)],0xd75250);
        for i in 0..6 {
            poly(&[(365+i*4,4+i*4),(382+i*4,1+i*4),(383+i*4,2+i*4),(366+i*4,5+i*4)],0x963c3a);
        }
        poly(&[(w-18,0),(w,19),(w-18,19)],paper::FLAP_RED);
        let italic=price_ui::editorial_font(self.sp(15),FW_BOLD as i32,"Segoe UI",true);
        let serif=price_ui::editorial_font(self.sp(28),FW_BOLD as i32,"Georgia",false);
        let condensed=price_ui::editorial_font(self.sp(10),FW_NORMAL as i32,"Consolas",false);
        let secondary=price_ui::editorial_font(self.sp(13),FW_NORMAL as i32,"Segoe UI",false);
        let center=DT_VCENTER|DT_SINGLELINE|DT_CENTER|DT_END_ELLIPSIS;
        literal(dc,italic,"EVALUATE",f(25,10,145,27),0xffecd6,DT_SINGLELINE|DT_VCENTER);
        if let Some(card)=&self.card {
            let item_class=self.item["ItemClass"].as_str().filter(|s|!s.is_empty())
                .or_else(||self.raw_item.lines().find_map(|s|s.strip_prefix("Item Class: ")))
                .unwrap_or("");
            let rarity=card.rarity.trim_end_matches(" ITEM");
            let eyebrow=format!("{rarity}   /   {}",item_class.to_uppercase());
            literal(dc,condensed,&eyebrow,f(20,44,w-40,19),0xeac184,center);
            literal(dc,serif,&card.title,f(19,63,w-38,40),0xf7e9d0,center);
            literal(dc,secondary,&card.subtitle,f(19,100,w-38,17),0xcab9a5,center);
            literal(dc,secondary,&window_text(self.c.inspector_note),f(19,117,w-38,18),0xcab9a5,center);
        }
        for font in [italic,serif,condensed,secondary] {DeleteObject(font);}
        if let Some(y)=self.flap_top() {
            let (x,z,b)=(paper::MARGIN,w-paper::MARGIN,y+paper::FLAP);
            poly(&[(x,y+14),(x+13,y),(x+24,y+14),(z,y+14),(z,b),(x,b)],paper::RED);
            poly(&[(x+1,y+15),(x+13,y+2),(x+24,y+15),(z-1,y+15),(z-1,b-1),(x+1,b-1)],paper::FLAP_RED);
            poly(&[(32,y+39),(141,y+39),(136,y+69),(29,y+69)],paper::RED);
            price_ui::fill(dc,f(34,y+41,101,1),0xdb6b6e);
        }
        price_ui::fill(dc,f(20,l.header-6,w-40,1),0x675248);
        if self.price_advanced {
            price_ui::fill(dc,f(20,l.table,w-40,138),0x241c1f);
            price_ui::fill(dc,f(20,l.table,w-40,1),0x675248);
            return;
        }
        let mut table:RECT=std::mem::zeroed();
        GetClientRect(self.c.table,&mut table);
        let top=self.sp(l.table);
        price_ui::fill(dc,RECT{left:self.sp(20),top,right:self.sp(w-20),bottom:top+table.bottom},paper::PAPER);
        if self.full_offer.is_some() || self.showing_raw {
            price_ui::fill(dc,f(20,l.header,w-40,paper::HEADER_H),0xd3bca1);
        }
    }

}
fn chord(vk: usize, alt: bool, ctrl: bool, shift: bool) -> Option<String> {
    if !(alt || ctrl || shift) {
        return None;
    }
    let name = match vk {
        0x30..=0x39 | 0x41..=0x5a => char::from_u32(vk as u32)?.to_string(),
        0x70..=0x7b => format!("F{}", vk - 0x6f),
        _ => return None,
    };
    let parts = [
        (ctrl, "Ctrl"),
        (alt, "Alt"),
        (shift, "Shift"),
        (true, name.as_str()),
    ];
    Some(
        parts
            .into_iter()
            .filter(|x| x.0)
            .map(|x| x.1)
            .collect::<Vec<_>>()
            .join("+"),
    )
}
unsafe extern "system" fn shortcut_field(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(shortcut_field), id);
    }
    if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && !(down(VK_RMENU) && down(VK_LCONTROL)) {
        if let Some(s) = chord(wp, down(VK_MENU), down(VK_CONTROL), down(VK_SHIFT)) {
            show(h, &s);
            SendMessageW(h, EM_SETSEL, 0, -1);
            return 0;
        }
    }
    DefSubclassProc(h, msg, wp, lp)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_capture_only_supported_combinations() {
        assert_eq!(
            chord(0x77, true, true, false).as_deref(),
            Some("Ctrl+Alt+F8")
        );
        assert_eq!(
            chord(b'X' as usize, true, false, false).as_deref(),
            Some("Alt+X")
        );
        assert!(chord(0x09, true, false, false).is_none());
        assert!(chord(0x77, false, false, false).is_none());
    }
}
