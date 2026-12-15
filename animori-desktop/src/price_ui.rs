//! Win32 adaptation of the existing Ink Price Check panels.
//! Shares the dark surface, crimson accent, ivory text and left item column.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::{evaluate::SortBy, market::Listing};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::*,
    UI::{Controls::*, WindowsAndMessaging::*},
};

pub(super) fn rgb(t: u32) -> u32 {
    ((t & 0xff0000) >> 16) | (t & 0x00ff00) | ((t & 0x0000ff) << 16)
}
// One output row per provider offer. Long mods live in the independent
// scrollable inspector, so opening one cannot change the table's geometry.
pub const CARD_H: i32 = crate::compact_price::OFFER_H;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OfferRow {
    pub offer: usize,
}
impl OfferRow {
    pub fn height(self) -> i32 {
        CARD_H
    }
}
pub fn offer_rows(offers: &[Listing]) -> Vec<OfferRow> {
    (0..offers.len()).map(|offer| OfferRow { offer }).collect()
}
pub const OFFER_ID: i32 = 250;
const RULE: u32 = 0x634047;
const INK: u32 = 0xf8ead6;
const SUB: u32 = 0xc6ac9a;
const GOLD: u32 = 0xeac184;
pub unsafe fn fill(dc: HDC, rc: RECT, color: u32) {
    let brush = GetStockObject(DC_BRUSH) as HBRUSH;
    let old = SetDCBrushColor(dc, rgb(color));
    FillRect(dc, &rc, brush);
    SetDCBrushColor(dc, old);
}
unsafe fn text(dc: HDC, s: &str, mut r: RECT, color: u32, flags: u32) {
    if s.is_empty() {
        return;
    }
    let chars: Vec<_> = s.encode_utf16().collect();
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, rgb(color));
    DrawTextW(
        dc,
        chars.as_ptr(),
        chars.len() as i32,
        &mut r,
        flags | DT_NOPREFIX,
    );
}
unsafe fn inset(r: RECT, left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left: r.left + left,
        top: r.top + top,
        right: r.right - right,
        bottom: r.bottom - bottom,
    }
}
pub unsafe fn button(d: &DRAWITEMSTRUCT, title: &str, font: HFONT, back: u32) {
    let dc = d.hDC;
    let outer = d.rcItem;
    fill(dc, outer, RULE);
    let focused = d.itemState & ODS_FOCUS != 0;
    let fg = if d.itemState & ODS_DISABLED != 0 {
        SUB
    } else {
        INK
    };
    let rect = inset(outer, 1, 1, 1, 1);
    fill(dc, rect, back);
    let before = SelectObject(dc, font as HGDIOBJ);
    text(
        dc,
        title,
        rect,
        fg,
        DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS,
    );
    if focused {
        DrawFocusRect(dc, &inset(rect, 3, 3, 3, 3));
    }
    SelectObject(dc, before);
}
pub unsafe fn polygon(dc: HDC, points: &[(i32, i32)], color: u32) {
    use windows_sys::Win32::Foundation::POINT;
    let pts: Vec<_> = points.iter().map(|&(x, y)| POINT { x, y }).collect();
    let old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
    let old_color = SetDCBrushColor(dc, rgb(color));
    Polygon(dc, pts.as_ptr(), pts.len() as i32);
    SetDCBrushColor(dc, old_color);
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
}

pub unsafe fn editorial_font(px: i32, weight: i32, face: &str, italic: bool) -> HFONT {
    let wide: Vec<_> = face.encode_utf16().chain([0]).collect();
    CreateFontW(
        -px,
        0,
        0,
        0,
        weight,
        italic as u32,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        wide.as_ptr(),
    )
}

pub unsafe fn editorial_button(d: &DRAWITEMSTRUCT, title: &str, base: u32, dpi: f64) {
    use crate::compact_price as layout;
    let r = d.rcItem;
    let p = |x: i32| (x as f64 * dpi).round() as i32;
    let (l, t, z, b) = (r.left, r.top, r.right, r.bottom);
    fill(d.hDC, r, layout::NIGHT);
    polygon(d.hDC, &[(l + p(5), t), (z, t), (z - p(6), b), (l, b)], base);
    fill(
        d.hDC,
        RECT {
            left: l + p(7),
            top: t + p(2),
            right: z - p(4),
            bottom: t + p(3),
        },
        0xcf6769,
    );
    let font = editorial_font(p(13), FW_BOLD as i32, "Segoe UI", true);
    let old = SelectObject(d.hDC, font as HGDIOBJ);
    text(
        d.hDC,
        title,
        inset(r, p(9), 0, p(9), 0),
        INK,
        DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS,
    );
    SelectObject(d.hDC, old);
    DeleteObject(font);
    if d.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(d.hDC, &inset(r, p(9), p(5), p(9), p(4)));
    }
}

pub unsafe fn quiet_button(
    d: &DRAWITEMSTRUCT,
    title: &str,
    background: u32,
    dpi: f64,
    compact: bool,
) {
    let p = |x: i32| (x as f64 * dpi).round() as i32;
    let rect = d.rcItem;
    fill(d.hDC, rect, background);
    let font = editorial_font(
        p(if compact { 11 } else { 12 }),
        if compact { FW_NORMAL } else { FW_BOLD } as i32,
        "Segoe UI",
        !compact,
    );
    let old = SelectObject(d.hDC, font as HGDIOBJ);
    text(
        d.hDC,
        title,
        inset(rect, p(1), 0, p(1), 0),
        if compact { SUB } else { GOLD },
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | if compact { DT_CENTER } else { DT_LEFT },
    );
    SelectObject(d.hDC, old);
    DeleteObject(font);
    if d.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(d.hDC, &inset(rect, 1, 1, 1, 1));
    }
}

fn offer_bands(left: i32, right: i32) -> [i32; 6] {
    let width = (right - left).max(1);
    [0, 120, 164, 224, 327, 400].map(|v| left + width * v / 400)
}
const LEDGER: u32 = 0xeedfc8;
const LEDGER_LINE: u32 = 0xbca892;
const LEDGER_TINT: u32 = 0x342621;
const LEDGER_INK: u32 = 0x281d19;
const MOD_PANEL: u32 = LEDGER;
pub(super) const ITEM_SELECTION: u32 = 0xd2bbab;
pub(super) const ITEM_SELECTION_EDIT: u32 = 0xc5a993;
pub(super) const ITEM_INK: u32 = 0x332822;
pub(super) const ITEM_QUIET: u32 = 0x645449;
pub(super) const ITEM_MARK: u32 = 0x523e35;
const ROW_TEXT: u32 = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;

fn band(g: &[i32; 6], i: usize, r: RECT, p: impl Fn(i32) -> i32) -> RECT {
    RECT {
        left: g[i] + p(if i == 0 { 28 } else { 2 }),
        right: g[i + 1] - p(if i == 4 { 15 } else { 2 }),
        ..r
    }
}
pub unsafe fn headings(
    d: &DRAWITEMSTRUCT,
    _font: HFONT,
    dpi: f64,
    descending: bool,
    order: SortBy,
    metric: SortBy,
) {
    let r = d.rcItem;
    let p = |n: i32| (n as f64 * dpi).round() as i32;
    fill(d.hDC, r, LEDGER);
    fill(
        d.hDC,
        RECT {
            top: r.bottom - 1,
            ..r
        },
        LEDGER_LINE,
    );
    let g = offer_bands(r.left, r.right);
    let font = editorial_font(p(12), FW_SEMIBOLD as i32, "Segoe UI", false);
    let old = SelectObject(d.hDC, font);
    let header = |key: SortBy, label: &str| {
        if order == key {
            format!(
                "{} {label}",
                if descending { "\u{2193}" } else { "\u{2191}" }
            )
        } else {
            label.to_owned()
        }
    };
    let aux = if metric == SortBy::Dps {
        header(SortBy::Dps, "DPS")
    } else if metric == SortBy::GemLevel {
        "Skt".to_string()
    } else {
        header(SortBy::Quality, "Q%")
    };
    for (i, label) in [
        header(SortBy::Price, "Price"),
        if metric == SortBy::Dps {
            header(SortBy::Level, "rLvL")
        } else {
            header(metric, metric.label())
        },
        aux,
        "Account".into(),
        header(SortBy::Listed, "Listed"),
    ]
    .iter()
    .enumerate()
    {
        text(
            d.hDC,
            label,
            band(&g, i, r, p),
            LEDGER_INK,
            ROW_TEXT
                | if i == 4 {
                    DT_RIGHT
                } else if i == 3 {
                    DT_LEFT
                } else {
                    DT_CENTER
                },
        );
    }
    SelectObject(d.hDC, old);
    DeleteObject(font);
}

fn compact_currency(v: &str) -> &str {
    match v {
        "chaos" => "c",
        "divine" => "div",
        "exalted" => "ex",
        "mirror" => "mirror",
        _ => v,
    }
}

pub unsafe fn card(
    d: &DRAWITEMSTRUCT,
    row: Option<&Listing>,
    open: bool,
    index: usize,
    _font: HFONT,
    dpi: f64,
    metric: SortBy,
) {
    let r = d.rcItem;
    let dc = d.hDC;
    let p = |x: i32| (x as f64 * dpi).round() as i32;
    let saved = SaveDC(dc);
    if saved == 0 {
        return;
    }
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    let selected = d.itemState & ODS_SELECTED != 0;
    let bg = if open || selected && d.itemState & ODS_FOCUS != 0 {
        0xe1cab1
    } else if index % 2 != 0 {
        0xe9d9c1
    } else {
        LEDGER
    };
    fill(dc, r, bg);
    if let Some(item) = row {
        let g = offer_bands(r.left, r.right);
        fill(
            dc,
            RECT {
                top: r.bottom - 1,
                ..r
            },
            LEDGER_LINE,
        );
        let cx = r.left + p(11);
        let cy = (r.top + r.bottom) / 2;
        let frame = RECT {
            left: cx - p(9),
            right: cx + p(10),
            top: cy - p(7),
            bottom: cy + p(8),
        };
        fill(dc, frame, LEDGER_LINE);
        fill(dc, inset(frame, 1, 1, 1, 1), 0xf4e7d3);
        let lid = |x: i32, y: i32| {
            [
                (cx - x, cy),
                (cx - x / 2, cy - y),
                (cx + x / 2, cy - y),
                (cx + x, cy),
                (cx + x / 2, cy + y),
                (cx - x / 2, cy + y),
            ]
        };
        polygon(dc, &lid(p(8), p(5)), LEDGER_TINT);
        polygon(dc, &lid(p(5), p(3)), 0xf4e7d3);
        polygon(dc, &lid(p(2), p(2)), 0xa12028);
        let body_font = editorial_font(p(12), FW_NORMAL as i32, "Segoe UI", false);
        let price_font = editorial_font(p(12), FW_BOLD as i32, "Segoe UI", false);
        SelectObject(dc, price_font);
        text(
            dc,
            &format!("{} {}", item.price, compact_currency(&item.currency)),
            band(&g, 0, r, p),
            LEDGER_INK,
            ROW_TEXT | DT_CENTER,
        );
        SelectObject(dc, body_font);
        DeleteObject(price_font);
        let age = item
            .relative_age(chrono::Utc::now())
            .unwrap_or_else(|| "—".into());
        let value = if metric == SortBy::Dps {
            SortBy::Level.value(item)
        } else {
            metric.value(item)
        };
        let aux = if metric == SortBy::Dps {
            SortBy::Dps.value(item)
        } else if metric == SortBy::GemLevel {
            item.details
                .iter()
                .find_map(|s| s.strip_prefix("Gem sockets: "))
                .unwrap_or("—")
                .to_string()
        } else {
            let q = SortBy::Quality.value(item);
            if q == "—" { q } else { format!("{q}%") }
        };
        let account = item.account.as_deref().unwrap_or("—");
        for (j, txt) in [value.as_str(), aux.as_str(), account, &age]
            .into_iter()
            .enumerate()
        {
            let i = j + 1;
            text(
                dc,
                txt,
                band(&g, i, r, p),
                if i == 3 { LEDGER_INK } else { LEDGER_TINT },
                ROW_TEXT
                    | if i == 4 {
                        DT_RIGHT
                    } else if i == 3 {
                        DT_LEFT
                    } else {
                        DT_CENTER
                    },
            );
        }
        RestoreDC(dc, saved);
        DeleteObject(body_font);
        return;
    }
    RestoreDC(dc, saved);
}

pub fn mod_range_x(w: i32) -> i32 {
    w - (w / 6).max(34)
}

pub unsafe fn draw_tooltip(
    d: &DRAWITEMSTRUCT,
    line: Option<&crate::tooltip_ui::Line>,
    on: bool,
    _numeric: bool,
    _range_badge: Option<&str>,
    editing: bool,
    _font: HFONT,
    dpi: f64,
) {
    let dc = d.hDC;
    let r = d.rcItem;
    let p = |n: i32| (f64::from(n) * dpi).round() as i32;
    fill(dc, r, MOD_PANEL);
    let Some(line) = line else {
        return;
    };
    if line.text.is_empty() {
        return;
    }
    let y = (r.top + r.bottom) / 2;
    if line.text == "--" {
        fill(
            dc,
            RECT {
                left: r.left + (r.right - r.left) / 6,
                right: r.right - (r.right - r.left) / 6,
                top: y,
                bottom: y + 1,
            },
            LEDGER_LINE,
        );
        return;
    }
    let (tier, label) = line
        .text
        .split_once('|')
        .or_else(|| line.text.split_once("  "))
        .filter(|(prefix, _)| {
            prefix.len() <= 6
                && (prefix.ends_with('%')
                    || (prefix.len() > 1
                        && matches!(prefix.as_bytes().first(), Some(b'P' | b'S' | b'T'))
                        && prefix.as_bytes()[1..].iter().all(u8::is_ascii_digit)))
        })
        .unwrap_or(("", &line.text));
    let font = editorial_font(
        p(13),
        if on || editing {
            FW_SEMIBOLD
        } else {
            FW_NORMAL
        } as i32,
        "Segoe UI",
        false,
    );
    let old = SelectObject(dc, font);
    let spacing = p(40); // Left tier gutter is not part of the roll text.
    let room = (r.right - r.left - 2 * spacing).max(1);
    let pad = p(11);
    let wide: Vec<_> = label.encode_utf16().collect();
    let mut measured = RECT {
        left: 0,
        top: 0,
        right: (room - 2 * pad).max(1),
        bottom: 0,
    };
    let wrap = r.bottom - r.top >= p(33);
    DrawTextW(
        dc,
        wide.as_ptr(),
        wide.len() as i32,
        &mut measured,
        DT_CALCRECT | DT_NOPREFIX | if wrap { DT_WORDBREAK } else { DT_SINGLELINE },
    );
    let w = (measured.right + pad * 2).min(room);
    let h = (measured.bottom + p(3)).min(r.bottom - r.top);
    let x = (r.left + r.right - w) / 2;
    let t = y - h / 2;
    let rect = RECT {
        left: x,
        top: t,
        right: x + w,
        bottom: t + h,
    };
    if on || editing {
        fill(dc, rect, if editing { ITEM_SELECTION_EDIT } else { ITEM_SELECTION });
        let mx = r.right - p(20);
        let d = p(3).max(2);
        polygon(dc, &[(mx,y-d),(mx+d,y),(mx,y+d),(mx-d,y)], ITEM_MARK);
    }
    let ink = if on || editing { ITEM_INK } else if line.index.is_none() { 0x715e52 } else { ITEM_QUIET };
    let label_rect = inset(rect, pad, 0, pad, 0);
    if !wrap && let Some((key,value)) = label.split_once(": ") {
        // Separate stat labels and values, independent from rarity and selection.
        let mid = (label_rect.left + label_rect.right) / 2;
        let width = |part: &str| {
            let u: Vec<u16> = part.encode_utf16().collect();
            let mut size: windows_sys::Win32::Foundation::SIZE = std::mem::zeroed();
            GetTextExtentPoint32W(dc,u.as_ptr(),u.len() as i32,&mut size);
            size.cx
        };
        let key=format!("{key}: ");
        let kw=width(&key);
        let vf=editorial_font(p(13),FW_SEMIBOLD as i32,"Segoe UI",false);
        SelectObject(dc,vf);
        let vw=width(value);
        SelectObject(dc,font);
        let space=label_rect.right-label_rect.left;
        if kw+vw<=space {
            let left=mid-(kw+vw)/2;
            text(dc,&key,RECT{left,right:left+kw,..label_rect},ink,ROW_TEXT);
            SelectObject(dc,vf);
            text(dc,value,RECT{left:left+kw,right:label_rect.right,..label_rect},ITEM_INK,ROW_TEXT);
            SelectObject(dc,font);
        } else {
            text(dc,label,label_rect,ink,DT_CENTER|ROW_TEXT);
        }
        DeleteObject(vf);
    } else {
        text(dc,label,label_rect,ink,DT_CENTER | if wrap { DT_WORDBREAK } else { ROW_TEXT });
    }
    // Percentiles are visible in the approved layout; affix P/S markers are not.
    if tier.ends_with('%') {
        let font_tier = editorial_font(p(11), FW_BOLD as i32, "Segoe UI", false);
        SelectObject(dc, font_tier);
        text(
            dc,
            tier,
            RECT {
                left: r.left + p(8),
                right: r.left + spacing + p(9),
                ..r
            },
            0x725647,
            ROW_TEXT,
        );
        SelectObject(dc, font);
        DeleteObject(font_tier);
    }
    SelectObject(dc, old);
    DeleteObject(font);
}

pub unsafe fn evaluate_button(d: &DRAWITEMSTRUCT, title: &str, font: HFONT, back: u32) {
    let r = d.rcItem;
    let dc = d.hDC;
    let pressed = d.itemState & ODS_SELECTED != 0;
    fill(dc, r, if pressed { 0x302d23 } else { back });
    let old = SelectObject(dc, font);
    let fg = match (d.itemState & ODS_DISABLED != 0, title.starts_with("◈")) {
        (true, _) => 0x666453,
        (_, true) => 0xdacfa7,
        _ => 0xaaa58f,
    };
    text(dc, title, inset(r, 1, 0, 1, 0), fg, ROW_TEXT | DT_CENTER);
    SelectObject(dc, old);
}

pub unsafe fn draw_combo(d: &DRAWITEMSTRUCT, font: HFONT) {
    let (label, bg) = if d.itemState & ODS_SELECTED != 0 {
        (LEDGER_INK, 0xe1cbb0)
    } else {
        (LEDGER_INK, LEDGER)
    };
    fill(d.hDC, d.rcItem, bg);
    if d.itemID != u32::MAX {
        let n = SendMessageW(d.hwndItem, CB_GETLBTEXTLEN, d.itemID as usize, 0);
        if (1..=120).contains(&n) {
            let mut s = vec![0u16; n as usize + 1];
            let a = SendMessageW(
                d.hwndItem,
                CB_GETLBTEXT,
                d.itemID as usize,
                s.as_mut_ptr() as isize,
            );
            if a >= 0 && a <= n {
                let font = SelectObject(d.hDC, font as HGDIOBJ);
                text(
                    d.hDC,
                    &String::from_utf16_lossy(&s[..a as usize]),
                    inset(d.rcItem, 7, 0, 3, 0),
                    label,
                    DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
                SelectObject(d.hDC, font);
            }
        }
    }
    if d.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(d.hDC, &inset(d.rcItem, 2, 1, 2, 1));
    }
}
pub unsafe fn combo_face(h: HWND, dc: HDC) {
    let mut r: RECT = std::mem::zeroed();
    if GetClientRect(h, &mut r) == 0 {
        return;
    }
    let font = SendMessageW(h, WM_GETFONT, 0, 0) as HFONT;
    let focus = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() == h
        || SendMessageW(h, CB_GETDROPPEDSTATE, 0, 0) != 0;
    fill(dc, r, if focus { 0x985f54 } else { LEDGER_LINE });
    fill(dc, inset(r, 1, 1, 1, 1), LEDGER);
    let arrow = (r.bottom * 3 / 4).clamp(15, 27);
    let field = RECT {
        left: 8,
        top: 1,
        right: (r.right - arrow - 5).max(9),
        bottom: r.bottom - 1,
    };
    let n = GetWindowTextLengthW(h).clamp(0, 120);
    let mut b = vec![0u16; n as usize + 1];
    let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32).max(0) as usize;
    let old = SelectObject(dc, font as HGDIOBJ);
    text(
        dc,
        &String::from_utf16_lossy(&b[..n]),
        field,
        LEDGER_INK,
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
    let cx = r.right - arrow / 2;
    let cy = r.bottom / 2;
    let color = CreatePen(PS_SOLID as i32, 1, rgb(LEDGER_TINT));
    let pp = SelectObject(dc, color as HGDIOBJ);
    use windows_sys::Win32::Foundation::POINT;
    let v = [
        POINT {
            x: cx - 4,
            y: cy - 2,
        },
        POINT { x: cx, y: cy + 2 },
        POINT {
            x: cx + 4,
            y: cy - 2,
        },
    ];
    Polyline(dc, v.as_ptr(), 3);
    SelectObject(dc, pp);
    DeleteObject(color as HGDIOBJ);
    SelectObject(dc, old);
}
pub unsafe fn snapshot(window: HWND, path: &std::path::Path) -> Result<(), String> {
    let mut rect = std::mem::zeroed();
    if GetClientRect(window, &mut rect) == 0 {
        return Err("Cannot get fixture rectangle".into());
    }
    let (w, h) = (rect.right, rect.bottom);
    if !(100..=1800).contains(&w) || !(100..=1300).contains(&h) {
        return Err("Fixture viewport out of range".into());
    }
    let dc = CreateCompatibleDC(std::ptr::null_mut());
    if dc.is_null() {
        return Err("Cannot allocate fixture DC".into());
    }
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let mut bits = std::ptr::null_mut();
    let dib = CreateDIBSection(
        dc,
        &info,
        DIB_RGB_COLORS,
        &mut bits,
        std::ptr::null_mut(),
        0,
    );
    if dib.is_null() || bits.is_null() {
        DeleteDC(dc);
        return Err("Cannot allocate fixture image".into());
    }
    let old = SelectObject(dc, dib as HGDIOBJ);
    SendMessageW(window, WM_ERASEBKGND, dc as usize, 0);
    // Print the app's synthetic hidden window, never the desktop or the game.
    let mut child = GetWindow(window, GW_CHILD);
    while !child.is_null() {
        let mut rc: RECT = std::mem::zeroed();
        if GetWindowLongW(child, GWL_STYLE) as u32 & WS_VISIBLE != 0
            && GetWindowRect(child, &mut rc) != 0
        {
            let mut p = windows_sys::Win32::Foundation::POINT {
                x: rc.left,
                y: rc.top,
            };
            ScreenToClient(window, &mut p);
            let saved = SaveDC(dc);
            IntersectClipRect(
                dc,
                p.x,
                p.y,
                p.x + rc.right - rc.left,
                p.y + rc.bottom - rc.top,
            );
            SetViewportOrgEx(dc, p.x, p.y, std::ptr::null_mut());
            SendMessageW(
                child,
                WM_PRINT,
                dc as usize,
                (PRF_CLIENT | PRF_ERASEBKGND | PRF_NONCLIENT) as isize,
            );
            // Hidden EDIT/COMBOBOX WM_PRINT can omit the text supplied by the
            // OS control (especially editable combos). Draw its real value
            // using its WM_GETTEXT, actual font and the active control palette.
            let mut name = [0u16; 24];
            let n = GetClassNameW(child, name.as_mut_ptr(), name.len() as i32);
            let klass = String::from_utf16_lossy(&name[..n.max(0) as usize]);
            let style = GetWindowLongW(child, GWL_STYLE) as u32;
            let combo = klass.eq_ignore_ascii_case("ComboBox");
            let edit = klass.eq_ignore_ascii_case("Edit") && style & ES_MULTILINE as u32 == 0;
            if combo || edit {
                SendMessageW(window, WM_CTLCOLOREDIT, dc as usize, child as isize);
                let fore = GetTextColor(dc);
                let back = GetBkColor(dc);
                let flip =
                    |c: u32| ((c & 0xff0000) >> 16) | (c & 0x00ff00) | ((c & 0x0000ff) << 16);
                let height = (rc.bottom - rc.top).min((h / 17).max(28));
                let bounds = RECT {
                    left: 0,
                    top: 0,
                    right: rc.right - rc.left,
                    bottom: height,
                };
                let outer = if edit {
                    bounds
                } else {
                    RECT {
                        right: (bounds.right - 18).max(2),
                        ..bounds
                    }
                };
                let border = if (back & 0xff) > 128 {
                    0xa68f7d
                } else {
                    0x86706a
                };
                fill(dc, outer, border);
                fill(dc, inset(outer, 1, 1, 1, 1), flip(back));
                let value_len = GetWindowTextLengthW(child).clamp(0, 200);
                let mut v = vec![0u16; value_len as usize + 1];
                let m = GetWindowTextW(child, v.as_mut_ptr(), v.len() as i32).max(0) as usize;
                let previous = SelectObject(dc, SendMessageW(child, WM_GETFONT, 0, 0) as HGDIOBJ);
                text(
                    dc,
                    &String::from_utf16_lossy(&v[..m]),
                    inset(outer, 6, 1, 2, 1),
                    flip(fore),
                    DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
                SelectObject(dc, previous);
            }
            RestoreDC(dc, saved);
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    GdiFlush();
    let mem = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize);
    let pixels: Vec<u8> = mem
        .chunks_exact(4)
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    SelectObject(dc, old);
    DeleteObject(dib as HGDIOBJ);
    DeleteDC(dc);
    let file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(file, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .and_then(|mut e| e.write_image_data(&pixels))
        .map_err(|e| e.to_string())
}
