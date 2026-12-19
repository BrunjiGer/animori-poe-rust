#![allow(unsafe_op_in_unsafe_fn)]
// The game-size label layer remains entirely click-through. Each interactive
// rectangle has a tiny owned, non-activating HWND. No input is forwarded.
use super::*;
use crate::runeshape::{Action, Hint};
const INK: u32 = 0x221a1d;
const PAPER: u32 = 0xd1e7f4;
const RED: u32 = 0x2b209e;
const PALE: u32 = 0xc2dac5;
const GREY: u32 = 0x393239;
#[derive(Clone)]
struct Tile {
    r: Rect,
    label: String,
    fill: u32,
    color: u32,
    size: i32,
    action: Option<Action>,
    check: Option<bool>,
}
fn tile(x: i32, y: i32, w: i32, h: i32, label: &str, fill: u32, color: u32, size: i32) -> Tile {
    Tile {
        r: Rect { x, y, w, h },
        label: label.into(),
        fill,
        color,
        size,
        action: None,
        check: None,
    }
}
impl Tile {
    fn link(mut self, action: Action) -> Self {
        self.action = Some(action);
        self
    }
    fn rect(&self) -> RECT {
        RECT {
            left: self.r.x,
            top: self.r.y,
            right: self.r.x + self.r.w,
            bottom: self.r.y + self.r.h,
        }
    }
}
fn layout(frame: Frame, hints: &[Hint]) -> Vec<Tile> {
    let mut tiles = vec![];
    let Some(head) = hints.first() else {
        return tiles;
    };
    let (ox, oy) = frame.origin;
    let strip = head.strip.as_ref();
    let scale = (head.area.h / 3).clamp(12, 21);
    for (i, h) in hints.iter().enumerate() {
        let a = h.area;
        let height = (a.h / 3).clamp(9, 22);
        let top = a.y - oy + (a.h - 3 * height) / 2;
        let mut x = a.x - ox;
        let mut width = a.w.min(frame.width - x).min(height * 21);
        let mut dense = false;
        let after = h.end - ox + height * 3;
        let before = h.begin - ox - height * 3;
        // Prefer adjacent margin on an actual wide viewport. Compact PNG
        // crops retain the reward name if the native text must be covered.
        if width < height * 17 {
            if frame.width - after >= height * 17 {
                x = after;
                width = (frame.width - after).min(height * 22);
            } else if before >= height * 17 {
                width = before.min(height * 22);
                x = before - width;
            } else if width < height * 13 {
                width = (h.end - ox - x - 4).min(frame.width - x);
                dense = true;
            }
        }
        if width < 85 || x < 0 || top < 0 || top + height * 3 > frame.height {
            continue;
        }
        let checked = strip.is_some_and(|s| s.selected == Some(i));
        let locked = strip.is_some_and(|s| s.locked);
        let active = strip.is_some_and(|s| s.inspect == Some(i));
        let bg = if checked { RED } else { INK };
        let side = (height * 2).clamp(19, 34);
        let hazard = if h.critical {
            (height * 3).max(37)
        } else {
            side
        };
        let mut select = tile(
            x,
            top,
            side,
            height * 3,
            "",
            if checked { RED } else { GREY },
            PAPER,
            height,
        );
        if h.selectable {
            select.check = Some(checked);
            select.action = Some(Action::Pick(i));
            if locked && !checked {
                select.color = 0x817871;
            }
        } else {
            select.label = "-".into()
        }
        tiles.push(select);
        let left = x + side;
        let span = width - side - hazard;
        let size = (height * 9 / 10).clamp(10, 17);
        let cost = if dense {
            format!("{}    /    {}", h.reward, h.price)
        } else {
            h.price.clone()
        };
        let first = &h.carry;
        tiles.push(tile(
            left,
            top,
            span,
            height,
            &first,
            if h.best { RED } else { bg },
            PAPER,
            size,
        ));
        tiles.push(tile(
            left,
            top + height,
            span,
            height,
            &h.note,
            0x2d2728,
            PALE,
            size - 1,
        ));
        tiles.push(tile(
            left,
            top + 2 * height,
            span,
            height,
            &cost,
            INK,
            0xb4c4d5,
            size - 1,
        ));
        let mut detail = tile(
            left + span,
            top,
            hazard,
            height * 3,
            if active { "Close" } else { h.alert },
            if h.critical { 0x2516ad } else { GREY },
            if h.critical { 0xffffff } else { 0x8ac8ff },
            size,
        );
        if strip.is_some() {
            detail.action = Some(Action::Inspect(i))
        }
        tiles.push(detail);
    }
    let Some(v) = strip else { return tiles };
    let width = (head.end - head.begin)
        .max(320)
        .min(frame.width - 4)
        .min(790);
    if width < 210 {
        return tiles;
    }
    let left = (head.begin - ox).clamp(2, frame.width - width - 2);
    let first = head.area.y - oy;
    let last = hints.last().unwrap().area;
    let end = last.y - oy + last.h;
    let below = frame.height - end - 8;
    let above = first - 9;
    let lines = v.detail.lines().chain(v.status.lines()).collect::<Vec<_>>();
    let units = (if v.buttons.is_empty() { 2 } else { 4 }) + lines.len() as i32;
    let line = ((below.max(above) - 2) / units).clamp(9, scale + 2);
    let total = line * units;
    let y = if above >= total {
        first - total - 7
    } else if below >= total {
        end + 6
    } else {
        2
    };
    if y + total > frame.height || y + total > first && y < end {
        return tiles;
    }
    let bar = width / 6;
    let size = (line * 9 / 10).clamp(10, 18);
    let mut yy = y;
    for (tag, value, color) in [("HELD", &v.held, PAPER), ("IF TAKEN", &v.forecast, PALE)] {
        tiles.push(tile(
            left,
            yy,
            bar,
            line,
            tag,
            if tag == "HELD" { RED } else { GREY },
            PAPER,
            size - 1,
        ));
        tiles.push(tile(
            left + bar,
            yy,
            width - bar,
            line,
            value,
            INK,
            color,
            size,
        ));
        yy += line;
    }
    for text in lines {
        tiles.push(tile(left, yy, width, line, text, 0x251f2d, 0x9dcaff, size));
        yy += line;
    }
    if v.buttons.is_empty() {
        return tiles;
    }
    let room = if v.buttons.len() > 4 || !v.status.is_empty() {
        0
    } else {
        if v.buttons.len() <= 2 {
            width * 2 / 3
        } else {
            width / 3
        }
    };
    if room > 0 {
        let title = if v.locked {
            "Confirmed / Undo to edit".into()
        } else if v.selected.is_some() {
            "Confirm after completion".into()
        } else {
            format!("Steps  {}   /   Tick to plan", v.steps)
        };
        tiles.push(tile(
            left,
            yy,
            room,
            2 * line,
            &title,
            INK,
            0xb6afbd,
            size - 1,
        ));
    }
    let weighted = |t: &str| (t.len() + 3).clamp(9, 28) as i32;
    let sum: i32 = v.buttons.iter().map(|(t, _)| weighted(t)).sum();
    let mut offset = 0;
    for (title, act) in &v.buttons {
        let x = left + room + offset * (width - room) / sum;
        offset += weighted(title);
        let w = left + room + offset * (width - room) / sum - x;
        tiles.push(
            tile(
                x + 1,
                yy,
                w - 1,
                line * 2,
                title,
                if matches!(act, Action::Done | Action::First | Action::Second) {
                    RED
                } else {
                    GREY
                },
                PAPER,
                size - 2,
            )
            .link(*act),
        );
    }
    tiles
}
unsafe fn draw_tile(dc: HDC, t: &Tile, local: bool) {
    let brush = GetStockObject(DC_BRUSH) as HBRUSH;
    let mut r = t.rect();
    if local {
        r = RECT {
            left: 0,
            top: 0,
            right: t.r.w,
            bottom: t.r.h,
        }
    }
    SetDCBrushColor(dc, t.fill);
    FillRect(dc, &r, brush);
    if let Some(checked) = t.check {
        let w = (t.r.w - 8).clamp(12, 21);
        let x = r.left + (t.r.w - w) / 2;
        let y = r.top + (t.r.h - w) / 2;
        SetDCBrushColor(dc, t.color);
        FrameRect(
            dc,
            &RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + w,
            },
            brush,
        );
        if checked {
            let pen = CreatePen(PS_SOLID, 2, PAPER);
            let old = SelectObject(dc, pen);
            MoveToEx(dc, x + 3, y + w / 2, null_mut());
            LineTo(dc, x + w / 2, y + w - 4);
            LineTo(dc, x + w - 3, y + 3);
            SelectObject(dc, old);
            DeleteObject(pen);
        }
        return;
    }
    SetTextColor(dc, t.color);
    SetBkMode(dc, TRANSPARENT as i32);
    let txt = w(&t.label);
    let mut f = compact_font(1., t.size);
    let old = SelectObject(dc, f);
    let mut extent: SIZE = std::mem::zeroed();
    GetTextExtentPoint32W(dc, txt.as_ptr(), txt.len() as i32 - 1, &mut extent);
    if extent.cx > t.r.w - 10 && t.size > 9 {
        SelectObject(dc, old);
        DeleteObject(f);
        f = compact_font(1., (t.size * (t.r.w - 10) / extent.cx).max(9));
        SelectObject(dc, f);
    }
    DrawTextW(
        dc,
        txt.as_ptr(),
        -1,
        &mut r,
        DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    SelectObject(dc, old);
    DeleteObject(f);
}
pub(super) unsafe fn paint(dc: HDC, frame: Frame, hints: &[Hint]) {
    let state = SaveDC(dc);
    let brush = GetStockObject(DC_BRUSH) as HBRUSH;
    for h in hints {
        for r in std::iter::once(h.rune).chain(h.second) {
            let x = r.x - frame.origin.0;
            let y = r.y - frame.origin.1;
            for (d, color) in [(0, INK), (1, 0x3641d3)] {
                SetDCBrushColor(dc, color);
                FrameRect(
                    dc,
                    &RECT {
                        left: x + d,
                        top: y + d,
                        right: x + r.w - d,
                        bottom: y + r.h - d,
                    },
                    brush,
                );
            }
        }
    }
    for t in layout(frame, hints) {
        draw_tile(dc, &t, false)
    }
    RestoreDC(dc, state);
}

struct Button {
    hwnd: HWND,
    tile: Tile,
}
#[derive(Default)]
struct Buttons {
    ticket: usize,
    root: HWND,
    owner: HWND,
    entries: Vec<Button>,
    pressed: HWND,
}
thread_local! { static BAR:RefCell<Buttons>=RefCell::new(Buttons::default()); }
pub(super) unsafe fn release() {
    let old = BAR.with(|b| std::mem::take(&mut *b.borrow_mut()));
    for e in old.entries {
        DestroyWindow(e.hwnd);
    }
}
pub(crate) fn interactive() -> bool {
    BAR.with(|b| b.try_borrow().is_ok_and(|b| !b.entries.is_empty()))
}
pub(crate) unsafe fn owns_point(p: POINT) -> bool {
    BAR.with(|b| {
        b.try_borrow().is_ok_and(|b| {
            !b.entries.is_empty() && {
                let w = WindowFromPoint(p);
                b.entries.iter().any(|e| e.hwnd == w)
            }
        })
    })
}
pub(crate) fn action(ticket: usize, hwnd: HWND) -> Option<Action> {
    BAR.with(|b| {
        let b = b.try_borrow().ok()?;
        if ticket != b.ticket {
            return None;
        }
        b.entries.iter().find(|e| e.hwnd == hwnd)?.tile.action
    })
}
unsafe extern "system" fn button_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        WM_NCHITTEST => HTCLIENT as isize,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            if !dc.is_null() {
                BAR.with(|b| {
                    if let Ok(b) = b.try_borrow()
                        && let Some(e) = b.entries.iter().find(|e| e.hwnd == hwnd)
                    {
                        draw_tile(dc, &e.tile, true)
                    }
                });
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_LBUTTONDOWN => {
            BAR.with(|b| {
                if let Ok(mut b) = b.try_borrow_mut() {
                    b.pressed = hwnd
                }
            });
            0
        }
        WM_LBUTTONUP => {
            BAR.with(|b| {
                if let Ok(mut b) = b.try_borrow_mut()
                    && std::mem::take(&mut b.pressed) == hwnd
                    && b.entries.iter().any(|e| e.hwnd == hwnd)
                    && IsWindowVisible(b.owner) != 0
                {
                    PostMessageW(b.root, crate::win::RECIPE_CLICK, b.ticket, hwnd as isize);
                }
            });
            0
        }
        WM_CANCELMODE => {
            BAR.with(|b| {
                if let Ok(mut b) = b.try_borrow_mut() {
                    b.pressed = null_mut()
                }
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
pub(crate) unsafe fn bind(root: HWND, ticket: usize) -> bool {
    release();
    let Some((owner, frame, buttons)) = SCENE.with(|s| {
        let s = s.try_borrow().ok()?;
        let s = s.as_ref()?;
        let rows = &s.header.as_ref()?.recipes;
        if rows.is_empty() {
            return None;
        }
        Some((s.hwnd, s.frame, layout(s.frame, rows)))
    }) else {
        return true;
    };
    let class = w("AnimoriRecipeAction");
    let module = GetModuleHandleW(null());
    let spec = WNDCLASSW {
        lpfnWndProc: Some(button_proc),
        hInstance: module,
        lpszClassName: class.as_ptr(),
        ..std::mem::zeroed()
    };
    if RegisterClassW(&spec) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
        return false;
    }
    BAR.with(|b| {
        *b.borrow_mut() = Buttons {
            ticket,
            root,
            owner,
            ..Default::default()
        }
    });
    for t in buttons.into_iter().filter(|t| t.action.is_some()) {
        let r = t.r;
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            class.as_ptr(),
            null(),
            WS_POPUP,
            frame.origin.0 + r.x,
            frame.origin.1 + r.y,
            r.w,
            r.h,
            owner,
            null_mut(),
            module,
            null(),
        );
        if h.is_null() {
            release();
            return false;
        }
        BAR.with(|b| b.borrow_mut().entries.push(Button { hwnd: h, tile: t }));
        if SetWindowPos(
            h,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        ) == 0
            || IsWindowVisible(h) == 0
        {
            release();
            return false;
        }
    }
    true
}
pub(super) unsafe fn rebind() -> bool {
    let (root, ticket) = BAR.with(|s| {
        let b = s.borrow();
        (b.root, b.ticket)
    });
    root.is_null() || bind(root, ticket)
}
