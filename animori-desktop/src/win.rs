#![cfg(windows)]
#![allow(unsafe_op_in_unsafe_fn)]
use crate::{
    market, price_ui,
    store::{Ledger, OpenRun, Run, Settings, Store, checked_number},
};
use serde_json::{Value, json};
#[path = "win_tools.rs"]
mod tools;
#[path = "win_desk.rs"]
mod desk;
#[path = "win_filters.rs"]
mod filter_panel;
#[path = "win_price.rs"]
mod price_view;
#[path = "win_offer.rs"]
mod offer_peek;
#[path = "win_rail.rs"]
mod rail;
#[path = "win_chrome.rs"]
mod chrome;
#[path = "win_reference.rs"]
mod reference;
#[path = "win_tactile.rs"]
mod tactile;
#[path = "win_theme.rs"]
mod theme;
use std::{
    cell::{Cell, RefCell},
    path::Path,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Threading::*},
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

use crate::tray;
use crate::evaluate::app_metric;
pub(crate) const RECIPE_CLICK:u32=WM_APP+121;
const HIDE_LABELS: u32 = WM_APP + 21;
const DISMISS_PRICE: u32 = WM_APP + 40;
const OFFER_PREVIEW: u32 = WM_APP + 73;
const OFFER_HOVER: u32 = WM_APP + 78;
const TRAY_RETRY: usize = 91;
const SCAN_WATCH: usize = 92;
const RUMOUR_PAGE_TIMER:usize=94;
const PIN_WATCH: usize = 93;
pub fn review_rumours(input:&Path,out:&Path,more:&[std::path::PathBuf])->Result<(),String>{unsafe{rumours::review(input,out,more)}}
#[path="win_rumours.rs"]
mod rumours;
#[path="win_uniques.rs"]
mod uniques;
const V_KEY:isize=(1<<16)|b'V' as isize;
const OPEN_UNIQUES:u32=WM_APP+190;
const RUMOURS:u32=WM_APP+189;
const R_KEY:isize=(1<<16)|b'R' as isize;
static KEY_RUMOUR: AtomicIsize = AtomicIsize::new(R_KEY);
const BUSY_KEY:&str="Rumours key unavailable. Check NVIDIA Statistics or change the shortcut.";
const OPEN_RUMOURS:i32=6990;
const MENU_KEY:i32=0x48b3;
// Keep unrelated applications' shortcuts untouched. The low-level game
// shortcut is foreground gated. Only the interactive Animori window owns
// a Windows registration, released on loss of activation.
static LIVE_KEYS:AtomicBool=AtomicBool::new(false);
static GAME_KEYS:AtomicBool=AtomicBool::new(false);
static MENU_ACTIVE:AtomicBool=AtomicBool::new(false);
static MENU_BINDING:AtomicIsize=AtomicIsize::new(0);
unsafe fn menu_key(h:HWND,active:bool){
    MENU_ACTIVE.store(active,Ordering::Release);
    if MENU_BINDING.swap(0,Ordering::AcqRel)!=0 { UnregisterHotKey(h,MENU_KEY); }
    let key=KEY_RUMOUR.load(Ordering::Acquire);
    if active && key>0 && RegisterHotKey(h,MENU_KEY,((key>>16) as u32)|MOD_NOREPEAT,(key&65535) as u32)!=0 {
        MENU_BINDING.store(key,Ordering::Release);
    }
}
fn key_busy()->bool {
    KEY_RUMOUR.load(Ordering::Acquire)==0 ||
        (MENU_ACTIVE.load(Ordering::Acquire) && MENU_BINDING.load(Ordering::Acquire)==0)
}
fn rumours_status()->&'static str {
    if key_busy() {"Key busy. Remap or open Rumours from Home."}
    else if LIVE_KEYS.load(Ordering::Acquire) && !GAME_KEYS.load(Ordering::Acquire) {"Game shortcut offline. Open Rumours from Home."}
    else {"Rumours ready. Use PgUp/PgDn for one read while active."}
}
fn matches_menu_key(lp:LPARAM)->bool {
    menu_chord(MENU_BINDING.load(Ordering::Acquire),lp)
}
fn menu_chord(key:isize,lp:LPARAM)->bool {
    key!=0 && (lp>>16)&65535==key&65535 && lp&15==key>>16
}
#[test]
fn rumour_menu_rejects_inactive_stale_or_mismatched_shortcuts(){
    let alt_r=(b'R' as isize)<<16 | 1;
    assert!(menu_chord(R_KEY,alt_r));
    assert!(!menu_chord(0,alt_r));
    assert!(!menu_chord(R_KEY,(b'F' as isize)<<16 | 1));
    assert!(!menu_chord(R_KEY,alt_r | 4));
    assert!(!menu_chord(0x60079,alt_r));
    assert!(menu_chord(0x60079,0x790006));
}
// A short reservation probes Windows conflicts, then immediately releases
// the key. Only the foreground-gated game hook can request a scan.
unsafe fn probe_rumour(h:HWND,key:isize)->bool{
    if key<=0 || matches!(key,E_KEY|V_KEY|0x30050) {return false}
    let mask=(key>>16) as u32;
    if RegisterHotKey(h,0x48b1,mask|MOD_NOREPEAT,(key&0xffff)as u32)==0{return false}
    UnregisterHotKey(h,0x48b1)!=0
}
const E_KEY:isize=(1<<16)|b'E' as isize;
const PRICE: u32 = WM_APP + 1;
const SCAN: u32 = WM_APP + 2;
const FARM: u32 = WM_APP + 3;
const MARKET: u32 = WM_APP + 4;
const FRAME_RESULT: u32 = WM_APP + 5;
const PRICE_BOOK: u32 = WM_APP + 6;
const BCHECK: i32 = 102;
const BOPEN: i32 = 103;
const UI_MODE: i32 = 104;
const BSAVE: i32 = 105;
const BADD: i32 = 106;
const BACK_TO_LIST:i32=3061;
const BREFRESH: i32 = 107;
const BQUIT: i32 = 108;
const LIST: i32 = 109;
const BTN_MODE: i32 = 111;
const MORE_OFFERS: i32 = 114;
const SHOW_DETAILS: i32 = 126;
const OFFER_DETAILS: i32 = 130;
const PRESET_EXACT: i32 = 127;
const PRESET_LOWER: i32 = 128;
const PRESET_CLEAR: i32 = 129;
const BSETTINGS: i32 = 117;
const BMIN: i32 = 118;
const BCLOSE: i32 = 119;
const BADVANCED: i32 = 120;
const BQUOTE: i32 = 121;
const HOME_ROWS: i32 = 251;
const BOOKMARK: i32 = 253;
const FARM_ROWS: i32 = 252;
const STATUS_TIMER: usize = 40;
const PUBLIC_CHECK_DONE: u32 = WM_APP + 96;
const UPDATE_PUBLIC: i32 = 289;
const ROLLBACK_PUBLIC: i32 = 290;
const STARTUP_TOGGLE: i32 = 115;
const BST_CHECKED: u32 = 1;
static MAIN: AtomicIsize = AtomicIsize::new(0);

static KEY_SCAN: AtomicIsize = AtomicIsize::new((1 << 16) | b'F' as isize);
static HELD: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];
pub static PAINT_COUNT: AtomicUsize = AtomicUsize::new(0);
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}

#[derive(Clone)]
pub(crate) struct Filter {
    pub(crate) id: String,
    pub(crate) caption: String,
    pub(crate) roll: Option<f64>,
    pub(crate) low: String,
    pub(crate) high: String,
    pub(crate) enabled: bool,
    pub(crate) manual: bool,
}
#[derive(Clone, Copy)]
enum Mode {
    Uniques,
    Tools,
    Filters,
    Home,
    Settings,
    Price,
    Farm,
}
struct ScanJob {
    league: String,
    rumour_only: bool,
    ticket: usize,
    game: HWND,
    started: Instant,
    bounds: crate::overlay::Frame,
    rx: mpsc::Receiver<(crate::overlay::Frame, Result<crate::scan::Read, String>)>,
}
impl ScanJob {
    fn accepts(&self, result: crate::overlay::Frame, league: &str, current: bool) -> bool {
        self.league == league && self.bounds == result
            && self.started.elapsed() < Duration::from_secs(6) && current
    }
}

#[test]
fn delayed_frames_cannot_replace_the_ledger_or_rumours() {
    let b = crate::overlay::Frame {origin: (400, 175), width: 944, height: 971, dpi: 96};
    let mut job = ScanJob { league: "L".into(), ticket: 1, game: null_mut(),
        started: Instant::now(), bounds: b, rx: mpsc::channel().1, rumour_only: false };
    for tab in [false, true] {
        job.rumour_only = tab;
        job.started = Instant::now();
        assert!(job.accepts(b, "L", true));
        assert!(!job.accepts(b, "L", false));
        assert!(!job.accepts(b, "Standard", true));
        assert!(!job.accepts(crate::overlay::Frame { origin: (0, 0), ..b }, "L", true));
        assert!(!job.accepts(crate::overlay::Frame { dpi: 144, ..b }, "L", true));
        assert!(!job.accepts(crate::overlay::Frame { width: 945, ..b }, "L", true));
        job.started -= Duration::from_secs(7);
        assert!(!job.accepts(b, "L", true));
    }
}

struct SameSnapshot {
    ticket: usize,
    game: HWND,
    since: Instant,
    at: chrono::DateTime<chrono::Utc>,
    frame: crate::overlay::Frame,
    league: String,
    read: crate::scan::Read,
}
struct PriceJob {
    req: crate::price_flow::Request,
    rx: mpsc::Receiver<crate::prices::Refresh>,
}
#[derive(Default)]
struct OfferWindow {
    rows: Vec<market::Listing>,
    handoff: Option<market::Cursor>,
    total: usize,
    considered: usize,
    available: usize,
}
struct Controls {
    children: Vec<HWND>,
    heading: HWND,
    status: HWND,
    table: HWND,
    a: HWND,
    b: HWND,
    c: HWND,
    d: HWND,
    exact: HWND,
    person: HWND,
    hideout: HWND,
    details: HWND,
    tooltip: HWND,
    inspector_note: HWND,
    inspector_base: HWND,
    match_exact: HWND,
    match_broad: HWND,
    fold: HWND,
    range_caption: HWND,
    range_min_label: HWND,
    range_max_label: HWND,
    range_min: HWND,
    range_max: HWND,
    range_done: HWND,
    preview_name: HWND,
    currency: HWND,
    purchase: HWND,
    listed: HWND,
    advanced_heading: HWND,
    age_caption: HWND,
    offer_headers: HWND,
    no_offers: HWND,
    estimate: HWND,
    selected_count: HWND,
    offer_status: HWND,
    more: HWND,
    offer_details: HWND,
    startup: HWND,
    floor: HWND,
    floor_unit: HWND,
    reward_name: HWND,
    reward_qty: HWND,
    sale_edit: HWND,
    farm_time: HWND,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            children: Vec::new(),
            heading: null_mut(),
            status: null_mut(),
            table: null_mut(),
            a: null_mut(),
            b: null_mut(),
            c: null_mut(),
            d: null_mut(),
            exact: null_mut(),
            person: null_mut(),
            hideout: null_mut(),
            details: null_mut(),
            tooltip: null_mut(),
            inspector_note: null_mut(),
            inspector_base: null_mut(),
            match_exact: null_mut(),
            match_broad: null_mut(),
            fold: null_mut(),
            range_caption: null_mut(),
            range_min_label: null_mut(),
            range_max_label: null_mut(),
            range_min: null_mut(),
            range_max: null_mut(),
            range_done: null_mut(),
            preview_name: null_mut(),
            currency: null_mut(),
            purchase: null_mut(),
            listed: null_mut(),
            advanced_heading: null_mut(),
            age_caption: null_mut(),
            offer_headers: null_mut(),
            no_offers: null_mut(),
            estimate: null_mut(),
            selected_count: null_mut(),
            offer_status: null_mut(),
            more: null_mut(),
            offer_details: null_mut(),
            startup: null_mut(),
            floor: null_mut(),
            floor_unit: null_mut(),
            reward_name: null_mut(),
            reward_qty: null_mut(),
            sale_edit: null_mut(),
            farm_time: null_mut(),
        }
    }
}
struct App {
    chain:crate::runeshape::Chain,
    unique_view: uniques::View,
    root: HWND,
    font: HFONT,
    dpi: f64,
    force_dpi: Option<f64>,
    view_size: (i32, i32),
    folded_mods: bool,
    all_mods: bool,
    price_advanced: bool,
    collapse_seller: bool,
    range_edit: Option<usize>,
    expanded_body: bool,
    card: Option<crate::parsed_card::Card>,
    tooltip: Vec<crate::tooltip_ui::Line>,
    raw_item: String,
    showing_raw: bool,
    showing_criteria: bool,
    full_offer: Option<usize>,
    sheet: desk::Sheet,
    visible_rewards: Vec<usize>,
    advanced: bool,
    public_action: Option<crate::public_session::Action>,
    public_check: Option<mpsc::Receiver<Result<Option<String>, ()>>>,
    filter_ui: filter_panel::FiltersUi,
    tools: tools::Tools,
    store: Store,
    settings: Settings,
    ledger: Ledger,
    // Volatile until the player presses Finish; never imported into other runs.
    displayed_farm_run: Option<chrono::DateTime<chrono::Utc>>,
    farm_draft: Option<(chrono::DateTime<chrono::Utc>, [String; 5])>,
    settings_valid: bool,
    ledger_valid: bool,
    mode: Mode,
    c: Controls,
    item: Value,
    filters: Vec<Filter>,
    scan_mouse: HHOOK,
    return_to: HWND,
    market: Option<mpsc::Receiver<Result<market::Results, market::MarketError>>>,
    market_cancel: Option<Arc<AtomicBool>>,
    offer_error: Option<market::MarketError>,
    cursor: Option<market::Cursor>,
    offer_window: Option<OfferWindow>,
    offers: Vec<market::Listing>,
    offer_rows: Vec<price_ui::OfferRow>,
    offer_opt_in_pending: bool,
    high_first: bool,
    sort_by: crate::evaluate::SortBy,
    offer_peek: Option<(HWND,usize)>,
    fixture_attempts: usize,
    rarity_choice: Option<&'static str>,
    recovery: Option<price_view::Recovery>,
    price_generation: usize,
    price_focused: bool,
    price_presented: bool,
    price_placement: Option<RECT>,
    price_work_area: Option<RECT>,
    fixture_work_area: Option<RECT>,
    reader: Option<crate::scan::Reader>,
    scan: Option<ScanJob>,
    prices_update: Option<PriceJob>,
    pricing: crate::price_flow::Flow,
    latest_scan: Option<SameSnapshot>,
    // A notice can be dismissed but has no Read and cannot be repriced.
    win_card: Option<std::sync::Arc<crate::ritual::Prize>>,
    scan_notice: Option<(HWND, usize, crate::overlay::Frame)>,
    diag: Option<crate::diagnostics::Diagnostics>,
    book: crate::prices::Book,
    fixture: bool,
    profile: crate::evaluate::Profile,
    exact_base:bool,
    pinned_price:bool,
    preset_drafts:[Option<(Vec<Filter>,crate::evaluate::Profile)>;2],
    listing_preference:Option<market::ListingOptions>,
    last_selected: Option<usize>,
    tray: tray::Tray,
    trap_close_without_tray: bool,
}
fn w(s: &str) -> Vec<u16> {
    s.replace('\0', "").encode_utf16().chain([0]).collect()
}
fn hwnd() -> HWND {
    MAIN.load(Ordering::Acquire) as HWND
}
unsafe fn window_text(h: HWND) -> String {
    let n = GetWindowTextLengthW(h).max(0);
    let mut v = vec![0; (n + 1) as usize];
    let r = GetWindowTextW(h, v.as_mut_ptr(), n + 1).max(0) as usize;
    String::from_utf16_lossy(&v[..r])
}
unsafe fn show(h: HWND, s: &str) {
    SetWindowTextW(h, w(s).as_ptr());
}

unsafe fn game_window() -> HWND {
    let h = GetForegroundWindow();
    if checked_game_window(h) { h } else { null_mut() }
}
unsafe fn checked_game_window(h: HWND) -> bool {
    if h.is_null() || IsWindow(h) == 0 || IsIconic(h) != 0 || !window_text(h).starts_with("Path of Exile 2") {
        return false;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if proc.is_null() {
        return false;
    }
    let mut image = [0; 1024];
    let mut n = image.len() as u32;
    let ok = QueryFullProcessImageNameW(proc, 0, image.as_mut_ptr(), &mut n);
    CloseHandle(proc);
    let p = String::from_utf16_lossy(&image[..(n as usize).min(image.len())]);
    ok != 0 && Path::new(&p).file_name().is_some_and(|n| {
        n.to_string_lossy().to_lowercase().starts_with("pathofexile")
    })
}
fn parse_key(key: &str) -> Option<isize> {
    let mut modifiers = 0;
    let mut vk = None;
    for part in key.trim().split('+').map(str::trim) {
        match part.to_ascii_uppercase().as_str() {
            "ALT" => modifiers |= 1,
            "CTRL" | "CONTROL" => modifiers |= 2,
            "SHIFT" => modifiers |= 4,
            x if x.len() == 1 && x.as_bytes()[0].is_ascii_alphanumeric() => {
                vk = Some(x.as_bytes()[0] as isize)
            }
            x if x.starts_with('F') => {
                let n = x[1..].parse::<isize>().ok()?;
                if !(1..=12).contains(&n) {
                    return None;
                }
                vk = Some(VK_F1 as isize + n - 1);
            }
            _ => return None,
        }
    }
    let v = vk?;
    (modifiers != 0).then_some((modifiers << 16) | v)
}
unsafe fn down(key: u16) -> bool {
    GetAsyncKeyState(key as i32) < 0
}
unsafe extern "system" fn hook(code: i32, msg: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        let e = &*(data as *const KBDLLHOOKSTRUCT);
        if e.flags & LLKHF_INJECTED == 0 {
            let vk = e.vkCode as isize;
            if msg == WM_KEYUP as usize || msg == WM_SYSKEYUP as usize {
                if let Some(key) = HELD.get(vk as usize) {
                    key.store(false, Ordering::Relaxed);
                }
            }
            if msg == WM_KEYDOWN as usize || msg == WM_SYSKEYDOWN as usize {
                let repeated = HELD
                    .get(vk as usize)
                    .is_some_and(|key| key.swap(true, Ordering::Relaxed));
                let flags = down(VK_MENU) as isize
                    | ((down(VK_CONTROL) as isize) << 1)
                    | ((down(VK_SHIFT) as isize) << 2);
                let id = (flags << 16) | vk;
                // Physical page keys pass straight through, including when armed.
                rumours::physical_key(vk as u16,flags,repeated);
                let cmd=key_command(flags,vk);
                if cmd != 0 && !(down(VK_RMENU) && down(VK_LCONTROL)) {
                    let game = game_window();
                    if !game.is_null() {
                        if !repeated {
                            let key=if tools::is_search(cmd) {id} else {vk};
                            let key=key as usize;
                            PostMessageW(hwnd(), cmd, key, game as isize);
                        }
                        return 1;
                    }
                }
                if !repeated && crate::scan_events::key(vk as u16, flags) {
                    dismiss_scan_input();
                }
                if vk == VK_ESCAPE as isize && GetForegroundWindow() == hwnd() {
                    PostMessageW(hwnd(), price_view::PRICE_ESCAPE, 0, 0);
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(null_mut(), code, msg, data)
}
unsafe fn dismiss_scan_input() {
    if let Some(ticket) = crate::scan_events::dismiss(GetForegroundWindow()) {
        PostMessageW(hwnd(), HIDE_LABELS, ticket, 0);
    }
}
unsafe extern "system" fn mouse_observer(code: i32, msg: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 && data != 0 && (crate::scan_events::click(msg as u32) || (matches!(msg as u32,WM_MOUSEWHEEL|WM_MOUSEHWHEEL) && crate::overlay::recipes::interactive()))
        && (*(data as *const MSLLHOOKSTRUCT)).flags & LLMHF_INJECTED == 0
    {
        let point=(*(data as *const MSLLHOOKSTRUCT)).pt;
        if msg as u32!=WM_LBUTTONDOWN || !crate::overlay::recipes::owns_point(point){
            dismiss_scan_input();
        }
    }
    CallNextHookEx(null_mut(), code, msg, data)
}

// Resolve shortcuts with their modifier bits intact. A queued search
// needs to be checked again after an edit, deletion or reassignment.
fn key_command(flags:isize, vk:isize) -> u32 {
    let id=(flags<<16)|vk;
    let check=shortcut(flags,vk);
    if id==E_KEY {0}
    else if check!=0 {check}
    else if let Some(index)=tools::bound(id) {tools::FIRE+index as u32}
    else if id==((3<<16)|b'P' as isize) {FARM}
    else {0}
}
fn shortcut(flags:isize,vk:isize) -> u32 {
    let id=(flags<<16)|vk;
    if id==V_KEY {OPEN_UNIQUES}
    else if flags!=0 && id==KEY_RUMOUR.load(Ordering::Relaxed) {RUMOURS}
    else if id==KEY_SCAN.load(Ordering::Relaxed){SCAN}
    else {0}
}
fn copied_item(text:Option<String>)->Result<(Value,String),String>{
    text.ok_or_else(|| "Clipboard unavailable. Copy the item with Ctrl+C and try again.".to_owned())
        .and_then(|s| market::item(&s).map(|i| (i, s)).map_err(|_| "Copy an item with Ctrl+C before using the price hotkey.".to_owned()))
}
unsafe fn clipboard(h: HWND) -> Option<String> {
    // One attempt per manually requested action; borrowed memory is not retained.
    if OpenClipboard(h) == 0 {
        return None;
    }
    let result = (|| {
        let data = GetClipboardData(13); // CF_UNICODETEXT
        if data.is_null() {
            return None;
        }
        let length = (GlobalSize(data) / 2).min(32_768);
        let ptr = GlobalLock(data) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let result = std::slice::from_raw_parts(ptr, length);
        let end = result.iter().position(|&c| c == 0).unwrap_or(result.len());
        let text = String::from_utf16_lossy(&result[..end]);
        GlobalUnlock(data);
        Some(text)
    })();
    CloseClipboard();
    result
}
impl App {
    unsafe fn control(
        &mut self,
        class: &str,
        text: &str,
        id: i32,
        style: u32,
        x: i32,
        y: i32,
        wide: i32,
        tall: i32,
    ) -> HWND {
        let h = CreateWindowExW(
            0,
            w(class).as_ptr(),
            w(text).as_ptr(),
            WS_VISIBLE | WS_CHILD | style,
            self.sp(x),
            self.sp(y),
            self.sp(wide),
            self.sp(tall),
            self.root,
            id as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        if !h.is_null() {
            self.publish_style();
            SendMessageW(h, WM_SETFONT, self.font as WPARAM, 0);
            theme::instrument(h, class, style);
            self.c.children.push(h);
        }
        h
    }
    unsafe fn label(&mut self, text: &str, x: i32, y: i32, wide: i32, tall: i32) -> HWND {
        self.control("STATIC", text, 0, 0, x, y, wide, tall)
    }
    unsafe fn btn(&mut self, text: &str, id: i32, x: i32, y: i32, v: i32) -> HWND {
        let style = WS_TABSTOP | BS_OWNERDRAW as u32;
        self.control("BUTTON", text, id, style, x, y, v, 32)
    }
    unsafe fn edit(&mut self, text: &str, x: i32, y: i32, v: i32) -> HWND {
        self.control(
            "EDIT",
            text,
            0,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            x,
            y,
            v,
            23,
        )
    }
    unsafe fn status(&self, s: &str) {
        show(self.c.status, s);
    }
    unsafe fn table_add(&self, text: &str) {
        SendMessageW(self.c.table, LB_ADDSTRING, 0, w(text).as_ptr() as LPARAM);
    }
    unsafe fn save_farm_draft(&mut self) {
        let Some(id) = self.displayed_farm_run.take() else { return; };
        self.farm_draft = Some((
            id,
            [self.c.b, self.c.reward_name, self.c.reward_qty, self.c.c, self.c.d]
                .map(|h| window_text(h))
        ));
    }
    unsafe fn reset(&mut self, title: &str) {
        self.save_farm_draft();
        self.publish_style();
        for h in self.c.children.drain(..) {
            DestroyWindow(h);
        }
        self.c = Controls::default();
        show(self.root, title);
        self.c.heading = self.label(title, 22, 14, 540, 27);
        self.c.status = self.label("", 22, 427, 620, 37);
    }
    unsafe fn home(&mut self) {
        self.build_home();
    }
    unsafe fn resize(&mut self, price: bool) -> (i32, i32) {
        use crate::window_surface::{place, root_rect, usable};
        let keep = price && self.price_presented && IsIconic(self.root) == 0;
        let source = if keep || self.return_to.is_null() || IsWindow(self.return_to) == 0 {
            self.root
        } else {
            self.return_to
        };
        let monitor = MonitorFromWindow(source, MONITOR_DEFAULTTONEAREST);
        let mut m: MONITORINFO = std::mem::zeroed();
        m.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let mut area = self.fixture_work_area.unwrap_or_else(|| {
            if GetMonitorInfoW(monitor, &mut m) != 0 {
                m.rcWork
            } else {
                RECT { left: 0, top: 0, right: 1024, bottom: 768 }
            }
        });
        let desired = if price {
            self.price_shape()
        } else if matches!(self.mode, Mode::Farm) {
            (550, 810)
        } else if matches!(self.mode, Mode::Filters) {
            (1010, filter_panel::FILTER_HEIGHT)
        } else {
            (1010, 666)
        };
        let dpi = self.force_dpi.unwrap_or_else(|| {
            if keep { self.dpi } else { GetDpiForWindow(source).max(96) as f64 / 96.0 }
        });
        let fit_height = desired.1;
        let inner = usable(area);
        // Don't selectively rescale controls halfway through editing. If a
        // dragged window is on a smaller monitor, prefer the original safe
        // work area while that monitor is still present.
        if keep && ((inner.right - inner.left) < (desired.0 as f64 * dpi).round() as i32
            || (inner.bottom - inner.top) < (fit_height as f64 * dpi).round() as i32) {
            if let Some(prior) = self.price_work_area
                && (self.fixture || !MonitorFromRect(&prior, MONITOR_DEFAULTTONULL).is_null())
            {
                area = prior;
            }
        }
        let origin = keep.then(|| root_rect(self.root).map(|r| (r.left,r.top))).flatten();
        let layout = place(area, desired, fit_height, dpi, origin);
        self.rescale_font(layout.scale);
        self.view_size = desired;
        if price {
            self.price_work_area = Some(area);
            self.price_placement = Some(layout.rect);
        }
        self.publish_style();
        let r = layout.rect;
        SetWindowPos(self.root, null_mut(), r.left,r.top,r.right-r.left,r.bottom-r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        SetWindowRgn(self.root,null_mut(),1);
        self.view_size
    }
    unsafe fn enter_idle(&mut self, interactive_fixture: bool) {
        if interactive_fixture {
            crate::window_surface::reveal(self.root, false, None, false);
        } else if !self.fixture && !self.tray.available {
            // Explorer can start after the preview at login. Retry registration
            // without showing anything; TaskbarCreated can also recover it.
            SetTimer(self.root, TRAY_RETRY, 2000, None);
        }
    }
    unsafe fn retry_tray(&mut self) {
        self.tray.add();
        if self.tray.available {
            KillTimer(self.root, TRAY_RETRY);
        } else {
            SetTimer(self.root, TRAY_RETRY, 2000, None);
        }
    }
    unsafe fn present_price_surface(&mut self, request_focus: bool) -> bool {
        self.price_presented = crate::window_surface::reveal(self.root, true, self.price_placement, request_focus);
        self.price_focused = self.price_presented && GetForegroundWindow() == self.root;
        self.price_presented
    }
    unsafe fn dismiss_price_if_current(&mut self, generation: usize, foreground: HWND) {
        if self.pinned_price && foreground == self.return_to && checked_game_window(self.return_to) {return;}
        if generation == self.price_generation && matches!(self.mode, Mode::Price)
            && self.price_focused && foreground != self.root
            && (foreground.is_null() || GetAncestor(foreground,GA_ROOTOWNER) != self.root)
        {
            self.price_focused = false;
            self.price_presented = false;
            self.pinned_price=false;
            KillTimer(self.root,PIN_WATCH);
            self.clear_offers();
            ShowWindow(self.root, SW_HIDE);
        }
    }
    unsafe fn saved_scan_review(&mut self,scene:&str)->Result<(),String>{
        if !self.fixture||!crate::visible_probe::is_private()||shortcut(1,b'F' as isize)!=SCAN{
            return Err("Review requires isolated Alt+F routing.".into())
        }
        let path=std::env::var_os(match scene{
            "scan-islands"|"scan-islands-owned"|"scan-islands-history"=>"ANIMORI_REVIEW_CHART",
            "scan-ritual"=>"ANIMORI_REVIEW_BOARD",
            "scan-stash"=>"ANIMORI_REVIEW_STASH",
            _=>"ANIMORI_REVIEW_EXPEDITION"
        }).ok_or("Supply the review screenshot.")?;
        let shot=crate::scan::png(std::path::Path::new(&path))?;
        let read=crate::scan::read(shot.clone())?;
        self.book=Default::default();
        self.settings.overlay_floor=0.;
        let feeds=crate::price_flow::demand(&read);
        // Private-desktop replay only. Reuse a dated cache across the archived
        // PNGs without new network calls or changing the original feed ages.
        if let Some(path)=std::env::var_os("ANIMORI_REVIEW_BOOK") {
            let path=std::path::Path::new(&path);
            if !path.is_absolute(){return Err("Expected an absolute review cache path".into())}
            self.book=crate::store::read(path).map_err(|e|e.to_string())?;
            if self.book.league!=self.settings.league(){return Err("Review league mismatch".into())}
            println!("Offline cache replay · {} · {:?}",self.book.league,self.book.source_at);
        }else if !feeds.is_empty(){
            let refresh=crate::prices::refresh(self.settings.league(),&self.book,&feeds);
            println!("poe.ninja {:?}, {} updated, {} unavailable",feeds,refresh.updated,refresh.failures.len());
            self.book=refresh.book;
        }
        // Review only. A separate, saved goal proves conditional ranking.
        // No claim of a real path or in-game adjacency is made by this test.
        if scene=="scan-expedition" && let Some(f)=std::env::var_os("ANIMORI_REVIEW_GOAL"){
            let goal=crate::scan::read(crate::scan::png(std::path::Path::new(&f))?)?;
            let crate::scan::Read::Recipes(lines,_) = &goal else{return Err("Expected a saved goal".into())};
            if lines.len()!=1{return Err("Review goal must be a single known recipe.".into())}
            let at=chrono::Utc::now();
            self.remember_scan_read(&goal,at);
            let name=crate::prices::reward_parts(&lines[0].text).0;
            self.chain.pin(name,at)?;
            println!("Conditional next goal: {name}. Link assumed for offline comparison only.");
        }
        self.remember_scan_read(&read,chrono::Utc::now());
        let (labels,header)=self.scan_display(&read);
        println!("Alt+F saved screenshot through scan, overlays and ledger. {} · {} labels",header.caption,labels.len());
        if !header.recipes.is_empty() && crate::visible_probe::is_private(){
            if let Some(out)=std::env::var_os("ANIMORI_REVIEW_RECIPE_PNG"){
                let (_,proof)=self.scan_display(&read);
                crate::overlay::recipe_preview(&shot,proof,std::path::Path::new(&out))?;
            }
        }
        for hint in &header.recipes{println!("Carry {},{} / {} / {} / {}",hint.rune.x,hint.rune.y,hint.caption,hint.risk,hint.note);}
        for label in &labels {println!("Overlay · {}",label.caption);}
        for r in &self.sheet.rows{println!("{} qty={:?} price={:?} stale={:?}",r.name,r.qty,r.price,r.stale);}
        if self.sheet.rows.is_empty() {
            if scene=="scan-stash" && matches!(&read, crate::scan::Read::Stash(s) if s.cells.is_empty() && !s.tab.is_empty())
                && labels.is_empty() && header.caption.contains("no subtotal") {
                println!("Empty layout only. No inventory or price verified.");
            } else {
                return Err("No confirmed rows".into());
            }
        }
        self.home();
        if let crate::scan::Read::Recipes(_,marks)=&read && marks.iter().any(|m|m.paired.is_some()) {
            for c in &self.chain.observed {println!("Dual {} x{:?} / {}",c.name,c.qty,c.positions());}
            if !self.chain.active(self.settings.league()).is_empty() { return Err("Unexpected automatic transfer".into()); }
        }
        if let crate::scan::Read::Recipes(_,marks)=&read && marks.iter().all(|m|m.carried().is_some()) {
            SendMessageW(self.c.table,LB_SETCURSEL,0,0);
            self.command(HOME_ROWS,LBN_SELCHANGE as usize);
            for c in &self.chain.observed{println!("Slots {} / {}",c.name,c.positions());}
            self.command(BREFRESH,0);
            self.command(BREFRESH,0);
            if self.chain.active(self.settings.league()).len()!=1{return Err("Must record one choice only".into());}
            self.command(6988,0);
            if !self.chain.active(self.settings.league()).is_empty(){return Err("Could not clear chain".into())}
            self.refresh_sheet();
            println!("Ledger selection + duplicate refusal + chain reset verified");
        }
        if let Some(card)=self.win_card.clone(){
            self.command(BACK_TO_LIST,0);
            if self.win_card.is_some() || self.sheet.rows.is_empty() || self.c.table.is_null() {return Err("Reward list was not restored".into());}
            self.win_card=Some(card);
            self.home();
            println!("MAX WIN and return to list verified");
        }
        if scene=="scan-islands-history" {
            // Two offline rasters. The chosen point and Saga membership are
            // synthetic test inputs, never inferred from matching pixels.
            let path=std::env::var_os("ANIMORI_REVIEW_PRIOR_CHART").ok_or("Supply a prior chart")?;
            let crate::scan::Read::Chart(mut prior)=crate::scan::read(crate::scan::png(std::path::Path::new(&path))?)?
                else {return Err("Prior screenshot is not a chart".into())};
            let crate::scan::Read::Chart(ref current)=read else{return Err("Expected current chart".into())};
            let key=crate::voyage::notebook::Scope::new(self.settings.league(),"Test point","Olroth + Medved").map_err(|e|e.to_string())?;
            prior.save_at(self.store.data_dir(),key.clone()).map_err(|e|e.to_string())?;
            self.home();
            SendMessageW(self.c.a,CB_SETCURSEL,1,0);
            let index=crate::voyage::notebook::choices().iter().position(|s|*s==key.sagas).ok_or("Set missing")?;
            SendMessageW(self.c.b,CB_SETCURSEL,index,0);
            self.command(BOOKMARK,0);
            let (_,merged)=self.sheet.chart.as_ref().ok_or("No merged chart")?;
            let count=prior.rows().into_iter().chain(current.rows()).map(|r|r.2.split(" · ").next().unwrap().to_string()).collect::<std::collections::HashSet<_>>().len();
            if merged.scope.as_ref()!=Some(&key)||merged.stops.len()!=count||merged.overlay_rows().count()!=current.visible {
                return Err("Incorrect grouping or historical overlay label".into())
            }
            println!("Synthetic point and Saga assignment. {} prior, {} visible, {} unique, {} overlay labels.",prior.visible,current.visible,count,merged.overlay_rows().count());
            for row in &self.sheet.rows{println!("Ledger: {}",row.name);}
        }
        if scene=="scan-islands-owned" {
            let crate::scan::Read::Chart(ref snapshot)=read else{return Err("Expected island routes".into())};
            // Real controls on the private desktop. No preselected Saga set.
            let press=|app:&mut Self|app.command(BOOKMARK,0);
            press(self);
            if self.sheet.chart.as_ref().is_none_or(|(_,c)|c.scope.is_some()) {return Err("Unconfirmed save".into())}
            show(self.c.a,"Review point");
            SendMessageW(self.c.b,CB_SETCURSEL,1,0);
            press(self);
            let scope=self.sheet.chart.as_ref().and_then(|(_,c)|c.scope.clone()).ok_or("Save scan failed")?;
            if scope.point!="Review point"||scope.sagas!=crate::voyage::notebook::NONE{return Err("Wrong bookmark".into())}
            let slot=*snapshot.display_order().first().ok_or("No routes")?;
            let prior=snapshot.held(slot).ok_or("Missing selection")?;
            let verify=|app:&Self,expected:bool|->Result<(),String>{
                let mut again=snapshot.clone();
                again.save_at(app.store.data_dir(),scope.clone()).map_err(|e|e.to_string())?;
                if again.held(slot)!=Some(expected){return Err("Wrong persisted rumour ownership".into())}
                Ok(())
            };
            for action in 0..3{
                let (_,chart)=self.sheet.chart.as_ref().ok_or("No saved chart")?;
                let pos=chart.display_order().iter().position(|v|*v==slot).ok_or("Lost route after sorting")?;
                SendMessageW(self.c.table,LB_SETCURSEL,pos,0);
                self.command(HOME_ROWS,LBN_SELCHANGE as usize);
                if IsWindowEnabled(GetDlgItem(self.root,BREFRESH))==0{return Err("Ownership control inaccessible".into())}
                if action==1{self.command(HOME_ROWS,LBN_DBLCLK as usize);}
                else{self.command(BREFRESH,0);}
                verify(self,if action==1{prior}else{!prior})?;
            }
            let saved=std::mem::take(&mut self.sheet);
            self.home();
            SendMessageW(self.c.b,CB_SETCURSEL,1,0);
            press(self);
            let (_,loaded)=self.sheet.chart.as_ref().ok_or("Could not reopen bookmark")?;
            if loaded.visible!=0||loaded.overlay_rows().next().is_some()||loaded.stops.len()!=snapshot.visible||loaded.scope.as_ref()!=Some(&scope){
                return Err("Wrong recalled chart".into())
            }
            self.sheet=saved;
            self.home();
            println!("Unconfirmed set refused. Save scan / mark / double-click clear / re-mark / reload / Load saved. No overlay for history.");
        }
        Ok(())
    }
    unsafe fn total_proof(&mut self, scene:&str)->Result<(),String>{
        if matches!(scene,"price-variant-2"|"price-variant-4"){
            let n=if scene.ends_with('2'){2}else{4};
            let raw=reference::VENTOR_FILTER_PROOF.replace("+5(0-20) to Spirit",&format!("+{n}(0-20) to Spirit"));
            if !self.fixture || shortcut(1,b'E' as isize)!=PRICE{return Err("Alt+E not mapped".into())}
            self.fixture=false;
            self.settings.anonymous_listings=true;
            let (it,full)=copied_item(Some(raw))?;
            self.item_view(it,&full);
            let id="explicit.stat_3981240776";
            let row=self.tooltip.iter().position(|r|r.index.is_some_and(|i|self.filters[i].id==id&&self.filters[i].roll==Some(n as f64))).ok_or("Unknown unique roll")?;
            self.toggle_tooltip(row,false);
            self.toggle_tooltip(row,true);
            show(self.c.range_min,&n.to_string());show(self.c.range_max,&n.to_string());
            self.save_range_fields();self.close_range();
            let query=self.current_query()?;
            let v=&query["query"];
            if v["name"]!="Ventor's Gamble"||v["type"]!="Gold Ring"||v["stats"][0]["filters"][0]!=json!({"id":id,"value":{"min":n,"max":n}}){return Err(query.to_string())}
            println!("Unique integer roll; edited both bounds in Win32. URL {}",self.current_trade_link()?);
            return Ok(())
        }
        let text;
        let raw = match scene {
            "price-sockets-2"|"price-sockets-4" => {
                let sockets=if scene.ends_with('2') {"S S"} else {"S S S S (augmented)"};
                text=reference::GREENTUSK_LOCAL_PROOF.replace("Item Level: 80",&format!("Sockets: {sockets}\n--------\nItem Level: 80"));
                &text
            }
            "price-total-three" => "Item Class: Rings\nRarity: Rare\nLight Ring\nGold Ring\n--------\n+40% to Fire Resistance\n+40% to Cold Resistance\n+40% to Lightning Resistance",
            "price-total-four" => "Item Class: Rings\nRarity: Rare\nAsh Ring\nGold Ring\n--------\n+30% to Fire Resistance\n+35% to Cold Resistance\n+25% to Lightning Resistance\n+10% to all Elemental Resistances",
            "price-total-hybrid" => "Item Class: Rings\nRarity: Rare\nAsh Ring\nGold Ring\n--------\n+35% to Fire and Cold Resistances\n+20% to Lightning Resistance\n+10% to all Elemental Resistances\n+10% to Fire Resistance\n+10% to Cold Resistance\n+10% to Lightning Resistance",
            "price-total-120" | "price-total-bounds" =>
                "Item Class: Rings\nRarity: Rare\nAsh Coil\nGold Ring\n--------\nItem Level: 84\n--------\n+15% to all Elemental Resistances (implicit)\n--------\n+20% to Fire and Lightning Resistances\n+35% to Cold Resistance\n+26% to Chaos Resistance\n+78 to maximum Life",
            "price-flat-25"|"price-damage-cold"|"price-damage-lightning"|"price-damage-both" => "Item Class: Rings\nRarity: Rare\nAsh Coil\nGold Ring\n--------\nAdds 2 to 18 Lightning Damage to Attacks\nAdds 10 to 20 Cold Damage to Attacks\n+34% to Cold Resistance\n+37 to maximum Life",
            "price-greentusk" => reference::GREENTUSK_LOCAL_PROOF,
            _=>return Err("Invalid proof".into()),
        };
        if !self.fixture || shortcut(1,b'E' as isize)!=PRICE {return Err("Alt+E not mapped".into());}
        let (item,full)=copied_item(Some(raw.to_owned()))?;
        self.fixture=false;
        self.settings.anonymous_listings=true;
        self.item_view(item,&full);
        if scene.starts_with("price-damage-") || scene.starts_with("price-sockets-"){
            let socket=scene.starts_with("price-sockets-");
            let ids:&[&str]=match scene {
                "price-damage-cold"=>&["explicit.stat_4067062424"],
                "price-damage-lightning"=>&["explicit.stat_1754445556"],
                "price-damage-both"=>&["explicit.stat_4067062424","explicit.stat_1754445556"],
                _=>&["equipment_filters.rune_sockets"],
            };
            for id in ids {
                let i=self.tooltip.iter().position(|r|r.index.is_some_and(|j|self.filters[j].id==*id)).ok_or("Missing actual stat row")?;
                if !self.filters[self.tooltip[i].index.unwrap()].enabled {self.toggle_tooltip(i,false);}
            }
            let current=self.current_query()?;
            let v=&current["query"];
            if v["status"]["option"]!="securable" || self.market.is_some()||!self.offers.is_empty(){return Err(current.to_string())}
            if socket {
                let n=if scene.ends_with('2'){2}else{4};
                if v["name"]!="Greentusk" || v["type"]!="Sanctuary Sword" || v["filters"]["equipment_filters"]["filters"]["rune_sockets"]!=json!({"min":n,"max":n}){return Err(current.to_string())}
            } else {
                let stats=v["stats"].as_array().ok_or("No stats")?;
                if stats.len()!=1 || stats[0]["type"]!="and" || !stats[0]["filters"].as_array().is_some_and(|a| a.len()==ids.len() && ids.iter().all(|id|a.iter().any(|f|f["id"]==*id && f["value"]["min"]==if *id=="explicit.stat_4067062424"{15}else{10}))){return Err(current.to_string())}
            }
            println!("Selected actual item rows in Win32, no market request. URL {}",self.current_trade_link()?);
            return Ok(())
        }
        let flat=scene=="price-flat-25";
        let unique=scene=="price-greentusk";
        let id=if flat {"sum.elemental_attacks"}else if unique{"explicit.stat_210067635"}else{animori_market::TOTAL};
        let row=self.tooltip.iter().position(|r|r.index.is_some_and(|i|self.filters[i].id==id)).ok_or("Missing click target")?;
        let auto=self.filters.iter().filter(|f|f.enabled).count();
        println!("Alt+E path, supplied text, {auto} presets. One click row {row}: {}",self.tooltip[row].text);
        self.toggle_tooltip(row,false);
        let q=self.current_query()?;
        let qq=&q["query"];
        if qq["status"]["option"]!="securable" {return Err(q.to_string());}
        if unique {
            if qq["name"]!="Greentusk"||qq["type"]!="Sanctuary Sword"||qq["stats"][0]["filters"][0]["id"]!=id{return Err(q.to_string());}
        } else{
            if qq.get("type").is_some()||qq.get("name").is_some() || qq["filters"]["type_filters"]["filters"]["category"]["option"]!="accessory.ring" || qq["filters"]["type_filters"]["filters"]["rarity"]["option"]!="rare" || self.local_filters()?.len()!=1{return Err(q.to_string());}
            if flat{
                if qq["stats"][0]["type"]!="weight" || qq["stats"][0]["value"]["min"]!=25{return Err(q.to_string());}
            } else if qq["stats"]!=json!([{"type":"and","filters":[{"id":animori_market::TOTAL,"value":{"min":120}}]}]){return Err(q.to_string());}
        }
        if scene=="price-total-bounds"{
            self.toggle_tooltip(row,true);
            show(self.c.range_min,"121");show(self.c.range_max,"120");
            if self.current_trade_link().is_ok(){return Err("Reversed bounds accepted".into())}
            show(self.c.range_min,"120");
            self.save_range_fields();self.close_range();
            let b=self.current_query()?;
            if b["query"]["stats"][0]["filters"][0]["value"]!=json!({"min":120,"max":120}){return Err(b.to_string());}
        }
        let link=self.current_trade_link()?;
        println!("No market data or game input in proof. URL {link}");
        if self.market.is_some()||self.fixture_attempts!=0||!self.offers.is_empty(){return Err("Unexpected fixture offers".into());}
        Ok(())
    }
    unsafe fn review_case(&mut self, scene: &str) -> Result<(),String>{
        if !self.fixture || shortcut(1,b'E' as isize)!=PRICE || shortcut(1,b'F' as isize)!=SCAN {
            return Err("Wrong input path for fixture".into());
        }
        let (raw,want,bounds):(&str,&[&str],Option<(&str,&str)>)=match scene {
            "price-live-weapon" => ("Item Class: One Hand Swords\nRarity: Rare\nTouch of Ruin\nAncestral Sword\n--------\nPhysical Damage: 122-263\nAttacks per Second: 1.62\n--------\n15% increased Attack Speed\n+82 to Accuracy Rating\n+10 to all Attributes",&["explicit.stat_210067635"],Some(("12","20"))),
            "price-live-allres" => ("Item Class: Rings\nRarity: Rare\nDemo Ring\nGold Ring\n--------\n-12% to Fire Resistance\n+25% to Cold Resistance\n-5% to Lightning Resistance\n+9% to Chaos Resistance\n+10% to all Elemental Resistances",&["explicit.stat_2901986750"],Some(("8","12"))),
            "price-live-global" => ("Item Class: Gloves\nRarity: Rare\nStorm Hold\nIron Gauntlets\n--------\n15% increased Attack Speed\n+34 to maximum Life",&["explicit.stat_681332047"],Some(("10","18"))),
            "price-live-affinity" | "price-live-full" | "price-live-vitae" =>
                ("Item Class: Jewels\nRarity: Unique\nPale Sovereign's Demand\nDiamond\n--------\nLimited to: 1\n--------\nItem Level: 82\n--------\nGrants Lesser Impact Affinity\nGrants Moderate Resilience Affinity\nGrants Greater Vitae Affinity",if scene=="price-live-vitae"{&["explicit.stat_2541588780|7"]}else{&["explicit.stat_1867001943|5","explicit.stat_3850797892|28","explicit.stat_2541588780|7"]},None),
            "price-unique-nazir" | "price-unique-nazir-forged" => (
                if scene=="price-unique-nazir" {
                    "Item Class: Quarterstaves\nRarity: Unique\nNazir's Judgement\nSteelpoint Quarterstaff\n--------\nDazes on Hit"
                }else{
                    "Item Class: Quarterstaves\nRarity: Unique\nNazir's Judgement\nRuneforged Steelpoint Quarterstaff\n--------\nDazes on Hit"
                }, &["explicit.stat_2933846633"], None),
            "price-unique-faith" => (
                "Item Class: Two Hand Maces\nRarity: Unique\nThe Hammer of Faith\nGiant Maul\n--------\nEvery 10 seconds, gain a random non-damaging Shrine buff for 20 seconds",
                &["explicit.stat_2879778895"], None),
            "price-unique-lich" | "price-unique-lich-range" => (
                "Item Class: Staves\nRarity: Unique\nThe Unborn Lich\nRavenous Staff\n--------\n{ Desecrated Modifier }\n+78 to Spirit\n12% increased Spirit Reservation Efficiency of Skills",
                if scene=="price-unique-lich"{&["desecrated.stat_3981240776","desecrated.stat_53386210"]}else{&["desecrated.stat_3981240776"]},
                (scene=="price-unique-lich-range").then_some(("70","90"))),
            "price-unique-knight-legacy" => (
                "Item Class: Boots\nRarity: Unique\nThe Knight-errant\nMail Sabatons\n--------\n{ Unique Modifier }\nIron Reflexes",
                &["explicit.stat_326965591"], None),
            "price-unique-knight" => (
                "Item Class: Boots\nRarity: Unique\nThe Knight-errant\nMail Sabatons\n--------\nGain 1 Valour for every metre travelled\nAlternating every 5 seconds:\n100% increased Armour\n100% increased Evasion Rating",
                &["explicit.stat_3633615598","explicit.stat_3686924792"], None),
            _=>return Err("Unknown review case".into())
        };
        let (item,full)=copied_item(Some(raw.to_owned()))?;
        self.item_view(item,&full);
        self.command(price_view::CLEAR_ITEM_FILTERS,0);
        for id in want {
            let row=self.tooltip.iter().position(|r|r.index.is_some_and(|i|self.filters[i].id==*id))
                .ok_or_else(||format!("No exact row for {id}. Parsed {:?}",self.filters.iter().map(|s|s.id.as_str()).collect::<Vec<_>>()))?;
            self.toggle_tooltip(row,false);
            if let Some((lo,hi))=bounds {
                self.toggle_tooltip(row,true);
                show(self.c.range_min,hi);
                show(self.c.range_max,lo);
                if self.current_trade_link().is_ok(){return Err("Reversed bounds accepted".into())}
                show(self.c.range_min,lo);
                show(self.c.range_max,hi);
                self.save_range_fields();
                self.close_range();
            }
        }
        let link=self.current_trade_link()?;
        let q=self.current_query()?;
        let picked=q["query"]["stats"][0]["filters"].as_array().ok_or("No predicates")?;
        if scene=="price-unique-lich-range"
            && (picked.len()!=1 || picked[0]["value"]["min"].as_f64()!=Some(70.) || picked[0]["value"]["max"].as_f64()!=Some(90.)) {
            return Err(format!("Lost Spirit bounds: {q}"));
        }
        if matches!(scene,"price-unique-knight-legacy"|"price-unique-faith"|"price-unique-nazir"|"price-unique-nazir-forged")
            && picked.iter().any(|f|!f["value"]["min"].is_null()||!f["value"]["max"].is_null()){
            return Err(format!("Invented roll for a fixed caption: {q}"));
        }
        if picked.len()!=want.len()||want.iter().any(|id|!picked.iter().any(|f|f["id"]==*id && f["value"].get("option").is_none())) {return Err(format!("Lost or added stat: {q}"))}
        self.command(SHOW_DETAILS,0);
        if window_text(self.c.details).replace("\r\n","\n")!=raw {return Err("Item text preview incomplete".into())}
        self.command(SHOW_DETAILS,0);
        self.command(BOPEN,0);
        if !window_text(self.c.status).contains("browser not opened"){return Err("Wrong button path".into())}
        self.tray_action(tray::LAST_PRICE);
        if self.current_trade_link()?!=link{return Err("Changed after Last Price Check".into())}
        if scene=="price-live-full" { self.command(SHOW_DETAILS,0); }
        println!("Shortcut mapping + copied sample + row selection + Item text + BOPEN + Last Price Check. No game or external browser. URL {link}");
        Ok(())
    }
    unsafe fn item_view(&mut self, item: Value, full: &str) {
        self.build_price(item, full);
    }
    unsafe fn invalidate(&mut self) {
        self.sort_by = Default::default();
        self.high_first = false;
        self.display_order();
        self.invalidate_results();
    }
    unsafe fn invalidate_results(&mut self) {
        self.clear_offers();
        self.clear_full_offer();
        SendMessageW(self.c.table, LB_RESETCONTENT, 0, 0);
        EnableWindow(self.c.more, 0);
        self.set_offer_visible(false);
        show(self.c.offer_status,"Criteria changed");
        self.status(if self.settings.anonymous_listings || self.fixture {
            "Criteria changed. Press Enter to search."
        } else { "Choose Trade in Animori to open GGG." });
    }
    unsafe fn show_rumours(&self) {
        self.rumour_result(None,None)
    }
    unsafe fn rumour_result(&self, game: Option<HWND>, chart:Option<crate::voyage::Chart>) {
        let count=chart.as_ref().map_or(0,|c|c.visible);
        let result=match game {
            Some(source)=>rumours::scanned(self.store.data_dir(),self.settings.league(),chart,source),
            None=>rumours::open(self.store.data_dir(),self.settings.league()),
        };
        self.log(crate::diagnostics::Event::Scan{phase:if result.is_ok(){"rumours_open"}else{"rumours_open_failed"},count});
        if let Err(e)=result {self.status(&e);}
    }
    unsafe fn tray_action(&mut self, action: u32) {
        match action {
            tray::SHOW | tray::JOURNAL | tray::SETTINGS | tray::SOUND_PACK | tray::TOOLS | tray::WEALTH => {
                self.return_to = null_mut();
                if action==tray::TOOLS {self.tools_page(tools::RULES)} else if action==tray::WEALTH {self.tools_page(tools::WEALTH)} else if action == tray::JOURNAL {
                    self.farm();
                } else if action == tray::SOUND_PACK {
                    self.build_filters();
                } else if action == tray::SETTINGS {
                    self.build_settings();
                } else {
                    self.home();
                }
                if !self.trap_close_without_tray {
                    crate::window_surface::reveal(self.root, false, None, !self.fixture);
                }
            }
            tray::RUMOURS => self.show_rumours(),
            tray::LAST_PRICE if self.fixture && !self.raw_item.is_empty() => {
                self.return_to = null_mut();
                self.rebuild_price(true);
                if !self.trap_close_without_tray && !self.fixture { self.present_price_surface(true); }
            }
            tray::EXIT => PostQuitMessage(0),
            _ => (),
        }
    }
    unsafe fn current_query(&self) -> Result<Value, String> {
        if let Some(reason) = market::unique_index(&self.item).blocks_regular_search() {
            return Err(reason.into());
        }
        let fs = self.local_filters()?;
        let mut item = self.item.clone();
        if let Some(name) = item["SelectedUnique"].as_str() {
            item["Name"] = json!(name);
        }
        let mut q = market::query_with_options(&item,&fs,self.exact_base,self.listing_options())?;
        // Only the crafting profile carries its exact current rarity. The
        // other modes compare finished gear by category, not by base.
        if self.profile == crate::evaluate::Profile::Craft {
            let rarity = if item["Magic"] == true { "magic" }
                else if item["Rare"] == true { "rare" } else { "normal" };
            q["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"] = json!(rarity);
        }
        if self.rare_gear()
            && fs.iter().any(|s|s["Id"].as_str().is_some_and(|id| matches!(id,animori_market::TOTAL | "sum.elemental_attacks") || animori_market::attack_component(id))) {
            q["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"]=json!("rare");
        }
        if let Some(rarity) = self.rarity_choice {
            q["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"] = json!(rarity);
        }
        q["sort"] = json!({(self.sort_by.field()): if self.high_first { "desc" } else { "asc" }});
        Ok(q)
    }
    fn current_trade_link(&self) -> Result<String, String> {
        // Previewing a listing does not mutate the search criteria.
        let q = unsafe { self.current_query()? };
        let league = self.settings.league();
        if !self.fixture && let Some(url) = self.offer_window.as_ref()
            .and_then(|o| o.handoff.as_ref())
            .and_then(|cursor| cursor.trade_url(league, &q, Instant::now()))
        {
            return Ok(url);
        }
        market::link(league, &q)
    }
    unsafe fn unique_browser_link(&self) -> Result<String, String> {
        let q = market::unique_browser_query(&self.item, self.listing_options())?;
        // Not the previous listing cursor or the filtered search. This URL
        // is deliberately rebuilt from exact name/base and market settings.
        market::link(self.settings.league(), &q)
    }
    unsafe fn open_trade_link(&self, request: Result<String, String>, identity_only: bool) {
        match request {
            Ok(_) if self.fixture => self.status(if identity_only {
                "Exact-pair preview · browser not opened."
            } else { "Filtered preview · browser not opened." }),
            Ok(_) => self.status("Manual price checking is disabled."),
            Err(e) => self.status(&e),
        }
    }

    unsafe fn request_maintenance(&mut self, id: i32) {
        use crate::{public_release as channel, public_session::{self, Action}};
        if !self.advanced || self.fixture || channel::installed_launcher().is_none() {
            self.status("Open Settings from the installed public launcher.");
            return;
        }
        let button = GetDlgItem(self.root, id);
        if button.is_null() { return; }
        if self.public_check.is_some() {
            self.status("Checking for updates. Please wait.");
            return;
        }
        let action = if id == UPDATE_PUBLIC { Action::Update } else { Action::Restore };
        if self.public_action == Some(action) {
            public_session::on_clean_exit(action);
            PostQuitMessage(0);
            return;
        }
        self.reset_public_buttons();
        if action == Action::Restore {
            match channel::home().and_then(|root| channel::previous_tag(&root)) {
                Ok(Some(tag)) => {
                    self.public_action = Some(action);
                    show(button, "Restore & restart");
                    self.status(&format!("{tag} available. Save edits before restarting."));
                }
                Ok(None) => self.status("No previous version is installed."),
                Err(_) => self.status("Previous version unavailable. Nothing changed."),
            }
            return;
        }
        let hwnd = self.root as isize;
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::Builder::new().name("public-version-check".into()).spawn(move || {
            let value = channel::home().and_then(|root| channel::check(&root))
                .map(|update| update.map(|u| u.payload.tag))
                .map_err(|_| ());
            if tx.send(value).is_ok() {
                unsafe { PostMessageW(hwnd as HWND, PUBLIC_CHECK_DONE, 0, 0); }
            }
        });
        if worker.is_ok() {
            self.public_check = Some(rx);
            show(button, "Checking...");
            self.status("Checking GitHub for a newer app version...");
        } else {
            self.status("Could not start the update check.");
        }
    }

    unsafe fn reset_public_buttons(&mut self) {
        self.public_action = None;
        for (id, label) in [(UPDATE_PUBLIC, "Check for updates"), (ROLLBACK_PUBLIC, "Restore prior version")] {
            let button = GetDlgItem(self.root, id);
            if !button.is_null() { show(button, label); }
        }
    }

    unsafe fn finish_public_check(&mut self) {
        let Some(rx) = &self.public_check else {return};
        let result = match rx.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(()),
        };
        self.public_check = None;
        if !matches!(self.mode, Mode::Settings) || !self.advanced { return; }
        self.reset_public_buttons();
        match result {
            Ok(Some(tag)) => {
                self.public_action = Some(crate::public_session::Action::Update);
                show(GetDlgItem(self.root,UPDATE_PUBLIC), "Update & restart");
                self.status(&format!("{tag} available. Save edits before restarting."));
            }
            Ok(None) => self.status("No newer public preview was found."),
            Err(()) => self.status("Could not verify GitHub releases. Try again later."),
        }
    }

    unsafe fn command(&mut self, id: i32, notice: usize) {
        if id==OPEN_RUMOURS && notice==0 {self.show_rumours();return;}
        if id==BACK_TO_LIST && self.win_card.is_some() {
            self.win_card=None;
            self.dismiss_labels_now();
            self.home();
            return;
        }
        if self.public_action.is_some() && matches!(self.mode,Mode::Settings)
            && !matches!(id, UPDATE_PUBLIC | ROLLBACK_PUBLIC) && (notice == 0 || notice==EN_CHANGE as usize || notice==CBN_SELCHANGE as usize) {
            self.reset_public_buttons();
        }
        if rail::id_in_rail(id) { self.rail_input(id,notice); return; }
        if matches!(self.mode,Mode::Price) && id==price_view::CULTIVATED && (notice==CBN_SELCHANGE as usize||notice==CBN_CLOSEUP as usize) {
            self.set_cultivated();
            return;
        }
        if matches!(self.mode,Mode::Price)
            && [price_view::MINIMUM,price_view::MAXIMUM].contains(&id)
            && notice==EN_CHANGE as usize
        {
            if self.save_range_fields() && (self.market.is_some()||self.offer_window.is_some()||self.recovery.is_some()) {
                self.invalidate();
            }
            return;
        }
        if matches!(self.mode, Mode::Price) &&
            [price_view::PURCHASE,price_view::CURRENCY,price_view::LISTED].contains(&id) &&
            (notice == CBN_SELCHANGE as usize || notice == CBN_CLOSEUP as usize)
        {
            // Arrowing through an open combo is not a committed selection.
            // A mouse selection can notify twice: compare the complete state.
            if notice == CBN_SELCHANGE as usize &&
                SendMessageW(GetDlgItem(self.root, id), CB_GETDROPPEDSTATE, 0, 0)!=0 { return; }
            let next = self.listing_options();
            if self.listing_preference != Some(next) {
                self.listing_preference=Some(next);
                self.invalidate();
                if id == price_view::CURRENCY { self.refresh_after_action(); }
            }
            return;
        }
        if notice > 1 && !matches!(self.mode, Mode::Tools)
            && !(matches!(self.mode,Mode::Home) && id==HOME_ROWS && notice==LBN_DBLCLK as usize)
            && !(matches!(self.mode, Mode::Price) && id == price_ui::OFFER_ID && notice == 2)
        {
            return;
        }
        match id {
            tools::RULES..=tools::WEALTH if notice==0 => {self.tools_page(id);return;}
            filter_panel::F_NAV => {
                self.build_filters();
                return;
            }
            BMIN => {
                PostMessageW(self.root, WM_CLOSE, 0, 0);
                return;
            }
            BCLOSE => {
                PostMessageW(self.root, WM_CLOSE, 0, 0);
                return;
            }
            _ => (),
        }
        match self.mode {
            Mode::Uniques => self.unique_action(id, notice),
            Mode::Tools => self.tools_action(id, notice),
            Mode::Home => match id {
                uniques::OPEN => self.open_uniques(),
                BSETTINGS => self.build_settings(),
                BOOKMARK if notice==0 =>self.bookmark_action(),
                HOME_ROWS if self.sheet.chart.is_some() && notice==LBN_SELCHANGE as usize=>self.rumour_action(false),
                HOME_ROWS if self.sheet.chart.is_some() && notice==LBN_DBLCLK as usize=>self.rumour_action(true),
                HOME_ROWS if self.sheet.title=="RUNESHAPES" && notice==LBN_SELCHANGE as usize=>self.recipe_menu(false),
                6989 if self.sheet.title=="RUNESHAPES"=>self.recipe_menu(true),
                BREFRESH if self.sheet.tablet_page=>{},
                BREFRESH if self.sheet.title=="RUNESHAPES"=>self.remnant_action(false),
                6988 if self.sheet.title=="RUNESHAPES"=>self.remnant_action(true),
                BREFRESH if self.sheet.chart.is_some()=>self.rumour_action(true),
                BTN_MODE => self.farm(),
                BREFRESH => self.refresh_prices(),
                BQUIT => PostQuitMessage(0),
                _ => (),
            },
            Mode::Settings => match id {
                UI_MODE => self.home(),
                BADVANCED => {
                    self.advanced = !self.advanced;
                    // Keep current draft values when revealing advanced options.
                    let draft = [
                        window_text(self.c.a),
                        window_text(self.c.b),
                        window_text(self.c.d),
                        window_text(self.c.floor),
                        window_text(self.c.floor_unit),
                        window_text(self.c.exact),
                    ];
                    let listings = SendMessageW(self.c.c, BM_GETCHECK, 0, 0);
                    let inperson = SendMessageW(self.c.person, BM_GETCHECK, 0, 0);
                    let hideout = SendMessageW(self.c.hideout, BM_GETCHECK, 0, 0);
                    self.build_settings();
                    for (h, v) in [self.c.a, self.c.b, self.c.d, self.c.floor]
                        .into_iter()
                        .zip(draft.iter())
                    {
                        show(h, v);
                    }
                    for (h, v) in [(self.c.floor_unit, &draft[4]), (self.c.exact, &draft[5])] {
                        SendMessageW(h, CB_SELECTSTRING, usize::MAX, w(v).as_ptr() as isize);
                    }
                    SendMessageW(self.c.c, BM_SETCHECK, listings as usize, 0);
                    SendMessageW(self.c.person, BM_SETCHECK, inperson as usize, 0);
                    SendMessageW(self.c.hideout, BM_SETCHECK, hideout as usize, 0);
                }
                BSAVE => {
                    let mut s = self.settings.clone();
                    let scan = window_text(self.c.d);
                    let Some(b) = parse_key(&scan) else {
                        self.status("Use a modifier with a letter, digit or function key.");
                        return;
                    };
                    let rumour=window_text(self.c.b);
                    let Some(a)=parse_key(&rumour) else{self.status("Choose a valid Rumours shortcut.");return};
                    if tools::bound(a).is_some() || a==b || matches!(a, E_KEY|V_KEY|0x30050|0x10073)
                        || tools::bound(b).is_some() || matches!(b, E_KEY | V_KEY | 0x30050) {
                        self.status("Shortcut in use or retired. Choose another.");
                        return;
                    }
                    let league = window_text(self.c.a).trim().to_string();
                    if league.is_empty() || league.len() > 150 {
                        self.status("Enter a valid league name.");
                        return;
                    }
                    s.league = Some(league);
                    let unit = window_text(self.c.exact).trim().to_ascii_lowercase();
                    if !matches!(unit.as_str(), "chaos" | "ex") {
                        self.status("Choose chaos or ex.");
                        return;
                    }
                    s.price_unit = unit;

                    if !self.fixture && a!=MENU_BINDING.load(Ordering::Acquire) && !probe_rumour(self.root,a) {self.status(BUSY_KEY);return}
                    s.rumour_key=rumour;
                    s.toggle_key = scan;
                    if !self.c.c.is_null() {
                        s.anonymous_listings =
                            SendMessageW(self.c.c, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                    }
                    let Some(floor) = checked_number(&window_text(self.c.floor)) else {
                        self.status("Enter a non-negative price floor.");
                        return;
                    };
                    s.overlay_floor = floor;
                    s.overlay_floor_unit = window_text(self.c.floor_unit);
                    s.trade_in_person =
                        SendMessageW(self.c.person, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                    // Retain the stored legacy preference. This build sends no game input.
                    if self.settings_valid && self.store.write_settings(&s).is_ok() {
                        if self.settings.trade_in_person != s.trade_in_person || self.settings.league() != s.league() {
                            self.listing_preference = None;
                        }
                        if self.settings.league() != s.league() {
                            rumours::league_changed();
                            self.raw_item.clear();
                            self.item = Value::Null;
                            self.filters.clear();
                            self.preset_drafts = [None, None];
                            self.card = None;
                            self.tooltip.clear();
                            self.sheet = desk::Sheet::default();
                            self.latest_scan = None;
                            self.pricing.cancel_demand();
                            crate::overlay::hide();
                        }
                        self.settings = s;
                        KEY_RUMOUR.store(a,Ordering::Release);
                        if !self.fixture {menu_key(self.root,MENU_ACTIVE.load(Ordering::Acquire));}
                        KEY_SCAN.store(b, Ordering::Release);
                        self.status(rumours_status());
                    } else {
                        self.status("Settings could not be saved.");
                    }
                }
                UPDATE_PUBLIC | ROLLBACK_PUBLIC if !self.fixture => self.request_maintenance(id),
                STARTUP_TOGGLE if !self.fixture && !self.c.startup.is_null() => {
                    match crate::install::startup_configured()
                        .and_then(|old| crate::install::set_startup(!old).map(|_| !old))
                        .and_then(|want| crate::install::startup_configured().map(|now| (want, now)))
                    {
                        Ok((true, true)) => self.status("Startup shortcut configured. Windows Startup Apps can still disable it."),
                        Ok((false, false)) => self.status("Startup shortcut removed."),
                        Ok(_) => self.status("Could not verify the startup change."),
                        Err(e) => self.status(&format!("Could not update startup: {e}")),
                    }
                    if let Ok(state) = crate::install::startup_configured() {
                        SendMessageW(
                            self.c.startup,
                            BM_SETCHECK,
                            if state { BST_CHECKED as usize } else { 0 },
                            0,
                        );
                    }
                }
                BTN_MODE => self.farm(),
                BREFRESH => self.refresh_prices(),
                BQUIT => PostQuitMessage(0),
                _ => (),
            },
            Mode::Price => match id {
                SHOW_DETAILS => self.toggle_raw(),
                price_view::CRITERIA_REVIEW => self.toggle_criteria_review(),
                price_view::CLEAR_ITEM_FILTERS => self.clear_item_filters(),
                OFFER_DETAILS => self.close_price_preview(),
                price_view::FOLD => self.toggle_mods(),
                price_view::ALL_MODS => self.expand_mods(),
                price_view::MODS_UP => self.scroll_mods(-1),
                price_view::MODS_DOWN => self.scroll_mods(1),
                price_view::PRICE_ADVANCED => self.toggle_price_advanced(),
                price_view::MODIFIABLE => self.toggle_condition(price_view::CORRUPTION),
                price_view::CORRUPTION | price_view::IDENTIFICATION | price_view::MIRRORING =>
                    self.toggle_condition(id),
                price_view::SELLERS => self.toggle_sellers(),
                price_view::ITEM_PRESET => self.toggle_item_preset(),
                price_view::PROFILE_FIRST..=price_view::PROFILE_LAST => self.select_price_profile(id),
                price_view::PICK_UNIQUE => self.pick_unique(),
                price_view::PIN => self.toggle_price_pin(),
                price_view::RESET_PRICE => self.reset_price_criteria(),
                price_view::PRICE_ORDER => self.toggle_price_order(crate::evaluate::SortBy::Price),
                price_view::LISTED_ORDER => self.toggle_price_order(crate::evaluate::SortBy::Listed),
                price_view::METRIC_ORDER => {
                    use crate::evaluate::SortBy;
                    let metric=app_metric(&self.item,self.profile);
                    self.toggle_price_order(if metric==SortBy::Dps {SortBy::Level}else{metric});
                },
                price_view::QUALITY_ORDER if !crate::evaluate::gem(&self.item) => {
                    use crate::evaluate::SortBy;
                    self.toggle_price_order(if app_metric(&self.item,self.profile)==SortBy::Dps {SortBy::Dps}else{SortBy::Quality});
                },
                price_view::CLOSE_RANGE => self.close_range(),
                PRESET_EXACT | PRESET_LOWER | PRESET_CLEAR => self.preset(id),
                UI_MODE => self.home(),
                price_view::RARITY | price_view::BASE_SELECT | price_view::BASE_RARITY => self.pick_rarity(),
                BOPEN | BCHECK if !self.fixture => self.status("Manual price checking is disabled."),
                BOPEN => self.open_trade_link(self.current_trade_link(), false),
                price_view::NAME_BASE_TRADE => self.open_trade_link(self.unique_browser_link(), true),
                BCHECK => {
                    if self.price_advanced { self.toggle_price_advanced(); }
                    if self.fixture { self.load_offer_page(false); }
                    else if !self.settings.anonymous_listings { self.live_offer_opt_in(); }
                    else { self.open_trade_link(self.current_trade_link(), false); }
                },
                MORE_OFFERS if self.recovery.is_some() => self.change_one_filter(),
                MORE_OFFERS => self.load_offer_page(true),
                price_ui::OFFER_ID if notice == LBN_DBLCLK as usize => self.show_selected_offer(false),
                price_ui::OFFER_ID if notice == LBN_SELCHANGE as usize => {InvalidateRect(self.c.table,null(),0);},
                _ => (),
            },
            Mode::Farm => self.farm_control(id),
            Mode::Filters => self.filter_command(id),
        }
    }
    fn clear_offers(&mut self) {
        if let Some(token) = self.market_cancel.take() {
            token.store(true, Ordering::Release);
        }
        unsafe { self.hide_offer_peek(); }
        self.market = None;
        self.cursor = None;
        self.offer_error = None;
        self.offer_window = None;
        self.recovery = None;
        self.offers.clear();
        self.offer_rows.clear();
    }
    unsafe fn live_offer_opt_in(&mut self) {
        use crate::diagnostics::Event;
        self.log(Event::PriceCheck { phase: "browser_search_off", count: 0 });
        let check = GetDlgItem(self.root, BCHECK);
        if !self.offer_opt_in_pending {
            self.offer_opt_in_pending = true;
            show(check, "Enable browser search");
            self.status("Use your browser for live listings?");
        } else {
            let mut s = self.settings.clone();
            s.anonymous_listings = true;
            self.offer_opt_in_pending = false;
            if self.settings_valid && self.store.write_settings(&s).is_ok() {
                self.settings = s;
                show(check, "Browser");
                self.status("Browser opens the same search externally.");
                self.log(Event::PriceCheck { phase: "browser_search_enabled", count: 0 });
            } else {
                show(check, "Enable browser search");
                self.status("Could not save permission. Browser search remains off.");
            }
        }
        self.layout_price();
        InvalidateRect(check, null(), 0);
    }

    // Automated refresh is limited to offline samples. Browser opens require explicit action.
    unsafe fn refresh_after_action(&mut self) {
        if self.fixture && self.settings.anonymous_listings && !self.offer_opt_in_pending && self.market.is_none() {
            self.load_offer_page(false);
        }
    }
    unsafe fn price_presented_search(&mut self) {
        if crate::evaluate::auto_search(&self.item, &self.raw_item) {
            self.refresh_after_action();
        }
    }

    // Local accelerator in this dialog only. It can never grant consent,
    // submit from a game/chat box, or repeat requests while a key is held.
    unsafe fn price_accelerator(&mut self, repeat: bool) -> bool {
        if !matches!(self.mode, Mode::Price) { return false; }
        if [self.c.currency, self.c.purchase, self.c.listed].iter()
            .any(|&h| SendMessageW(h, CB_GETDROPPEDSTATE, 0, 0) != 0) {
            return false;
        }
        if repeat || self.market.is_some() { return true; }
        if let Some(reason) = market::unique_index(&self.item).blocks_regular_search() {
            self.status(reason);
            return true;
        }
        if !self.settings.anonymous_listings || self.offer_opt_in_pending {
            self.status("Choose Trade in Animori to open GGG.");
            return true;
        }
        self.command(if self.fixture { BCHECK } else { BOPEN }, 0);
        true
    }

    unsafe fn load_offer_page(&mut self, more: bool) {
        use crate::diagnostics::Event;
        if self.market.is_some() {
            return;
        }
        if let Some(reason) = market::unique_index(&self.item).blocks_regular_search() {
            self.status(reason);
            return;
        }
        if !self.fixture {
            self.status("Trade in Animori opens the official site.");
            return;
        }
        let q = match self.current_query() {
            Ok(q) => q,
            Err(e) => {
                self.log(Event::PriceCheck { phase: "query_invalid", count: 0 });
                self.status(&e);
                return;
            }
        };
        if self.item["Rare"] == true && !self.exact_base
            && q["query"]["stats"][0]["filters"]
                .as_array()
                .is_none_or(|f| f.is_empty())
            && q["query"]["filters"]["equipment_filters"]["filters"]
                .as_object()
                .is_none_or(|f| f.is_empty())
        {
            self.log(Event::PriceCheck { phase: "no_rare_mod_selected", count: 0 });
            self.status("Select a mod or choose Crafting Base.");
            return;
        }
        let l = self.settings.league().to_owned();
        let cursor = if more {
            let Some(c) = self.cursor.clone() else { return };
            if let Err(e) = c.can_resume(&l, &q, std::time::Instant::now()) {
                self.cursor = None;
                self.sync_page_button();
                self.status(&e.to_string());
                return;
            }
            Some(c)
        } else {
            self.clear_offers();
            self.clear_full_offer();
            SendMessageW(self.c.table, LB_RESETCONTENT, 0, 0);
            self.set_offer_visible(false);
            None
        };
        self.offer_error = None;
        EnableWindow(self.c.more, 0);
        if self.fixture {
            // Fixture swaps only the response transport. The app itself still
            // validates the selected modifiers, mode, league and original cursor.
            self.mark_offer_progress(more);
            self.fixture_attempts += 1;
            match market::fixture_request(&l, &q, cursor) {
                Ok(result) => self.add_offer_page(result),
                Err(error) => {
                    self.offer_error=Some(error);
                    self.set_offer_visible(!self.offers.is_empty());
                    show(self.c.offer_status,"Search unavailable");
                    self.status(&self.offer_error.as_ref().unwrap().to_string())
                },
            }
            return;
        }
    }
    unsafe fn mark_offer_progress(&self, more: bool) {
        show(self.c.offer_status, if more { "Next page…" } else { "Searching…" });
        if !more { show(self.c.no_offers, "Checking official trade…"); }
        self.status(if more { "Loading the next offer page." } else { "Loading matching offers." });
        theme::redraw(self.root);
    }

    unsafe fn add_offer_page(&mut self, r: market::Results) {
        self.offer_error = None;
        let current=self.offer_window.get_or_insert_with(OfferWindow::default);
        current.handoff=r.handoff;
        current.total=r.total;
        current.considered=r.considered;
        current.available=r.available;
        current.rows.extend(r.listings);
        self.cursor=r.more;
        self.refresh_offer_window(false);
    }

    unsafe fn refresh_offer_window(&mut self, reset:bool) {
        let Some(open)=self.offer_window.as_ref() else{return;};
        let (total,considered,available)=(open.total,open.considered,open.available);
        let top=if reset{None}else{self.offer_row_at(LB_GETTOPINDEX)};
        let chosen=if reset{None}else{self.offer_row_at(LB_GETCURSEL).map(|r|r.offer)};
        self.offers=open.rows.clone();
        self.rebuild_offer_rows(top,chosen);
        self.set_offer_visible(!self.offers.is_empty());
        show(self.c.offer_status,&if self.fixture{
            format!("{} sample offers",self.offers.len())
        }else{
            format!("{} shown · {considered}/{available}",self.offers.len())
        });
        self.status(&if self.fixture {"Preview data only. No market requests.".into()}
            else if total==0 {"Official trade found no matches for this search.".into()}
            else if self.offers.is_empty() {"No priced offers on this page.".into()}
            else {format!("{total} listings on official trade. Asking prices only.")});
        if self.offers.is_empty(){
            show(self.c.no_offers,if total==0{"No matches. Review your ranges or seller mode."}else{"No priced offers on this page."});
            if total == 0 { self.suggest_relaxation(); }
        }
        InvalidateRect(self.c.table,null(),1);
    }
    unsafe fn offer_row_at(&self, request:u32)->Option<price_ui::OfferRow>{
        self.offer_rows.get(SendMessageW(self.c.table,request,0,0) as usize).copied()
    }

    unsafe fn rebuild_offer_rows(&mut self,top:Option<price_ui::OfferRow>,selected:Option<usize>){
        let list=self.c.table;
        SendMessageW(list,WM_SETREDRAW,0,0);
        SendMessageW(list,LB_RESETCONTENT,0,0);
        self.hide_offer_peek();
        self.offer_rows=price_ui::offer_rows(&self.offers);
        if self.sort_by == crate::evaluate::SortBy::Price
            && let Some(prices) = self.comparable_prices() {
            self.offer_rows.sort_by(|a,b| {
                let order = prices[a.offer].total_cmp(&prices[b.offer]);
                if self.high_first { order.reverse() } else { order }
            });
        }
        for (i,row) in self.offer_rows.iter().enumerate(){
            let item=&self.offers[row.offer];
            let label=format!("{} {} · {}",item.price,item.currency,item.name);
            let actual=SendMessageW(list,LB_ADDSTRING,0,w(&label).as_ptr() as LPARAM);
            if actual!=i as isize || SendMessageW(list,LB_SETITEMHEIGHT,i,self.sp(row.height()) as isize)==LB_ERR as isize{
                SendMessageW(list,LB_RESETCONTENT,0,0);
                self.offer_rows.clear();
                self.status("Could not lay out offers. Search again.");
                break;
            }
        }
        let row_index = |offer| self.offer_rows.iter().position(|r| r.offer == offer);
        if !self.offer_rows.is_empty() {
            SendMessageW(list,LB_SETCURSEL,selected.and_then(row_index).unwrap_or(0),0);
        }
        if let Some(i)=top.and_then(|r|row_index(r.offer)){SendMessageW(list,LB_SETTOPINDEX,i,0);}
        SendMessageW(list,WM_SETREDRAW,1,0);
        InvalidateRect(list,null(),0);
    }
    unsafe fn add_listing_results(&mut self) {
        use crate::diagnostics::Event;
        let result = match self.market.as_ref().map(|r| r.try_recv()) {
            Some(Ok(result)) => result,
            Some(Err(mpsc::TryRecvError::Disconnected)) => Err(market::MarketError::Network),
            _ => return,
        };
        self.market = None;
        self.market_cancel = None;
        match result {
            Ok(r) => {
                self.log(Event::PriceCheck { phase: if r.total == 0 { "no_matches" } else { "listings_received" }, count: r.listings.len() });
                self.add_offer_page(r);
            }
            Err(e) => {
                self.log(Event::PriceCheck { phase: e.diagnostic(), count: 0 });
                if matches!(
                    &e,
                    market::MarketError::Blocked
                        | market::MarketError::Expired
                        | market::MarketError::FiltersChanged
                        | market::MarketError::TooComplex
                ) {
                    self.cursor = None;
                }
                self.sync_page_button();
                show(self.c.offer_status, if self.offers.is_empty() {
                    "Search unavailable"
                } else { "Next page unavailable" });
                let message = e.to_string();
                self.offer_error = Some(e);
                self.status(&message);
                if self.offers.is_empty() {
                    show(self.c.no_offers,&message);
                }
                theme::redraw(self.root);
            }
        }
    }

    unsafe fn farm(&mut self) {
        self.build_farm();
    }
    unsafe fn farm_control(&mut self, id: i32) {
        if id == UI_MODE {
            self.home();
            return;
        }
        if id == BQUOTE {
            self.farm_quote();
            return;
        }
        if !self.ledger_valid {
            return;
        }
        let mut ledger = self.ledger.clone();
        match id {
            BSAVE => {
                let Some(cost) = checked_number(&window_text(self.c.b)) else {
                    self.status("Enter a non-negative entry cost.");
                    return;
                };
                match ledger.active.take() {
                    None => {
                        let mechanic = window_text(self.c.a).trim().to_owned();
                        if mechanic.is_empty() || mechanic.len() > 100 {
                            self.status("Name the mechanic.");
                            return;
                        }
                        ledger.active = Some(OpenRun {
                            league: self.settings.league().into(),
                            mechanic,
                            cost,
                            start: chrono::Utc::now(),
                        });
                    }
                    Some(mut entry) => {
                        let Some(loot) = checked_number(&window_text(self.c.c)) else {
                            self.status("Enter the value of loot taken, or zero if you took none.");
                            return;
                        };
                        let a = window_text(self.c.d);
                        let sold = checked_number(&a);
                        if sold.is_none() && !a.trim().is_empty() {
                            self.status("Enter a valid sale total or leave it blank.");
                            return;
                        }
                        entry.cost = cost;
                        ledger.runs.push(Run {
                            entry,
                            loot,
                            sold,
                            end: chrono::Utc::now(),
                        });
                    }
                }
            }
            FARM_ROWS => {
                let i = SendMessageW(self.c.table, LB_GETCURSEL, 0, 0);
                self.last_selected = if i >= 0 {
                    ledger.runs.len().checked_sub(i as usize + 1)
                } else {
                    None
                };
                if let Some(r) = self.last_selected.and_then(|j| ledger.runs.get(j)) {
                    show(
                        self.c.sale_edit,
                        &r.sold.map(|x| x.to_string()).unwrap_or_default(),
                    );
                }
                return;
            }
            BADD => {
                let Some(r) = self.last_selected.and_then(|i| ledger.runs.get_mut(i)) else {
                    self.status("Select a completed run.");
                    return;
                };
                let a = window_text(self.c.sale_edit);
                let sold = checked_number(&a);
                if sold.is_none() && !a.trim().is_empty() {
                    self.status("Enter a valid sale total or leave it blank.");
                    return;
                }
                r.sold = sold;
            }
            _ => return,
        }
        if self.store.write_ledger(&ledger).is_ok() {
            self.ledger = ledger;
            self.last_selected = None;
            self.farm();
        } else {
            self.status("Save failed. The old journal was not changed.");
        }
    }

    fn log(&self, event: crate::diagnostics::Event) {
        if let Some(d) = &self.diag {
            d.log(event);
        }
    }
    unsafe fn price_status(&self, caption: &str) {
        if matches!(self.mode, Mode::Home | Mode::Settings) || (matches!(self.mode,Mode::Tools)&&self.tools.page==tools::WEALTH) {
            self.status(caption);
        }
    }
    unsafe fn refresh_prices(&mut self) {
        self.request_prices(crate::price_flow::MANUAL, true);
    }
    unsafe fn request_prices(&mut self, feeds: &[&'static str], manual: bool) {
        use crate::{
            diagnostics::Event,
            price_flow::{Decision, Request},
        };
        // Saved-item demonstrations stay offline unless the operator explicitly
        // requests a league/category baseline. No item text goes to the service.
        let entry = std::env::args().nth(1);
        let manual_pair = entry.as_deref()==Some("--review-item")
            && std::env::args().nth(3).as_deref()==Some("--base-estimate")
            && feeds.len()==1 && self.current_unique_feed()==Some(feeds[0]);
        if self.fixture || (entry.as_deref()==Some("--review-item") && !manual_pair)
            || matches!(entry.as_deref(),Some("--prove-visible"|"--window-selftest")) {
            if manual {
                self.price_status("Network is disabled in the sample view.");
            }
            return;
        }
        let league = self.settings.league().to_owned();
        let missing = self.book.missing(&league, feeds, chrono::Utc::now());
        if missing.is_empty() {
            if manual {
                self.price_status("poe.ninja price cache is current for the supported feeds.");
            }
            return;
        }
        let rq = Request {
            league,
            feeds: missing,
            manual,
        };
        match self.pricing.request(&rq, Instant::now()) {
            Decision::Queued => {
                if manual {
                    self.price_status(
                        "Prices are already loading. Requested feeds will be checked next.",
                    );
                }
                return;
            }
            Decision::Backoff(s) => {
                if manual {
                    self.price_status(&s);
                }
                return;
            }
            Decision::Start => (),
        }
        let previous = self.book.clone();
        let args = rq.clone();
        let root = self.root as isize;
        let (tx, rx) = mpsc::channel();
        self.log(Event::Pricing {
            phase: "loading",
            selected: args.feeds.len(),
            updated: 0,
            retained: 0,
            quotes: previous.index.len(),
        });
        self.prices_update = Some(PriceJob { req: rq, rx });
        self.price_status("Checking poe.ninja prices…");
        std::thread::spawn(move || {
            let refreshed = crate::prices::refresh(&args.league, &previous, &args.feeds);
            if tx.send(refreshed).is_ok() {
                unsafe {
                    PostMessageW(root as HWND, PRICE_BOOK, 0, 0);
                }
            }
        });
    }
    unsafe fn receive_book(&mut self) {
        use crate::diagnostics::Event;
        let Some(result) = self
            .prices_update
            .as_ref()
            .and_then(|job| job.rx.try_recv().ok())
        else {
            return;
        };
        let Some(job) = self.prices_update.take() else {
            return;
        };
        let same = job.req.league == self.settings.league();
        for e in &result.failures {
            self.log(Event::PricingFault {
                feed: e.feed,
                status: e.status,
            });
        }
        let fault = result
            .failures
            .iter()
            .find(|f| f.status == Some(429))
            .or_else(|| {
                result
                    .failures
                    .iter()
                    .find(|f| matches!(f.status, Some(401 | 403)))
            })
            .or_else(|| result.failures.first());
        let backoff = fault.map(|e| match e.status {
            Some(429) => (
                Duration::from_secs(e.retry_after.unwrap_or(120).clamp(5, 86_400)),
                "poe.ninja rate-limited the request. Cached prices kept.".to_owned(),
            ),
            Some(401 | 403) => (
                Duration::from_secs(1800),
                format!(
                    "poe.ninja declined access ({0}). No sign-in or bypass attempted.",
                    e.status.unwrap_or_default()
                ),
            ),
            Some(200 | 304) => (
                Duration::from_secs(120),
                format!(
                    "poe.ninja {}: {}. Cached estimates kept.",
                    e.feed, e.message
                ),
            ),
            Some(code) => (
                Duration::from_secs(120),
                format!("poe.ninja {0} (HTTP {code}). Cached prices kept.", e.feed),
            ),
            None => (
                Duration::from_secs(120),
                format!(
                    "poe.ninja {}: {}. Cached estimates kept.",
                    e.feed, e.message
                ),
            ),
        });
        let queued = self.pricing.complete(backoff.clone(), Instant::now());
        if same {
            let mut saved = true;
            if result.updated > 0
                && result.book.league == job.req.league
                && (!result.book.index.is_empty() || result.book.feeds.values().any(|f| !f.index.is_empty()))
            {
                saved = self.store.write_book(&result.book).is_ok();
                self.book = result.book;
            }
            self.log(Event::Pricing {
                phase: if fault.is_some() {
                    "partial_or_unavailable"
                } else {
                    "ready"
                },
                selected: job.req.feeds.len(),
                updated: result.updated,
                retained: result.retained,
                quotes: self.book.index.len(),
            });
            let report = if let Some((_, status)) = &backoff {
                status.clone()
            } else {
                format!(
                    "poe.ninja · {} cached prices.{}",
                    self.book.index.len(),
                    if saved {
                        ""
                    } else {
                        " Could not save cache to disk."
                    }
                )
            };
            if job.req.feeds.iter().any(|feed| *feed != crate::prices::LINEAGE_FEED)
                && let Some(scene) = self.latest_scan.take() {
                if scene.league == job.req.league {
                    self.remember_scan_read(&scene.read, scene.at);
                    let (labels, header) = self.scan_display(&scene.read);
                    let count = Self::quote_count(&scene.read, &labels);
                    let updated = crate::scan_events::current(scene.game, scene.ticket)
                        && scene.since.elapsed() < Duration::from_secs(24)
                        && GetForegroundWindow() == scene.game
                        && crate::overlay::refresh(scene.game, scene.frame, labels, header);
                    self.log(Event::Reprice {
                        rows: count,
                        overlay: updated,
                    });
                }
                self.latest_scan = Some(scene);
            }
            if matches!(self.mode, Mode::Price) {
                self.update_price_reference();
                InvalidateRect(self.root,null(),0);
            }
            self.refresh_wealth_preview();
            if matches!(self.mode,Mode::Uniques) && job.req.feeds.iter().any(|f|crate::prices::UNIQUE_FEEDS.contains(f)){
                self.bands_updated(&report);
            }else{self.price_status(&report);}
        }
        if let Some(need) = queued.filter(|q| q.league == self.settings.league()) {
            self.request_prices(&need.feeds, need.manual);
        }
        // Recheck the open pair only when an unrelated job finished successfully.
        if same && fault.is_none() && backoff.is_none() && matches!(self.mode,Mode::Price)
            && !self.pricing.is_loading() && IsWindowVisible(self.root)!=0
            && let Some(feed)=self.current_unique_feed()
            && !job.req.feeds.contains(&feed)
        {
            self.request_prices(&[feed],false);
        }
        // A gem was opened while another category was already loading. Finish
        // the existing work first, then check the still-open item view once.
        // Failed/denied/cooling-down requests never trigger a retry here.
        if same && backoff.is_none() && matches!(self.mode, Mode::Price)
            && !self.pricing.is_loading() && !job.req.feeds.contains(&crate::prices::LINEAGE_FEED)
            && self.price_reference_feeds() == Some(&[crate::prices::LINEAGE_FEED])
        {
            self.request_prices(&[crate::prices::LINEAGE_FEED], false);
            self.update_price_reference();
        }
    }
    unsafe fn release_scan_mouse(&mut self) {
        if !self.scan_mouse.is_null() {
            let _ = UnhookWindowsHookEx(self.scan_mouse);
            self.scan_mouse = null_mut();
        }
    }
    unsafe fn dismiss_labels_now(&mut self) {
        KillTimer(self.root, SCAN_WATCH);
        if let Some((game, ticket, _)) = self.scan_notice.take() {
            crate::scan_events::retire(game, ticket);
        }
        if let Some(s) = &self.latest_scan {
            crate::scan_events::retire(s.game,s.ticket);
        }
        if let Some(s) = &self.scan {
            crate::scan_events::retire(s.game,s.ticket);
        }
        self.release_scan_mouse();
        crate::overlay::hide();
    }
    unsafe fn watch_scan(&mut self) {
        let alive = if let Some(s) = &self.scan {
            GetForegroundWindow() == s.game && crate::scan_events::current(s.game, s.ticket)
                && s.started.elapsed() < Duration::from_secs(6)
                && crate::overlay::matches_window_frame(s.game, s.bounds)
        } else if let Some((game, ticket, frame)) = self.scan_notice {
            crate::scan_events::current(game, ticket) && crate::overlay::is_live(game, frame)
        } else {
            self.latest_scan.as_ref().is_some_and(|s| crate::scan_events::current(s.game, s.ticket)
                && crate::overlay::is_live(s.game,s.frame))
        };
        if !alive {
            let fallback=self.scan.as_ref().filter(|s|s.rumour_only&&s.game==game_window()
                && crate::scan_events::current(s.game,s.ticket)).map(|s|s.game);
            self.dismiss_labels_now();
            if fallback.is_some() { self.rumour_result(fallback,None); }
        }
    }
    unsafe fn recipe_click(&mut self,ticket:usize,button:HWND){
        let Some(scene)=self.latest_scan.as_ref() else{return};
        let Some(action)=crate::overlay::recipes::action(ticket,button) else{return};
        if scene.ticket!=ticket || scene.league!=self.settings.league() || self.chain.league!=scene.league
            || !matches!(scene.read,crate::scan::Read::Recipes(..))
            || !crate::scan_events::current(scene.game,ticket)
            || !crate::overlay::is_live(scene.game,scene.frame) {return}
        if self.chain.act(scene.at,action).is_err(){return}
        let (labels,header)=self.scan_display(&scene.read);
        if !crate::overlay::refresh(scene.game,scene.frame,labels,header){self.dismiss_labels_now()}
    }
    unsafe fn scan_input_dismissal(&mut self, ticket: usize) {
        if self.scan.as_ref().is_some_and(|s| s.ticket == ticket)
            || self.latest_scan.as_ref().is_some_and(|s| s.ticket == ticket)
            || self.scan_notice.is_some_and(|(_, t, _)| t == ticket)
        {
            self.dismiss_labels_now();
            self.log(crate::diagnostics::Event::Scan { phase:"overlay_dismissed_by_input", count: 0 });
        }
    }
    unsafe fn scan_failure(&mut self, game: HWND, ticket: usize, frame: Option<crate::overlay::Frame>,
                           phase: &'static str, caption: &'static str) {
        // The capture was already taken. Never retry, inspect another window,
        // or feed this notice into the market / history pipeline.
        self.latest_scan = None;
        self.remember_scan(&Err(caption.into()));
        let mut shown = false;
        if let Some(frame) = frame
            && crate::scan_events::current(game, ticket)
            && !self.scan_mouse.is_null()
            && SetTimer(self.root, SCAN_WATCH, 150, None) != 0
        {
            let notice = crate::overlay::Header {recipes:vec![],prize:None,
                at: (frame.width / 20, (frame.height / 7).max(54)),
                pane: None, caption: caption.to_owned(),
            };
            if crate::overlay::present_scene(game, frame, Vec::new(), Some(notice), true).is_ok() {
                self.scan_notice = Some((game, ticket, frame));
                shown = true;
            }
        }
        if !shown {
            crate::scan_events::retire(game, ticket);
            self.release_scan_mouse();
            KillTimer(self.root, SCAN_WATCH);
        }
        self.log(crate::diagnostics::Event::ScanShown { phase, quotes: 0, presented: shown });
    }
    unsafe fn manual_scan(&mut self) {rumours::pause();self.capture_once(false,)}
    unsafe fn manual_rumours(&mut self, source:HWND) {
        rumours::pause();
        if source.is_null() || source!=game_window() || self.scan.is_some() || rumours::busy_editing() {
            return;
        }
        self.capture_once(true)
    }
    unsafe fn capture_once(&mut self, rumour_only:bool,
    ) {
        use crate::diagnostics::Event;
        self.log(Event::Scan {
            phase: "hotkey_received",
            count: 0,
        });
        if self.scan.is_some() {
            self.log(Event::Scan {
                phase: "already_reading",
                count: 0,
            });
            return;
        }
        let game = game_window();
        if game.is_null() {
            self.log(Event::Scan {
                phase: "game_not_foreground",
                count: 0,
            });
            return;
        }
        self.return_to = game;
        if self.win_card.take().is_some() { self.sheet=Default::default(); if matches!(self.mode,Mode::Home) { self.home(); } }
        self.dismiss_labels_now();
        self.latest_scan = None;
        let ticket = crate::scan_events::begin(game);
        self.scan_mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_observer), GetModuleHandleW(null()), 0);
        let started = Instant::now();
        match rumours::without_panel(||crate::scan::once(game)) {
            Ok((bounds, frame)) => {
                self.log(Event::Scan {
                    phase: "one_frame_captured",
                    count: 1,
                });
                let root = self.root as isize;
                let (tx, rx) = mpsc::channel();
                self.scan = Some(ScanJob { league: self.settings.league().into(), rumour_only, ticket, game, started, bounds, rx });
                if SetTimer(self.root, SCAN_WATCH, 150, None) == 0 {
                    crate::scan_events::retire(game, ticket);
                    self.release_scan_mouse();
                }
                if self.reader.is_none() {
                    self.reader = crate::scan::Reader::start().ok();
                }
                let sent = self.reader.as_ref().is_some_and(|reader|
                    reader.submit(frame, move |result| {
                        if tx.send((bounds, result)).is_ok() {
                            unsafe { PostMessageW(root as HWND, FRAME_RESULT, 0, 0); }
                        }
                    }));
                if !sent {
                    self.log(Event::Scan { phase: "reader_unavailable", count: 0 });
                    self.receive_scan();
                }
            }
            Err(_) => {
                self.log(Event::Scan { phase: "capture_failed", count: 0 });
                if rumour_only {
                    crate::scan_events::retire(game, ticket);
                    self.release_scan_mouse();
                    if game==game_window() { self.rumour_result(Some(game),None); }
                } else {
                    self.scan_failure(game, ticket, crate::overlay::Frame::window(game),
                        "capture_failed", "Alt+F: No image. Focus the game and try again.");
                }
            }
        }
    }
    unsafe fn receive_scan(&mut self) {
        use crate::{diagnostics::Event, price_flow};
        let Some(active) = self.scan.as_ref() else { return };
        let (frame, result) = match active.rx.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) =>
                (active.bounds, Err("Scan reader unavailable".into())),
        };
        let Some(job) = self.scan.take() else {
            return;
        };
        // Reject a stale result before it can change the notebook, ledger,
        // selected stash or price queue. A cursor move alone keeps the ticket.
        if !job.accepts(frame, self.settings.league(), crate::scan_events::current(job.game, job.ticket))
            || (job.rumour_only && (job.game!=game_window() || !crate::overlay::matches_window_frame(job.game, job.bounds))) {
            let fallback=job.rumour_only && job.game==game_window() && crate::scan_events::current(job.game,job.ticket);
            crate::scan_events::retire(job.game,job.ticket);
            self.release_scan_mouse();
            KillTimer(self.root, SCAN_WATCH);
            self.log(Event::Scan { phase: "stale_scan_ignored", count: 0 });
            if fallback { self.rumour_result(Some(job.game),None); }
            return;
        }
        if job.rumour_only {
            crate::scan_events::retire(job.game,job.ticket);
            self.release_scan_mouse();
            KillTimer(self.root,SCAN_WATCH);
            let chart=match result { Ok(crate::scan::Read::Chart(c))=>Some(c), _=>None };
            self.rumour_result(Some(job.game),chart);
            return
        }
        let read = match result {
            Ok(read) => read,
            Err(e) => {
                self.log(Event::Scan {
                    phase: "not_recognized",
                    count: 0,
                });
                let (phase, caption) = crate::scan::failure_notice(&e);
                self.scan_failure(job.game, job.ticket, Some(frame), phase, caption);
                return;
            }
        };
        if let crate::scan::Read::Stash(tab)=&read{self.keep_scan(tab);}
        let count = price_flow::read_count(&read);
        self.log(Event::Scan {
            phase: price_flow::read_kind(&read),
            count,
        });
        let feeds = price_flow::demand(&read);
        if count > 0 && !feeds.is_empty() {
            self.request_prices(&feeds, false);
        }
        let at = chrono::Utc::now()
            - chrono::Duration::from_std(job.started.elapsed()).unwrap_or_default();
        if crate::unique_log::Journal::save_scan(self.store.data_dir(),self.settings.league(),at,&read).is_err() {
            self.log(Event::Scan{phase:"unique_journal_write_failed", count:0});
            self.unique_view.missed=true;
        }
        self.remember_scan_read(&read, at);
        let (labels, header) = self.scan_display(&read);
        let priced = Self::quote_count(&read, &labels);
        let mut shown = crate::scan_events::current(job.game, job.ticket)
            && !self.scan_mouse.is_null()
            && job.started.elapsed() < Duration::from_secs(6)
            && !matches!(&read, crate::scan::Read::Ritual(r) if r.placement.is_none())
            && crate::overlay::present_scene(job.game, frame, labels, Some(header), true).is_ok();
        if shown && matches!(&read,crate::scan::Read::Recipes(..))
            && !crate::overlay::recipes::bind(self.root,job.ticket){
            crate::overlay::hide();shown=false;
        }
        if !shown {
            crate::scan_events::retire(job.game, job.ticket);
            self.release_scan_mouse();
            KillTimer(self.root, SCAN_WATCH);
        } else {
            // Root owns this watchdog, independently of the transparent popup's
            // own timer. An input or geometry change ends the generation sooner.
            if SetTimer(self.root, SCAN_WATCH, 150, None) == 0 {
                crate::scan_events::retire(job.game, job.ticket);
                self.release_scan_mouse();
                crate::overlay::hide();
                shown = false;
            }
        }
        self.log(Event::ScanShown { phase: price_flow::read_kind(&read), quotes: priced, presented: shown });
        self.latest_scan = Some(SameSnapshot {
            ticket: job.ticket,
            game: job.game,
            since: job.started,
            at,
            frame,
            league: self.settings.league().into(),
            read,
        });
    }

    // Ledger and the brief overlay share the same verified unit rows,
    // league and exchange rate. Unknown stacks remain in their own rows.
    fn stash_summary(&self, tab:&crate::stash::Stash, now:chrono::DateTime<chrono::Utc>)->String {
        let (rows, missing)=crate::counts::rows(tab);
        let unread=missing.len();
        let clipped=tab.cells.iter().filter(|c|c.rect.w<=0 || c.rect.h<=0).count();
        let icons=tab.cells.iter().filter(|c|c.name.is_none() && c.rect.w>0 && c.rect.h>0).count();
        let qty=unread.saturating_sub(icons+clipped);
        let mut issues=String::new();
        if clipped!=0 {issues.push_str(&format!(" · {clipped} cropped"))}
        if icons!=0 {issues.push_str(&format!(" · {icons} unknown ID"))}
        if qty!=0 {issues.push_str(&format!(" · {qty} qty ?"))}
        if rows.is_empty(){return format!("No verified stacks{issues} · no subtotal")}
        let units=rows.iter().map(|r| u64::from(r.qty)).sum::<u64>();
        if tab.tab=="Tablets (visible page)" {
            let noun=if units==1{"tablet"}else{"tablets"};
            return format!("{units} {noun} · {unread} unread · Rolls unknown · No quote · No subtotal")
        }
        let Ok(v)=crate::toolkit::Snapshot::calculate(
            self.settings.league(),&rows,&[tab.tab.clone()].into(),&self.book,now
        ) else{return format!("{units} units · No quote · {unread} unread")};
        let amount=if v.excluded==v.rows.len(){
            if self.pricing.is_loading(){"Loading prices"}else{"No quote"}.to_owned()
        }else if let Some((div,ex))=v.exchange {
            format!("~{:.2} div / {:.1} ex",v.total/div,v.total*ex)
        }else{format!("~{:.2} c",v.total)};
        let status=if v.excluded==v.rows.len(){"No subtotal"}else if unread>0||v.excluded>0{"Priced subtotal"}else{"Total"};
        if v.excluded>0 {
            let why=if self.pricing.is_loading(){"pending"}else{"unpriced"};
            issues.push_str(&format!(" · {} {why}",v.excluded));
        }
        format!("{status} · {amount} · {units} units read{issues}")
    }
    fn priced_labels(labels: &[crate::overlay::Label]) -> usize {
        labels.iter().filter(|l| l.caption.as_bytes().first().is_some_and(|b|
            b.is_ascii_digit() || matches!(b, b'~' | b'<'))).count()
    }
    // Keep the initial and delayed Ritual diagnostics consistent with the
    // header. "?", "No quote" and loading labels carry no price.
    fn quote_count(read: &crate::scan::Read, labels: &[crate::overlay::Label]) -> usize {
        match read {
            crate::scan::Read::Ritual(_) | crate::scan::Read::Stash(_) => Self::priced_labels(labels),
            _ => labels.len(),
        }
    }
    fn scan_display(&self, read: &crate::scan::Read) -> (Vec<crate::overlay::Label>, crate::overlay::Header) {
        use crate::scan::Read;
        if let Read::Recipes(lines,marks)=read {
            let league=self.settings.league();
            let recipes=crate::runeshape::advice(lines,marks,&self.book,league,&self.settings.price_unit,self.pricing.is_loading(),&self.chain);
            let labels=recipes.iter().filter(|m|m.priced).map(|m|crate::overlay::Label{box_:m.rune,caption:m.caption.clone(),outside:false}).collect();
            let caption=if self.pricing.is_loading(){"Runeshapes / Loading prices"}else{"Runeshapes / Visible choices"};
            return (labels,crate::overlay::Header{recipes,prize:None,at:(0,0),pane:None,caption:caption.into()});
        }
        if let Read::Ritual(b)=read && let Some(prize)=&b.prize {
            return (vec![],crate::overlay::Header {recipes:vec![],prize:Some(prize.clone()),at:(0,0),pane:None,
                caption:format!("MAX WIN / {}",prize.name)});
        }
        if let Read::Chart(c)=read{
            let (entry,detail)=c.items.notes(&self.book,self.settings.league(),&self.settings.price_unit,
                chrono::Utc::now(),self.pricing.is_loading());
            let history=if c.scope.is_some(){""}else{" · Save point in Loot Ledger"};
            let caption=format!("Islands · {entry} · {detail}{history}");
            return (c.overlay_rows().map(|(box_,caption,_)|crate::overlay::Label{box_,caption,outside:true}).collect(),
                crate::overlay::Header {recipes:vec![],prize:None,at:c.anchor,pane:None,caption})
        }
        let (mut labels, below_floor) = self.evaluated_labels(read);
        let at = if let Read::Ritual(ritual) = read {
            ritual.placement.map(|r| (r.x, r.y)).unwrap_or((0, 0))
        } else {
            labels.iter().min_by_key(|l| (l.box_.y, l.box_.x))
                .map(|l| (l.box_.x, l.box_.y)).unwrap_or((18, 105))
        };
        // The ledger and the Ritual overlay both expose missing quotes.
        // Count only price captions in the subtotal/header. An unidentified
        // icon is different from a named item with no current market row.
        let shown = Self::priced_labels(&labels);
        // Keep explicit No quote / Qty ? markers. They have already been
        // excluded from the subtotal by counts::rows and the snapshot.
        let (title, basis) = match read {
            Read::Ritual(_) => ("Ritual".to_owned(), "each; ~ base"),
            Read::Stash(stash) => (format!("{} stash", stash.tab), "each"),
            Read::Chart(_)=>unreachable!(),
            Read::Text(_) | Read::Recipes(_,_) => ("Expedition".to_owned(), if labels.iter().any(|l| l.caption.ends_with(" ea")) { "stack total unless marked ea" } else { "stack total" }),
        };
        let recognized = crate::price_flow::read_count(read);
        let loading = self.pricing.is_loading();
        // A hidden quote, an unfinished feed and an item without a reliable
        // quote are different. Don't present all three as a failed scan.
        let known = shown + below_floor;
        let missing = recognized.saturating_sub(known);
        let suffix = if recognized == 0 && known == 0 {
            "nothing recognized".into()
        } else if loading && missing > 0 {
            format!("Loading prices ({known}/{recognized})")
        } else if below_floor > 0 {
            let low = format!("{below_floor} below floor");
            if missing == 0 { format!("{shown} shown · {low} · {basis}") }
            else { format!("{shown} shown · {low} · {missing} unpriced") }
        } else if shown == 0 {
            format!("{missing} unpriced · no estimates")
        } else if missing > 0 {
            format!("{shown}/{recognized} estimated · {basis} · {missing} unpriced")
        } else {
            format!("{shown}/{recognized} estimated · {basis}")
        };
        let suffix = match read {
            Read::Ritual(r) if r.found.is_empty() && r.cells.is_empty() =>
                "No estimates · icon data unavailable".to_owned(),
            Read::Ritual(r) if r.cells.iter().any(|c|c.name.is_none()) =>
            {
                let partial = r.families.len();
                let unknown = r.cells.iter().filter(|c| c.name.is_none()).count().saturating_sub(partial);
                match (partial, unknown) {
                    (0, n) => format!("{suffix} · {n} unidentified"),
                    (n, 0) => format!("{suffix} · {n} icon only"),
                    (n, m) => format!("{suffix} · {n} icon only · {m} unidentified"),
                }
            }
            Read::Ritual(_) if !cfg!(feature="review-search")&&!crate::ritual::geometry::templates_present() =>
                format!("{suffix} · text only"),
            _=>suffix,
        };
        let mut suffix=suffix;
        if let Read::Stash(s)=read {
            suffix=self.stash_summary(s,chrono::Utc::now());
        }
        if let Read::Text(lines)=read && self.book.league==self.settings.league()
            && let Some(i)=crate::prices::top_stack(lines,&self.book,chrono::Utc::now())
            && let Some(label)=labels.iter_mut().find(|l|l.box_==lines[i].rect){
            label.caption.push_str(" · Pick");
            suffix.push_str(" · highest fresh stack");
        }
        (labels, crate::overlay::Header {recipes:vec![],prize:None, at, pane: match read { Read::Ritual(r) => r.placement, _ => None }, caption: format!("{title} · {suffix}") })
    }

    fn labels_for(&self, read: &crate::scan::Read) -> Vec<crate::overlay::Label> {
        self.evaluated_labels(read).0
    }

    fn evaluated_labels(&self, read: &crate::scan::Read) -> (Vec<crate::overlay::Label>, usize) {
        use crate::{overlay::Label, scan::Read};
        let below = std::cell::Cell::new(0);
        let visible = |total: f64| {
            let ok = self.meets_price_floor(total);
            if !ok { below.set(below.get() + 1); }
            ok
        };
        let now = chrono::Utc::now();
        let phase = self.pricing.state(Instant::now());
        let unknown = if phase == Some("Checking prices…") {
            "Checking prices…"
        } else if phase.is_some() {
            "No price data"
        } else {
            "?"
        };
        let fallback = crate::prices::Book::default();
        let eligible = if self.book.league == self.settings.league() {
            &self.book
        } else {
            &fallback
        };
        let caption = |name: &str, qty: f64| match if matches!(read, Read::Text(_)|Read::Recipes(..)) {
            crate::expedition_prices::quote(eligible,name,now)
        } else if matches!(read, Read::Stash(_)) {
            eligible.stash_quote(name, now)
        } else { eligible.quote(name,now) } {
            Some(q) if visible(q.value * qty) => {
                let v = self.book.format(q.value * qty, &self.settings.price_unit);
                if q.fresh {
                    Some(v)
                } else {
                    Some(format!("~{v} · {}m", q.age_minutes))
                }
            }
            Some(_) => None,
            None if matches!(read,Read::Text(_)|Read::Recipes(..)|Read::Stash(_)) && !self.pricing.is_loading()=>Some("No quote".into()),
            None => Some(unknown.into()),
        };
        let labels = match read {
            Read::Stash(s) => s
                .cells
                .iter().enumerate()
                .filter_map(|(i,c)| {
                    let n=s.counts.get(i).copied().flatten();
                    if c.rect.w<=0 || c.rect.h<=0{return None}
                    let label=match (c.name.as_deref(),n){
                        (Some(name),Some(qty))=>caption(name,f64::from(qty))?,
                        (Some(_),None)=>"Qty ?".into(),
                        (None,_)=>"ID ?".into(),
                    };
                    let label=if label=="Qty ?" && s.counts.iter().filter(|q|q.is_none()).count()>5 {"?".into()} else {label};
                    Some(Label {
                        box_: c.rect,
                        caption: label,
                        outside: false,
                    })
                })
                .collect(),
            Read::Ritual(s) => s
                .cells
                .iter()
                .filter(|c| s.placement.is_some_and(|pane| pane.contains(c.rect)))
                .filter_map(|c| {
                    Some(Label {
                        box_: c.rect,
                        caption: match c.name.as_deref() {
                            Some(n) => {
                                if let Some((q, true)) = eligible.ritual_quote(n, now) {
                                    if !visible(q.value) { return None; }
                                    let value = self.book.format(q.value, &self.settings.price_unit);
                                    if q.fresh { format!("~{value}") } else { format!("~{value} {}m", q.age_minutes) }
                                } else if eligible.ritual_quote(n,now).is_none() {
                                    if self.pricing.is_loading() { "...".into() } else { "No quote".into() }
                                } else { caption(n, 1.0)? }
                            },
                            None if s.placement.is_some_and(|g| c.rect.h * 5 > g.h) => {
                                if s.families.iter().any(|(area,_)| *area == c.rect) {
                                    "Variant ?".into()
                                } else {
                                    "No quote".into()
                                }
                            }
                            None => "?".into(),
                        },
                        outside: false,
                    })
                })
                .collect(),
            Read::Chart(_)=>Vec::new(),
            Read::Text(lines) | Read::Recipes(lines,_) => lines
                .iter()
                .filter_map(|l| {
                    let mut r =
                        crate::prices::reward_lines(std::slice::from_ref(&l.text), eligible)
                            .into_iter();
                    let item = r.next()?;
                    Some(Label {
                        box_: l.rect,
                        caption: {
                            let label = caption(&item.name, item.count as f64)?;
                            if !item.count_known && label.as_bytes().first().is_some_and(|b|
                                b.is_ascii_digit() || matches!(b, b'~' | b'<')) {
                                format!("{label} ea")
                            } else { label }
                        },
                        outside: true,
                    })
                })
                .collect(),
        };
        (labels, below.get())
    }

    unsafe fn selftest_price_bootstrap(&mut self) -> bool {
        use crate::{
            overlay::Frame,
            price_flow::{Decision, Request},
            prices::{Book, Failure, Refresh},
            ritual_model::Rect,
            scan::{Line, Read},
        };
        if !self.fixture {
            return false;
        }
        self.book = Book::default();
        self.pricing = crate::price_flow::Flow::default();
        self.settings.overlay_floor = 0.0;
        self.home();
        let rect = Rect {
            x: 80,
            y: 30,
            w: 164,
            h: 20,
        };
        let stamp = chrono::Utc::now() - chrono::Duration::seconds(2);
        let frame = Frame {
            origin: (0, 0),
            width: 720,
            height: 500,
            dpi: 96,
        };
        let now = Instant::now();
        let req = Request {
            league: self.settings.league().into(),
            feeds: vec!["Expedition"],
            manual: false,
        };
        let read = Read::Text(vec![
            Line {
                text: "2x Adaptive Alloy".into(),
                rect,
            },
            Line {
                text: "Expedition Logbook".into(),
                rect: Rect { y: 52, ..rect },
            },
        ]);
        if self.book.missing(&req.league, &req.feeds, stamp) != vec!["Expedition"]
            || self.pricing.request(&req, now) != Decision::Start
        {
            return false;
        }
        let (tx, rx) = mpsc::channel();
        self.prices_update = Some(PriceJob {
            req: req.clone(),
            rx,
        });
        self.remember_scan_read(&read, stamp);
        self.latest_scan = Some(SameSnapshot {
            ticket: 0,
            game: null_mut(),
            since: now,
            at: stamp,
            frame,
            league: req.league.clone(),
            read,
        });
        self.receive_book(); // empty worker channel: must still be waiting
        let Some(s) = &self.latest_scan else {
            return false;
        };
        if self.prices_update.is_none()
            || !self.sheet.caption.contains("Checking prices")
            || self
                .labels_for(&s.read)
                .first()
                .is_none_or(|l| l.caption != "Checking prices…")
        {
            return false;
        }
        let mut b = Book {
            league: req.league.clone(),
            source_at: Some(chrono::Utc::now()),
            ..Book::default()
        };
        if crate::prices::apply_feed(&mut b,"Expedition",200,None,Some(&json!({
            "core":{"primary":"chaos","rates":{}},
            "items":[{"id":"a","name":"Adaptive Alloy"},{"id":"b","name":"Expedition Logbook"}],
            "lines":[{"id":"a","primaryValue":3.0},{"id":"b","primaryValue":22.0}]
        })),chrono::Utc::now())
        .is_err()
        {
            return false;
        }
        if tx
            .send(Refresh {
                book: b,
                updated: 1,
                retained: 0,
                failures: Vec::new(),
            })
            .is_err()
        {
            return false;
        }
        self.receive_book();
        let Some(s) = &self.latest_scan else {
            return false;
        };
        let got = self.labels_for(&s.read);
        let (displayed, header) = self.scan_display(&s.read);
        let ritual = Read::Ritual(crate::ritual::Ritual { prize:None, families: vec![], found: vec!["Adaptive Alloy".into(), "Unknown".into()], cells: vec![
            crate::ritual_model::Cell { name: Some("Adaptive Alloy".into()), rect, confidence: 0.0 },
            crate::ritual_model::Cell { name: Some("Unknown".into()), rect, confidence: 0.0 },
        ], placement: Some(rect), corroborated: true });
        let (ritual_display, ritual_header) = self.scan_display(&ritual);
        if self.pricing.request(&req, Instant::now()) != Decision::Start {
            return false;
        }
        let (cold_labels, cold_header) = self.scan_display(&ritual);
        self.pricing.complete(None, Instant::now());
        if cold_labels.len() != ritual_display.len() || !cold_header.caption.contains("Loading prices (1/2)") || cold_labels[1].caption!="..."
            || cold_header.caption.contains("estimated")
        {
            eprintln!("Partial Ritual cache looked like a completed estimate ({} vs {}, {:?})",cold_labels.len(),ritual_display.len(),cold_header.caption);
            return false;
        }
        if displayed.len() != 2 || !header.caption.contains("Expedition") || !header.caption.contains("stack total")
            || ritual_display.len() != 2 || ritual_display[0].caption != "3.00 c" || ritual_display[1].caption!="No quote"
            || !ritual_header.caption.contains("Ritual · 1/2 estimated · each")
            || ritual_header.at != (rect.x, rect.y) {
            eprintln!("Named scan summary or quote units failed");
            return false;
        }
        if self.prices_update.is_some()
            || self.sheet.when != Some(stamp)
            || got.len() != 2
            || got[0].box_.x != rect.x
            || got[0].box_.y != rect.y
            || got[0].caption != "6.00 c"
            || got[1].caption != "22.00 c ea"
            || self.scan.is_some()
        {
            return false;
        }
        if !ritual_header.caption.contains("1 unpriced") { return false; }
        let stash = Read::Stash(crate::stash::Stash {
            tab:"Orbs".into(),names:vec!["Adaptive Alloy".into()],
            cells:vec![
                crate::ritual_model::Cell{rect,name:None,confidence:0.},
                crate::ritual_model::Cell{rect,name:Some("Adaptive Alloy".into()),confidence:1.}
            ], counts:vec![Some(3),None],
        });
        let (badges,header)=self.scan_display(&stash);
        if badges.len()!=2 || badges[0].caption!="ID ?" || badges[1].caption!="Qty ?"
            || !header.caption.contains("no subtotal") {return false}
        self.settings.overlay_floor = 8.0;
        self.settings.overlay_floor_unit = "chaos".into();
        let (low, low_header) = self.scan_display(&ritual);
        let (filtered, exp_header) = self.scan_display(&s.read);
        if low.len()!=1 || low[0].caption!="No quote" || !low_header.caption.contains("1 below floor · 1 unpriced")
            || filtered.len() != 1 || !exp_header.caption.contains("1 below floor") {
            eprintln!("Threshold or missing price feedback mismatch: {} / {}", low_header.caption, exp_header.caption);
            return false;
        }
        self.settings.overlay_floor = 0.0;
        let mut partial = ritual;
        if let Read::Ritual(r) = &mut partial { r.placement = None; }
        self.remember_scan_read(&partial, stamp);
        if self.sheet.rows.len() != 2 || !self.sheet.caption.contains("no on-screen labels")
            || !self.scan_display(&partial).0.is_empty()
        {
            eprintln!("Uncertain Ritual geometry lost Ledger rows or drew labels");
            return false;
        }
        // A source refusal never evicts the successfully loaded cache or lifts
        // its cooldown by retrying in the background.
        if self.pricing.request(&req, now) != Decision::Start {
            return false;
        }
        let (tx, rx) = mpsc::channel();
        self.prices_update = Some(PriceJob {
            req: req.clone(),
            rx,
        });
        if tx
            .send(Refresh {
                book: Book::default(),
                updated: 0,
                retained: 0,
                failures: vec![Failure {
                    feed: "Expedition",
                    status: Some(403),
                    retry_after: None,
                    message: "Fixture".into(),
                }],
            })
            .is_err()
        {
            return false;
        }
        self.receive_book();
        if self.book.index.len() != 2
            || !window_text(self.c.status).contains("(403)")
            || !matches!(
                self.pricing.request(&req, Instant::now()),
                Decision::Backoff(_)
            )
        {
            return false;
        }
        true
    }

    // The user copies in the game. This event reads one Unicode snapshot.
    // Never synthesize a copy command or subscribe to clipboard changes.
    unsafe fn price_from_clipboard(&mut self, game: HWND) {
        use crate::diagnostics::Event;
        if game.is_null() || game != game_window() || IsIconic(game) != 0 {
            self.log(Event::PriceCheck { phase: "game_not_foreground", count: 0 });
            return;
        }
        self.return_to = game;
        let value = copied_item(clipboard(self.root));
        if game_window() != game || IsIconic(game) != 0 {
            self.log(crate::diagnostics::Event::PriceCheck { phase: "presentation_source_changed", count: 0 });
            return;
        }
        match value {
            Ok((i, s)) => {
                self.log(crate::diagnostics::Event::PriceCheck { phase: "item_parsed", count: i["Mods"].as_array().map_or(0, Vec::len) });
                self.item_view(i, &s);
            }
            Err(e) => {
                self.log(crate::diagnostics::Event::PriceCheck { phase: "item_not_parsed", count: 0 });
                self.home();
                self.status(&e);
            }
        }
        self.publish_style();
        if GetForegroundWindow() == game && IsIconic(game) == 0 {
            if matches!(self.mode, Mode::Price) {
                let shown = self.present_price_surface(true);
                if shown { self.price_presented_search(); }
                self.log(crate::diagnostics::Event::PriceCheck {
                    phase: if !shown { "presentation_failed" } else if self.price_focused { "presented_and_focused" } else { "presented_click_to_focus" },
                    count: 0,
                });
            } else {
                crate::window_surface::reveal(self.root, false, None, true);
            }
            theme::redraw(self.root);
        }
    }
}
unsafe extern "system" fn window_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg==WM_ACTIVATEAPP && h==hwnd() && LIVE_KEYS.load(Ordering::Acquire) {
        menu_key(h,wp!=0);
    }
    if let Some(result)=tray::themed_message(msg,wp,lp) {return result;}
    if let Some(r) = theme::paint_message(h, msg, wp, lp) {
        return r;
    }
    if msg == WM_NCHITTEST {
        let drag = APP.with(|a| {
            a.try_borrow()
                .ok()
                .and_then(|a| {
                    a.as_ref().map(|app| {
                        let mut p = POINT {
                            x: lp as i16 as i32,
                            y: (lp >> 16) as i16 as i32,
                        };
                        ScreenToClient(h, &mut p);
                        !matches!(app.mode, Mode::Price)
                            && p.y >= 0
                            && p.y < app.sp(46)
                            && p.x >= 0
                            && p.x
                                < app.sp(if matches!(app.mode, Mode::Farm) {
                                    430
                                } else {
                                    500
                                })
                    })
                })
                .unwrap_or(false)
        });
        if drag {
            return HTCAPTION as isize;
        }
    }
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    if msg==WM_MEASUREITEM && tools::list_id(wp as i32) && lp!=0{
        (*(lp as *mut MEASUREITEMSTRUCT)).itemHeight=23*GetDpiForWindow(h).max(96)/96;
        return 1;
    }
    if msg == WM_MEASUREITEM
        && [
            price_ui::OFFER_ID,
            crate::tooltip_ui::TOOLTIP_ID,
            LIST,
            HOME_ROWS,
            FARM_ROWS,
            filter_panel::F_ROWS,
        ]
        .into_iter()
        .any(|id| wp == id as usize)
        && lp != 0
    {
        let size = match wp as i32 {
            LIST => 28,
            crate::tooltip_ui::TOOLTIP_ID => 27,
            HOME_ROWS => 35,
            FARM_ROWS => 22,
            filter_panel::F_ROWS => 51,
            _ => price_ui::CARD_H,
        };
        (*(lp as *mut MEASUREITEMSTRUCT)).itemHeight = APP.with(|a| {
            a.try_borrow()
                .ok()
                .and_then(|a| a.as_ref().map(|app| app.sp(size)))
                .unwrap_or(size)
        }) as u32;
        return 1;
    }
    if msg == WM_DRAWITEM && lp != 0 {
        let row = &*(lp as *const DRAWITEMSTRUCT);
        if row.CtlType == ODT_COMBOBOX && [price_view::CURRENCY,price_view::PURCHASE,price_view::LISTED,price_view::CULTIVATED].contains(&(row.CtlID as i32)) {
            price_ui::draw_combo(row,SendMessageW(row.hwndItem,WM_GETFONT,0,0) as HFONT);
            return 1;
        }
        if tools::paint_tool_list(row){return 1;}
        if row.CtlType == ODT_STATIC && row.CtlID as i32 == price_view::HEADERS {
            let _ = APP.with(|a| {
                let g=a.try_borrow().ok()?;
                let app=g.as_ref()?;
                price_ui::headings(row,app.font,app.dpi,app.high_first,app.sort_by,app_metric(&app.item, app.profile));
                Some(())
            });
            return 1;
        }
        if row.CtlType == ODT_BUTTON {
            if theme::price_editorial_button(row) { return 1; }
            let font = SendMessageW(row.hwndItem, WM_GETFONT, 0, 0) as HFONT;
            if filter_panel::editorial_button(row, font, row.CtlID as i32) {
                return 1;
            }
            let current = window_text(row.hwndItem);
            let primary = theme::is_primary(row.CtlID as i32)
                || ([PRESET_EXACT,PRESET_LOWER].contains(&(row.CtlID as i32)) && current.starts_with('●'));
            let base = theme::crest(
                primary,
                theme::is_hot(row.hwndItem),
                row.itemState & ODS_SELECTED != 0,
                row.itemState & ODS_DISABLED == 0,
            );
            price_ui::button(row, &current, font, base);
            return 1;
        }
        if row.CtlType == ODT_LISTBOX && row.CtlID as i32 == crate::tooltip_ui::TOOLTIP_ID {
            price_view::draw_mod_ink(row);
            return 1;
        }
        let result = APP.with(|a| {
            let guard = a.try_borrow().ok()?;
            let app = guard.as_ref()?;
            if row.CtlType != ODT_LISTBOX {
                return None;
            }
            match row.CtlID as i32 {
                price_ui::OFFER_ID => {
                    let model = app.offer_rows.get(row.itemID as usize);
                    price_ui::card(row,model.and_then(|r|app.offers.get(r.offer)),
                        model.is_some_and(|r|app.full_offer==Some(r.offer)),row.itemID as usize,app.font,app.dpi,app_metric(&app.item, app.profile));
                }
                HOME_ROWS => app.draw_sheet_row(row),
                FARM_ROWS => app.draw_farm_row(row),
                filter_panel::F_ROWS => app.draw_tier_row(row),
                filter_panel::F_SOURCES => app.draw_filter_source(row),
                _ => return None,
            }
            Some(1)
        });
        if let Some(r) = result {
            return r;
        }
        // Paint re-entrancy can precede the final content's invalidation; no
        // white placeholder even when callbacks arrive during construction.
        price_ui::fill(row.hDC, row.rcItem, theme::list_base(row.CtlID as i32));
        return 1;
    }

    if msg == WM_COMMAND && (wp & 65535) == 0 {
        return DefWindowProcW(h, msg, wp, lp);
    }
    let used = APP.with(|a| {
        let Ok(mut guard) = a.try_borrow_mut() else {
            return false;
        };
        let Some(app) = guard.as_mut() else {
            return false;
        };
        match msg {
            PUBLIC_CHECK_DONE => app.finish_public_check(),
            WM_COMMAND => app.command((wp & 65535) as i32, wp >> 16),
            PRICE => (), // Retired. Never read the clipboard for legacy messages.
            OPEN_UNIQUES if lp!=0 && lp as HWND==game_window() => {
                app.open_uniques();
                crate::window_surface::reveal(app.root,false,None,!app.fixture);
            }
            // Menu requests can never capture. Only the trusted game
            // keyboard callback supplies a foreground game window.
            WM_HOTKEY if wp==MENU_KEY as usize && matches_menu_key(lp) => app.show_rumours(),
            RUMOURS if KEY_RUMOUR.load(Ordering::Acquire)!=0 => app.manual_rumours(lp as HWND),
            n if tools::is_search(n)=>{
                let verified = !app.fixture && lp!=0 && lp as HWND==game_window();
                // The isolated window test uses its own root as the recipient
                // and can write only to the in-process test buffer.
                let private = app.fixture && lp as HWND==h && crate::visible_probe::is_private();
                if verified || private {
                    app.fire_search((n-tools::FIRE) as usize, wp as isize);
                }
            }
            SCAN => app.manual_scan(),
            RECIPE_CLICK => app.recipe_click(wp,lp as HWND),
            HIDE_LABELS => app.scan_input_dismissal(wp),
            WM_TIMER if wp == SCAN_WATCH => app.watch_scan(),
            WM_TIMER if wp == RUMOUR_PAGE_TIMER => {
                if let Some(game)=rumours::tick(app.root) && KEY_RUMOUR.load(Ordering::Acquire)!=0 {
                    app.manual_rumours(game);
                }
            },
            price_view::MARKET_SCROLL if matches!(app.mode,Mode::Price)=>app.market_track_scroll(wp,lp as HWND),
            price_view::PRICE_ESCAPE if matches!(app.mode,Mode::Price)=>app.price_escape(),
            price_view::PRICE_ESCAPE if matches!(app.mode,Mode::Home) && app.win_card.is_some() => app.command(BACK_TO_LIST,0),
            price_view::PRICE_ESCAPE=>{PostMessageW(h,WM_CLOSE,0,0);},
            crate::tooltip_ui::TOGGLE_TOOLTIP | price_view::EDIT_TOOLTIP
                if matches!(app.mode,Mode::Price)&&lp==app.c.tooltip as LPARAM =>
                    app.toggle_tooltip(wp,msg==price_view::EDIT_TOOLTIP),
            price_view::MOD_NAV if matches!(app.mode,Mode::Price) && lp==app.c.tooltip as LPARAM =>
                app.navigate_mods(wp as u16),
            price_view::MOD_SCROLL if matches!(app.mode,Mode::Price) && lp==app.c.tooltip as LPARAM => app.scroll_mods(wp as isize),
            OFFER_HOVER if matches!(app.mode,Mode::Price) && lp == app.c.table as LPARAM => app.peek_offer(wp),
            OFFER_PREVIEW if matches!(app.mode,Mode::Price)&&lp==app.c.table as LPARAM => {
                if wp < app.offer_rows.len() && !app.pin_offer(wp) {
                    SendMessageW(app.c.table,LB_SETCURSEL,wp,0);
                    app.show_selected_offer(false);
                }
            }
            FRAME_RESULT => app.receive_scan(),
            PRICE_BOOK => app.receive_book(),
            FARM => {
                app.return_to = GetForegroundWindow();
                app.farm();
                crate::window_surface::reveal(h, false, None, true);
            }
            tray::CALLBACK => {
                if let Some(event) = tray::event(wp, lp, app.tray.modern) {
                    let action = if event == 0 { app.tray.menu(wp, !app.raw_item.is_empty()) } else { event };
                    app.tray_action(action);
                }
            }
            n if app.tray.restart != 0 && n == app.tray.restart && !app.fixture => {
                app.retry_tray();
            }
            WM_TIMER if wp == TRAY_RETRY && !app.fixture => app.retry_tray(),
            MARKET => app.add_listing_results(),
            filter_panel::F_PICK_TIER => app.filter_pick(wp as HWND),
            filter_panel::F_PICK_SOURCE => app.filter_select_source(wp as HWND, lp != 0),
            filter_panel::F_SOURCE_RESULT => app.read_filter_scan(),
            filter_panel::F_PACK_RESULT => app.read_official_pack(),
            filter_panel::F_SCROLL_TIER => app.filter_scrolled(wp as HWND),
            WM_TIMER if wp == PIN_WATCH => {
                if !app.pinned_price || !matches!(app.mode,Mode::Price) {
                    KillTimer(h,PIN_WATCH);
                } else if app.price_presented {
                    let current=GetForegroundWindow();
                    if current!=h && (current!=app.return_to || IsIconic(current)!=0)
                        && (current.is_null() || GetAncestor(current,GA_ROOTOWNER)!=h) {
                        app.price_focused=true;
                        app.dismiss_price_if_current(app.price_generation,current);
                    }
                }
            }
            WM_TIMER if wp == STATUS_TIMER && matches!(app.mode, Mode::Farm) => app.farm_timer(),
            WM_ACTIVATE if matches!(app.mode, Mode::Price) && !app.fixture => {
                if wp & 0xffff == WA_INACTIVE as usize {
                    if app.price_focused {
                        PostMessageW(h, DISMISS_PRICE, app.price_generation, 0);
                    }
                } else {
                    app.price_focused = true;
                }
            }
            DISMISS_PRICE => app.dismiss_price_if_current(wp, GetForegroundWindow()),
            WM_CLOSE => {
                if std::env::args().nth(1).as_deref()==Some("--review-item") {
                    PostQuitMessage(0);
                    return true;
                }
                let was_focused = GetForegroundWindow() == h;
                app.price_generation = app.price_generation.wrapping_add(1);
                app.price_presented = false;
                app.price_focused = false;
                app.pinned_price=false;
                KillTimer(h,PIN_WATCH);
                if matches!(app.mode, Mode::Filters) { app.close_filter_sources(false); }
                app.clear_offers();
                KillTimer(h, STATUS_TIMER);
                if !app.tray.available && !app.trap_close_without_tray {
                    // Never strand the app as a hidden process if Explorer has no tray.
                    PostQuitMessage(0);
                    return true;
                }
                ShowWindow(h, SW_HIDE);
                if wp == 0 && was_focused && checked_game_window(app.return_to) {
                    SetForegroundWindow(app.return_to);
                }
            }
            _ => return false,
        };
        true
    });
    if used {
        0
    } else {
        DefWindowProcW(h, msg, wp, lp)
    }
}
pub fn report_error(detail: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            w(detail).as_ptr(),
            w("Animori Poe Native Preview").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}
pub fn run(
    fixture: Option<&str>,
    selftest: bool,
    minimized: bool,
    render: Option<&Path>,
) -> Result<(), String> {
    run_inner(fixture, selftest, minimized, render, None, "price", false)
}
pub fn review_item(text:&str) -> Result<(),String> {
    market::item(text)?;
    run_inner(Some(text),false,false,None,None,"review-item",false)
}
unsafe fn selftest_window_surface(root: HWND) -> anyhow::Result<()> {
    use crate::window_surface::root_rect;
    use anyhow::{Context, ensure};
    let foreground = GetForegroundWindow();
    APP.with(|a| {
        let mut guard = a.borrow_mut();
        let app = guard.as_mut().unwrap();
        app.enter_idle(false);
        app.trap_close_without_tray = false;
    });
    ensure!(IsWindowVisible(root) == 0 && GetForegroundWindow() == foreground, "Startup used focus or showed Home");
    SendMessageW(root, tray::CALLBACK, 1, WM_LBUTTONUP as LPARAM);
    ensure!(IsWindowVisible(root) != 0 && GetWindowLongW(root, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0,
        "Explicit tray callback failed to show normal Home");
    tools::native_clicks(root)?;
    desk::bookmark_clicks(root)?;
    APP.with(|a| -> anyhow::Result<()> {
        let mut a=a.borrow_mut();
        let app=a.as_mut().context("Animated root")?;
        app.tray_action(tray::SOUND_PACK);
        ensure!(matches!(app.mode,Mode::Filters));
        ensure!(window_text(app.root).contains("Animori Sound Pack"));
        Ok(())
    })?;
    ShowWindow(root, SW_HIDE);
    let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w("STATIC").as_ptr(), w("Animori private windowed game fixture").as_ptr(),
        WS_POPUP, -1710, 110, 1280, 1000, null_mut(),null_mut(),GetModuleHandleW(null()),null());
    ensure!(!h.is_null(), "Cannot create the private game stand-in");
    SetWindowPos(h, HWND_TOPMOST, -1710,110,1280,1000, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    let result = APP.with(|a| -> anyhow::Result<()> {
        let mut guard = a.borrow_mut();
        let app = guard.as_mut().unwrap();
        let work = RECT { left: -1710, top: 110, right: -430, bottom: 1110 };
        app.fixture_work_area = Some(work);
        app.return_to = h;
        let sample = "Item Class: Rings\nRarity: Rare\nStorm Loop\nGold Ring\n--------\n+45% to Fire Resistance\n+45% to Cold Resistance";
        let item = market::item(sample).map_err(|e| anyhow::anyhow!(e))?;
        app.item_view(item, sample);
        ShowWindow(root, SW_SHOWMINNOACTIVE);
        ensure!(IsIconic(root) != 0, "Minimized-window regression fixture did not become iconic");
        ensure!(app.present_price_surface(false), "Price surface not restored/presented");
        let ex = GetWindowLongW(root, GWL_EXSTYLE) as u32;
        let initial = root_rect(root).context("No positioned window bounds")?;
        ensure!(ex & WS_EX_TOPMOST != 0 && initial.left >= work.left && initial.top >= work.top
            && initial.right <= work.right && initial.bottom <= work.bottom, "Price appears outside the selected game work area");
        let mut sibling = root;
        let mut higher_than_game = false;
        for _ in 0..64 {
            sibling = GetWindow(sibling, GW_HWNDNEXT);
            if sibling == h {higher_than_game = true; break;}
            if sibling.is_null() {break;}
        }
        ensure!(higher_than_game, "Price surface is behind a topmost game stand-in");
        app.command(BCHECK, 0);
        let expanded = root_rect(root).context("No expanded bounds")?;
        ensure!(app.expanded_body && expanded.left >= work.left && expanded.right <= work.right
            && expanded.top >= work.top && expanded.bottom <= work.bottom, "Offers moved Price out of its game work area");
        let generation = app.price_generation;
        app.price_focused = true;
        app.dismiss_price_if_current(generation.wrapping_sub(1), h);
        ensure!(IsWindowVisible(root) != 0, "A stale dismissal hid a newer Price view");
        app.dismiss_price_if_current(generation, root);
        ensure!(IsWindowVisible(root) != 0, "A queued dismissal hid a refocused Price view");
        app.dismiss_price_if_current(generation, h);
        ensure!(IsWindowVisible(root) == 0, "Price did not dismiss when it actually lost focus");
        let frame = crate::overlay::Frame::window(h).context("Missing windowed client screen geometry")?;
        ensure!(frame.origin.0 < 0 && frame.origin.1 != 0 && crate::overlay::matches_window_frame(h,frame));
        SetWindowPos(h, null_mut(), -1640,113,1280,1000, SWP_NOACTIVATE | SWP_NOZORDER);
        ensure!(!crate::overlay::matches_window_frame(h,frame), "Alt+F reused coordinates after the window moved");
        Ok(())
    });
    DestroyWindow(h);
    result
}

pub fn review_hotkeys()->Result<(),String>{
    if !crate::visible_probe::is_private(){return Err("An isolated review desktop is required".into())}
    unsafe {
        let module=GetModuleHandleW(null());
        let keyboard=SetWindowsHookExW(WH_KEYBOARD_LL,Some(hook),module,0);
        if keyboard.is_null(){return Err(format!("Hook registration: {}",std::io::Error::last_os_error()))}
        let mapped=key_command(1,b'E' as isize)==0&&key_command(1,b'V' as isize)==OPEN_UNIQUES&&key_command(1,b'F' as isize)==SCAN&&key_command(1,b'R' as isize)==RUMOURS&&key_command(0,b'R' as isize)==0;
        let released=UnhookWindowsHookEx(keyboard)!=0;
        println!("Isolated Win32 desktop. Keyboard hook installed, Alt+E inactive, Alt+R/Alt+F default routing={mapped}, unhook={released}. No keyboard input or clipboard read.");
        if !released||!mapped{return Err("Keyboard registration verification failed.".into())}
        // Use a private, synthetic conflict on this non-input desktop.
        let key=0x60079;
        if RegisterHotKey(null_mut(),0x48b2,MOD_SHIFT|MOD_CONTROL,0x79)==0{return Err("Private reservation failed.".into())}
        let busy=!probe_rumour(null_mut(),key);
        UnregisterHotKey(null_mut(),0x48b2);
        let free=probe_rumour(null_mut(),key);
        if !busy || !free{return Err("Conflict check failed.".into())}
        KEY_RUMOUR.store(key,Ordering::Release);
        let ok=key_command(6,0x79)==RUMOURS&&key_command(1,b'R' as isize)==0&&key_command(1,b'E' as isize)==0;
        KEY_RUMOUR.store(R_KEY,Ordering::Release);
        if !ok{return Err("Remap failed.".into())}
        println!("Private occupied key refused, released then remapped. {BUSY_KEY}");
    }
    Ok(())
}
pub fn verify_window_surface() -> Result<(), String> {
    run_inner(None, true, true, None, Some(1.25), "window-selftest", false)
}
pub fn render_visible(scene: &str, scale: u32, path: &Path) -> Result<(), String> {
    render_scene(scene, scale, path, true)
}
pub fn render_ink(scene: &str, scale: u32, path: &Path) -> Result<(), String> {
    render_scene(scene, scale, path, false)
}
fn render_scene(scene: &str, scale: u32, path: &Path, visible: bool) -> Result<(), String> {
    if ![
        "home",
        "unique-log","keys-busy","home-empty", "scan-ritual","scan-expedition","scan-islands","scan-islands-owned","scan-islands-history","scan-stash",
        "tray-ink",
        "filters",
        "filters-bottom",
        "filters-empty",
        "filters-picker",
        "filters-picker-empty",
        "settings",
        "farm",
        "price",
        "unique",
        "weapon",
        "price-empty",
        "price-stack",
        "price-lineage", "price-lineage-unknown", "price-lineage-unrelated",
        "price-astramentis",
        "price-unique-font-spirit", "price-unique-idol-spirit", "price-unique-unknown-spirit",
        "price-unique-snakepit",
        "price-unique-aegis", "price-unique-aegis-unverified", "price-unique-agnar",
        "price-unique-name-base", "price-unique-runemastered-name-base", "price-unique-new-exact-pair",
        "price-unique-untradeable", "price-unique-penance",
        "price-gem",
        "price-tablet",
        "price-waystone",
        "price-svalinn",
        "price-sword",
        "ref-sable", "ref-sable-expanded", "ref-unique", "ref-craft", "ref-rare",
        "ventor-summed-resists", "verified-signed-resists", "ambiguous-stat-sources",
        "greentusk-local", "greentusk-parried-plural", "speed-global-gloves", "speed-global-ring",
        "ventor-modifiers", "ventor-equal-rolls", "ventor-trade-review",
        "tools-sets","tools-line","tools-history","tools-order","tools-draft","tools-settings","tools-rules","tools-auto","tools-pull","tools-reset","tools-map","tools-warning","tools-find","tools-wealth","tools-wealth-image","tools-wealth-tab","tools-wealth-public","tools-lots","tools-lots-full","tools-lots-error","tools-lots-loading","tools-offline",
        "price-damage-cold","price-damage-lightning","price-damage-both","price-sockets-2","price-sockets-4","price-total-three","price-total-four","price-total-hybrid","price-total-120","price-total-bounds","price-flat-25","price-greentusk","price-variant-2","price-variant-4",
        "price-unique-nazir","price-unique-nazir-forged","price-unique-faith",
        "price-unique-lich","price-unique-lich-range","price-unique-knight","price-unique-knight-legacy",
        "price-live-weapon","price-live-global","price-live-allres","price-live-affinity","price-live-vitae","price-live-full",
        "rift-search-error", "rift-offer-error", "rift-no-matches", "rift-both-manual",
        "sable-criteria-before", "sable-criteria-active", "sable-offer-full", "sable-offer-partial", "sable-eye-full", "sable-eye-partial","sable-unmapped",
        "overlay-eye",
        "overlay31-sable-compare", "overlay31-narrow", "overlay31-readonly",
        "overlay31-rare", "overlay31-normal", "overlay31-magic",
        "overlay-crafting",
        "overlay-actions",
        "price-loading",
        "price-zero",
        "price-broaden",
        "price-high",
        "price-blocked",
        "price-consent",
        "price-long-offers",
        "price-offer-scroll",
        "price-position",
        "ee2-trade-controls",
        "ee2-advanced",
        "ee2-base",
        "oro-live",
        "oro-ready",
        "unidentified-diamond",
        "oro-inline",
        "oro-wheel",
        "rare-compact",
        "rare-wheel",
        "scan",
    ]
    .contains(&scene)
    {
        return Err("Unknown Ink fixture scene".into());
    }
    let item = if matches!(scene,"oro-live"|"oro-ready"|"oro-inline"|"oro-wheel") {
        price_view::ORO_SAMPLE
    } else if matches!(scene,"rare-wheel"|"ee2-base") {
        "Item Class: One Hand Swords\nRarity: Rare\nPreview Wheel Sword\nAncestral Sword\n--------\nPhysical Damage: 269-508\nFire Damage: 51-87\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.54\n--------\nItem Level: 81\n--------\n186% increased Physical Damage\nAdds 33 to 61 Physical Damage\n36% increased Attack Speed\n+28 to Strength\n+32% to Cold Resistance\n+101 to Accuracy Rating\n26% increased Critical Hit Chance\n+4 to Level of all Melee Skills"
    } else if matches!(scene, "price-long-offers" | "price-offer-scroll" | "rare-compact") {
        "Item Class: One Hand Swords\nRarity: Rare\nPreview Search Sword\nAncestral Sword\n--------\nPhysical Damage: 269-508\nFire Damage: 51-87\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.54\n--------\nItem Level: 81\n--------\n186% increased Physical Damage\nAdds 33 to 61 Physical Damage\n36% increased Attack Speed"
    } else if scene.starts_with("ref-") || scene.starts_with("sable-") || scene.starts_with("overlay31-") || scene == "overlay-crafting" {
        "Item Class: Gloves\nRarity: Normal\nMassive Mitts\n--------\nArmour: 187\n--------\nRequires Level: 80\nRune Sockets: 2\nItem Level: 83"
    } else if matches!(scene, "price-sword" | "overlay-eye") {
        "Item Class: One Hand Swords\nRarity: Rare\nHavoc Edge\nAncestral Sword\n--------\nPhysical Damage: 300-500\nAttacks per Second: 1.58\n--------\nItem Level: 81\n--------\n180% increased Physical Damage\nAdds 50 to 70 Physical Damage\n36% increased Attack Speed"
    } else if scene == "price-stack" {
        "Item Class: Stackable Currency\nRarity: Currency\nOrb of Chance\n--------\nStack Size: 7/20"
    } else if scene == "price-lineage" {
        "Item Class: Support Gems\nRarity: Gem\nDoedre's Undoing\n--------\nSupport, Curse\n--------\nSupports Curse Skills."
    } else if scene == "price-lineage-unknown" {
        "Item Class: Lineage Support Gems\nRarity: Gem\nDoedre's Unknown Fixture\n--------\nSupport, Curse\n--------\nSupports Curse Skills."
    } else if scene == "price-lineage-unrelated" {
        "Item Class: Skill Gems\nRarity: Gem\nDoedre's Undoing\n--------\nLevel: 19"
    } else if scene == "price-astramentis" {
        "Item Class: Amulets\nRarity: Unique\nAstramentis\nStellar Amulet\n--------\nRequires Level: 24\n--------\n+5 to all Attributes (implicit)\n--------\n{ Unique Modifier }\n+63(50–100) to all Attributes\n{ Unique Modifier }\n-4 Physical Damage taken from Attack Hits"
    } else if scene == "price-unique-font-spirit" {
        "Item Class: Sceptres\nRarity: Unique\nFont of Power\nOmen Sceptre\n--------\n{ Unique Modifier }\n45(30–50)% increased Spirit\n{ Unique Modifier }\n+45 to maximum Mana"
    } else if scene == "price-unique-idol-spirit" {
        "Item Class: Amulets\nRarity: Unique\nIdol of Uldurn\nCrimson Amulet\n--------\n{ Unique Modifier }\n13(10–15)% increased Spirit\n{ Unique Modifier }\nSkills have +1 to Limit"
    } else if scene == "price-unique-unknown-spirit" {
        "Item Class: Amulets\nRarity: Unique\nUnknown Candidate Fixture\nCrimson Amulet\n--------\n{ Unique Modifier }\n13% increased Spirit"
    } else if scene == "price-unique-snakepit" {
        "Item Class: Rings\nRarity: Unique\nSnakepit\nPearl Ring\n--------\n{ Unique Modifier }\nLeft ring slot: Projectiles from Spells cannot Chain\n{ Unique Modifier }\nRight ring slot: Projectiles from Spells Chain 1 times"
    } else if scene == "price-unique-aegis" {
        "Item Class: Shields\nRarity: Unique\nAegis Aurora\nDeified Crest Shield\n--------\n{ Unique Modifier }\nRecover Energy Shield equal to 2% of Armour over 4 seconds when you Block\n{ Unique Modifier }\n+5% to Maximum Cold Resistance"
    } else if scene == "price-unique-aegis-unverified" {
        "Item Class: Shields\nRarity: Unique\nAegis Aurora\nDeified Crest Shield\n--------\n{ Unique Modifier }\nRecover Energy Shield equal to 2% of Armour over 7 seconds when you Block"
    } else if scene == "price-unique-agnar" {
        "Item Class: Two Hand Swords\nRarity: Unique\nAgnar\nVampiric Longsword\n--------\n{ Unique Modifier }\n+7% to Critical Hit Chance\n{ Unique Modifier }\nLife Leech recovers based on your Cold damage as well as Physical damage"
    } else if scene == "price-unique-name-base" {
        "Item Class: Shields\nRarity: Unique\nSvalinn\nCrucible Tower Shield\n--------\n{ Unique Modifier }\nYou take 2% of damage from Blocked Hits\n{ Unique Modifier }\nThis is an unverified property for the fixture"
    } else if scene == "price-unique-runemastered-name-base" {
        "Item Class: Shields\nRarity: Unique\nSvalinn\nRunemastered Crucible Tower Shield\n--------\n{ Unique Modifier }\nYou take 2% of damage from Blocked Hits\n{ Unique Modifier }\nThis is an unverified property for the fixture"
    } else if scene == "price-unique-new-exact-pair" {
        "Item Class: Shields\nRarity: Unique\nSvalinn\nUnverified Tower Shield\n--------\n{ Unique Modifier }\nThis is an unverified property for the fixture"
    } else if scene == "price-unique-untradeable" {
        "Item Class: Shields\nRarity: Unique\nUntradeable Fixture\nCrucible Tower Shield\n--------\nCannot be traded"
    } else if scene == "price-unique-penance" {
        "Item Class: Crossbows\nRarity: Unique\nPenance\nConscripted Instrument\n--------\n{ Unique Modifier }\n275% increased Physical Damage\n{ Unique Modifier }\n40% increased Projectile Speed\n{ Unique Modifier }\n25% reduced Attack Speed\n{ Unique Modifier }\nYou can apply +12 Maximum Impales on targets\n{ Unique Modifier }\nInactive Ammunition Skills Overload a bolt every second\n{ Unique Modifier }\nEnemies killed with this Weapon explode, dealing 1% of their maximum Life as Physical Damage per Impale on them to targets within 2 metres"
    } else if scene == "price-gem" {
        "Item Class: Uncut Gems\nRarity: Currency\nUncut Skill Gem\n--------\nLevel: 19"
    } else if scene == "price-tablet" {
        "Item Class: Tablets\nRarity: Unique\nThe Grand Project\nIrradiated Tablet\n--------"
    } else if scene == "price-waystone" {
        "Item Class: Waystones\nRarity: Magic\nAbundant Waystone (Tier 15) of the Foe\n--------\nWaystone Tier: 15"
    } else if scene == "price-svalinn" {
        price_view::SVALINN_SAMPLE
    } else if scene == "unidentified-diamond" {
        "Item Class: Jewels\nRarity: Unique\nDiamond\n--------\nUnidentified"
    } else if scene == "weapon" {
        "Item Class: Crossbows\nRarity: Rare\nBehemoth Sever\nSiege Crossbow\n--------\nPhysical Damage: 335-451\nCold Damage: 35-53\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.38\n--------\nItem Level: 82\n--------\n172% increased Physical Damage\nAdds 35 to 53 Cold Damage"
    } else if scene == "unique" {
        "Item Class: Rings\nRarity: Unique\nBlackheart\nIron Ring\n--------\nAdds 1 to 4 Physical Damage to Attacks\n--------\n+20 to maximum Life\n5% of Physical Attack Damage Leeched as Life"
    } else {
        "Item Class: Rings\nRarity: Rare\nStorm Loop\nGold Ring\n--------\n+45% to Fire Resistance\n+45% to Cold Resistance\n+32% to Chaos Resistance\n+126 to maximum Life"
    };
    run_inner(
        Some(item),
        true,
        false,
        Some(path),
        Some(scale as f64 / 100.0),
        scene,
        visible,
    )
}
fn run_inner(
    fixture: Option<&str>,
    selftest: bool,
    minimized: bool,
    render: Option<&Path>,
    force_dpi: Option<f64>,
    scene: &str,
    visible: bool,
) -> Result<(), String> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_null() {
            return Err("Windows could not establish physical per-monitor coordinates.".into());
        }
        let harness = selftest || fixture.is_some();
        let preview_item = scene=="review-item";
        if !harness && ["AnimoriPoe42Review3","AnimoriPoe42FriendReview","AnimoriPoe42TradeReview","AnimoriPoeNative","AnimoriPoeNative42WithoutAuthor","AnimoriPoeReview46","AnimoriPoeReview47","AnimoriPoeReview48"]
            .iter().any(|cls| !FindWindowW(w(cls).as_ptr(),null()).is_null()) {
            return Err("Another Animori owns the game shortcuts. Close it before starting this preview.".into());
        }
        let name = if harness {
            format!("Local\\AnimoriPoe.Fixture-{}", std::process::id())
        } else {
            if option_env!("ANIMORI_RELEASE_TAG").is_some() {"Local\\AnimoriPoe.Public".into()} else {"Local\\AnimoriPoe.SourcePreview".into()}
        };
        let mutex = CreateMutexW(null(), 0, w(&name).as_ptr());
        if mutex.is_null() {
            return Err("Cannot lock preview instance".into());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(mutex);
            // Launch is tray-only, including duplicate launches. Existing
            // processes are not messaged, activated or repositioned.
            return Ok(());
        }
        let store = if selftest {
            Store::test_window()
        } else {
            Store::preview().map_err(|e| e.to_string())?
        };
        let settings = store.settings();
        let ledger = store.ledger();
        let book = store.book().unwrap_or_default();
        let settings_valid = settings.is_ok();
        let ledger_valid = ledger.is_ok();
        let mut settings = settings.unwrap_or_default();
        let ledger = ledger.unwrap_or_default();
        // Keep legacy JSON intact. Never let an old shortcut steal Rumours.
        let key=parse_key(&settings.toggle_key).filter(|k|!matches!(*k,E_KEY|V_KEY|0x30050))
            .unwrap_or_else(||{settings.toggle_key="Alt+F".into();0x10046});
        KEY_SCAN.store(key,Ordering::Relaxed);
        let name = w("AnimoriPoeNative");
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module,
            lpszClassName: name.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: GetStockObject(BLACK_BRUSH) as HBRUSH,
            ..std::mem::zeroed()
        };
        if RegisterClassW(&class) == 0 {
            return Err("Cannot register native window".into());
        }
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            name.as_ptr(),
            w("Animori Poe").as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            662,
            525,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if h.is_null() {
            return Err("Cannot create native window".into());
        }
        MAIN.store(h as isize, Ordering::Release);
        let font = CreateFontW(
            -14,
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            w("Segoe UI").as_ptr(),
        );
        let rkey=parse_key(&settings.rumour_key)
            .filter(|n|*n!=key && !matches!(*n,E_KEY|V_KEY|0x30050|0x10073))
            .filter(|n|harness || probe_rumour(h,*n)).unwrap_or(0);
        KEY_RUMOUR.store(rkey,Ordering::Release);
        let listener = false;
        let hook = if !harness {
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), module, 0)
        } else {
            null_mut()
        };
        LIVE_KEYS.store(!harness,Ordering::Release);
        GAME_KEYS.store(!hook.is_null(),Ordering::Release);
        if preview_item {
            println!("review-item hook={} clipboard_listener={} fixture=false",!hook.is_null(),listener);
        }
        let diag = (!harness).then(|| crate::diagnostics::Diagnostics::new(store.data_dir()));
        if let Some(d) = &diag {
            d.log(crate::diagnostics::Event::Scan{phase:if rkey==0{"rumours_conflict"}else if hook.is_null(){"rumours_hook_failed"}else{"rumours_hook_ready"},count:0});
            d.log(crate::diagnostics::Event::Started {
                keyboard: !hook.is_null(),
                clipboard: listener,
                cached: book.index.len(),
            });
        }
        APP.with(|a| {
            let mut borrow = a.borrow_mut();
            *borrow = Some(App {
                root: h,
                font,
                dpi: 1.0,
                force_dpi,
                view_size: (1010, 666),
                folded_mods: false,
                all_mods: false,
                price_advanced: false,
                collapse_seller: false,
                range_edit: None,
                expanded_body: false,
                card: None,
                tooltip: Vec::new(),
                raw_item: String::new(),
                showing_raw: false,
                showing_criteria: false,
                full_offer: None,
                sheet: desk::Sheet::default(),
                visible_rewards: Vec::new(),
                advanced: false,
                public_action: None,
                public_check: None,
                filter_ui: filter_panel::FiltersUi::default(),
                tools: tools::Tools::load(store.data_dir(),harness),
                store,
                settings,
                ledger,
                displayed_farm_run: None,
                farm_draft: None,
                settings_valid,
                ledger_valid,
                mode: Mode::Home,
                c: Controls::default(),
                item: Value::Null,
                filters: vec![],
                scan_mouse: null_mut(),
                return_to: null_mut(),
                market: None,
                market_cancel: None,
                offer_error: None,
                cursor: None,
                offer_window: None,
                offers: Vec::new(),
                offer_rows: Vec::new(),
                offer_opt_in_pending: false,
                high_first: false,
                sort_by: Default::default(),
                offer_peek: None,
                fixture_attempts: 0,
                rarity_choice: None,
                recovery: None,
                price_generation: 0,
                price_focused: false,
                price_presented: false,
                price_placement: None,
                price_work_area: None,
                fixture_work_area: None,
                reader: None,
                scan: None,
                prices_update: None,
                pricing: crate::price_flow::Flow::default(),
                latest_scan: None,
                win_card: None,
        unique_view: Default::default(),
        chain:Default::default(),
                scan_notice: None,
                diag,
                book,
                fixture: harness && !preview_item,
                profile: Default::default(),
                exact_base:false,
                pinned_price:false,
                preset_drafts:[None,None],
                listing_preference:None,
                last_selected: None,
                tray: tray::Tray::create(h, !harness),
                trap_close_without_tray: selftest,
            });
            let app = borrow.as_mut().unwrap();
            // Use the actual work area for the high-DPI Sable proofs. A
            // taller synthetic desktop placed ListBox pixels off monitor
            // under PrintWindow, which did not test the real placement path.
            if render.is_some()&&(scene.starts_with("price")||scene.starts_with("oro")
                ||scene.starts_with("overlay31-")||scene.starts_with("rift-")||scene.starts_with("ventor-")||scene.starts_with("greentusk-")||scene.starts_with("speed-global-")||scene=="verified-signed-resists"||scene=="ambiguous-stat-sources"||matches!(scene,"weapon"|"unique"|"rare-compact")){
                app.fixture_work_area=Some(RECT{ left:0,top:0,right:1920,bottom:1040 });
            }
            if let Some((i, s)) = fixture.and_then(|s| market::item(s).ok().map(|i| (i, s))) {
                app.item_view(i, s);
            } else {
                app.home();
            }
            if !harness && hook.is_null() {
                app.status("Global hotkeys could not be started.");
            }
        });

        let success = if let Some(path) = render {
            let ready = APP.with(|a| {
                let mut guard = a.borrow_mut();
                let app = guard.as_mut().unwrap();
                match scene {
                    scene if scene.starts_with("tools-") => {
                        if let Err(e)=app.tool_proof(scene){eprintln!("Native tools proof: {e:#}");return false;}
                    }
                    "home" | "scan" => {
                        app.sheet = desk::Sheet::sample();
                        app.home();
                    }
                    "scan-ritual"|"scan-expedition"|"scan-islands"|"scan-islands-owned"|"scan-islands-history"|"scan-stash"=>{
                        if let Err(e)=app.saved_scan_review(scene){eprintln!("Scan failed: {e}");return false;}
                    }
                    "unique-log"=>{if let Err(e)=app.prove_unique(){eprintln!("{e}"); return false;}},
                    "keys-busy"=>{KEY_RUMOUR.store(0,Ordering::Release);app.build_settings();},
                    "home-empty" => app.home(),
                    "filters" | "filters-bottom" => {
                        let input = match filter_panel::visible_sample() {
                            Ok(input) => input,
                            Err(error) => {
                                eprintln!("Cannot open Filters proof fixture: {error}");
                                return false;
                            }
                        };
                        app.filter_ui.const_sample = Some(input);
                        app.build_filters();
                        if scene == "filters-bottom" {
                            app.filter_command(filter_panel::F_NEXT);
                        }
                    }
                    "filters-empty" => {
                        app.build_filters();
                        if let Err(e) = app.verify_pack_onboarding() {
                            eprintln!("Missing Sound Pack onboarding: {e:#}"); return false;
                        }
                    }
                    "filters-picker" | "filters-picker-empty" => {
                        if let Err(error) = app.picker_proof(scene == "filters-picker-empty") {
                            eprintln!("Cannot prepare Filters picker proof: {error}");
                            return false;
                        }
                    }
                    "settings" => app.build_settings(),
                    "farm" => {
                        let now = chrono::Utc::now();
                        let duration = chrono::Duration::minutes;
                        app.ledger.active = Some(OpenRun {
                            league: app.settings.league().into(),
                            mechanic: "Expedition".into(),
                            cost: 55.0,
                            start: now - duration(7),
                        });
                        for (i, cost, loot, sold) in [
                            (3, 52., 65., Some(63.)),
                            (2, 58., 53., Some(45.)),
                            (1, 55., 87., Some(76.)),
                        ] {
                            let end = now - duration(8 + i * 10);
                            app.ledger.runs.push(Run {
                                entry: OpenRun {
                                    league: app.settings.league().into(),
                                    mechanic: "Expedition".into(),
                                    cost,
                                    start: end - duration(10),
                                },
                                loot,
                                sold,
                                end,
                            });
                        }
                        app.farm();
                    }
                    "unidentified-diamond" => {
                        if let Err(error)=app.unidentified_diamond_fixture(){
                            eprintln!("Unidentified Diamond proof: {error:#}");
                            return false;
                        }
                    }
                    "oro-live" | "oro-ready" | "oro-inline" | "oro-wheel" => {
                        if let Err(error)=app.oro_fixture(scene!="oro-ready"){
                            eprintln!("Oro filter proof: {error:#}");
                            return false;
                        }
                        if scene=="oro-inline"{
                            let Some(idx)=app.tooltip.iter().position(|m|m.index.is_some_and(|i|app.filters[i].id=="explicit.stat_210067635" && app.filters[i].roll==Some(17.))) else{return false;};
                            app.toggle_tooltip(idx,true);
                        }
                    }
                    "price" => {
                        app.command(BCHECK, 0);
                    }
                    "price-consent" => app.live_offer_opt_in(),
                    "ee2-trade-controls" | "ee2-advanced" => {
                        app.command(price_view::PRICE_ADVANCED, 0);
                        SendMessageW(app.c.currency,CB_SETCURSEL,4,0);
                        app.command(price_view::CURRENCY,CBN_SELCHANGE as usize);
                        SendMessageW(app.c.purchase,CB_SETCURSEL,2,0);
                        app.command(price_view::PURCHASE,CBN_SELCHANGE as usize);
                        SendMessageW(app.c.listed,CB_SETCURSEL,2,0);
                        app.command(price_view::LISTED,CBN_SELCHANGE as usize);
                        app.command(price_view::SELLERS,0);
                        if !app.current_query().is_ok_and(|q|
                            q["query"]["status"]["option"]=="online" &&
                            q["query"]["filters"]["trade_filters"]["filters"]["price"]["option"]=="exalted_divine" &&
                            q["query"]["filters"]["trade_filters"]["filters"]["indexed"]["option"]=="3days" &&
                            q["query"]["filters"]["trade_filters"]["filters"]["collapse"]["option"]=="true"
                        ){return false;}
                        if scene=="ee2-trade-controls" {
                            app.command(price_view::PRICE_ADVANCED, 0);
                            app.command(BCHECK,0);
                            if app.offers.is_empty()||!app.offers.iter().all(|r|r.currency=="divine"||r.currency=="exalted"){return false;}
                        }
                    }
                    "ee2-base" => {
                        app.command(price_view::ITEM_PRESET,0);
                        if !app.current_query().is_ok_and(|q|q["query"]["type"]=="Ancestral Sword" &&
                            q["query"]["filters"]["type_filters"]["filters"]["ilvl"]["min"]==81) {return false;}
                        if app.tooltip.first().is_none_or(|t|!t.text.starts_with("Item Level")){return false;}
                    }
                    "price-position" => {
                        app.fixture_work_area = Some(RECT { left: -2010, top: -120, right: -30, bottom: 1290 });
                        app.resize(true);
                        app.layout_price();
                    }
                    "price-long-offers" | "price-offer-scroll" | "rare-compact" | "rare-wheel" => {
                        if let Err(error) = app.long_offer_fixture(scene == "price-offer-scroll") {
                            eprintln!("Long offer fixture: {error}");
                            return false;
                        }
                        if matches!(scene,"rare-compact"|"rare-wheel"){app.price_escape();}
                    }
                    n if n.starts_with("overlay31-") => {
                        if let Err(e) = app.overlay31_proof(scene) {
                            eprintln!("Overlay31 proof: {e:#}"); return false;
                        }
                    }
                    "sable-unmapped" => {
                        if let Err(e)=app.unmapped_regression(){
                            eprintln!("Read-only mod regression: {e:#}");return false;
                        }
                    }
                    "ventor-summed-resists"|"verified-signed-resists"|"ambiguous-stat-sources" => {
                        if let Err(e)=app.resistance_schema_proof(scene) {
                            eprintln!("Verified resistance proof: {e:#}"); return false;
                        }
                    }
                    "greentusk-local"|"greentusk-parried-plural"|"speed-global-gloves"|"speed-global-ring" => {
                        if let Err(e)=app.source_aware_speed_proof(scene) {
                            eprintln!("Source-aware speed proof: {e:#}"); return false;
                        }
                    }
                    "price-damage-cold"|"price-damage-lightning"|"price-damage-both"|"price-sockets-2"|"price-sockets-4"|"price-total-three"|"price-total-four"|"price-total-hybrid"|"price-total-120"|"price-total-bounds"|"price-flat-25"|"price-greentusk"|"price-variant-2"|"price-variant-4" => {
                        if let Err(e)=app.total_proof(scene) {eprintln!("Totals: {e}");return false;}
                    }
                    scene if scene.starts_with("price-live-") || scene.starts_with("price-unique-") => {
                        if let Err(e)=app.review_case(scene) {eprintln!("Review: {e}");return false;}
                    }
                    "ventor-trade-review" => {
                        if !app.fixture {return false;}
                        let item_text="Item Class: Rings\nRarity: Unique\nVentor's Gamble\nGold Ring\n--------\nItem Level: 82\n--------\n+15 to Spirit\n+31% to Fire Resistance\n+38% to Cold Resistance\n+17% to Lightning Resistance";
                        let Ok(item)=market::item(item_text) else{return false;};
                        app.item_view(item,item_text);
                        app.command(price_view::CLEAR_ITEM_FILTERS,0);
                        let Some(row)=app.tooltip.iter().position(|r|r.index.is_some_and(|i|app.filters[i].id=="explicit.stat_3372524247")) else{return false;};
                        app.toggle_tooltip(row,false);
                        app.toggle_tooltip(row,true);
                        show(app.c.range_min,"10");show(app.c.range_max,"40");
                        let Ok(link)=app.current_trade_link() else{return false;};
                        app.command(BOPEN,0);
                        if !window_text(app.c.status).contains("browser not opened") {return false;}
                        app.save_range_fields();
                        app.rebuild_price(true);
                        if app.current_trade_link().as_deref()!=Ok(link.as_str()) {return false;}
                        println!("Trade button handler, no external browser. Restored identical URL {link}");
                    }
                    "ventor-modifiers"|"ventor-equal-rolls" => {
                        if let Err(e)=app.ventor_filters_proof(scene=="ventor-equal-rolls") {
                            eprintln!("Ventor modifier proof: {e:#}"); return false;
                        }
                    }
                    "rift-search-error"|"rift-offer-error"|"rift-no-matches"|"rift-both-manual" => {
                        if let Err(e)=app.rift_reply_fixture(scene) {
                            eprintln!("Rift search proof: {e:#}"); return false;
                        }
                    }
                    "sable-criteria-before"|"sable-criteria-active"|"sable-offer-full"|"sable-offer-partial"|"sable-eye-full"|"sable-eye-partial" => {
                        if let Err(e)=app.sable_live_regression(scene) {
                            eprintln!("Sable live regression: {e:#}"); return false;
                        }
                    }
                    "ref-craft"|"ref-rare"|"ref-unique"|"ref-sable"|"ref-sable-expanded" => {
                        if let Err(e) = app.reference_scene(scene) {
                            eprintln!("Evaluate reference item: {e:#}"); return false;
                        }
                    }
                    "overlay-actions" => {
                        if let Err(error) = tactile::verify_fixture(app.root).and_then(|_| app.verify_overlay_actions()) {
                            eprintln!("Evaluate interaction proof: {error:#}"); return false;
                        }
                    }
                    "overlay-crafting" => {
                        if let Err(error) = app.verify_crafting_profile() {
                            eprintln!("Crafting Base: {error:#}"); return false;
                        }
                    }
                    "price-sword" | "overlay-eye" => {
                        if let Err(error)=app.verify_sword() {
                            eprintln!("Sword search: {error:#}"); return false;
                        }
                        if let Err(error) = app.verify_hover(scene=="overlay-eye") {
                            eprintln!("Offer hover: {error:#}"); return false;
                        }
                    }
                    "price-stack" => {
                        if let Err(error)=app.verify_stack() {
                            eprintln!("Stack check: {error:#}"); return false;
                        }
                    }
                    "price-lineage" | "price-lineage-unknown" | "price-lineage-unrelated" => {
                        if let Err(error) = app.verify_lineage(scene) {
                            eprintln!("Lineage check: {error:#}"); return false;
                        }
                    }
                    "price-astramentis" => {
                        if let Err(error) = app.verify_astramentis() {
                            eprintln!("Astramentis check: {error:#}"); return false;
                        }
                    }
                    "price-unique-font-spirit" | "price-unique-idol-spirit" | "price-unique-unknown-spirit" => {
                        if let Err(error) = app.verify_unique_spirit_identity(scene) {
                            eprintln!("Scoped unique modifiers: {error:#}"); return false;
                        }
                    }
                    "price-unique-snakepit" => {
                        if let Err(error) = app.verify_snakepit() {
                            eprintln!("Snakepit exact trade modifiers: {error:#}"); return false;
                        }
                    }
                    "price-unique-aegis" | "price-unique-aegis-unverified" | "price-unique-agnar" => {
                        if let Err(error) = app.verify_current_unique_proof(scene) {
                            eprintln!("Current unique proof: {error:#}"); return false;
                        }
                    }
                    "price-unique-name-base" | "price-unique-runemastered-name-base" |
                    "price-unique-new-exact-pair" | "price-unique-untradeable" => {
                        if let Err(error) = app.verify_unique_browser_fallback(scene) {
                            eprintln!("Exact unique fallback proof: {error:#}"); return false;
                        }
                    }
                    "price-unique-penance" => {
                        if let Err(error) = app.verify_penance_mods() {
                            eprintln!("Penance exact unique proof: {error:#}"); return false;
                        }
                    }
                    "price-gem" | "price-waystone" | "price-tablet" => {
                        let Ok(q) = app.current_query() else { return false; };
                        if q["query"]["type"] != match scene {
                            "price-gem" => "Uncut Skill Gem (Level 19)",
                            "price-waystone" => "Waystone (Tier 15)",
                            _ => "Irradiated Tablet"
                        } || (scene == "price-tablet" && q["query"]["name"] != "The Grand Project") {
                            eprintln!("Invalid market identity for {scene}: {q}"); return false;
                        }
                    }
                    "price-svalinn" => {
                        if let Err(e)=app.verify_svalinn() {
                            eprintln!("Svalinn threshold: {e:#}"); return false;
                        }
                    }
                    "price-zero" | "price-broaden" => {
                        app.add_offer_page(market::Results::default());
                        if scene=="price-broaden" { app.command(MORE_OFFERS,0); }
                    }
                    "price-high" => {
                        SendMessageW(app.c.currency,CB_SETCURSEL,1,0);
                        app.command(price_view::CURRENCY,CBN_SELCHANGE as usize);
                        app.command(price_view::PRICE_ORDER,0);
                        app.command(BCHECK,0);
                    }
                    "price-loading" => app.mark_offer_progress(false),
                    "price-blocked" => {
                        let (tx, rx) = mpsc::channel();
                        app.market = Some(rx);
                        app.mark_offer_progress(false);
                        tx.send(Err(market::MarketError::Blocked)).unwrap();
                        app.add_listing_results();
                    }
                    "weapon" | "price-empty" | "unique" | "tray-ink" => (),
                    _ => return false,
                }
                if matches!(app.mode,Mode::Price)
                    && let Err(e)=app.verify_compact_geometry() {
                    eprintln!("Compact window proof: {e:#}");
                    return false;
                }
                true
            });
            ready
                && (if scene=="tray-ink" {
                    tray::prove(h,path).map_err(|e|format!("Tray fixture: {e:#}"))
                } else if scene == "overlay-eye" || scene.starts_with("sable-eye-") {
                    let peek = APP.with(|a| a.borrow().as_ref().and_then(|app| app.offer_peek));
                    if let Some((popup,_)) = peek { price_ui::snapshot(popup,path) }
                    else { Err("No preview surface created".to_string()) }
                } else if visible {
                    crate::visible_probe::show_capture(h, path, &PAINT_COUNT, || {
                        if scene=="overlay31-sable-compare" {
                            let popup = APP.with(|a| a.borrow().as_ref().and_then(|app| app.offer_peek))
                                .map(|(popup,_)| popup).ok_or("Pinned comparison was not created")?;
                            let a=crate::window_surface::root_rect(h).ok_or("No item card bounds")?;
                            let b=crate::window_surface::root_rect(popup).ok_or("No comparison bounds")?;
                            if b.left<a.right && b.right>a.left {
                                return Err("Reference requires an adjacent comparison at this work area".into());
                            }
                            ShowWindow(popup, SW_SHOWNOACTIVATE);
                            if IsWindowVisible(popup) == 0 { return Err("Comparison was not rendered on the private desktop".into()); }
                            price_ui::snapshot(popup,&path.with_extension("compare.png"))?;
                            std::fs::write(path.with_extension("compare.txt"),format!("{} {}",b.left-a.left,b.top-a.top))
                                .map_err(|e| e.to_string())?;
                        }
                        if matches!(scene,"oro-wheel"|"rare-wheel") {
                            price_view::prove_mod_wheel(h,scene=="rare-wheel")
                                .map_err(|error|format!("Mod wheel proof: {error:#}"))
                        } else {Ok(())}
                    })
                } else {
                    price_ui::snapshot(h, path)
                })
                .map_err(|e| {
                    eprintln!("Render: {e}");
                    e
                })
                .is_ok()
        } else if scene == "window-selftest" {
            match selftest_window_surface(h) {
                Ok(()) => { println!("Hidden startup, real tray callback, restored topmost Price, off-axis bounds, stale dismissal and moved game geometry verified."); true }
                Err(error) => { eprintln!("Window surface test: {error:#}"); false }
            }
        } else if selftest {
            let panels_ok = APP.with(|a| {
                let mut guard = a.borrow_mut();
                let app = guard.as_mut().unwrap();
                // Local controller cost on warm clipboard text only; no game,
                // network, filesystem reads, capture, or compositor timings.
                let raw = app.raw_item.clone();
                let mut samples = Vec::new();
                for _ in 0..20 {
                    let start = Instant::now();
                    let Ok(item) = market::item(&raw) else { return false; };
                    app.item_view(item, &raw);
                    if app.current_query().is_err() { return false; }
                    samples.push(start.elapsed().as_secs_f64() * 1e3);
                }
                samples.sort_by(f64::total_cmp);
                println!("Warm parse + hidden Price Check window + query: median {:.2} ms, p95 {:.2} ms (n=20); no capture, render or network",
                    (samples[9] + samples[10]) * 0.5, samples[18]);
                if app.filters.len()<3 || app.expanded_body || app.range_edit.is_some(){
                    return false;
                }
                let Some(index) = app
                    .filters
                    .iter()
                    .position(|f| f.id == "pseudo.pseudo_total_elemental_resistance")
                else {
                    return false;
                };
                let Some(row)=app.tooltip.iter().position(|t|t.index==Some(index))else{return false;};
                app.toggle_tooltip(row,true);
                let write=|a:&App,l:&str,h:&str|{show(a.c.range_min,l);show(a.c.range_max,h);};
                write(app,"85","100");
                let Ok(q) = app.current_query() else {
                    return false;
                };
                if q["query"]["stats"][0]["filters"]
                    .as_array()
                    .is_none_or(|x| {
                        !x.iter().any(|f| {
                            f["id"] == "pseudo.pseudo_total_elemental_resistance"
                                && f["value"]["min"].as_f64() == Some(85.0)
                        })
                    })
                {
                    return false;
                }
                app.command(price_view::ITEM_PRESET,0);
                if !app.current_query().is_ok_and(|q|q["query"]["type"]=="Gold Ring"){return false;}
                app.command(price_view::ITEM_PRESET,0);
                if !app.current_query().is_ok_and(|q|q["query"]["type"].is_null()
                    && q["query"]["stats"][0]["filters"].as_array().is_some_and(|v|v.iter().any(|f|f["id"]=="pseudo.pseudo_total_elemental_resistance" && f["value"]["min"]==85))){return false;}
                let Some(row)=app.tooltip.iter().position(|t|t.index==Some(index))else{return false;};
                app.toggle_tooltip(row,true);
                write(app,"101","100");
                if app.current_query().is_ok(){return false;}
                write(app,"85","100");
                let mut l: RECT = std::mem::zeroed();
                let mut r: RECT = std::mem::zeroed();
                let mut f: RECT = std::mem::zeroed();
                GetWindowRect(app.c.tooltip, &mut l);
                GetWindowRect(app.c.table, &mut r);
                GetWindowRect(app.c.range_min, &mut f);
                if GetWindowLongW(app.c.tooltip, GWL_STYLE) as u32 & WS_VISIBLE == 0
                    || !app.tooltip.iter().any(|r|r.text=="+126 to maximum Life")
                    || app.tooltip.iter().any(|r|r.text.starts_with("Item Class:"))
                    || !((l.left-r.left).abs()<4 && l.right<=f.left && f.top>=l.top && f.bottom<=l.bottom+3 && f.bottom<r.top && r.bottom-r.top>=app.sp(24)*4)
                {
                    return false;
                }
                app.command(SHOW_DETAILS,0);
                if !window_text(app.c.details).contains("Item Class:"){return false;}
                app.command(SHOW_DETAILS,0);
                // Explicit opt-in is persisted, but neither click performs a request.
                app.settings.anonymous_listings=false;
                app.live_offer_opt_in();
                if !app.offer_opt_in_pending || app.settings.anonymous_listings || app.market.is_some(){return false;}
                app.live_offer_opt_in();
                if app.offer_opt_in_pending || !app.store.settings().is_ok_and(|s|s.anonymous_listings) || app.market.is_some(){return false;}
                write(app,"101","100");
                app.command(BCHECK, 0);
                if !app.offers.is_empty(){return false;}
                write(app,"85","100");
                app.command(BCHECK, 0);
                if SendMessageW(app.c.table,LB_GETCOUNT,0,0)!=3 || !app.expanded_body {
                    return false;
                }
                let original=SendMessageW(app.c.table,LB_GETCOUNT,0,0);
                let original_top=SendMessageW(app.c.table,LB_GETTOPINDEX,0,0);
                app.command(price_view::PRICE_ADVANCED,0);
                if !app.price_advanced || app.verify_compact_geometry().is_err() {return false;}
                app.price_escape();
                if app.price_advanced || app.verify_compact_geometry().is_err()
                    || SendMessageW(app.c.table,LB_GETCOUNT,0,0)!=original
                    || SendMessageW(app.c.table,LB_GETTOPINDEX,0,0)!=original_top {return false;}
                app.show_selected_offer(false);
                if app.full_offer != Some(0) || !window_text(app.c.details).contains("+52% to Cold Resistance")
                    || SendMessageW(app.c.table,LB_GETCOUNT,0,0)!=original {return false;}
                app.price_escape();
                if app.full_offer.is_some() || !app.tooltip.iter().any(|l|l.text=="+45% to Cold Resistance"){return false;}
                app.command(MORE_OFFERS,0);
                if SendMessageW(app.c.table,LB_GETCOUNT,0,0)!=5 || app.cursor.is_some(){return false;}
                SendMessageW(app.c.purchase,CB_SETCURSEL,1,0);
                app.command(price_view::PURCHASE,CBN_SELCHANGE as usize);
                if !app.current_query().is_ok_and(|q|q["query"]["status"]["option"]=="available"){return false;}
                SendMessageW(app.c.purchase,CB_SETCURSEL,0,0);
                app.command(price_view::PURCHASE,CBN_SELCHANGE as usize);
                if !app.current_query().is_ok_and(|q|q["query"]["status"]["option"]=="securable"){return false;}
                SendMessageW(app.c.currency,CB_SETCURSEL,3,0);
                app.command(price_view::CURRENCY,CBN_SELCHANGE as usize);
                app.command(BCHECK,0);
                if app.offers.is_empty() || app.offers.iter().any(|o|o.currency!="chaos") {return false;}
                SendMessageW(app.c.listed,CB_SETCURSEL,1,0);
                app.command(price_view::LISTED,CBN_SELCHANGE as usize);
                if app.cursor.is_some() || app.market.is_some() || !app.offers.is_empty()
                    || !app.current_query().is_ok_and(|q|q["query"]["filters"]["trade_filters"]["filters"]["indexed"]["option"]=="1day"){
                    return false;
                }
                app.command(price_view::SELLERS,0);
                if !app.current_query().is_ok_and(|q|q["query"]["filters"]["trade_filters"]["filters"]["collapse"]["option"]=="true"){
                    return false;
                }
                if let Err(e) = app.verify_price_recovery() {
                    eprintln!("Filter recovery and tray proof: {e:#}");
                    return false;
                }
                app.command(PRESET_CLEAR,0);
                if SendMessageW(app.c.table,LB_GETCOUNT,0,0)!=0 || !app.offers.is_empty()||app.expanded_body {
                    return false;
                }
                app.command(PRESET_EXACT,0);
                let item=market::item(price_view::ORO_SAMPLE).expect("Oro fixture");
                app.item_view(item,price_view::ORO_SAMPLE);
                if let Err(error)=app.oro_fixture(false){
                    eprintln!("Unique tooltip/editor proof: {error:#}");
                    return false;
                }
                if let Err(error) = app.long_offer_fixture(true) {
                    eprintln!("Long offer native geometry: {error}");
                    return false;
                }
                app.command(UI_MODE,0);
                if !matches!(app.mode,Mode::Home) || app.c.table.is_null(){return false;}
                app.command(BSETTINGS,0);
                if !matches!(app.mode,Mode::Settings){return false;}
                show(app.c.b,"Alt+Q");
                show(app.c.d,"Alt+W");
                show(app.c.floor,"3");
                app.command(BADVANCED, 0);
                SendMessageW(app.c.c, BM_SETCHECK, 0, 0);
                app.command(BADVANCED, 0);
                app.command(BADVANCED, 0);
                if SendMessageW(app.c.c, BM_GETCHECK, 0, 0) != 0 || !app.settings.anonymous_listings {
                    eprintln!("Advanced toggles lost the live-offers draft or saved it prematurely"); return false;
                }
                app.command(BADVANCED, 0);
                app.command(BSAVE,0);
                let Ok(persisted)=app.store.settings()else{return false;};
                if persisted.anonymous_listings || persisted.item_check_key!="Alt+Q" || persisted.toggle_key!="Alt+W" || persisted.overlay_floor!=3.0 {
                    eprintln!("Settings round trip: {} {} {} ({})",persisted.item_check_key,persisted.toggle_key,persisted.overlay_floor,window_text(app.c.status));
                    return false;
                }
                if let Err(e) = app.filters_fixture_test() {
                    eprintln!("Filters UI fixture: {e:#}");return false;
                }
                app.command(BTN_MODE,0);
                if !matches!(app.mode,Mode::Farm)||app.c.table.is_null(){return false;}
                show(app.c.b,"40");
                app.command(BSAVE,0);
                if app.ledger.active.is_none(){return false;}
                app.book.league=app.settings.league().into();
                app.book.source_at=Some(chrono::Utc::now());
                if app.book.exchange(&json!({"core":{"primary":"chaos","rates":{}},"items":[{"id":"ex","name":"Exalted Orb"}],"lines":[{"id":"ex","primaryValue":5}]})).is_err(){return false;}
                show(app.c.reward_name,"Exalted Orb");
                show(app.c.reward_qty,"10");
                app.command(BQUOTE,0);
                if checked_number(&window_text(app.c.c))!=Some(50.0){return false;}
                show(app.c.d,"42");
                app.command(UI_MODE,0);
                app.tray_action(tray::JOURNAL);
                if checked_number(&window_text(app.c.c)) != Some(50.0)
                    || window_text(app.c.d) != "42" || window_text(app.c.b) != "40" {
                    eprintln!("Active run lost its draft during a tray round-trip"); return false;
                }
                app.command(BSAVE,0);
                let Ok(ledger)=app.store.ledger()else{return false;};
                if ledger.active.is_some() || ledger.runs.len()!=1 || ledger.runs[0].cash()!=Some(2.0){return false;}
                SendMessageW(app.c.table,LB_SETCURSEL,0,0);
                app.command(FARM_ROWS,1);
                show(app.c.sale_edit,"45");
                app.command(BADD,0);
                app.store.ledger().ok().is_some_and(|l|l.runs[0].cash()==Some(5.0)) && app.selftest_price_bootstrap()
            });
            // Dispatch synthetic WM_APP from a hidden window; no shell icon,
            // production focus changes, user inputs or registry.
            SendMessageW(h, tray::CALLBACK, 1, WM_LBUTTONUP as isize);
            let show_ok = APP.with(|a| {
                a.borrow()
                    .as_ref()
                    .is_some_and(|a| matches!(a.mode, Mode::Home))
            });
            APP.with(|a| a.borrow_mut().as_mut().unwrap().tray_action(tray::SETTINGS));
            let settings_ok = APP.with(|a| {
                a.borrow()
                    .as_ref()
                    .is_some_and(|app| matches!(app.mode, Mode::Settings))
            });
            APP.with(|a| a.borrow_mut().as_mut().unwrap().tray_action(tray::JOURNAL));
            let journal_ok = APP.with(|a| {
                a.borrow()
                    .as_ref()
                    .is_some_and(|a| matches!(a.mode, Mode::Farm))
            });
            SendMessageW(h, WM_CLOSE, 0, 0);
            APP.with(|a| a.borrow_mut().as_mut().unwrap().tray_action(tray::EXIT));
            let mut quit: MSG = std::mem::zeroed();
            let exited = (0..128).any(|_| {
                PeekMessageW(&mut quit, null_mut(), 0, 0, PM_REMOVE) != 0 && quit.message == WM_QUIT
            });
            if !(panels_ok && show_ok && settings_ok && journal_ok && exited) {
                eprintln!(
                    "selftest details: panels={panels_ok}, show={show_ok}, journal={journal_ok}, exit={exited} (msg={}, wparam={})",
                    quit.message, quit.wParam
                );
            }
            panels_ok && show_ok && settings_ok && journal_ok && exited
        } else {
            // Do not interrupt a player while reviewing a saved clipboard example.
            if preview_item && !game_window().is_null() {
                eprintln!("Review paused. Path of Exile 2 is foreground. No input was sent.");
                PostQuitMessage(0);
            } else {
                APP.with(|a| a.borrow_mut().as_mut().unwrap().enter_idle(fixture.is_some() && !minimized));
            }
            let mut m: MSG = std::mem::zeroed();
            while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
                if m.message==WM_KEYDOWN && m.wParam==VK_ESCAPE as usize && rumours::escape(m.hwnd){continue}
                if m.message == WM_KEYDOWN && m.wParam == VK_RETURN as usize
                    && GetKeyState(VK_MENU as i32) >= 0
                    // Offer rows and explicit non-search footer actions retain
                    // their keyboard activation. Enter cannot opt a user in.
                    && (GetKeyState(VK_CONTROL as i32) < 0 || !matches!(GetDlgCtrlID(m.hwnd),
                        price_ui::OFFER_ID | BOPEN | price_view::NAME_BASE_TRADE | MORE_OFFERS | BCLOSE | OFFER_DETAILS))
                    && GetKeyState(VK_SHIFT as i32) >= 0 && GetForegroundWindow() == h
                    && (m.hwnd == h || IsChild(h, m.hwnd) != 0)
                    && APP.with(|a| a.borrow_mut().as_mut()
                        .is_some_and(|app| app.price_accelerator(m.lParam & (1 << 30) != 0)))
                { continue; }
                if IsDialogMessageW(h, &m) == 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            true
        };
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
        crate::overlay::hide();
        // Drain the last submitted image before destroying the reply HWND.
        // No WinRT teardown in a thread-local destructor or window callback.
        let reader = APP.with(|a| a.borrow_mut().as_mut().and_then(|app| app.reader.take()));
        drop(reader);
        let current_font = APP
            .with(|a| {
                a.borrow_mut().take().map(|app| {
                    if selftest {
                        app.store.clean_test_window();
                    }
                    app.font
                })
            })
            .unwrap_or(font);
        LIVE_KEYS.store(false,Ordering::Release);
        if !harness {menu_key(h,false);}
        MAIN.store(0, Ordering::Release);
        DestroyWindow(h);
        if !current_font.is_null() {
            DeleteObject(current_font);
        }
        CloseHandle(mutex);
        if success {
            if selftest {
                if render.is_some() {
                    println!("Rendered native Ink fixture window; no game UI or account read");
                } else {
                    println!(
                        "Win32 UI smoke: price-cache bootstrap, delayed same-snapshot reprice, denied-cache fallback, filters, journal, tray OK"
                    );
                }
            }
            Ok(())
        } else {
            Err("Win32 UI smoke failed".into())
        }
    }
}

#[test]
fn overlay_price_telemetry_excludes_unknown_and_pending_labels() {
    let labels = ["?", "ID ?", "Qty ?", "No quote", "...", "2 c", "~0.3 c", "<0.01 c"].map(|caption| {
        crate::overlay::Label {
            caption: caption.into(),
            box_: crate::ritual_model::Rect {x:0, y:0, w:1, h:1},
            outside:false,
        }
    });
    assert_eq!(App::priced_labels(&labels), 3);
    assert_eq!(App::priced_labels(&labels[..5]), 0);
}
