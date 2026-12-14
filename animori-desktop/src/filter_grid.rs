#![allow(unsafe_op_in_unsafe_fn)]
use serde_json::{Value, json};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const CHANGED: u32 = WM_APP + 71;
const CLASS: &str = "AnimoriInkFilterGrid";
const PAPER: u32 = 0xCEE2F0;
const PICKED: u32 = 0xBCCEE6;
const INK: u32 = 0x181B23;
const RED: u32 = 0x2A23A9;
const RULE: u32 = 0xAC9FB6;
const INPUT: u32 = 0xDAEFF8;

#[derive(Clone)]
pub struct Row {
    pub id: String,
    pub caption: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub enabled: bool,
}
struct Widgets {
    row: Row,
    check: HWND,
    low: HWND,
    high: HWND,
}
struct State {
    root: HWND,
    font: HFONT,
    dpi: f64,
    rows: Vec<Widgets>,
    offset: i32,
    ready: bool,
    dragging: bool,
}
pub struct Grid {
    hwnd: HWND,
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn number(s: &str) -> Result<Option<f64>, ()> {
    if s.trim().is_empty() {
        return Ok(None);
    }
    s.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() <= 1e9)
        .map(Some)
        .ok_or(())
}
unsafe fn read(h: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), 64).max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}
impl State {
    fn px(&self, n: i32) -> i32 {
        (n as f64 * self.dpi).round() as i32
    }
    fn extent(&self) -> i32 {
        self.px(25) + self.px(33) * self.rows.len() as i32
    }
    unsafe fn layout(ptr: *mut State, h: HWND) {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(h, &mut rc);
        let this = &mut *ptr;
        let step = this.px(33);
        let head = this.px(25);
        let max = (this.extent() - rc.bottom).max(0);
        this.offset = this.offset.clamp(0, max);
        let dpi = this.dpi;
        let px = |n: i32| (n as f64 * dpi).round() as i32;
        let offset = this.offset;
        let windows: Vec<_> = this.rows.iter().map(|w| (w.check, w.low, w.high)).collect();
        let field = px(74);
        let gutter = px(13);
        for (i, (check, low, high)) in windows.into_iter().enumerate() {
            let y = head + i as i32 * step - offset;
            MoveWindow(check, px(6), y + px(5), px(22), px(22), 1);
            MoveWindow(
                low,
                rc.right - field * 2 - px(12) - gutter,
                y + px(4),
                field,
                px(25),
                1,
            );
            MoveWindow(
                high,
                rc.right - field - px(6) - gutter,
                y + px(4),
                field,
                px(25),
                1,
            );
        }
        InvalidateRect(h, null(), 0);
    }
}
unsafe fn fill(dc: HDC, r: RECT, c: u32) {
    SetDCBrushColor(dc, c);
    FillRect(dc, &r, GetStockObject(DC_BRUSH) as HBRUSH);
}
unsafe fn label(dc: HDC, s: &str, mut r: RECT, c: u32, flags: u32) {
    if s.is_empty() {
        return;
    }
    let t = wide(s);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, c);
    DrawTextW(
        dc,
        t.as_ptr(),
        (t.len() - 1) as i32,
        &mut r,
        flags | DT_NOPREFIX | DT_END_ELLIPSIS | DT_VCENTER | DT_SINGLELINE,
    );
}
unsafe fn paint(h: HWND, dc: HDC, s: &State) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(h, &mut rc);
    fill(dc, rc, PAPER);
    let old = SelectObject(dc, s.font as HGDIOBJ);
    let field = s.px(74);
    let head = s.px(25);
    let yt = -s.offset;
    let gutter = s.px(13);
    let content = rc.right - gutter;
    for (text, x) in [
        ("Include modifier", s.px(35)),
        ("Min.", content - 2 * field - s.px(12)),
        ("Max.", content - field - s.px(6)),
    ] {
        label(
            dc,
            text,
            RECT {
                left: x,
                top: yt,
                right: rc.right,
                bottom: yt + head,
            },
            INK,
            DT_LEFT,
        );
    }
    for (i, w) in s.rows.iter().enumerate() {
        let y = head + i as i32 * s.px(33) - s.offset;
        let bottom = y + s.px(33);
        if bottom <= 0 || y >= rc.bottom {
            continue;
        }
        fill(
            dc,
            RECT {
                top: y,
                bottom,
                ..rc
            },
            if w.row.enabled { PICKED } else { PAPER },
        );
        fill(
            dc,
            RECT {
                top: bottom - 1,
                bottom,
                ..rc
            },
            RULE,
        );
        label(
            dc,
            &w.row.caption,
            RECT {
                left: s.px(35),
                top: y,
                right: content - field * 2 - s.px(18),
                bottom,
            },
            INK,
            DT_LEFT,
        );
    }
    let max = (s.extent() - rc.bottom).max(0);
    if max > 0 && rc.bottom > 0 {
        let thumb = (rc.bottom * rc.bottom / s.extent()).max(s.px(20));
        let tail = (rc.bottom - thumb).max(0);
        let y = (i64::from(tail) * i64::from(s.offset) / i64::from(max)) as i32;
        fill(
            dc,
            RECT {
                left: content,
                top: 0,
                right: rc.right,
                bottom: rc.bottom,
            },
            0xc0cfe2,
        );
        fill(
            dc,
            RECT {
                left: content + s.px(3),
                right: rc.right - s.px(3),
                top: y,
                bottom: y + thumb,
            },
            RED,
        );
    }
    SelectObject(dc, old);
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return DefWindowProcW(h, msg, wp, lp);
    }
    // A callback borrows the native state only between Win32 calls that may
    // synchronously paint child controls; control creation happens separately.
    match msg {
        WM_ERASEBKGND => {
            paint(h, wp as HDC, &*ptr);
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            paint(h, dc, &*ptr);
            EndPaint(h, &ps);
            0
        }
        WM_PRINTCLIENT => {
            paint(h, wp as HDC, &*ptr);
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let dc = wp as HDC;
            SetTextColor(dc, INK);
            SetBkColor(dc, INPUT);
            SetDCBrushColor(dc, INPUT);
            GetStockObject(DC_BRUSH) as isize
        }
        WM_SIZE => {
            State::layout(ptr, h);
            0
        }
        WM_MOUSEWHEEL => {
            let step = ((wp >> 16) as i16 as i32) / 120;
            (*ptr).offset -= step * (*ptr).px(66);
            State::layout(ptr, h);
            0
        }
        WM_LBUTTONDOWN | WM_MOUSEMOVE => {
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(h, &mut rc);
            let s = &mut *ptr;
            let max = s.extent() - rc.bottom;
            let x = lp as i16 as i32;
            let y = (lp >> 16) as i16 as i32;
            if max > 0
                && rc.bottom > 0
                && ((msg == WM_LBUTTONDOWN && x >= rc.right - s.px(13)) || s.dragging)
            {
                let thumb = (rc.bottom * rc.bottom / s.extent()).max(s.px(20));
                let travel = (rc.bottom - thumb).max(1);
                s.offset = ((i64::from(y - thumb / 2) * i64::from(max)) / i64::from(travel))
                    .clamp(0, i64::from(max)) as i32;
                if msg == WM_LBUTTONDOWN {
                    s.dragging = true;
                    SetCapture(h);
                }
                State::layout(ptr, h);
                0
            } else {
                DefWindowProcW(h, msg, wp, lp)
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            (*ptr).dragging = false;
            if msg == WM_LBUTTONUP && GetCapture() == h {
                ReleaseCapture();
            }
            0
        }
        WM_DRAWITEM if lp != 0 => {
            let d = &*(lp as *const DRAWITEMSTRUCT);
            let id = d.CtlID as usize;
            if id >= 2000 && (id - 2000) % 3 == 0 {
                if let Some(w) = (&(*ptr).rows).get((id - 2000) / 3) {
                    fill(d.hDC, d.rcItem, if w.row.enabled { PICKED } else { PAPER });
                    let mut r = d.rcItem;
                    r.left += 2;
                    r.top += 2;
                    r.right -= 2;
                    r.bottom -= 2;
                    fill(d.hDC, r, if w.row.enabled { RED } else { RULE });
                    if w.row.enabled {
                        label(d.hDC, "✓", r, 0xE7F6FF, DT_CENTER);
                    } else {
                        r.left += 1;
                        r.right -= 1;
                        r.top += 1;
                        r.bottom -= 1;
                        fill(d.hDC, r, INPUT);
                    }
                    if d.itemState & ODS_FOCUS != 0 {
                        DrawFocusRect(d.hDC, &d.rcItem);
                    }
                    return 1;
                }
            }
            0
        }
        WM_COMMAND => {
            let id = (wp & 65535) as usize;
            if id < 2000 {
                return 0;
            }
            let index = (id - 2000) / 3;
            let field = (id - 2000) % 3;
            let notice = (wp >> 16) as u32;
            if field == 0 && notice == BN_CLICKED as u32 {
                if let Some(w) = (&mut (*ptr).rows).get_mut(index) {
                    w.row.enabled = !w.row.enabled;
                    InvalidateRect(w.check, null(), 0);
                }
                InvalidateRect(h, null(), 0);
            }
            if (field == 0 && notice == BN_SETFOCUS as u32)
                || (field != 0 && notice == EN_SETFOCUS as u32)
            {
                let mut rc: RECT = std::mem::zeroed();
                GetClientRect(h, &mut rc);
                let y = (*ptr).px(25 + 33 * index as i32);
                let off = (*ptr).offset;
                if y < off {
                    (*ptr).offset = y;
                    State::layout(ptr, h);
                } else if y + (*ptr).px(33) > off + rc.bottom {
                    (*ptr).offset = y + (*ptr).px(33) - rc.bottom;
                    State::layout(ptr, h);
                }
            }
            if (*ptr).ready
                && ((field == 0 && notice == BN_CLICKED as u32)
                    || (field != 0 && notice == EN_CHANGE as u32))
            {
                PostMessageW((*ptr).root, CHANGED, h as usize, 0);
            }
            0
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            DefWindowProcW(h, msg, wp, lp)
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
impl Grid {
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
    pub fn checked(&self) -> usize {
        unsafe {
            self.state()
                .map_or(0, |s| s.rows.iter().filter(|r| r.row.enabled).count())
        }
    }
    pub fn len(&self) -> usize {
        unsafe { self.state().map_or(0, |s| s.rows.len()) }
    }
    unsafe fn state(&self) -> Option<&State> {
        (GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *const State).as_ref()
    }
    pub fn new(
        parent: HWND,
        font: HFONT,
        dpi: f64,
        rect: RECT,
        rows: &[Row],
    ) -> Result<Self, String> {
        if !dpi.is_finite()
            || dpi <= 0.0
            || rows.len() > 400
            || rect.right <= rect.left
            || rect.bottom <= rect.top
        {
            return Err("Invalid filter grid layout".into());
        }
        unsafe {
            let class = wide(CLASS);
            let module = GetModuleHandleW(null());
            let spec = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: module,
                lpszClassName: class.as_ptr(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                ..std::mem::zeroed()
            };
            if RegisterClassW(&spec) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err("Could not register price filters".into());
            }
            let h = CreateWindowExW(
                WS_EX_CONTROLPARENT,
                class.as_ptr(),
                wide("Price filters").as_ptr(),
                WS_VISIBLE | WS_CHILD | WS_CLIPCHILDREN,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                parent,
                null_mut(),
                module,
                null(),
            );
            if h.is_null() {
                return Err("Could not create price filters".into());
            }
            let grid = Self { hwnd: h };
            let p = Box::into_raw(Box::new(State {
                root: parent,
                font,
                dpi,
                offset: 0,
                rows: Vec::new(),
                ready: false,
                dragging: false,
            }));
            SetWindowLongPtrW(h, GWLP_USERDATA, p as isize);
            for (i, row) in rows.iter().enumerate() {
                let create = |class: &str, title: &str, id: usize, style: u32| {
                    let w = CreateWindowExW(
                        0,
                        wide(class).as_ptr(),
                        wide(title).as_ptr(),
                        WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                        0,
                        0,
                        0,
                        0,
                        h,
                        id as HMENU,
                        module,
                        null(),
                    );
                    if !w.is_null() {
                        SendMessageW(w, WM_SETFONT, font as usize, 0);
                    }
                    w
                };
                let base = 2000 + 3 * i;
                let check = create(
                    "BUTTON",
                    &row.caption,
                    base,
                    BS_OWNERDRAW as u32 | BS_NOTIFY as u32,
                );
                let low = create(
                    "EDIT",
                    &row.min.map(|x| x.to_string()).unwrap_or_default(),
                    base + 1,
                    ES_AUTOHSCROLL as u32 | WS_BORDER,
                );
                let high = create(
                    "EDIT",
                    &row.max.map(|x| x.to_string()).unwrap_or_default(),
                    base + 2,
                    ES_AUTOHSCROLL as u32 | WS_BORDER,
                );
                if check.is_null() || low.is_null() || high.is_null() {
                    return Err("Could not create modifier controls".into());
                }
                SendMessageW(low, EM_SETLIMITTEXT, 32, 0);
                SendMessageW(high, EM_SETLIMITTEXT, 32, 0);
                (*p).rows.push(Widgets {
                    row: row.clone(),
                    check,
                    low,
                    high,
                });
            }
            State::layout(p, h);
            (*p).ready = true;
            Ok(grid)
        }
    }
    pub fn selection(&self) -> Result<Vec<Value>, String> {
        unsafe {
            let s = self.state().ok_or("Price filters are unavailable")?;
            s.rows
                .iter()
                .filter(|w| w.row.enabled)
                .map(|w| {
                    let lo = number(&read(w.low))
                        .map_err(|_| format!("Invalid minimum: {}", w.row.caption))?;
                    let hi = number(&read(w.high))
                        .map_err(|_| format!("Invalid maximum: {}", w.row.caption))?;
                    if matches!((lo,hi),(Some(a),Some(b)) if a>b) {
                        return Err(format!("Minimum exceeds maximum: {}", w.row.caption));
                    }
                    Ok(json!({"Id":w.row.id,"Min":lo,"Max":hi}))
                })
                .collect()
        }
    }
    pub fn apply(&self, index: usize, enabled: bool, min: &str, max: &str) -> bool {
        unsafe {
            let Some((check, lo, hi, current)) = self
                .state()
                .and_then(|s| s.rows.get(index))
                .map(|w| (w.check, w.low, w.high, w.row.enabled))
            else {
                return false;
            };
            SetWindowTextW(lo, wide(min).as_ptr());
            SetWindowTextW(hi, wide(max).as_ptr());
            if current != enabled {
                SendMessageW(check, BM_CLICK, 0, 0);
            }
            true
        }
    }
}
impl Drop for Grid {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.hwnd) != 0 {
                DestroyWindow(self.hwnd);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_are_optional_signed_and_finite() {
        assert_eq!(number(""), Ok(None));
        assert_eq!(number("-1,2"), Ok(Some(-1.2)));
        assert!(number("NaN").is_err());
        assert!(number("1000000001").is_err());
    }
}
