//! Visible-Win32 paint path. Theme metadata is copy-only and intentionally
//! independent from the mutable App model: ShowWindow/CreateWindowEx can send
//! synchronous erase/control-color messages while App's RefCell is borrowed.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

const NIGHT: u32 = 0x181415;
const DARK: u32 = 0x2b2422;
const RULE: u32 = 0x655752;
const CARMINE: u32 = 0xa9232a;
const PAPER: u32 = 0xf0e2ce;
const FILL: u32 = 0xf7ecd9;
const INK: u32 = 0x231b18;
const IVORY: u32 = 0xf4e7d1;
const CTA: u32 = 0x9c2930;

#[derive(Clone, Copy)]
struct Palette {
    mode: Mode,
    dpi: f64,
    details: HWND,
    table: HWND,
    farm_time: HWND,
    price_paper: [HWND; 2],
    flap_labels: [HWND; 3],
    flap_min: [HWND; 2],
}
impl Palette {
    const BLANK: Self = Self {
        mode: Mode::Home,
        dpi: 1.0,
        details: null_mut(),
        table: null_mut(),
        farm_time: null_mut(),
        price_paper: [null_mut();2],
        flap_labels: [null_mut();3],
        flap_min: [null_mut();2],
    };
}
thread_local! {static LIVE:Cell<Palette>=const{Cell::new(Palette::BLANK)};}

impl App {
    pub(super) fn publish_style(&self) {
        LIVE.with(|p| {
            p.set(Palette {
                mode: self.mode,
                dpi: self.dpi,
                details: self.c.details,
                table: self.c.table,
                farm_time: self.c.farm_time,
                price_paper: [self.c.no_offers,self.c.preview_name],
                flap_labels: [self.c.range_caption,self.c.range_min_label,self.c.range_max_label],
                flap_min:[self.c.range_min, self.c.range_min_label],
            })
        });
    }
}
pub(super) unsafe fn redraw(hwnd: HWND) {
    RedrawWindow(
        hwnd,
        null(),
        null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
    );
}
unsafe fn region(parent: HWND, child: HWND) -> POINT {
    let mut rect: RECT = std::mem::zeroed();
    let _ = GetWindowRect(child, &mut rect);
    let mut p = POINT {
        x: rect.left,
        y: rect.top,
    };
    ScreenToClient(parent, &mut p);
    p
}
fn accents(state: Palette, p: POINT, id: HWND, field: bool) -> (u32, u32) {
    match state.mode {
        Mode::Filters if (195.0..518.0).contains(&(p.y as f64 / state.dpi)) => {
            (INK, if field { FILL } else { PAPER })
        }
        Mode::Settings
            if p.y >= ((328.0 * state.dpi) as i32) && p.y <= ((521.0 * state.dpi) as i32) =>
        {
            (INK, if field { FILL } else { PAPER })
        }
        Mode::Price if id==state.details || id==state.table => (INK,crate::compact_price::PAPER),
        Mode::Price if state.price_paper.contains(&id) => (INK,crate::compact_price::PAPER),
        Mode::Price if state.flap_min.contains(&id) => (IVORY,crate::compact_price::RED),
        Mode::Price if state.flap_labels.contains(&id) => (IVORY,crate::compact_price::FLAP_RED),
        Mode::Price if field =>(IVORY,DARK),
        Mode::Price => (0xcab9a5,crate::compact_price::NIGHT),
        Mode::Farm if id == state.farm_time => (IVORY, 0xb92025),
        Mode::Farm if id == state.table => (INK, 0xe8d9c3),
        Mode::Farm if field => (IVORY, DARK),
        Mode::Home if id == state.table => (INK, PAPER),
        _ => (IVORY, NIGHT),
    }
}
unsafe fn paper(root: HWND, dc: HDC) {
    let drawn = APP.with(|a| {
        let Ok(g) = a.try_borrow() else {
            return false;
        };
        let Some(app) = g.as_ref() else {
            return false;
        };
        if matches!(app.mode, Mode::Price) {
            app.paint_price(dc);
        } else {
            app.paint_desktop(dc);
        }
        true
    });
    if !drawn {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(root, &mut r);
        // A synchronous WM_ERASEBKGND without model access is always Ink,
        // never DefWindowProc(COLOR_WINDOW), then WM_PAINT renders it.
        price_ui::fill(dc, r, NIGHT);
    }
}
pub(super) unsafe fn paint_message(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_ERASEBKGND => {
            paper(h, wp as HDC);
            Some(1)
        }
        WM_PRINTCLIENT => {
            paper(h, wp as HDC);
            Some(0)
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            if !dc.is_null() {
                paper(h, dc);
                PAINT_COUNT.fetch_add(1, Ordering::Relaxed);
            }
            EndPaint(h, &ps);
            Some(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
            let child = lp as HWND;
            let p = region(h, child);
            let field = matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX);
            let (fg, bg) = accents(LIVE.with(Cell::get), p, child, field);
            Some(desk::brush(wp as HDC, fg, bg))
        }
        WM_SHOWWINDOW if wp != 0 => {
            redraw(h);
            None
        }
        _ => None,
    }
}

pub(super) unsafe fn instrument(h: HWND, class: &str, style: u32) {
    let kind = match class {
        "BUTTON" if style & BS_TYPEMASK as u32 == BS_AUTOCHECKBOX as u32 => 1,
        "BUTTON" => 2,
        "EDIT" => 3,
        "COMBOBOX" => 4,
        _ => return,
    };
    SetWindowSubclass(h, Some(control_proc), 309, kind);
    if kind == 3 {
        SendMessageW(
            h,
            EM_SETMARGINS,
            EC_LEFTMARGIN as usize | EC_RIGHTMARGIN as usize,
            7 | (7 << 16),
        );
    }
}
unsafe fn checkbox(h: HWND, dc: HDC) {
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    let parent = GetParent(h);
    let style = LIVE.with(Cell::get);
    let (_, bg) = accents(style, region(parent, h), h, false);
    price_ui::fill(dc, r, bg);
    let sz = (15.0 * style.dpi).round() as i32;
    let box_ = RECT {
        left: 2,
        top: ((r.bottom - sz) / 2).max(0),
        right: 2 + sz,
        bottom: ((r.bottom + sz) / 2).min(r.bottom),
    };
    let active = IsWindowEnabled(h) != 0;
    let check = SendMessageW(h, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
    let focus = GetFocus() == h;
    let picked = if active { CARMINE } else { 0x705a50 };
    price_ui::fill(dc, box_, if focus { CARMINE } else { RULE });
    let inner = RECT {
        left: box_.left + 1,
        top: box_.top + 1,
        right: box_.right - 1,
        bottom: box_.bottom - 1,
    };
    price_ui::fill(
        dc,
        inner,
        if check {
            picked
        } else if active {
            FILL
        } else {
            0xc9bbaa
        },
    );
    if check {
        let pen = CreatePen(PS_SOLID, (2.0 * style.dpi).round() as i32, desk::rgb(PAPER));
        let old = SelectObject(dc, pen as HGDIOBJ);
        let points = [
            POINT {
                x: box_.left + sz / 4,
                y: box_.top + sz / 2,
            },
            POINT {
                x: box_.left + sz / 2 - 1,
                y: box_.top + sz * 2 / 3,
            },
            POINT {
                x: box_.left + sz * 3 / 4,
                y: box_.top + sz / 3,
            },
        ];
        Polyline(dc, points.as_ptr(), points.len() as i32);
        SelectObject(dc, old);
        DeleteObject(pen as HGDIOBJ);
    }
    if focus {
        let outer = RECT {
            left: box_.left - 1,
            top: box_.top - 1,
            right: box_.right + 1,
            bottom: box_.bottom + 1,
        };
        DrawFocusRect(dc, &outer);
    }
}
unsafe fn border(h: HWND) {
    let dc = GetWindowDC(h);
    if dc.is_null() {
        return;
    }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    let (w, ht) = (r.right - r.left, r.bottom - r.top);
    let color = if GetFocus() == h { CARMINE } else if GetDlgCtrlID(h)==price_view::MINIMUM { crate::compact_price::RED } else { 0x9f8d7e };
    for rect in [
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: 1,
        },
        RECT {
            left: 0,
            top: 0,
            right: 1,
            bottom: ht,
        },
        RECT {
            left: w - 1,
            top: 0,
            right: w,
            bottom: ht,
        },
        RECT {
            left: 0,
            top: ht - 1,
            right: w,
            bottom: ht,
        },
    ] {
        price_ui::fill(dc, rect, color);
    }
    ReleaseDC(h, dc);
}
unsafe extern "system" fn control_proc(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    kind: usize,
) -> LRESULT {
    let price_combo = kind == 4 && [price_view::CURRENCY,price_view::PURCHASE,price_view::LISTED]
        .contains(&GetDlgCtrlID(h));
    if price_combo {
        match msg {
            WM_NCPAINT => return 0,
            WM_ERASEBKGND=>return 1,
            WM_PRINT | WM_PRINTCLIENT=>{
                price_ui::combo_face(h,wp as HDC);
                return 0;
            }
            WM_PAINT=>{
                let mut ps:PAINTSTRUCT=std::mem::zeroed();
                let dc=BeginPaint(h,&mut ps);
                if !dc.is_null(){price_ui::combo_face(h,dc);}
                EndPaint(h,&ps);
                return 0;
            }
            CB_SETCURSEL | WM_SETFOCUS | WM_KILLFOCUS | CB_SHOWDROPDOWN | WM_LBUTTONUP | WM_KEYUP=>{
                let out=DefSubclassProc(h,msg,wp,lp);
                InvalidateRect(h,null(),0);
                return out;
            }
            _=>{}
        }
    }
    match msg {
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(control_proc), id);
        }
        WM_ERASEBKGND if kind == 1 || kind == 2 => return 1,
        WM_PAINT if kind == 1 => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            if !dc.is_null() {
                checkbox(h, dc);
            }
            EndPaint(h, &ps);
            return 0;
        }
        WM_PRINTCLIENT if kind == 1 => {
            checkbox(h, wp as HDC);
            return 0;
        }
        WM_MOUSEWHEEL
            if kind == 3 && GetWindowLongPtrW(h, GWL_STYLE) as u32 & ES_MULTILINE as u32 != 0 =>
        {
            let n = ((wp >> 16) as i16 as i32) / 120;
            SendMessageW(h, EM_LINESCROLL, 0, (-3 * n) as isize);
            return 0;
        }
        WM_NCPAINT if kind == 3 => {
            let out = DefSubclassProc(h, msg, wp, lp);
            border(h);
            return out;
        }
        WM_MOUSEMOVE if kind <= 2 => {
            let mut m: TRACKMOUSEEVENT = std::mem::zeroed();
            m.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
            m.dwFlags = TME_LEAVE;
            m.hwndTrack = h;
            TrackMouseEvent(&mut m);
            InvalidateRect(h, null(), 0);
        }
        WM_MOUSELEAVE | WM_ENABLE | WM_SETFOCUS | WM_KILLFOCUS if kind <= 2 => {
            InvalidateRect(h, null(), 0);
        }
        BM_SETCHECK if kind == 1 => {
            let r = DefSubclassProc(h, msg, wp, lp);
            InvalidateRect(h, null(), 0);
            return r;
        }
        _ => (),
    }
    DefSubclassProc(h, msg, wp, lp)
}
pub(super) unsafe fn is_hot(h: HWND) -> bool {
    let mut p: POINT = std::mem::zeroed();
    let mut r: RECT = std::mem::zeroed();
    GetCursorPos(&mut p) != 0
        && GetWindowRect(h, &mut r) != 0
        && PtInRect(&r, p) != 0
        && IsWindowVisible(h) != 0
}
pub(super) fn crest(colored: bool, hot: bool, press: bool, enabled: bool) -> u32 {
    if !enabled {
        0x292125
    } else if press {
        0x76262c
    } else if colored && hot {
        0xb53940
    } else if colored {
        CTA
    } else if hot {
        0x3b2a2c
    } else {
        DARK
    }
}

pub(super) unsafe fn scroll_list(h: HWND) {
    SetWindowSubclass(h, Some(offer_scroll_proc), 311, 0);
}
unsafe extern "system" fn offer_scroll_proc(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(offer_scroll_proc), id);
    }
    if msg == WM_MOUSEWHEEL {
        let n = SendMessageW(h, LB_GETCOUNT, 0, 0);
        if n > 0 {
            let direction = ((wp >> 16) as u16 as i16).signum() as isize;
            let t = SendMessageW(h, LB_GETTOPINDEX, 0, 0);
            SendMessageW(
                h,
                LB_SETTOPINDEX,
                (t - direction * 2).clamp(0, n - 1) as usize,
                0,
            );
        }
        return 0;
    }
    DefSubclassProc(h, msg, wp, lp)
}

pub(super) fn filter_mode() -> bool {
    LIVE.with(|p| matches!(p.get().mode, Mode::Filters))
}
pub(super) fn is_primary(id: i32) -> bool {
    LIVE.with(|p| match p.get().mode {
        Mode::Home => id == UI_MODE,
        Mode::Filters => id == filter_panel::F_NAV || filter_panel::FiltersUi::install_id(id),
        Mode::Settings => id == BSETTINGS || id == BSAVE,
        Mode::Farm => id == BSAVE,
        Mode::Price => id == BCHECK,
    })
}
pub(super) fn list_base(id: i32) -> u32 {
    match id {
        HOME_ROWS | FARM_ROWS => PAPER,
        filter_panel::F_ROWS => filter_panel::CREAM,
        filter_panel::F_SOURCES => filter_panel::SOURCE_PANEL,
        price_ui::OFFER_ID => crate::compact_price::PAPER,
        _ => DARK,
    }
}


pub(super) unsafe fn price_editorial_button(d:&DRAWITEMSTRUCT)->bool {
    use crate::compact_price as paper;
    let p=LIVE.with(Cell::get);
    if !matches!(p.mode,Mode::Price) {return false;}
    let id=d.CtlID as i32;
    let label=window_text(d.hwndItem);
    let hot=is_hot(d.hwndItem);
    let enabled=d.itemState & ODS_DISABLED==0;
    let down=d.itemState & ODS_SELECTED!=0;
    match id {
        BCHECK=>price_ui::editorial_button(d,&label,
            if down{0x8f1b22}else if hot{0xc32e38}else{paper::RED},p.dpi),
        BCLOSE=>{
            let mut r=d.rcItem;
            price_ui::fill(d.hDC,r,if hot{0x38282b}else{paper::NIGHT});
            r.top-=1;
            let font=price_ui::editorial_font(price_scale_px(21),FW_NORMAL as i32,"Segoe UI",false);
            desk::literal(d.hDC,font,&label,r,0xf7e9d0,DT_CENTER|DT_VCENTER|DT_SINGLELINE);
            DeleteObject(font);
            if d.itemState & ODS_FOCUS!=0 {DrawFocusRect(d.hDC,&r);}
        }
        PRESET_CLEAR | SHOW_DETAILS | BOPEN |
        price_view::FOLD | PRESET_EXACT | PRESET_LOWER | price_view::ALL_MODS | price_view::MODS_UP | price_view::MODS_DOWN | price_view::SELLERS | price_view::ITEM_PRESET | price_view::PIN | price_view::RESET_PRICE | price_view::PRICE_ADVANCED | price_view::CORRUPTION | price_view::IDENTIFICATION | price_view::MIRRORING =>
            price_ui::quiet_button(d,&label,
              if [PRESET_EXACT,PRESET_LOWER].contains(&id) {
                if hot {0x89323a}else{paper::FLAP_RED}
              }else if id==price_view::PIN {if hot {0x88313a}else{paper::FLAP_RED}}
                else if id==price_view::PRICE_ADVANCED {if hot {0x3b2a2d}else{0x272023}}
                else if [PRESET_CLEAR, SHOW_DETAILS, BOPEN, price_view::SELLERS, price_view::ITEM_PRESET,
                    price_view::RESET_PRICE, price_view::CORRUPTION, price_view::IDENTIFICATION,price_view::MIRRORING].contains(&id) {
                    if hot {0x432e30}else{0x312629}
                }else if hot {0x332726}else{paper::NIGHT},p.dpi,id!=price_view::FOLD),
        MORE_OFFERS | price_view::CLOSE_RANGE => price_ui::button(d,&label,
            SendMessageW(d.hwndItem,WM_GETFONT,0,0) as HFONT,crest(false,hot,down,enabled)),
        _=>return false,
    }
    true
}


pub(super) fn price_scale_px(px:i32)->i32 { LIVE.with(|p| (px as f64*p.get().dpi).round() as i32) }
