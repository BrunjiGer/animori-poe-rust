//! Independent local controls. Clipboard output never sends paste, search, chat or purchase input.
use super::*;
use crate::toolkit::{self, Build, Entry, Finder, History, Prefs, Rule, Snapshot};
use chrono::Utc;
use std::collections::{BTreeSet, HashSet};
pub(super) const RULES: i32 = 6300;
pub(super) const AREAS: i32 = 6301;
pub(super) const FIND: i32 = 6302;
pub(super) const WEALTH: i32 = 6303;
pub(super) const APPLY: i32 = 6304;
const NEW: i32 = 6305;
const REMOVE: i32 = 6306;
const RESET: i32 = 6307;
const TEST: i32 = 6308;
const INDEX: i32 = 6309;
const A: i32 = 6310;
const B: i32 = 6311;
const C: i32 = 6312;
const D: i32 = 6313;
const E: i32 = 6314;
const F: i32 = 6315;
const COMPACT: i32 = 6316;
const RESULT: i32 = 6317;
const TABS: i32 = 6318;
const RELOAD: i32 = 6319;
const COPY: i32 = 6320;
const OPEN: i32 = 6321;

const PULL: i32 = 6323;
const TOGGLE: i32 = 6324;
const STAT: i32 = 6326;
pub(super) fn list_id(id: i32) -> bool {
    matches!(id, INDEX | TABS)
}
pub(super) unsafe fn paint_tool_list(row: &DRAWITEMSTRUCT) -> bool {
    if row.CtlType != ODT_LISTBOX || !list_id(row.CtlID as i32) {
        return false;
    }
    let chosen = row.itemState & ODS_SELECTED != 0;
    let ink = if chosen { 0xffeace } else { 0x291f1a };
    price_ui::fill(
        row.hDC,
        row.rcItem,
        if chosen { 0x9e202a } else { 0xf7eddc },
    );
    if row.itemID != u32::MAX {
        let len = SendMessageW(row.hwndItem, LB_GETTEXTLEN, row.itemID as usize, 0);
        if (0..=4096).contains(&len) {
            let mut buf = vec![0u16; len as usize + 1];
            SendMessageW(
                row.hwndItem,
                LB_GETTEXT,
                row.itemID as usize,
                buf.as_mut_ptr() as isize,
            );
            let text = String::from_utf16_lossy(&buf[..len as usize]);
            let mut rect = row.rcItem;
            rect.left += 6;
            rect.right -= 4;
            if row.CtlID == TABS as u32 {
                rect.left += 1;
            }
            let font = SendMessageW(row.hwndItem, WM_GETFONT, 0, 0) as HFONT;
            desk::literal(
                row.hDC,
                font,
                &text,
                rect,
                ink,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
    }
    if row.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(row.hDC, &row.rcItem);
    }
    true
}

const CHECK: i32 = 6325;
pub(super) const FIRE: u32 = WM_APP + 131;
static KEYS: [AtomicIsize; 12] = [const { AtomicIsize::new(0) }; 12];
pub(super) fn bound(id: isize) -> Option<usize> {
    if id == 0 {
        return None;
    }
    KEYS.iter().position(|v| v.load(Ordering::Acquire) == id)
}
fn key_code(s: &str) -> Result<isize, String> {
    let clean = s.trim().to_ascii_uppercase();
    if clean.is_empty() {
        return Ok(0);
    }
    let parts = clean.split('+').map(str::trim).collect::<Vec<_>>();
    let (key, mods) = parts.split_last().ok_or("Enter a hotkey.")?;
    if mods.is_empty()
        || mods.len() > 3
        || mods.iter().any(|s| !matches!(*s, "ALT" | "CTRL" | "SHIFT"))
        || mods.iter().collect::<HashSet<_>>().len() != mods.len()
        || matches!(*key, "ALT" | "CTRL" | "SHIFT")
    {
        return Err("Use Alt, Ctrl or Shift with one letter, number or F-key.".into());
    }
    let code =
        parse_key(&clean).ok_or("Use Alt, Ctrl or Shift with one letter, number or F-key.")?;
    if matches!(
        code,
        0x10073 | 0x20043 | 0x20056 | 0x20058 | 0x20046 | 0x20041 | 0x2005a | 0x30050
    ) || [
        KEY_PRICE.load(Ordering::Relaxed),
        KEY_SCAN.load(Ordering::Relaxed),
    ]
    .contains(&code)
    {
        return Err("That shortcut is reserved or already in use.".into());
    }
    Ok(code)
}
fn keymap(p: &Prefs) -> Result<[isize; 12], String> {
    let mut map = [0; 12];
    for (i, f) in p.finds.iter().enumerate() {
        let code = key_code(&f.key)?;
        if code != 0 && map.contains(&code) {
            return Err("Another saved search uses that shortcut.".into());
        }
        map[i] = code;
    }
    Ok(map)
}
fn publish(keys: [isize; 12]) {
    for (slot, code) in KEYS.iter().zip(keys) {
        slot.store(code, Ordering::Release)
    }
}
#[derive(Default)]
pub(super) struct Tools {
    pub prefs: Prefs,
    history: History,
    pub page: i32,
    valid: bool,
    history_valid: bool,
    sel: Option<usize>,
    confirm: bool,
    draft: String,
    typed: String,
    selected_tabs: Option<BTreeSet<String>>,
    league: String,
    loaded: Vec<Entry>,
    tabs: Vec<String>,
    pub copied: String,
}
impl Tools {
    pub fn load(dir: &Path, harness: bool) -> Self {
        let cfg = crate::store::read::<Prefs>(&dir.join("tools.json"));
        let history = crate::store::read::<History>(&dir.join("wealth.json"));
        let valid = cfg
            .as_ref()
            .is_ok_and(|p| p.validate().is_ok() && keymap(p).is_ok());
        let prefs = if valid {
            cfg.unwrap()
        } else {
            Prefs::default()
        };
        if !harness {
            publish(keymap(&prefs).unwrap_or_default());
        }
        Self {
            prefs,
            valid,
            history_valid: history.is_ok(),
            history: history.unwrap_or_default(),
            ..Self::default()
        }
    }
}
unsafe fn copy_plain(owner: HWND, text: &str) -> Result<(), String> {
    let data = w(text);
    let mem = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
    if mem.is_null() {
        return Err("Clipboard allocation failed.".into());
    }
    let ptr = GlobalLock(mem);
    if ptr.is_null() {
        GlobalFree(mem);
        return Err("Clipboard allocation failed.".into());
    }
    std::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u16, data.len());
    GlobalUnlock(mem);
    if OpenClipboard(owner) == 0 {
        GlobalFree(mem);
        return Err("Clipboard in use. Try again.".into());
    }
    let ok = EmptyClipboard() != 0 && !SetClipboardData(13, mem).is_null();
    CloseClipboard();
    if !ok {
        GlobalFree(mem);
        return Err("Could not copy search.".into());
    }
    Ok(())
}
impl App {
    unsafe fn hnd(&self, id: i32) -> HWND {
        GetDlgItem(self.root, id)
    }
    unsafe fn val(&self, id: i32) -> String {
        window_text(self.hnd(id)).trim().to_owned()
    }
    unsafe fn put(&self, id: i32, text: &str) {
        show(self.hnd(id), text)
    }
    unsafe fn field(&mut self, id: i32, s: &str, x: i32, y: i32, wid: i32) {
        self.control(
            "EDIT",
            s,
            id,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            x,
            y,
            wid,
            27,
        );
    }
    unsafe fn area(&mut self, id: i32, s: &str, x: i32, y: i32, wid: i32, ht: i32, read: bool) {
        let h = self.control(
            "EDIT",
            s,
            id,
            WS_TABSTOP
                | WS_VSCROLL
                | WS_BORDER
                | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32
                | if read { ES_READONLY as u32 } else { 0 },
            x,
            y,
            wid,
            ht,
        );
        SendMessageW(h, EM_SETLIMITTEXT, 200000, 0);
    }
    unsafe fn lines(
        &mut self,
        id: i32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        multi: bool,
    ) -> HWND {
        let h = self.control(
            "LISTBOX",
            "",
            id,
            WS_BORDER
                | WS_TABSTOP
                | WS_VSCROLL
                | (LBS_NOINTEGRALHEIGHT | LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS) as u32
                | if multi { LBS_MULTIPLESEL as u32 } else { 0 },
            x,
            y,
            width,
            height,
        );
        SendMessageW(h, LB_SETITEMHEIGHT, 0, self.sp(23) as isize);
        h
    }
    unsafe fn add_line(&self, id: i32, s: &str) {
        SendMessageW(self.hnd(id), LB_ADDSTRING, 0, w(s).as_ptr() as isize);
    }
    unsafe fn title_at(&mut self, text: &str, x: i32, y: i32, width: i32) {
        self.control("STATIC", text, 0, 0x80, x, y, width, 21);
    }
    unsafe fn choice(&mut self, id: i32, items: &[&str], x: i32, y: i32, width: i32, edit: bool) {
        let h = self.control(
            "COMBOBOX",
            "",
            id,
            WS_TABSTOP
                | WS_VSCROLL
                | if edit {
                    CBS_DROPDOWN as u32
                } else {
                    CBS_DROPDOWNLIST as u32
                },
            x,
            y,
            width,
            225,
        );
        for s in items {
            SendMessageW(h, CB_ADDSTRING, 0, w(s).as_ptr() as isize);
        }
        SendMessageW(h, CB_SETCURSEL, 0, 0);
    }
    pub(super) unsafe fn paint_tools(&self, dc: HDC) {
        let r = |a, b, c, e| RECT {
            left: self.sp(a),
            top: self.sp(b),
            right: self.sp(c),
            bottom: self.sp(e),
        };
        for (rect, color) in [
            (r(0, 0, 1010, 666), 0x171416),
            (r(0, 48, 1010, 118), 0x271619),
            (r(16, 54, 744, 111), 0x941e29),
            (r(26, 60, 706, 105), 0xb52a34),
            (r(18, 130, 992, 596), 0xf0e2cc),
            (r(18, 593, 992, 596), 0xc83940),
            (r(18, 611, 24, 648), 0xcd3842),
        ] {
            price_ui::fill(dc, rect, color)
        }
        let caption = match self.tools.page {
            RULES => "MODIFIER RULES",
            AREAS => "WAYSTONE CHECK",
            FIND => "STASH FIND",
            _ => "WEALTH TRACKER",
        };
        crate::desk_ink::tools_banner(dc, self.dpi, caption, self.tools.page - RULES + 1);
    }
    pub(super) unsafe fn tools_page(&mut self, page: i32) {
        self.remember_import();
        self.clear_offers();
        self.mode = Mode::Tools;
        self.tools.page = page;
        self.tools.confirm = false;
        KillTimer(self.root, STATUS_TIMER);
        self.price_presented = false;
        self.return_to = null_mut();
        self.pinned_price = false;
        KillTimer(self.root, PIN_WATCH);
        self.resize(false);
        self.plain_reset("Animori Poe | Tools");
        for (id, text, x, width) in [
            (RULES, "Modifier rules", 18, 152),
            (AREAS, "Waystones", 178, 137),
            (FIND, "Stash find", 323, 130),
            (WEALTH, "Wealth Tracker", 461, 159),
            (UI_MODE, "Loot Ledger", 683, 123),
            (BSETTINGS, "Settings", 814, 108),
            (BCLOSE, "×", 950, 41),
        ] {
            self.btn(text, id, x, 8, width);
        }
        self.c.status = self.label("", 38, 614, 932, 40);
        if page == WEALTH {
            self.wealth_ui()
        } else {
            self.edit_ui(page)
        }
        if !self.tools.valid && page != WEALTH {
            self.status("Saved rules are invalid. Original file preserved. Saving is disabled.");
        }
        self.publish_style();
        theme::redraw(self.root);
    }
    unsafe fn edit_ui(&mut self, page: i32) {
        let is_rule = page == RULES;
        let is_area = page == AREAS;
        let names: Vec<String> = if is_rule {
            self.tools
                .prefs
                .rules
                .iter()
                .map(|r| format!("{}  /  {}   {}", r.category, r.action, r.pattern))
                .collect()
        } else if is_area {
            self.tools
                .prefs
                .builds
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    format!(
                        "{}{}",
                        if i == self.tools.prefs.active {
                            "[Active]  "
                        } else {
                            ""
                        },
                        b.name
                    )
                })
                .collect()
        } else {
            self.tools
                .prefs
                .finds
                .iter()
                .map(|f| format!("{}    {}", f.name, f.key))
                .collect()
        };
        self.title_at(
            if is_rule {
                "SELECTION ORDER"
            } else if is_area {
                "BUILD PRESETS"
            } else {
                "SAVED SEARCHES"
            },
            40,
            151,
            320,
        );
        self.lines(INDEX, 40, 181, 328, 283, false);
        for n in &names {
            self.add_line(INDEX, n)
        }
        self.btn("New", NEW, 40, 476, 99);
        self.btn("Delete", REMOVE, 148, 476, 99);
        self.btn("Reset", RESET, 256, 476, 112);
        if is_rule {
            self.title_at("Category or item class", 398, 151, 315);
            self.title_at("Action", 764, 151, 189);
            self.choice(
                A,
                &[
                    "*",
                    "weapon",
                    "armour",
                    "accessory",
                    "accessory.ring",
                    "accessory.amulet",
                    "accessory.belt",
                    "armour.gloves",
                    "armour.boots",
                    "jewel",
                    "map.waystone",
                    "flask",
                ],
                398,
                180,
                345,
                true,
            );
            self.choice(B, &["Select", "Skip", "Only"], 764, 180, 202, false);
            self.title_at("Mod text (regex)  /  =exact Trade ID", 398, 222, 565);
            self.field(C, "", 398, 248, 568);
            for (i, (id, s)) in [
                (D, "Roll at least"),
                (E, "Min % of roll"),
                (F, "Max % of roll"),
            ]
            .iter()
            .enumerate()
            {
                let x = 398 + i as i32 * 196;
                self.title_at(s, x, 291, 174);
                self.field(*id, "", x, 317, 174)
            }
            self.title_at(
                "Blank limits keep profile defaults. 90 and 110 use ±10%.",
                398,
                357,
                568,
            );
            self.title_at(
                "Only starts from zero selected mods. Later matching rules win.",
                398,
                385,
                568,
            );
            self.check(COMPACT, self.tools.prefs.compact, 398, 420);
            self.title_at(
                "Compact price card  /  show up to four rows before expanding",
                428,
                422,
                538,
            );
            let stats = self
                .filters
                .iter()
                .filter(|s| s.id.contains(".stat_"))
                .map(|s| format!("{}   /   {}", s.caption, s.id))
                .collect::<Vec<_>>();
            if !stats.is_empty() {
                self.title_at("Last checked item", 40, 548, 185);
                self.choice(
                    STAT,
                    &stats.iter().map(String::as_str).collect::<Vec<_>>(),
                    221,
                    542,
                    745,
                    false,
                );
                let which = self
                    .filters
                    .iter()
                    .filter(|s| s.id.contains(".stat_"))
                    .position(|s| s.enabled && s.manual)
                    .unwrap_or(0);
                SendMessageW(self.hnd(STAT), CB_SETCURSEL, which, 0);
            }
            let use_stat = self.btn("Use item modifier", PULL, 398, 476, 205);
            EnableWindow(use_stat, (!stats.is_empty()) as i32);
            self.btn("Save display", TOGGLE, 612, 476, 145);
            self.status("Rules run once when Alt+E opens an item. You can still change every filter and range.");
        } else if is_area {
            self.title_at("Build name", 398, 151, 560);
            self.field(A, "", 398, 180, 568);
            self.title_at(
                "One pattern per line. Prefix ! for AVOID. Other matches show WATCH.",
                398,
                222,
                572,
            );
            self.area(B, "", 398, 252, 568, 158, false);
            self.title_at(
                "The active build is checked automatically on Alt+E for Waystones.",
                398,
                424,
                565,
            );
            self.btn("Test last Waystone", TEST, 398, 476, 188);
            self.status("Warnings use the printed English modifiers, including those without a known Trade ID.");
        } else {
            self.title_at("Preset name", 398, 151, 339);
            self.title_at("Shortcut (optional)", 764, 151, 201);
            self.field(A, "", 398, 180, 344);
            self.field(B, "", 764, 180, 202);
            self.title_at("Stash query   /   up to 50 characters", 398, 229, 565);
            self.field(C, "", 398, 256, 568);
            self.title_at(
                "Use {item} for the last Alt+E item. Example shortcut   Alt+Shift+J",
                398,
                300,
                565,
            );
            self.title_at(
                "Press a saved shortcut in game to copy its query.",
                398,
                343,
                565,
            );
            self.title_at(
                "Open stash search yourself with Ctrl+F and paste with Ctrl+V.",
                398,
                371,
                565,
            );
            self.btn("Use last item", PULL, 398, 476, 166);
            self.btn("Copy query", COPY, 580, 476, 160);
            self.status("Shortcuts are optional. Copy replaces the clipboard. The game receives no simulated input.");
        }
        self.btn(
            if is_area {
                "Save and activate"
            } else if is_rule {
                "Save rule"
            } else {
                "Save search"
            },
            APPLY,
            779,
            476,
            187,
        );
        if !is_rule || self.hnd(STAT).is_null() {
            self.title_at(if is_rule{"Match an actual mod on the item. Example     increased Attack Speed     ·     Category  weapon     ·     Min  90"}
    else if is_area{"Warnings depend on your build. An empty result is not a guarantee that a map is safe."}
    else{"Quoted patterns are checked locally. The game's search syntax can differ."},40,548,918);
        }
        let ix = if is_area {
            Some(self.tools.prefs.active)
        } else if names.is_empty() {
            None
        } else {
            Some(0)
        };
        self.choose_tool(ix)
    }
    unsafe fn choose_tool(&mut self, i: Option<usize>) {
        self.tools.sel = i;
        self.tools.confirm = false;
        SendMessageW(self.hnd(INDEX), LB_SETCURSEL, i.unwrap_or(usize::MAX), 0);
        match self.tools.page {
            RULES => {
                let r = i.and_then(|n| self.tools.prefs.rules.get(n));
                self.put(A, r.map_or("*", |r| &r.category));
                self.put(C, r.map_or("", |r| &r.pattern));
                SendMessageW(
                    self.hnd(B),
                    CB_SETCURSEL,
                    match r.map(|r| r.action.as_str()) {
                        Some("Skip") => 1,
                        Some("Only") => 2,
                        _ => 0,
                    },
                    0,
                );
                for (id, value) in [
                    (D, r.and_then(|r| r.minimum_roll)),
                    (E, r.and_then(|r| r.low)),
                    (F, r.and_then(|r| r.high)),
                ] {
                    self.put(id, &value.map(|n| n.to_string()).unwrap_or_default())
                }
            }
            AREAS => {
                let b = i.and_then(|n| self.tools.prefs.builds.get(n));
                self.put(A, b.map_or("", |b| &b.name));
                self.put(
                    B,
                    &b.map_or("", |b| b.lines.as_str())
                        .lines()
                        .collect::<Vec<_>>()
                        .join("\r\n"),
                );
            }
            FIND => {
                let f = i.and_then(|n| self.tools.prefs.finds.get(n));
                self.put(A, f.map_or("", |f| &f.name));
                self.put(B, f.map_or("", |f| &f.key));
                self.put(C, f.map_or("", |f| &f.query));
            }
            _ => (),
        }
    }
    unsafe fn remember_import(&mut self) {
        if matches!(self.mode, Mode::Tools) && self.tools.page == WEALTH && !self.hnd(A).is_null() {
            self.tools.typed = self.val(A);
            if !self.tools.loaded.is_empty() {
                self.tools.selected_tabs = Some(self.selected_tabs());
            }
        }
    }
    unsafe fn wealth_ui(&mut self) {
        let league = self.settings.league().to_owned();
        if self.tools.league != league {
            self.tools.league = league.clone();
            self.tools.draft.clear();
            self.tools.typed.clear();
            self.tools.selected_tabs = None;
            self.tools.loaded.clear();
            self.tools.tabs.clear();
        }
        self.title_at(&format!("MANUAL STASH   /   {league}"), 40, 150, 430);
        self.title_at(
            "Tab  |  Item  |  Count  |  Unit chaos (optional)",
            40,
            178,
            430,
        );
        self.area(A, &self.tools.typed.clone(), 40, 206, 434, 115, false);
        SendMessageW(
            self.hnd(A),
            0x1501,
            1,
            w("Currency | Divine Orb | 2").as_ptr() as isize,
        );
        self.btn("Read tabs", RELOAD, 40, 333, 126);
        self.btn("Refresh prices", BREFRESH, 179, 333, 139);
        self.btn("Preview", TEST, 331, 333, 143);
        self.title_at("Include tabs  /  click to toggle", 40, 382, 260);
        self.lines(TABS, 40, 409, 205, 111, true);
        self.title_at("Saved snapshots", 262, 382, 215);
        self.lines(INDEX, 262, 409, 212, 111, false);
        self.title_at("ESTIMATES  /  CHAOS", 498, 150, 454);
        self.area(RESULT, "", 498, 180, 470, 340, true);
        self.btn("View snapshot", OPEN, 262, 537, 212);
        self.btn("Save snapshot", APPLY, 749, 537, 219);
        self.btn("Select all", CHECK, 40, 537, 205);
        self.title_at("poe.ninja  /  manual", 498, 544, 243);
        let mut count = 0;
        for s in self
            .tools
            .history
            .snapshots
            .iter()
            .filter(|s| s.league == league)
        {
            let price = if s.excluded == s.rows.len() {
                "?".into()
            } else {
                format!("~{:.1}c", s.total)
            };
            self.add_line(INDEX, &format!("{}   {price}", s.at.format("%d %b %H:%M")));
            count += 1;
        }
        if count > 0 {
            SendMessageW(self.hnd(INDEX), LB_SETCURSEL, 0, 0);
        }
        self.put(RESULT,"PoE 2 account stashes unavailable.\r\n\r\nPaste a manual list or spreadsheet rows.\r\nUse one item per line. Example:\r\nCurrency | Divine Orb | 2\r\nMaps | Waystone | 1 | 5\r\n\r\nRead tabs, choose a subset and preview.\r\nA manual unit price overrides the cache.\r\nStale and unknown rows are excluded.\r\n\r\nHistory keeps the last 40 local snapshots.");
        if !self.tools.draft.is_empty() && self.tools.draft == self.tools.typed {
            let previous = self.tools.selected_tabs.clone();
            if self.read_tabs().is_ok()
                && let Some(tabs) = previous
            {
                for (n, tab) in self.tools.tabs.iter().enumerate() {
                    SendMessageW(
                        self.hnd(TABS),
                        LB_SETSEL,
                        tabs.contains(tab) as usize,
                        n as isize,
                    );
                }
                self.tools.selected_tabs = Some(tabs);
            }
        } else if self.tools.typed != self.tools.draft {
            self.tools.loaded.clear();
            self.tools.tabs.clear();
        }
        self.status(if self.tools.history_valid{"Manual import only. No account access. Switch league in Settings. Snapshots are independent of Farm Journal."}
      else{"Snapshot file unreadable. Saving is disabled to preserve the original."});
    }
    unsafe fn read_tabs(&mut self) -> Result<(), String> {
        let draft = self.val(A);
        let entries = toolkit::parse(&draft)?;
        self.tools.typed = draft.clone();
        self.tools.draft = draft;
        self.tools.selected_tabs = None;
        self.tools.tabs = entries
            .iter()
            .map(|e| e.tab.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        self.tools.loaded = entries;
        SendMessageW(self.hnd(TABS), LB_RESETCONTENT, 0, 0);
        for tab in &self.tools.tabs {
            self.add_line(TABS, tab)
        }
        SendMessageW(self.hnd(TABS), LB_SETSEL, 1, -1);
        Ok(())
    }
    unsafe fn selected_tabs(&self) -> BTreeSet<String> {
        self.tools
            .tabs
            .iter()
            .enumerate()
            .filter(|(i, _)| SendMessageW(self.hnd(TABS), LB_GETSEL, *i, 0) > 0)
            .map(|(_, s)| s.clone())
            .collect()
    }
    unsafe fn wealth_action(&mut self, id: i32) -> Result<String, String> {
        if id == RELOAD {
            self.read_tabs()?;
            self.put(
                RESULT,
                "Select tabs on the left, then preview or save a snapshot.",
            );
            return Ok(format!(
                "{} rows in {} tabs. All selected.",
                self.tools.loaded.len(),
                self.tools.tabs.len()
            ));
        }
        if id == CHECK {
            SendMessageW(self.hnd(TABS), LB_SETSEL, 1, -1);
            self.tools.selected_tabs = Some(self.selected_tabs());
            self.put(
                RESULT,
                "Selection changed. Preview again to update the total.",
            );
            return Ok("All loaded tabs selected.".into());
        }
        if id == OPEN {
            let index = SendMessageW(self.hnd(INDEX), LB_GETCURSEL, 0, 0);
            if index < 0 {
                return Err("Choose a saved snapshot.".into());
            }
            let Some(s) = self
                .tools
                .history
                .snapshots
                .iter()
                .filter(|s| s.league == self.settings.league())
                .nth(index as usize)
            else {
                return Err("No matching snapshot.".into());
            };
            self.put(RESULT, &s.report(&self.tools.history));
            return Ok("Saved values at capture time. Prices have not been refreshed.".into());
        }
        if self.val(A) != self.tools.draft || self.tools.loaded.is_empty() {
            return Err("Read tabs again after changing your import.".into());
        }
        let chosen = self.selected_tabs();
        self.tools.selected_tabs = Some(chosen.clone());
        let snap = Snapshot::calculate(
            self.settings.league(),
            &self.tools.loaded,
            &chosen,
            &self.book,
            Utc::now(),
        )?;
        self.put(RESULT, &snap.report(&self.tools.history));
        if id != APPLY {
            return Ok("Preview only. Manual values override cached prices. Excluded rows have no reliable price.".into());
        }
        if !self.tools.history_valid {
            return Err("Snapshot file unreadable. Saving disabled.".into());
        }
        let mut h = self.tools.history.clone();
        h.add(snap);
        crate::store::write(&self.store.data_dir().join("wealth.json"), &h)
            .map_err(|e| format!("Snapshot not saved: {e}"))?;
        self.tools.history = h;
        let s = &self.tools.history.snapshots[0];
        let price = if s.excluded == s.rows.len() {
            "?".into()
        } else {
            format!("~{:.1}c", s.total)
        };
        SendMessageW(
            self.hnd(INDEX),
            LB_INSERTSTRING,
            0,
            w(&format!("{}   {price}", s.at.format("%d %b %H:%M"))).as_ptr() as isize,
        );
        let count = self
            .tools
            .history
            .snapshots
            .iter()
            .filter(|s| s.league == self.settings.league())
            .count();
        if SendMessageW(self.hnd(INDEX), LB_GETCOUNT, 0, 0) > count as isize {
            SendMessageW(self.hnd(INDEX), LB_DELETESTRING, count, 0);
        }
        SendMessageW(self.hnd(INDEX), LB_SETCURSEL, 0, 0);
        Ok("Snapshot saved locally. Compare only complete snapshots with the same league and tabs.".into())
    }
    pub(super) fn stone(&self) -> bool {
        self.item["Category"] == "map.waystone"
            || self
                .raw_item
                .lines()
                .take(2)
                .any(|v| v.trim() == "Item Class: Waystones")
    }
    unsafe fn export_find(&mut self, query: String) -> Result<String, String> {
        if self.pending.is_some() {
            return Err("Wait for item capture to finish.".into());
        }
        let value = if query == "{item}" {
            let label = if self.item["Unique"] == true {
                self.item["Name"].as_str()
            } else {
                self.item["Base"].as_str()
            };
            label
                .filter(|s| {
                    !s.trim().is_empty()
                        && s.encode_utf16().count() <= 50
                        && !s.chars().any(char::is_control)
                })
                .ok_or("Check an item with Alt+E first. Maximum 50 characters.")?
                .to_string()
        } else {
            query
        };
        if !self.fixture {
            copy_plain(self.root, &value)?;
        } else {
            self.tools.copied = value;
        }
        Ok("Query copied. Open stash search and paste.".into())
    }
    pub(super) unsafe fn fire_search(&mut self, n: usize) {
        if let Some(f) = self.tools.prefs.finds.get(n) {
            let query = f.query.clone();
            if let Err(e) = self.export_find(query) {
                self.status(&e);
            }
        }
    }
    unsafe fn commit_tools(&mut self, id: i32) -> Result<String, String> {
        let page = self.tools.page;
        let mut p = self.tools.prefs.clone();
        let mut selected = self.tools.sel;
        if page == WEALTH {
            return self.wealth_action(id);
        }
        if id == NEW {
            self.choose_tool(None);
            return Ok("New entry. Save when ready.".into());
        }
        if id == PULL {
            if page == FIND {
                let name = if self.item["Unique"] == true {
                    self.item["Name"].as_str()
                } else {
                    self.item["Base"].as_str()
                }
                .filter(|s| !s.is_empty())
                .ok_or("Check an item first with Alt+E.")?;
                self.put(C, name);
                self.put(A, name);
                return Ok("Last checked item inserted. Copy now or save as a preset.".into());
            }
            let ix = SendMessageW(self.hnd(STAT), CB_GETCURSEL, 0, 0);
            let f = self
                .filters
                .iter()
                .filter(|s| s.id.contains(".stat_"))
                .nth(ix as usize)
                .ok_or("Choose an item modifier first.")?;
            self.put(C, &format!("={}", f.id));
            self.put(A, self.item["Category"].as_str().unwrap_or("*"));
            return Ok(format!("Using the exact Trade ID for {}", f.caption));
        }
        if id == COPY {
            let f = Finder {
                name: "Draft".into(),
                key: String::new(),
                query: self.val(C),
            };
            f.validate()?;
            return self.export_find(f.query);
        }
        if id == TEST {
            if !self.stone() {
                return Err("Check a Waystone with Alt+E first.".into());
            }
            let b = Build {
                name: self.val(A),
                lines: self.val(B),
            };
            return Ok(b.check(&self.raw_item)?.replace("\r\n", "   /   "));
        }
        if !self.tools.valid {
            return Err("Saved configuration unreadable. The original is preserved.".into());
        }
        if id == RESET {
            if !self.tools.confirm {
                self.tools.confirm = true;
                return Ok("Press Reset again to restore defaults for this page.".into());
            }
            self.tools.confirm = false;
            match page {
                RULES => {
                    p.rules.clear();
                    p.compact = false
                }
                AREAS => {
                    p.builds = Prefs::default().builds;
                    p.active = 0
                }
                _ => p.finds = Prefs::default().finds,
            }
            selected = None;
        } else if id == REMOVE {
            let n = selected.ok_or("Choose an entry to delete.")?;
            match page {
                RULES => {
                    p.rules.remove(n);
                }
                AREAS => {
                    if p.builds.len() == 1 {
                        return Err("Keep one build preset.".into());
                    }
                    p.builds.remove(n);
                    if n <= p.active {
                        p.active = p.active.saturating_sub(1)
                    }
                }
                _ => {
                    p.finds.remove(n);
                }
            }
            selected = None;
        } else if page == RULES {
            p.compact = SendMessageW(self.hnd(COMPACT), BM_GETCHECK, 0, 0) == 1;
            if id != TOGGLE {
                let rule = Rule {
                    category: self.val(A),
                    pattern: self.val(C),
                    action: self.val(B),
                    minimum_roll: toolkit::optional(&self.val(D))?,
                    low: toolkit::optional(&self.val(E))?,
                    high: toolkit::optional(&self.val(F))?,
                };
                if let Some(n) = selected {
                    p.rules[n] = rule
                } else {
                    selected = Some(p.rules.len());
                    p.rules.push(rule)
                }
            }
        } else if page == AREAS {
            let b = Build {
                name: self.val(A),
                lines: self.val(B),
            };
            if let Some(n) = selected {
                p.builds[n] = b;
                p.active = n
            } else {
                p.active = p.builds.len();
                p.builds.push(b);
                selected = Some(p.active)
            }
        } else {
            let f = Finder {
                name: self.val(A),
                key: self.val(B),
                query: self.val(C),
            };
            if let Some(n) = selected {
                p.finds[n] = f
            } else {
                selected = Some(p.finds.len());
                p.finds.push(f)
            }
        }
        p.validate()?;
        let keys = keymap(&p)?;
        crate::store::write(&self.store.data_dir().join("tools.json"), &p)
            .map_err(|e| format!("Could not save tools: {e}"))?;
        self.tools.prefs = p;
        if !self.fixture {
            publish(keys)
        }
        if id != TOGGLE {
            self.tools_page(page);
            if selected.is_some() {
                self.choose_tool(selected)
            }
        }
        Ok(if id == TOGGLE {
            "Display saved. Modifier draft not saved."
        } else if page == RULES {
            "Saved. Check the next item with Alt+E to apply these defaults."
        } else if page == AREAS {
            "Build active. Check a Waystone with Alt+E."
        } else {
            "Search settings saved locally."
        }
        .into())
    }
    pub(super) unsafe fn tools_action(&mut self, id: i32, notice: usize) {
        if self.tools.page == WEALTH && id == TABS && notice == LBN_SELCHANGE as usize {
            self.tools.selected_tabs = Some(self.selected_tabs());
            self.put(
                RESULT,
                "Selection changed. Preview again to update the total.",
            );
            return;
        }
        if self.tools.page == WEALTH && id == A && notice == EN_CHANGE as usize {
            self.tools.typed = self.val(A);
            self.put(
                RESULT,
                "Import changed. Read tabs again before saving a snapshot.",
            );
            return;
        }
        if id == INDEX && notice == LBN_DBLCLK as usize && self.tools.page == WEALTH {
            let msg = self.wealth_action(OPEN).unwrap_or_else(|e| e);
            self.status(&msg);
            return;
        }
        if id == INDEX && notice == LBN_SELCHANGE as usize && self.tools.page != WEALTH {
            let s = SendMessageW(self.hnd(INDEX), LB_GETCURSEL, 0, 0);
            if s >= 0 {
                self.choose_tool(Some(s as usize));
            }
            return;
        }
        if id != RESET {
            self.tools.confirm = false
        }
        if notice != 0 {
            return;
        }
        match id {
            UI_MODE => self.home(),
            BSETTINGS => self.build_settings(),
            BREFRESH => {
                if self.val(A) != self.tools.draft || self.tools.loaded.is_empty() {
                    self.status("Read tabs before refreshing their prices.");
                    return;
                }
                let tabs = self.selected_tabs();
                if tabs.is_empty() {
                    self.status("Choose the tabs to refresh.");
                    return;
                }
                let mut feeds = Vec::new();
                for e in self
                    .tools
                    .loaded
                    .iter()
                    .filter(|e| e.unit.is_none() && tabs.contains(&e.tab))
                {
                    let desired = if animori_market::exact_unique_label(&e.name).is_some()
                        || e.name.starts_with("Omen of ")
                    {
                        crate::price_flow::ritual_categories(std::slice::from_ref(&e.name))
                    } else if matches!(
                        e.name.to_ascii_lowercase().as_str(),
                        "divine orb"
                            | "exalted orb"
                            | "chaos orb"
                            | "orb of annulment"
                            | "orb of chance"
                            | "orb of alchemy"
                            | "regal orb"
                            | "orb of transmutation"
                            | "orb of augmentation"
                            | "mirror of kalandra"
                    ) {
                        vec!["Currency"]
                    } else {
                        crate::price_flow::MANUAL.to_vec()
                    };
                    for feed in desired {
                        if !feeds.contains(&feed) {
                            feeds.push(feed)
                        }
                    }
                }
                if feeds.is_empty() {
                    self.status("These rows already use your manual prices.");
                    return;
                }
                self.request_prices(&feeds, true)
            }
            APPLY | NEW | REMOVE | RESET | TEST | COPY | PULL | RELOAD | OPEN | TOGGLE | CHECK => {
                let msg = self.commit_tools(id).unwrap_or_else(|e| e);
                self.status(&msg)
            }
            _ => (),
        }
    }
}

impl App {
    pub(super) unsafe fn tool_proof(&mut self, scene: &str) -> anyhow::Result<()> {
        use anyhow::{Context, ensure};
        ensure!(self.fixture && shortcut(1, 'E' as isize) == PRICE);
        let item = |app: &mut Self, text: &str| -> anyhow::Result<()> {
            let (it, raw) = copied_item(Some(text.into())).map_err(anyhow::Error::msg)?;
            app.item_view(it, &raw);
            Ok(())
        };
        const WEAPON: &str = "Item Class: One Hand Swords\nRarity: Rare\nPreview Blade\nAncestral Sword\n--------\nPhysical Damage: 122-263\nAttacks per Second: 1.62\n--------\n15% increased Attack Speed\n+82 to Accuracy Rating\n+10 to all Attributes\n+40% to Fire Resistance\n+26% to Lightning Resistance\n+18 to Strength";
        const STONE: &str = "Item Class: Waystones\nRarity: Rare\nForgotten Crossing\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\n--------\nItem Level: 82\n--------\nPlayers have 42% less Recovery Rate of Life and Energy Shield\nMonsters deal 35% of Damage as Extra Chaos\nMonsters have 120% increased Critical Hit Chance";
        let update = |a: &mut Self, id| -> anyhow::Result<()> {
            ensure!(!a.hnd(id).is_null(), "Missing control {id}");
            a.command(id, BN_CLICKED as usize);
            Ok(())
        };
        self.tray_action(tray::TOOLS);
        ensure!(matches!(self.mode, Mode::Tools) && self.tools.page == RULES);
        if scene == "tools-settings" {
            update(self, BSETTINGS)?;
            return Ok(());
        }
        if scene == "tools-wealth-public" {
            self.tray_action(tray::WEALTH);
            self.put(
                A,
                "Currency | Divine Orb | 2\r\nCurrency | Exalted Orb | 3\r\nMaps | Waystone | 4",
            );
            update(self, RELOAD)?;
            SendMessageW(self.hnd(TABS), LB_SETSEL, 0, 1);
            ensure!(self.selected_tabs() == BTreeSet::from(["Currency".into()]));
            self.fixture = false;
            let start = Instant::now();
            update(self, BREFRESH)?;
            ensure!(
                self.prices_update
                    .as_ref()
                    .is_some_and(|j| j.req.feeds == vec!["Currency"]),
                "expected only currency"
            );
            while self.prices_update.is_some() && start.elapsed() < Duration::from_secs(15) {
                std::thread::sleep(Duration::from_millis(20));
                self.receive_book();
            }
            self.fixture = true;
            let elapsed = start.elapsed();
            ensure!(
                self.prices_update.is_none() && self.book.league == self.settings.league(),
                "{}",
                window_text(self.c.status)
            );
            let local = Instant::now();
            update(self, TEST)?;
            let warm = local.elapsed();
            ensure!(
                self.val(RESULT).contains("poe.ninja") && !self.val(RESULT).contains("Waystone"),
                "{}",
                self.val(RESULT)
            );
            update(self, APPLY)?;
            let saved = Tools::load(self.store.data_dir(), true);
            ensure!(
                saved.history.snapshots.len() == 1
                    && saved.history.snapshots[0].excluded == 0
                    && saved.history.snapshots[0].rows.len() == 2
            );
            let cached = self.store.book()?;
            ensure!(cached.league == self.settings.league());
            self.status("Manual test quantities. Fresh poe.ninja prices. No account access or automatic stash read.");
            println!(
                "Win32 manual rows > read tabs > Currency only > public poe.ninja Refresh prices {elapsed:?} > cached preview {warm:?} > saved and reopened.\n{}",
                self.val(RESULT)
            );
            return Ok(());
        }
        if scene.starts_with("tools-wealth") {
            self.tray_action(tray::WEALTH);
            self.put(A,"Currency | Divine Orb | 2 | 18.5\r\nCurrency | Exalted Orb | 30 | 0.24\r\nMaps | Waystone | 5 | 1.5\r\nJewels | Unknown Jewel | 1");
            update(self, RELOAD)?;
            ensure!(self.tools.tabs.len() == 3, "{}", window_text(self.c.status));
            SendMessageW(self.hnd(TABS), LB_SETSEL, 0, 2);
            update(self, TEST)?;
            ensure!(
                self.val(RESULT).contains("44.20c known")
                    && self.val(RESULT).contains("1 excluded"),
                "{}",
                self.val(RESULT)
            );
            update(self, APPLY)?;
            let loaded = Tools::load(self.store.data_dir(), true);
            ensure!(
                loaded.history.snapshots.len() == 1 && loaded.history.snapshots[0].rows.len() == 3
            );
            ensure!(!self.store.data_dir().join("farm-ledger.json").exists());
            update(self, OPEN)?;
            ensure!(
                self.val(RESULT).contains("Unknown Jewel")
                    && !self.val(RESULT).contains("Waystone")
            );
            self.status("Test rows  /  two selected tabs, one unknown excluded, manual values saved and reloaded.");
            println!(
                "Manual import > 2 of 3 tabs > preview > 44.20c known, one excluded > snapshot reload. No account or Farm Journal."
            );
            return Ok(());
        }
        if scene == "tools-find" {
            item(self, WEAPON)?;
            self.tray_action(tray::TOOLS);
            update(self, FIND)?;
            update(self, NEW)?;
            update(self, PULL)?;
            ensure!(self.val(C) == "Ancestral Sword", "{}", self.val(C));
            self.put(C, "{item}");
            update(self, COPY)?;
            ensure!(self.tools.copied == "Ancestral Sword");
            self.put(A, "Swords and bows");
            self.put(C, "\"sword|bow\"");
            self.put(B, "Alt+E");
            update(self, APPLY)?;
            ensure!(self.tools.prefs.finds.len() == 2, "collision accepted");
            self.put(B, "Alt+Shift+J");
            update(self, APPLY)?;
            let saved = Tools::load(self.store.data_dir(), true);
            let keys = keymap(&saved.prefs).map_err(anyhow::Error::msg)?;
            ensure!(
                keys[2] == parse_key("Alt+Shift+J").unwrap(),
                "{}",
                window_text(self.c.status)
            );
            publish(keys);
            let n = bound(keys[2]).context("shortcut dispatch")?;
            self.fire_search(n);
            publish([0; 12]);
            ensure!(self.tools.copied == "\"sword|bow\"");
            self.tools.copied.clear();
            update(self, COPY)?;
            ensure!(self.tools.copied == "\"sword|bow\"");
            self.status("Test only  /  query routed to a private buffer. No system clipboard write or game input.");
            println!(
                "Last base > saved regex > Alt+E conflict rejected > Alt+Shift+J mapped > private clipboard sink + Copy matched."
            );
            return Ok(());
        }
        if scene == "tools-pull" {
            item(self, WEAPON)?;
            self.tray_action(tray::TOOLS);
            update(self, NEW)?;
            let ix = self
                .filters
                .iter()
                .filter(|s| s.id.contains(".stat_"))
                .position(|s| s.id == "explicit.stat_210067635")
                .context("local mod")?;
            SendMessageW(self.hnd(STAT), CB_SETCURSEL, ix, 0);
            update(self, PULL)?;
            ensure!(self.val(C) == "=explicit.stat_210067635", "{}", self.val(C));
            self.put(E, "90");
            update(self, APPLY)?;
            ensure!(self.tools.prefs.rules[0].pattern == "=explicit.stat_210067635");
            println!(
                "Native item selector > exact local stat > save > category {}",
                self.tools.prefs.rules[0].category
            );
            return Ok(());
        }
        if scene == "tools-map" || scene == "tools-warning" {
            update(self, AREAS)?;
            self.choose_tool(Some(1));
            update(self, APPLY)?;
            self.tools.prefs = Tools::load(self.store.data_dir(), true).prefs;
            ensure!(self.tools.prefs.active == 1);
            if scene == "tools-map" {
                return Ok(());
            }
            item(self, STONE)?;
            let check = window_text(self.c.details);
            ensure!(
                self.stone()
                    && check.contains("AVOID")
                    && check.contains("WATCH")
                    && check.contains("Energy shield"),
                "{}",
                check
            );
            self.command(SHOW_DETAILS, 0);
            ensure!(window_text(self.c.details).contains("Waystone Tier: 15"));
            self.command(SHOW_DETAILS, 0);
            ensure!(window_text(self.c.details) == check);
            println!(
                "Waystone clipboard > active Energy shield checks > original text > same warnings.\n{check}"
            );
            return Ok(());
        }
        if scene.starts_with("tools-lots") || scene == "tools-offline" {
            if scene == "tools-offline" {
                self.fixture = false
            }
            self.settings.anonymous_listings = true;
            if scene == "tools-offline" {
                item(self, WEAPON)?;
            } else {
                item(
                    self,
                    "Item Class: Rings\nRarity: Rare\nTest Band\nGold Ring\n--------\n+53% to Cold Resistance\n+84 to maximum Life\n+27 to Strength",
                )?;
            }
            if scene == "tools-offline" {
                ensure!(
                    self.offers.is_empty() && window_text(self.c.no_offers).contains("unavailable")
                );
                ensure!(
                    self.current_trade_link()
                        .map_err(anyhow::Error::msg)?
                        .starts_with("https://pathofexile2.com/")
                );
                println!(
                    "Production card: native source unavailable, official Trade link available. No navigation."
                );
                return Ok(());
            }
            if scene == "tools-lots-loading" {
                self.mark_offer_progress(false);
                return Ok(());
            }
            if scene == "tools-lots-error" {
                self.offer_error = Some(market::MarketError::Blocked);
                self.set_offer_visible(false);
                show(self.c.offer_status, "Search unavailable");
                self.status("Test error. Open on PoE Trade keeps your current criteria.");
                return Ok(());
            }
            self.command(BCHECK, 0);
            let first = self.offers.len();
            ensure!(
                first > 0 && self.cursor.is_some(),
                "first: {first} {}",
                window_text(self.c.status)
            );
            self.command(MORE_OFFERS, 0);
            ensure!(
                self.offers.len() > first,
                "no next page: {}",
                window_text(self.c.status)
            );
            let count = self.offers.len();
            SendMessageW(self.c.table, LB_SETCURSEL, first, 0);
            self.show_selected_offer(false);
            ensure!(
                self.full_offer.is_some() && window_text(self.c.details).contains("Listed ask")
            );
            if scene == "tools-lots" {
                self.close_price_preview();
                SendMessageW(self.c.table, LB_SETTOPINDEX, first / 2, 0);
            }
            println!(
                "Fixture price table > {first} rows > More > {count} > selected row > full listing. No live sellers."
            );
            return Ok(());
        }
        update(self, NEW)?;
        self.put(A, "weapon");
        self.put(C, "increased Attack Speed");
        self.put(D, "12");
        self.put(E, "90");
        self.put(F, "110");
        SendMessageW(self.hnd(B), CB_SETCURSEL, 2, 0);
        SendMessageW(self.hnd(COMPACT), BM_SETCHECK, 1, 0);
        update(self, APPLY)?;
        self.tools.prefs = Tools::load(self.store.data_dir(), true).prefs;
        ensure!(
            self.tools.prefs.rules.len() == 1 && self.tools.prefs.compact,
            "save failed {}",
            window_text(self.c.status)
        );
        if scene == "tools-rules" {
            return Ok(());
        }
        item(self, WEAPON)?;
        let q = self.current_query().map_err(anyhow::Error::msg)?;
        let f = &q["query"]["stats"][0]["filters"];
        ensure!(
            f.as_array().is_some_and(|a| a.len() == 1)
                && f[0]["id"] == "explicit.stat_210067635"
                && f[0]["value"]["min"].as_f64() == Some(13.5)
                && f[0]["value"]["max"].as_f64() == Some(16.5),
            "rules lost {q} category {}",
            self.item["Category"]
        );
        let url = self.current_trade_link().map_err(anyhow::Error::msg)?;
        println!("Selected weapon rule + compact > fresh item > 13.5 to 16.5 > URL {url}");
        if scene == "tools-reset" {
            self.tray_action(tray::TOOLS);
            update(self, RESET)?;
            update(self, RESET)?;
            let r = Tools::load(self.store.data_dir(), true);
            ensure!(r.prefs.rules.is_empty() && !r.prefs.compact);
            println!("Reset verified from disk.")
        }
        Ok(())
    }
}

/// Exercise the native BUTTON -> WM_COMMAND route on the isolated test desktop.
/// No game, installed profiles, foreground shortcuts or real clipboard required.
pub(super) unsafe fn native_clicks(root: HWND) -> anyhow::Result<()> {
    use anyhow::ensure;
    let h = |id: i32| GetDlgItem(root, id);
    let click = |id| -> anyhow::Result<()> {
        let b = h(id);
        ensure!(
            !b.is_null() && IsWindowEnabled(b) != 0,
            "Button {id} missing or disabled"
        );
        SendMessageW(b, BM_CLICK, 0, 0);
        Ok(())
    };
    click(BSETTINGS)?;
    click(RULES)?;
    click(NEW)?;
    show(h(A), "accessory.ring");
    show(h(C), "Fire Resistance");
    show(h(D), "5");
    show(h(E), "120");
    show(h(F), "110");
    click(APPLY)?;
    APP.with(|a| -> anyhow::Result<()> {
        let b = a.borrow();
        let app = b.as_ref().unwrap();
        ensure!(
            app.tools.prefs.rules.is_empty() && window_text(app.c.status).contains("ordered"),
            "Inverted bounds accepted"
        );
        Ok(())
    })?;
    show(h(E), "90");
    click(APPLY)?;
    APP.with(|a| -> anyhow::Result<()> {
        let b = a.borrow();
        let app = b.as_ref().unwrap();
        ensure!(
            app.tools.prefs.rules.len() == 1 && app.tools.prefs.rules[0].low == Some(90.),
            "Bounds not persisted"
        );
        Ok(())
    })?;
    click(RESET)?;
    click(RESET)?;
    click(AREAS)?;
    SendMessageW(h(INDEX), LB_SETCURSEL, 2, 0);
    SendMessageW(
        root,
        WM_COMMAND,
        INDEX as usize | ((LBN_SELCHANGE as usize) << 16),
        h(INDEX) as isize,
    );
    ensure!(window_text(h(A)) == "Flask sustain");
    click(APPLY)?;
    click(FIND)?;
    click(NEW)?;
    show(h(A), "Filters");
    show(h(B), "Alt+Shift+K");
    show(h(C), "\"ring|amulet\"");
    click(APPLY)?;
    click(COPY)?;
    click(WEALTH)?;
    show(
        h(A),
        "Currencies | Test Orb | 3 | 10\r\nMaps | Test Map | 4 | 1",
    );
    click(RELOAD)?;
    SendMessageW(h(TABS), LB_SETSEL, 0, 1);
    click(TEST)?;
    click(RULES)?;
    click(WEALTH)?;
    ensure!(
        SendMessageW(h(TABS), LB_GETSEL, 1, 0) == 0,
        "Tab choice was reset"
    );
    click(TEST)?;
    ensure!(
        window_text(h(RESULT)).contains("30.00c known")
            && !window_text(h(RESULT)).contains("Test Map")
    );
    click(APPLY)?;
    click(OPEN)?;
    APP.with(|a| -> anyhow::Result<()> {
        let b = a.borrow();
        let app = b.as_ref().unwrap();
        ensure!(app.tools.copied == "\"ring|amulet\"");
        let loaded = Tools::load(app.store.data_dir(), true);
        ensure!(
            loaded.prefs.active == 2
                && loaded.prefs.rules.is_empty()
                && loaded.prefs.finds.len() == 3
        );
        ensure!(loaded.history.snapshots.len() == 1 && loaded.history.snapshots[0].total == 30.);
        Ok(())
    })?;
    println!(
        "Private desktop BM_CLICK: Settings > rules, rejected inverted range, saved, reset > Waystone profile > persisted search and copy sink > manual import > selected tab > switch page and back > preview > save > reopen OK"
    );
    Ok(())
}
