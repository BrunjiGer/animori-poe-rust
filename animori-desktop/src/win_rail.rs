#![allow(unsafe_op_in_unsafe_fn)]
//! Evaluate's right-hand range column. Visual ordering is supplied by the
//! main column, while edits address stable filter indices rather than rows.
use super::*;

const PAIRS: usize = 22;
const FIRST: i32 = 3900;
const RAIL_LEFT: i32 = crate::compact_price::WIDTH;
const WIDTH: i32 = 58;
const MARGIN: i32 = 5;

#[derive(Clone, Copy)]
struct CellBinding {
    edit: HWND,
    filter: usize,
    selected: bool,
}

thread_local! {
    static BINDINGS: RefCell<[Option<CellBinding>; PAIRS * 2]> =
        const { RefCell::new([None; PAIRS * 2]) };
}

pub(super) fn visible_ids() -> impl Iterator<Item=i32> {FIRST..FIRST+2*PAIRS as i32}
pub(super) fn id_in_rail(id: i32) -> bool {
    (FIRST..FIRST + (PAIRS * 2) as i32).contains(&id)
}

pub(super) unsafe fn rail_colors(h: HWND) -> (u32, u32) {
    let id = GetDlgCtrlID(h);
    let selected = id_in_rail(id)
        && BINDINGS.with(|cells| {
            cells.borrow()[(id - FIRST) as usize].is_some_and(|c| c.edit == h && c.selected)
        });
    if selected {
        (0xf5e8d1, 0x382724)
    } else {
        (0xc4b1a5, 0x292322)
    }
}

impl App {
    pub(super) unsafe fn build_rail(&mut self) {
        BINDINGS.with(|cells| cells.borrow_mut().fill(None));
        for n in 0..PAIRS * 2 {
            let edit = self.control(
                "EDIT",
                "",
                FIRST + n as i32,
                WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                0,
                WIDTH,
                18,
            );
            SendMessageW(edit, EM_SETLIMITTEXT, 32, 0);
            let margin = self.sp(4).max(2) as LPARAM;
            SendMessageW(
                edit,
                EM_SETMARGINS,
                (EC_LEFTMARGIN | EC_RIGHTMARGIN) as WPARAM,
                margin | (margin << 16),
            );
            SetWindowSubclass(edit, Some(rail_edit_proc), 819, self.sp(4).max(2) as usize);
            ShowWindow(edit, SW_HIDE);
        }
    }

    pub(super) unsafe fn layout_rail(&self, slots: &[(usize, i32)], visible: bool) {
        let mut candidates = slots.iter().copied().filter(|&(index, _)| {
            Some(index) != self.range_edit
                && self
                    .filters
                    .get(index)
                    .is_some_and(|filter| filter.roll.is_some())
        });
        for slot in 0..PAIRS {
            let binding = if visible { candidates.next() } else { None };
            for edge in 0..2 {
                let n = slot * 2 + edge;
                let edit = GetDlgItem(self.root, FIRST + n as i32);
                if edit.is_null() {
                    continue;
                }
                if let Some((index, y)) = binding {
                    let f = &self.filters[index];
                    // An inactive exact candidate presents a suggested minimum
                    // with an empty upper placeholder; values are committed only
                    // when the user selects a row or edits either range.
                    let value = if edge == 0 { &f.low } else if !f.enabled && f.low==f.high {
                        ""
                    } else { &f.high };
                    BINDINGS.with(|cells| {
                        cells.borrow_mut()[n] = Some(CellBinding {
                            edit,
                            filter: index,
                            selected: f.enabled,
                        })
                    });
                    MoveWindow(edit, self.sp(RAIL_LEFT+MARGIN+edge as i32*63),
                        y+self.sp(1),self.sp(WIDTH),self.sp(18),1);
                    if window_text(edit) != *value {
                        show(edit, value);
                    }
                    ShowWindow(edit, SW_SHOWNA);
                } else {
                    BINDINGS.with(|cells| cells.borrow_mut()[n] = None);
                    ShowWindow(edit, SW_HIDE);
                }
            }
        }
    }

    pub(super) unsafe fn rail_input(&mut self, id: i32, notice: usize) {
        if !matches!(self.mode, Mode::Price) || !id_in_rail(id) || notice != EN_CHANGE as usize {
            return;
        }
        let n = (id - FIRST) as usize;
        let Some(binding) = BINDINGS.with(|cells| cells.borrow()[n]) else {
            return;
        };
        if GetDlgItem(self.root, id) != binding.edit
            || GetWindowLongW(binding.edit, GWL_STYLE) as u32 & WS_VISIBLE == 0
        {
            return;
        }
        let next = window_text(binding.edit);
        let Some(f) = self.filters.get_mut(binding.filter) else {
            return;
        };
        let val = if n % 2 == 0 { &mut f.low } else { &mut f.high };
        if *val == next {
            return;
        }
        *val = next;
        f.enabled = true;
        let replaced = self.note_manual_filter(binding.filter);
        BINDINGS.with(|cells| {
            for i in [n & !1, n | 1] {
                let mut models = cells.borrow_mut();
                if let Some(model) = &mut models[i] {
                    model.selected = true;
                    InvalidateRect(model.edit, null(), 1);
                }
            }
        });
        self.update_filter_count();
        self.invalidate();
        if replaced { show(self.c.no_offers,"Your explicit Life filter replaces the preset Total Life."); }
    }
}

// Preserve the OS edit control, including typing, caret, selection, clipboard,
// IME and accessibility. Only the thin frame and unfocused empty cue are inked.
unsafe extern "system" fn rail_edit_proc(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    inset: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(rail_edit_proc), id);
    }
    let out = DefSubclassProc(h, msg, wp, lp);
    match msg {
        WM_PAINT => {
            let dc = GetDC(h);
            if !dc.is_null() {
                decorate_edit(h, dc, inset as i32);
                ReleaseDC(h, dc);
            }
        }
        WM_PRINTCLIENT if wp != 0 => decorate_edit(h, wp as HDC, inset as i32),
        WM_SETFOCUS | WM_KILLFOCUS | WM_SETTEXT => {
            InvalidateRect(h, null(), 0);
        }
        _ => {}
    }
    out
}

unsafe fn decorate_edit(h: HWND, dc: HDC, inset: i32) {
    let mut rect: RECT = std::mem::zeroed();
    GetClientRect(h, &mut rect);
    if rect.right <= inset || rect.bottom < 4 {
        return;
    }
    let focused = GetFocus() == h;
    let pen = CreatePen(
        PS_SOLID,
        1,
        desk::rgb(if focused { 0xa89560 } else { 0x736c55 }),
    );
    if !pen.is_null() {
        let prev_pen = SelectObject(dc, pen as HGDIOBJ);
        let prev_brush = SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
        RoundRect(dc, 0, 0, rect.right, rect.bottom, inset * 2, inset * 2);
        SelectObject(dc, prev_brush);
        SelectObject(dc, prev_pen);
        DeleteObject(pen as HGDIOBJ);
    }
    if !focused && GetWindowTextLengthW(h) == 0 {
        let limit = if (GetDlgCtrlID(h) - FIRST) % 2 == 0 {
            "min"
        } else {
            "max"
        };
        let font = SendMessageW(h, WM_GETFONT, 0, 0) as HGDIOBJ;
        let save = SaveDC(dc);
        if !font.is_null() {
            SelectObject(dc, font);
        }
        SetBkMode(dc, TRANSPARENT as i32);
        let (_, bg) = rail_colors(h);
        SetTextColor(
            dc,
            desk::rgb(if bg == 0x2a2924 { 0x948d7e } else { 0xb4b3ab }),
        );
        rect.left += inset;
        rect.right -= inset;
        DrawTextW(
            dc,
            w(limit).as_ptr(),
            limit.len() as i32,
            &mut rect,
            DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        if save != 0 {
            RestoreDC(dc, save);
        }
    }
}
