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
    price_modifiable: bool,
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
        price_modifiable: false,
        flap_labels: [null_mut();3],
        flap_min: [null_mut();2],
    };
}
thread_local! {static TOOL_PAGE:Cell<i32>=const{Cell::new(0)};}
thread_local! {static LIVE:Cell<Palette>=const{Cell::new(Palette::BLANK)};}

impl App {
    pub(super) fn publish_style(&self) {
        TOOL_PAGE.with(|p|p.set(self.tools.page));
        LIVE.with(|p| {
            p.set(Palette {
                mode: self.mode,
                dpi: self.dpi,
                details: self.c.details,
                table: self.c.table,
                farm_time: self.c.farm_time,
                price_paper: [self.c.no_offers,self.c.preview_name],
                price_modifiable: matches!(self.mode,Mode::Price) && self.condition_on(),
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
        Mode::Tools | Mode::Uniques if (130.0..593.0).contains(&(p.y as f64 / state.dpi))=>(INK,if field {FILL}else{PAPER}),
        Mode::Filters if (195.0..518.0).contains(&(p.y as f64 / state.dpi)) => {
            (INK, if field { FILL } else { PAPER })
        }
        Mode::Settings
            if p.y >= ((328.0 * state.dpi) as i32) && p.y <= ((521.0 * state.dpi) as i32) =>
        {
            (INK, if field { FILL } else { PAPER })
        }
        Mode::Price if id==state.details || id==state.table || state.price_paper.contains(&id) => (0x231b18, crate::compact_price::PAPER),
        Mode::Price if state.flap_min.contains(&id) || state.flap_labels.contains(&id) => (0xd2c7b6,0x171614),
        Mode::Price if field =>(0xd2c7b6,crate::compact_price::PANEL),
        Mode::Price => (0xafa58e,crate::compact_price::NIGHT),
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
            let (fg,bg)=if rail::id_in_rail(GetDlgCtrlID(child)) { rail::rail_colors(child) }
            else { accents(LIVE.with(Cell::get), p, child, field) };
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
    if kind == 2 && LIVE.with(|p| matches!(p.get().mode, Mode::Price)) { tactile::attach(h,false); }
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
    let color = if LIVE.with(|p| matches!(p.get().mode,Mode::Price)) { if GetFocus()==h {0x9b8857} else {0x464338} } else if GetFocus() == h { CARMINE } else { 0x9f8d7e };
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
    let price_combo = kind == 4 && [price_view::CURRENCY,price_view::PURCHASE,price_view::LISTED,price_view::CULTIVATED]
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
    if GetDlgCtrlID(h)==price_ui::OFFER_ID && LIVE.with(|p|matches!(p.get().mode,Mode::Price)) {
        match msg {
            WM_PAINT => {
                let mut ps:PAINTSTRUCT=std::mem::zeroed();
                let dc=BeginPaint(h,&mut ps);
                if !dc.is_null(){paint_offer_viewport(h,dc);}
                EndPaint(h,&ps);
                return 0;
            },
            WM_PRINT | WM_PRINTCLIENT => {
                if wp!=0 {paint_offer_viewport(h,wp as HDC);}
                return 0;
            },
            WM_ERASEBKGND => {
                let mut r:RECT=std::mem::zeroed();
                GetClientRect(h,&mut r);
                price_ui::fill(wp as HDC,r,crate::compact_price::PAPER);
                return 1;
            },
            _=>{},
        }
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
            InvalidateRect(GetParent(h),null(),0);
        }
        return 0;
    }
    DefSubclassProc(h, msg, wp, lp)
}

/// Keep the native ListBox input, scroll, selection and accessibility;
/// paint using its real row rectangles instead of Windows' partial repaint
/// path, which left the last visible offer blank at some scales.
unsafe fn paint_offer_viewport(h:HWND,dc:HDC) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    let mut client:RECT=std::mem::zeroed();
    if GetClientRect(h,&mut client)==0{return;}
    price_ui::fill(dc,client,crate::compact_price::PAPER);
    let old=SaveDC(dc);
    if old==0 {return;}
    IntersectClipRect(dc,client.left,client.top,client.right,client.bottom);
    let count=SendMessageW(h,LB_GETCOUNT,0,0).max(0);
    let chosen=SendMessageW(h,LB_GETCURSEL,0,0);
    let top=SendMessageW(h,LB_GETTOPINDEX,0,0).max(0);
    for index in top..count {
        let mut r:RECT=std::mem::zeroed();
        if SendMessageW(h,LB_GETITEMRECT,index as usize,&mut r as *mut _ as LPARAM)==LB_ERR as isize {
            break;
        }
        if r.top>=client.bottom {break;}
        let selected=if index==chosen{ODS_SELECTED}else{0};
        let focused=if index==chosen&&GetFocus()==h{ODS_FOCUS}else{0};
        let row=DRAWITEMSTRUCT{
            CtlType:ODT_LISTBOX,CtlID:price_ui::OFFER_ID as u32,
            itemID:index as u32,itemAction:ODA_DRAWENTIRE,itemState:selected|focused,
            hwndItem:h,hDC:dc,rcItem:r,itemData:0,
        };
        SendMessageW(GetParent(h),WM_DRAWITEM,price_ui::OFFER_ID as usize,&row as *const _ as LPARAM);
    }
    RestoreDC(dc,old);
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
        Mode::Uniques => id==6985,
        Mode::Tools => id==tools::APPLY || TOOL_PAGE.with(|p|p.get()==id),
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
    if id==price_view::CONNECT_ACCOUNT {
        let text=price_ui::editorial_font(price_scale_px(10).max(1),FW_NORMAL as i32,"Segoe UI",false);
        let hint=price_ui::editorial_font(price_scale_px(9).max(1),FW_NORMAL as i32,"Segoe UI",false);
        let r=d.rcItem;
        price_ui::fill(d.hDC,r,0x141212);
        let a=RECT{bottom:r.top+price_scale_px(16),..r};
        let b=RECT{top:a.bottom,..r};
        let flags=DT_CENTER|DT_VCENTER|DT_SINGLELINE|DT_END_ELLIPSIS;
        super::desk::literal(d.hDC,text,"Connect PoE account",a,0xc6b3a4,flags);
        super::desk::literal(d.hDC,hint,"Not configured",b,0x9c8e88,flags);
        DeleteObject(text); DeleteObject(hint);
        return true;
    }
    let hot=is_hot(d.hwndItem);
    let (base, text, size, color, angular) = match id {
        BCLOSE => (0x141212,"×".into(),15,0xc6b3a4,false),
        price_view::PIN => (0x141212, if label=="Pin" {"⌖".into()}else{"◆".into()},15,0xc6b3a4,false),
        price_view::PRICE_ADVANCED => (0x141212, "⚙".into(),16,0xc6b3a4,false),
        BOPEN => (paper::NIGHT,label,12,if d.itemState & ODS_DISABLED!=0 {0x92837a}else{0xf0e2ce},false),
        price_view::NAME_BASE_TRADE => (paper::NIGHT,label,12,0xe0c8b2,false),
        BCHECK => (0x2b2422, if d.rcItem.right>price_scale_px(85)||label=="Browser" {label}else{"Refresh".into()},11,
            if d.itemState & ODS_DISABLED!=0 {0x92837a}else{0xf0e2ce},false),
        price_view::PROFILE_FIRST..=price_view::PROFILE_LAST if label.starts_with("◈") =>
            (0xac242a,label,13,0xf5e8d1,true),
        price_view::PROFILE_FIRST..=price_view::PROFILE_LAST =>
            (paper::PANEL,label,13,0x231b18,false),
        price_view::ALL_MODS | price_view::MODS_DOWN | price_view::MODS_UP => (paper::PANEL,label,12,0x674f47,false),
        price_view::CRITERIA_REVIEW => (paper::PANEL,label,11,0x674f47,false),
        price_view::CLEAR_ITEM_FILTERS if d.itemState & ODS_DISABLED!=0 => (paper::PANEL,label,11,0x8a796b,false),
        price_view::CLEAR_ITEM_FILTERS => (paper::PANEL,label,11,0x9c2930,false),
        price_view::MODIFIABLE => (paper::PANEL,label,12,0x231b18,false),
        price_view::BASE_SELECT | price_view::PICK_UNIQUE => (paper::PANEL,label,12,0x231b18,false),
        price_view::RARITY | price_view::BASE_RARITY => (0x2b2422,label,11,0xf0e2ce,false),
        _ => (0x2b2422,label,11,0xf0e2ce,false),
    };
    let font=price_ui::editorial_font(price_scale_px(size).max(1),FW_NORMAL as i32,if size>=15 {"Segoe UI Symbol"}else{"Segoe UI"},false);
    let dc=d.hDC;let r=d.rcItem;
    let active = angular || (id==price_view::MODIFIABLE && label_from_app());
    let fill = if hot && base != paper::PANEL {0x50302e} else if hot{0xe5d3b9}else{base};
    price_ui::fill(dc,r,if active {paper::PANEL}else{fill});
    if active {
        let dx=price_scale_px(5);
        price_ui::polygon(dc,&[(r.left+dx,r.top),(r.right,r.top),(r.right-dx,r.bottom),(r.left,r.bottom)],if angular{0xac242a}else{0x712126});
    }
    if matches!(id,BCHECK|price_view::PROFILE_FIRST..=price_view::PROFILE_LAST) && !active {
        let pen=CreatePen(PS_SOLID,1,price_ui::rgb(if base==paper::PANEL{0xbca998}else{0x655752}));
        let old=SelectObject(dc,pen);
        let brush=SelectObject(dc,GetStockObject(NULL_BRUSH));
        Rectangle(dc,r.left,r.top,r.right,r.bottom);
        SelectObject(dc,brush);SelectObject(dc,old);DeleteObject(pen);
    }
    tactile::ink(d,None,active,if active {0xac242a} else {fill});
    let foreground=if active{0xf5e8d1}else{color};
    super::desk::literal(dc,font,&text,r,foreground,DT_CENTER|DT_VCENTER|DT_SINGLELINE|DT_END_ELLIPSIS);
    if d.itemState & ODS_FOCUS !=0 {DrawFocusRect(dc,&r);}
    DeleteObject(font);
    true
}
fn label_from_app()->bool {
    LIVE.with(|p|p.get().price_modifiable)
}


pub(super) fn price_scale_px(px:i32)->i32 { LIVE.with(|p| (px as f64*p.get().dpi).round() as i32) }
