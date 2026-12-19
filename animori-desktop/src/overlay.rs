#![allow(unsafe_op_in_unsafe_fn)]
use crate::ritual_model::Rect;
#[path = "overlay_ritual_proof.rs"]
mod proof;
pub(crate) use proof::proof_window;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

#[derive(Debug)]
pub struct Label {
    pub box_: Rect,
    pub caption: String,
    pub outside: bool,
}
#[path="overlay_recipes.rs"]pub(crate) mod recipes;
pub struct Header {
    pub recipes:Vec<crate::runeshape::Hint>,
    pub prize: Option<std::sync::Arc<crate::ritual::Prize>>,
    pub at: (i32, i32),
    pub caption: String,
    pub pane: Option<Rect>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub origin: (i32, i32),
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
}
impl Frame {
    pub unsafe fn window(game: HWND) -> Option<Self> {
        let (p, r) = crate::window_surface::game_frame(game)?;
        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(game);
        (dpi > 0).then_some(Self { origin: (p.x,p.y), width:r.right, height:r.bottom, dpi })
    }
}
struct Display {
    hwnd: HWND,
    game: HWND,
    frame: Frame,
    labels: Vec<Label>,
    header: Option<Header>,
    expires: Instant,
    font: HFONT,
    scale: f64,
}
thread_local! {static SCENE:RefCell<Option<Display>>=const{RefCell::new(None)};}
fn w(x: &str) -> Vec<u16> {
    x.encode_utf16().chain([0]).collect()
}
const MASK: u32 = 0x00bf008f;

const IVORY: (u32, u32, u32) = (0xd1e7f4, 0xbed4e5, 0x181b23);
const CRIMSON: (u32, u32, u32) = (0x2a23a9, 0x818de3, 0xe7f6ff);
const CHARCOAL: (u32, u32, u32) = (0x22242b, 0x525765, 0xe7f6ff);
fn neutral(s: &str) -> bool {
    let s = s.trim();
    matches!(s, "?" | "ID ?" | "Qty ?" | "No quote" | "...")
        || s.starts_with('~')
        || s.starts_with("Checking prices")
        || s.starts_with("No price data")
}
fn matches_capture(s: &Display, game: HWND, frame: Frame, now: Instant) -> bool {
    s.game == game && s.frame == frame && now < s.expires
}
pub(crate) unsafe fn matches_window_frame(game: HWND, frame: Frame) -> bool {
    Frame::window(game) == Some(frame)
}
unsafe fn live_geometry(game: HWND, frame: Frame) -> bool {
    GetForegroundWindow() == game && matches_window_frame(game, frame)
}
pub unsafe fn is_live(game: HWND, frame: Frame) -> bool {
    SCENE.with(|slot| {
        slot.try_borrow().ok().and_then(|s| {
            let r = s.as_ref()?;
            Some(matches_capture(r,game,frame,Instant::now()) && IsWindowVisible(r.hwnd) != 0
                && live_geometry(game,frame))
        }).unwrap_or(false)
    })
}
/// Never recreates a dismissed overlay or renews its TTL.
pub unsafe fn refresh(game: HWND, frame: Frame, labels: Vec<Label>, header: Header) -> bool {
    let hwnd = SCENE.with(|slot| {
        let mut slot = slot.try_borrow_mut().ok()?;
        let s = slot.as_mut()?;
        if !matches_capture(s, game, frame, Instant::now())
            || IsWindow(s.hwnd) == 0
            || IsWindowVisible(s.hwnd) == 0
            || !live_geometry(game, frame)
        {
            return None;
        }
        s.labels = labels;
        if header.recipes.is_empty() && !header.caption.contains("Loading prices") && s.header.as_ref().is_some_and(|h|h.caption.contains("Loading prices")){
            s.expires=Instant::now()+Duration::from_secs(5);
        }
        s.header = Some(header);
        Some(s.hwnd)
    });
    hwnd.is_some_and(|h| InvalidateRect(h, null(), 0) != 0 && recipes::rebind())
}

fn top_quote(labels: &[Label]) -> Option<usize> {
    let mut best = None;
    let mut common = None;
    for (i, label) in labels.iter().enumerate() {
        if neutral(&label.caption) {
            continue;
        }
        let Some((amount, unit)) = label.caption.trim().split_once(' ') else {
            continue;
        };
        let Ok(n) = amount.parse::<f64>() else {
            if amount.starts_with('<') {
                continue;
            }
            return None;
        };
        if !n.is_finite() || n <= 0.0 {
            continue;
        }
        if common.is_some_and(|known| known != unit) {
            return None;
        }
        common = Some(unit);
        if best.is_none_or(|(_, v)| v < n) {
            best = Some((i, n));
        }
    }
    best.map(|(idx, _)| idx)
}
unsafe fn font(scale: f64) -> HFONT {
    compact_font(scale, 13)
}
unsafe fn compact_font(scale: f64, size: i32) -> HFONT {
    CreateFontW(
        -(size as f64 * scale).round() as i32,
        0,
        0,
        0,
        FW_SEMIBOLD as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        ANTIALIASED_QUALITY as u32,
        0,
        w("Segoe UI").as_ptr(),
    )
}
unsafe fn draw(
    dc: HDC,
    frame: Frame,
    labels: &[Label],
    header: Option<&Header>,
    font: HFONT,
    scale: f64,
    clear: u32,
) {
    let scale = |p: i32| (p as f64 * scale).round() as i32;
    let brush = GetStockObject(DC_BRUSH) as HBRUSH;
    let fill = |r: &RECT, c| {
        SetDCBrushColor(dc, c);
        FillRect(dc, r, brush);
    };
    fill(
        &RECT {
            left: 0,
            top: 0,
            right: frame.width,
            bottom: frame.height,
        },
        clear,
    );
    if let Some(h)=header && !h.recipes.is_empty(){recipes::paint(dc,frame,&h.recipes);return;}
    if let Some(card)=header.and_then(|h|h.prize.as_ref()) {
        let w=scale(740).min(frame.width*4/5).min(frame.height*7/5);
        let h=w*56/100;
        let save=SaveDC(dc);
        SetViewportOrgEx(dc,(frame.width-w)/2,(frame.height-h)/2,null_mut());
        crate::desk_ink::max_win(dc,w,h,card,false);
        RestoreDC(dc,save);
        return;
    }
    let dpi = scale(100) as f64 / 100.0;
    let small = compact_font(dpi, 11);
    let old = SelectObject(dc, font as HGDIOBJ);
    let old_mode = SetBkMode(dc, TRANSPARENT as i32);
    let top = top_quote(labels);
    let client = Rect { x:0,y:0,w:frame.width,h:frame.height };
    for (i, label) in labels.iter().enumerate() {
        if !label.outside && (!client.contains(label.box_)
            || label.box_.w <= scale(6)
            || label.box_.h <= scale(24))
        {
            continue;
        }
        let raw = aligned(label, frame);
        let unknown = neutral(&label.caption);
        let caption = w(label.caption.trim());
        SelectObject(dc, font as HGDIOBJ);
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, caption.as_ptr(), caption.len() as i32 - 1, &mut size);
        let available = if label.outside {
            (frame.width - raw.left).max(1)
        } else {
            (label.box_.w - scale(6)).max(1)
        }
        .min(frame.width);
        let padding = scale(10);
        if size.cx + padding > available && !small.is_null() {
            SelectObject(dc, small as HGDIOBJ);
            GetTextExtentPoint32W(dc, caption.as_ptr(), caption.len() as i32 - 1, &mut size);
        }
        let width = (size.cx + padding).clamp(1, available);
        let height = scale(18).clamp(1, frame.height);
        let x = if label.outside {
            raw.left
        } else {
            label.box_.x + label.box_.w - scale(3) - width
        };
        let y = if label.outside {
            raw.top
        } else {
            label.box_.y + label.box_.h - scale(3) - height
        };
        // In-grid chips use their original cell, or are skipped. Clamping
        // a bad coordinate would turn it into a convincing price on another UI.
        let left = if label.outside { x.clamp(0,frame.width-width) } else { x };
        let top_pos = if label.outside { y.clamp(0,frame.height-height) } else { y };
        let r = RECT {
            left,
            top: top_pos,
            right: left + width,
            bottom: top_pos + height,
        };
        let (ground, edge, ink) = if unknown {
            CHARCOAL
        } else if top == Some(i) {
            CRIMSON
        } else {
            IVORY
        };
        fill(
            &RECT {
                left: r.left + 1,
                top: r.top + 2,
                right: (r.right + 1).min(frame.width),
                bottom: (r.bottom + 2).min(frame.height),
            },
            0x0c0d10,
        );
        fill(&r, edge);
        let mut interior = RECT {
            left: r.left + 1,
            top: r.top + 1,
            right: r.right - 1,
            bottom: r.bottom - 1,
        };
        if interior.right <= interior.left || interior.bottom <= interior.top {
            continue;
        }
        fill(&interior, ground);
        SetTextColor(dc, ink);
        DrawTextW(
            dc,
            caption.as_ptr(),
            -1,
            &mut interior,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
    if let Some(header) = header {
        SelectObject(dc, font as HGDIOBJ);
        let txt = w(&header.caption);
        let mut size: SIZE = std::mem::zeroed();
        GetTextExtentPoint32W(dc, txt.as_ptr(), txt.len() as i32 - 1, &mut size);
        let bounded = header.pane.filter(|p| client.contains(*p));
        let width = (size.cx + scale(16)).clamp(1, bounded.map_or(frame.width, |p| p.w));
        let height = scale(21).clamp(1, frame.height);
        let left = bounded.map_or_else(|| header.at.0.clamp(0, frame.width - width), |p| p.x);
        let top = (header.at.1 - height - scale(4)).clamp(0, frame.height - height);
        let outer = RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        };
        fill(&outer, 0x3b2d9b);
        let mut inner = RECT {
            left: left + 3,
            top: top + 1,
            right: outer.right - 1,
            bottom: outer.bottom - 1,
        };
        if inner.left < inner.right && inner.top < inner.bottom {
            fill(&inner, 0x221a1d);
            SetTextColor(dc, IVORY.0);
            inner.left += scale(4);
            inner.right -= scale(4);
            DrawTextW(
                dc,
                txt.as_ptr(),
                -1,
                &mut inner,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
    }
    SetBkMode(dc, old_mode);
    SelectObject(dc, old);
    if !small.is_null() {
        DeleteObject(small as HGDIOBJ);
    }
}
unsafe fn aligned(label: &Label, frame: Frame) -> RECT {
    let y = if label.outside {
        label.box_.y - 3
    } else {
        label.box_.y + label.box_.h - 18
    };
    let x = if label.outside {
        label.box_.x + label.box_.w + 6
    } else {
        label.box_.x + 3
    };
    let width = if label.outside {
        112
    } else {
        (label.box_.w - 6).max(45)
    };
    let left = x.clamp(0, (frame.width - width).max(0));
    let top = y.clamp(0, (frame.height - 20).max(0));
    RECT {
        left,
        top,
        right: (left + width).min(frame.width),
        bottom: (top + 19).min(frame.height),
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_TIMER => {
            let hide_it = SCENE.with(|slot| {
                let Ok(r) = slot.try_borrow() else {
                    return false;
                };
                let Some(s) = r.as_ref() else {
                    return false;
                };
                Instant::now() >= s.expires || !live_geometry(s.game, s.frame)
            });
            if hide_it {
                hide();
            }
            0
        }
        WM_PRINTCLIENT => {
            SCENE.with(|slot| {
                if let Ok(r) = slot.try_borrow()
                    && let Some(s) = r.as_ref() {
                    draw(wp as HDC, s.frame, &s.labels, s.header.as_ref(), s.font, s.scale, MASK);
                }
            });
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            if !dc.is_null() {
                SCENE.with(|slot| {
                    let Ok(r) = slot.try_borrow() else {
                        return;
                    };
                    let Some(s) = r.as_ref() else {
                        return;
                    };
                    draw(
                        dc,
                        s.frame,
                        &s.labels,
                        s.header.as_ref(),
                        s.font,
                        s.scale,
                        MASK,
                    );
                });
                EndPaint(h, &ps);
            }
            0
        }
        WM_ERASEBKGND => 1,
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
pub unsafe fn hide() {
    recipes::release();
    if let Some(s) = SCENE.with(|slot| slot.try_borrow_mut().ok().and_then(|mut m| m.take())) {
        KillTimer(s.hwnd, 124);
        DestroyWindow(s.hwnd);
        DeleteObject(s.font);
    }
}
/// Displays labels on the frozen image's original geometry. Foreground and size guards
/// inspect only HWND metadata; timer expiry does not acquire another screen frame.
pub unsafe fn present(
    game: HWND,
    frame: Frame,
    labels: Vec<Label>,
    show_now: bool,
) -> Result<(), String> {
    if labels.is_empty() {
        hide();
        return Err("No visible labels".into());
    }
    present_scene(game, frame, labels, None, show_now)
}

/// Shows a read-only scan and its named receipt for one capture's lifetime.
pub unsafe fn present_scene(
    game: HWND,
    frame: Frame,
    labels: Vec<Label>,
    header: Option<Header>,
    show_now: bool,
) -> Result<(), String> {
    hide();
    if frame.width <= 0 || frame.height <= 0 || frame.width > 10000 || frame.height > 10000 {
        return Err("No visible labels".into());
    }
    if show_now && !live_geometry(game, frame) {
        return Err("Game is no longer foreground".into());
    }
    let class = w("AnimoriSingleFrameLabels");
    let module = GetModuleHandleW(null());
    let spec = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: module,
        lpszClassName: class.as_ptr(),
        ..std::mem::zeroed()
    };
    if RegisterClassW(&spec) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
        return Err("Cannot register label surface".into());
    }
    let h = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOPMOST,
        class.as_ptr(),
        w("Animori: snapshot price labels").as_ptr(),
        WS_POPUP,
        frame.origin.0,
        frame.origin.1,
        frame.width,
        frame.height,
        null_mut(),
        null_mut(),
        module,
        null(),
    );
    if h.is_null() {
        return Err("Cannot create label surface".into());
    }
    if SetLayeredWindowAttributes(h, MASK, 0, LWA_COLORKEY) == 0 {
        DestroyWindow(h);
        return Err("Cannot set snapshot transparency".into());
    }
    let scale = frame.dpi.max(96) as f64 / 96.0;
    let font = font(scale);
    SCENE.with(|q| {
        *q.borrow_mut() = Some(Display {
            hwnd: h,
            game,
            frame,
            labels,
            // A cold multi-category request can take longer than five seconds.
            // Never revive a popup after input, losing focus or a geometry change.
            expires: Instant::now()+if header.as_ref().is_some_and(|h|!h.recipes.is_empty()){Duration::from_secs(60)}else if header.as_ref().is_some_and(|h|h.caption.contains("Loading prices")) {
                Duration::from_secs(18)
            } else {Duration::from_secs(5)},
            header,
            font,
            scale,
        })
    });
    if show_now {
        if SetWindowPos(
            h,
            HWND_TOPMOST,
            frame.origin.0,
            frame.origin.1,
            frame.width,
            frame.height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        ) == 0
            || IsWindowVisible(h) == 0
        {
            hide();
            return Err("Windows did not show the snapshot overlay.".into());
        }
        let mut actual: RECT = std::mem::zeroed();
        if GetWindowRect(h, &mut actual) == 0
            || (actual.left, actual.top) != frame.origin
            || actual.right - actual.left != frame.width
            || actual.bottom - actual.top != frame.height
            || SetTimer(h, 124, 90, None) == 0
        {
            hide();
            return Err("Cannot verify the snapshot surface or its expiry timer.".into());
        }
    }
    Ok(())
}

pub fn smoke() -> Result<(), String> {
    unsafe {
        let frame = Frame {
            origin: (0, 0),
            width: 900,
            height: 500,
            dpi: 96,
        };
        let label = Label {
            box_: Rect {
                x: 50,
                y: 50,
                w: 70,
                h: 70,
            },
            caption: "5.20 c".into(),
            outside: false,
        };
        let rect = aligned(&label, frame);
        if (rect.left, rect.top) != (53, 102) {
            return Err("Label geometry".into());
        }
        present(null_mut(), frame, vec![label], false)?;
        let h = SCENE.with(|q| q.borrow().as_ref().map(|s| s.hwnd).unwrap_or(null_mut()));
        let styles = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let valid = IsWindow(h) != 0
            && (WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT) & styles
                == (WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT);
        hide();
        if valid && IsWindow(h) == 0 {
            Ok(())
        } else {
            Err("Label window style/lifetime".into())
        }
    }
}

pub fn render_fixture(path: &std::path::Path, dpi_percent: u32) -> Result<(), String> {
    if !matches!(dpi_percent, 100 | 125 | 150) {
        return Err("Expected scale 100, 125 or 150".into());
    }
    let scale = dpi_percent as f64 / 100.0;
    let px = |v: i32| (v as f64 * scale).round() as i32;
    let frame = Frame {
        origin: (0, 0),
        width: px(460),
        height: px(136),
        dpi: 96,
    };
    let labels: Vec<_> = [(18, "7.20 c"), (105, "1.40 c")]
        .into_iter()
        .map(|(x, caption)| Label {
            box_: Rect {
                x: px(x),
                y: px(14),
                w: px(76),
                h: px(72),
            },
            caption: caption.into(),
            outside: false,
        })
        .collect();
        let header = Header {recipes:vec![],prize:None,
            at: ((14.0 * scale) as i32, (54.0 * scale) as i32),
            pane: None,
            caption: "Ritual · 2/3 estimated · each".into(),
        };
    proof_pixels(frame,scale,labels,header,None,path)
}
pub(super) fn recipe_preview(shot:&crate::scan::Shot, header:Header, path:&std::path::Path)->Result<(),String>{
    if header.recipes.is_empty() || !crate::visible_probe::is_private(){return Err("Need the isolated desktop and a recognized recipe.".into())}
    proof_pixels(Frame{origin:shot.origin,width:shot.width as i32,height:shot.height as i32,dpi:96},1.,vec![],header,Some(shot),path)
}
fn proof_pixels(frame:Frame,scale:f64,labels:Vec<Label>,header:Header,input:Option<&crate::scan::Shot>,path:&std::path::Path)->Result<(),String>{
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err("Could not allocate fixture surface".into());
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = frame.width;
        info.bmiHeader.biHeight = -frame.height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            DeleteDC(dc);
            return Err("Could not allocate fixture pixels".into());
        }
        let old = SelectObject(dc, bitmap as HGDIOBJ);
        let font = font(scale);
        draw(dc, frame, &labels, Some(&header), font, scale, MASK);
        GdiFlush();
        let raw = std::slice::from_raw_parts(
            bits.cast::<u8>(),
            (frame.width * frame.height * 4) as usize,
        );
        let pixels: Vec<_> = raw
            .chunks_exact(4)
            .enumerate().flat_map(|(i,p)|{
              let mask=MASK.to_le_bytes();
              if p[..3]==[mask[2],mask[1],mask[0]] {
                if let Some(shot)=input{return [shot.bgra[i*4+2],shot.bgra[i*4+1],shot.bgra[i*4]]}
                return [0x18,0x14,0x15];
              }
              [p[2],p[1],p[0]]
            })
            .collect();
        SelectObject(dc, old);
        DeleteObject(font as HGDIOBJ);
        DeleteObject(bitmap as HGDIOBJ);
        DeleteDC(dc);
        if input.is_none() && ![[0xa9, 0x23, 0x2a], [0xf4, 0xe7, 0xd1], [0x1d, 0x1a, 0x22]]
            .into_iter()
            .all(|c| pixels.chunks_exact(3).any(|p| p == c))
        {
            return Err("Missing Ink label colors".into());
        }
        let file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        let mut out = png::Encoder::new(file, frame.width as u32, frame.height as u32);
        out.set_color(png::ColorType::Rgb);
        out.set_depth(png::BitDepth::Eight);
        out.write_header()
            .and_then(|mut writer| writer.write_image_data(&pixels))
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(caption: &str) -> Label {
        Label {
            box_: Rect {
                x: 0,
                y: 0,
                w: 50,
                h: 30,
            },
            caption: caption.into(),
            outside: false,
        }
    }
    #[test]
    fn highlight_only_for_comparable_precise_quotes() {
        assert_eq!(
            top_quote(&[sample("?"), sample("2.0 c"), sample("7.0 c")]),
            Some(2)
        );
        assert_eq!(top_quote(&[sample("2.0 c"), sample("7.0 ex")]), None);
        assert_eq!(top_quote(&[sample("<0.01 c"), sample("?")]), None);
    }
}

#[cfg(test)]
mod async_refresh_tests {
    use super::*;

    #[test]
    fn refresh_must_match_original_capture_and_deadline() {
        let now = Instant::now();
        let frame = Frame {
            origin: (4, 6),
            width: 800,
            height: 600,
            dpi: 96,
        };
        let game = 1usize as HWND;
        let expires = now + Duration::from_secs(5);
        let s = Display {
            hwnd: null_mut(),
            game,
            frame,
            labels: vec![],
            header: None,
            expires,
            font: null_mut(),
            scale: 1.0,
        };
        assert!(matches_capture(&s, game, frame, now));
        assert!(!matches_capture(&s, 2usize as HWND, frame, now));
        assert!(!matches_capture(
            &s,
            game,
            Frame {
                origin: (4, 7),
                ..frame
            },
            now
        ));
        assert!(!matches_capture(
            &s,
            game,
            Frame {
                width: 801,
                ..frame
            },
            now
        ));
        assert!(!matches_capture(&s, game, frame, expires));
    }

    #[test]
    fn pending_and_stale_labels_do_not_compete_with_live_prices() {
        let box_ = Rect {
            x: 0,
            y: 0,
            w: 70,
            h: 70,
        };
        let item = |caption: &str| Label {
            box_,
            caption: caption.into(),
            outside: false,
        };
        let labels = [
            item("Checking prices…"),
            item("No price data"),
            item("~ 100 c"),
            item("5.00 c"),
        ];
        assert_eq!(top_quote(&labels), Some(3));
    }
}
