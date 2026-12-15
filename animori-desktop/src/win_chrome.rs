#![allow(unsafe_op_in_unsafe_fn)]
//! Evaluate's Black Market Ink hero. Hand-built ink shapes and live type.
use super::*;

const INK: u32 = 0x231b18;
const PAPER: u32 = 0xf0e2ce;
const CRIMSON: u32 = 0xac242a;

pub(super) unsafe fn evaluate_chrome(
    dc: HDC,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    title: &str,
    subtitle: &str,
    rarity: &str,
    rarity_ink: u32,
) {
    if w < 64 || h < 22 || dc.is_null() {
        return;
    }
    let save = SaveDC(dc);
    if save == 0 {
        return;
    }
    IntersectClipRect(dc, x, y, x + w, y + h);
    let xx = |n: i32| x + ((f64::from(w) * f64::from(n) / 900.).round() as i32);
    let yy = |n: i32| y + ((f64::from(h) * f64::from(n) / 166.).round() as i32);
    let points = |shape: &[(i32, i32)]| -> Vec<(i32, i32)> {
        shape.iter().map(|&(a, b)| (xx(a), yy(b))).collect()
    };
    let draw = |shape: &[(i32, i32)], color| price_ui::polygon(dc, &points(shape), color);
    let silhouette = [(0, 165), (26, 27), (900, 0), (880, 141)];
    draw(&silhouette, CRIMSON);
    let vertices: Vec<POINT> = points(&silhouette)
        .into_iter()
        .map(|(x, y)| POINT { x, y })
        .collect();
    let clip = CreatePolygonRgn(vertices.as_ptr(), vertices.len() as i32, WINDING);
    if !clip.is_null() {
        ExtSelectClipRgn(dc, clip, RGN_AND);
        DeleteObject(clip as HGDIOBJ);
    }
    draw(&[(468, 155), (691, 7), (870, 0), (654, 149)], 0x862029);
    draw(&[(527, 155), (900, 10), (860, 39), (645, 148)], 0x731d24);
    draw(&[(637, 151), (900, 76), (897, 87), (719, 146)], 0x6d1d24);
    draw(&[(718, 146), (898, 93), (885, 105), (759, 146)], 0x8e1f26);
    // Staggered print-screen ink. Clip to silhouette before touching the DC.
    let radius = (yy(3) - y).max(1) / 2;
    for (row, b) in (5..166).step_by(10).enumerate() {
        for a in ((row % 2) as i32 * 5..900).step_by(10) {
            let (px, py) = (xx(a), yy(b));
            price_ui::fill(
                dc,
                RECT {
                    left: px,
                    top: py,
                    right: px + radius + 1,
                    bottom: py + radius + 1,
                },
                0x872128,
            );
        }
    }
    // Preserve the angled sale-bill shape. A diluted rarity tint and a
    // clearer label introduce color without equating it with selection.
    let wash = |neutral: u32, accent: u32| {
        [0, 8, 16].into_iter().fold(0, |out, shift| {
            let a = (neutral >> shift) & 255;
            let b = (accent >> shift) & 255;
            out | ((a * 2 + b) / 3) << shift
        })
    };
    draw(&[(31, 150), (48, 41), (654, 13), (670, 112)], wash(PAPER, rarity_ink));
    draw(&[(34, 147), (47, 134), (665, 98), (668, 108)], rarity_ink);
    draw(&[(706, 81), (714, 30), (837, 40), (831, 91)], PAPER);

    let title = title.to_uppercase();
    ink_label(
        dc,
        xx(72),
        yy(39),
        xx(648) - xx(72),
        yy(66) - y,
        &title,
        match rarity_ink {
            0xffab72 => 0x763211,
            0xf5d47d => 0x624813,
            0xa8bffa => 0x263a73,
            _ => INK,
        },
        true,
        27,
    );
    ink_label(
        dc,
        xx(94),
        yy(106),
        xx(635) - xx(94),
        yy(25) - y,
        subtitle,
        0x604a40,
        false,
        0,
    );
    ink_label(
        dc,
        xx(736),
        yy(40),
        xx(821) - xx(736),
        yy(34) - y,
        "Alt+E",
        CRIMSON,
        true,
        -34,
    );
    let rarity = rarity.to_uppercase();
    ink_label(
        dc,
        xx(706),
        yy(105),
        xx(872) - xx(706),
        yy(18) - y,
        &rarity,
        rarity_ink,
        false,
        0,
    );
    RestoreDC(dc, save);
}

unsafe fn ink_label(
    dc: HDC,
    x: i32,
    y: i32,
    wide: i32,
    px: i32,
    text: &str,
    color: u32,
    display: bool,
    angle: i32,
) {
    if px < 6 || wide <= 0 || text.is_empty() {
        return;
    }
    let face = w(if display { "Impact" } else { "Segoe UI" });
    let text: Vec<u16> = text.encode_utf16().take(180).collect();
    let make_font = |size: i32| {
        CreateFontW(
            -size,
            0,
            angle,
            angle,
            if display { 700 } else { 500 },
            display as u32,
            0,
            0,
            1,
            0,
            0,
            ANTIALIASED_QUALITY.into(),
            0,
            face.as_ptr(),
        )
    };
    let mut font = make_font(px);
    if font.is_null() {
        return;
    }
    let old = SelectObject(dc, font as HGDIOBJ);
    let mut size: SIZE = std::mem::zeroed();
    GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
    if size.cx > wide {
        let shorter = make_font((px * wide / size.cx).max(6));
        if !shorter.is_null() {
            SelectObject(dc, shorter as HGDIOBJ);
            DeleteObject(font as HGDIOBJ);
            font = shorter;
        }
    }
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, desk::rgb(color));
    let clip = RECT {
        left: x - 2,
        top: y - px / 3,
        right: x + wide + 2,
        bottom: y + px + px / 3,
    };
    ExtTextOutW(
        dc,
        x,
        y,
        ETO_CLIPPED,
        &clip,
        text.as_ptr(),
        text.len() as u32,
        null(),
    );
    SelectObject(dc, old);
    DeleteObject(font as HGDIOBJ);
}
