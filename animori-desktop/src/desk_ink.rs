//! Decorative underlay for the Ink desktop, separate from real controls.
#![allow(unsafe_op_in_unsafe_fn)]
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Section {
    Filters,
    Home,
    Settings,
    Farm,
}
pub const NIGHT: u32 = 0x171314;
pub const HEADER: u32 = 0x141212;
pub const CRIMSON: u32 = 0xac242a;
pub const PAPER: u32 = 0xf0e2ce;
pub const INK: u32 = 0x231b18;
pub const TAUPE: u32 = 0xc6b3a4;
fn rgb(c: u32) -> u32 {
    ((c & 0xff0000) >> 16) | (c & 0xff00) | ((c & 0xff) << 16)
}
struct Canvas {
    dc: HDC,
    sx: f32,
    sy: f32,
}
impl Canvas {
    fn x(&self, x: i32) -> i32 {
        (x as f32 * self.sx).round() as i32
    }
    fn y(&self, y: i32) -> i32 {
        (y as f32 * self.sy).round() as i32
    }
    unsafe fn poly(&self, pts: &[(i32, i32)], color: u32) {
        let pts: Vec<POINT> = pts
            .iter()
            .map(|&(x, y)| POINT {
                x: self.x(x),
                y: self.y(y),
            })
            .collect();
        let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
        let brush = SelectObject(self.dc, GetStockObject(DC_BRUSH));
        let old = SetDCBrushColor(self.dc, rgb(color));
        Polygon(self.dc, pts.as_ptr(), pts.len() as i32);
        SetDCBrushColor(self.dc, old);
        SelectObject(self.dc, brush);
        SelectObject(self.dc, pen);
    }
    unsafe fn rect(&self, x: i32, y: i32, r: i32, b: i32, color: u32) {
        let old = SetDCBrushColor(self.dc, rgb(color));
        let rc = RECT {
            left: self.x(x),
            top: self.y(y),
            right: self.x(r),
            bottom: self.y(b),
        };
        FillRect(self.dc, &rc, GetStockObject(DC_BRUSH) as HBRUSH);
        SetDCBrushColor(self.dc, old);
    }
    unsafe fn label(
        &self,
        x: i32,
        y: i32,
        s: &str,
        size: i32,
        color: u32,
        display: bool,
        angle: i32,
    ) {
        if s.is_empty() {
            return;
        }
        let face: Vec<u16> = if display { "Impact" } else { "Segoe UI" }
            .encode_utf16()
            .chain([0])
            .collect();
        let font = CreateFontW(
            -self.y(size).max(1),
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
        );
        if font.is_null() {
            return;
        }
        let old = SelectObject(self.dc, font as HGDIOBJ);
        SetBkMode(self.dc, TRANSPARENT as i32);
        SetTextColor(self.dc, rgb(color));
        let text: Vec<u16> = s.encode_utf16().take(130).collect();
        TextOutW(
            self.dc,
            self.x(x),
            self.y(y),
            text.as_ptr(),
            text.len() as i32,
        );
        SelectObject(self.dc, old);
        DeleteObject(font as HGDIOBJ);
    }
    // Source preview uses the existing code-drawn Ink glyph; no raster is bundled.
    unsafe fn brand(&self, _cx: i32, _cy: i32, _r: i32) -> bool {
        false
    }
    unsafe fn dash(&self, hero: &[(i32, i32)]) {
        let pts: Vec<POINT> = hero
            .iter()
            .map(|&(x, y)| POINT {
                x: self.x(x),
                y: self.y(y),
            })
            .collect();
        let clip = CreatePolygonRgn(pts.as_ptr(), pts.len() as i32, WINDING);
        let old = SaveDC(self.dc);
        ExtSelectClipRgn(self.dc, clip, RGN_AND);
        for y in (53..375).step_by(6) {
            for x in (18..1010).step_by(6) {
                self.rect(
                    x + ((y / 6) % 2) * 3,
                    y,
                    x + 1 + ((y / 6) % 2) * 3,
                    y + 1,
                    0x741d24,
                );
            }
        }
        self.poly(&[(393, 340), (737, 82), (648, 139), (870, 75)], 0x701d22);
        self.poly(
            &[(475, 358), (1010, 240), (913, 261), (1010, 226)],
            0x731d23,
        );
        self.poly(&[(756, 298), (988, 203), (945, 223), (1010, 197)], 0x67191e);
        RestoreDC(self.dc, old);
        DeleteObject(clip as HGDIOBJ);
    }
}
/// Reuse the main-window word mark and licensed project glyph in Evaluate.
pub(crate) unsafe fn price_nav(dc: HDC, scale: f64, width: i32, rail: bool) {
    let w=(width as f64*scale).round() as i32;
    let h=(39.0*scale).round() as i32;
    if !price_tile(dc,0,0,w,h,0,if rail{"rail"}else{"base"},|off,d| {
        price_nav_art(off,scale*d,width,rail);
    }) {price_nav_art(dc,scale,width,rail);}
}
unsafe fn price_nav_art(dc: HDC, scale: f64, width: i32, rail: bool) {
    let c=Canvas{dc,sx:scale as f32,sy:scale as f32};
    c.rect(0,0,width,39,HEADER);
    c.rect(0,38,width,39,0x6b5650);
    c.poly(&[(18,10),(119,5),(115,28),(15,34)],PAPER);
    c.label(23,9,"ANIMORI POE",16,INK,true,35);
    c.label(141,12,"BLACK MARKET PRESS",11,TAUPE,false,0);
    c.poly(&[(300,7),(386,7),(381,32),(295,32)],CRIMSON);
    c.label(309,11,"Price Check",12,PAPER,false,0);
    if rail {c.brand(width-13,19,9);}
}
struct PriceTile {size:(i32,i32), key:String, pixels:Vec<u32>}
thread_local! {
    static PRICE_ART: std::cell::RefCell<[Option<PriceTile>;4]> = const {
        std::cell::RefCell::new([None,None,None,None])
    };
}
/// Use the exact 2x box-resolve renderer from the desktop's Ink canvas for
/// small opaque art tiles only. Controls and Edit HWNDs stay native and crisp.
pub(crate) unsafe fn price_tile(dc:HDC,x:i32,y:i32,w:i32,h:i32,slot:usize,key:&str,draw:impl FnOnce(HDC,f64)) -> bool {
    if !(1..=1600).contains(&w)||!(1..=220).contains(&h)||slot>3{return false;}
    PRICE_ART.with(|c| {
        let Ok(mut cache)=c.try_borrow_mut() else{return false;};
        let f=&mut cache[slot];
        if !f.as_ref().is_some_and(|t| t.size==(w,h)&&t.key==key) {
            let off=CreateCompatibleDC(dc);
            if off.is_null(){return false;}
            let info=bitmap_info(w*2,h*2);
            let mut b=std::ptr::null_mut();
            let bm=CreateDIBSection(off,&info,DIB_RGB_COLORS,&mut b,std::ptr::null_mut(),0);
            if bm.is_null()||b.is_null(){
                if !bm.is_null(){DeleteObject(bm as _);}
                DeleteDC(off);
                return false;
            }
            let old=SelectObject(off,bm as _);
            if old.is_null()||old as isize == -1 {DeleteObject(bm as _);DeleteDC(off);return false;}
            draw(off,2.0);
            GdiFlush();
            let pixels=resolve_2x(std::slice::from_raw_parts(b.cast(),(w*h*4) as usize),w as usize,h as usize);
            SelectObject(off,old); DeleteObject(bm as _); DeleteDC(off);
            *f=Some(PriceTile{size:(w,h),key:key.into(),pixels});
        }
        let Some(tile)=f.as_ref()else{return false;};
        SetDIBitsToDevice(dc,x,y,w as u32,h as u32,0,0,0,h as u32,tile.pixels.as_ptr().cast(),&bitmap_info(w,h),DIB_RGB_COLORS)!=0
    })
}
pub(crate) unsafe fn price_stamp(dc:HDC,r:RECT,label:&str,scale:f64,slot:usize,background:u32,fg:u32,sz:i32) {
    let w=r.right-r.left;let h=r.bottom-r.top;
    if !price_tile(dc,r.left,r.top,w,h,slot,label,|off,d| {
        let c=Canvas{dc:off,sx:1.,sy:1.};
        c.rect(0,0,w*2,h*2,background);
        let c=Canvas{dc:off,sx:(scale*d) as f32,sy:(scale*d) as f32};
        c.label(0,1,label,sz,fg,true,0);
    }) {
        let c=Canvas{dc,sx:scale as f32,sy:scale as f32};
        c.label((r.left as f64/scale).round() as i32,(r.top as f64/scale).round() as i32,label,sz,fg,true,0);
    }
}
/// Paint in coordinate space shared with interactive controls. No application state or IO.

#[derive(PartialEq)]
struct PaintKey {
    size: (i32, i32),
    section: Section,
    text: [String; 3],
}
struct CachedArt {
    key: PaintKey,
    pixels: Vec<u32>,
}
thread_local! {
    static ART_CACHE: std::cell::RefCell<Option<CachedArt>> = const { std::cell::RefCell::new(None) };
}
fn bitmap_info(w: i32, h: i32) -> BITMAPINFO {
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    info
}
fn resample_bgra(s: &[u8], sw: i32, sh: i32, t: &mut [u8], tw: i32, th: i32) {
    let map = |p: i32, from: i32, to: i32| {
        let f = (((p as f32 + 0.5) * from as f32 / to as f32) - 0.5).clamp(0., (from - 1) as f32);
        let i = f as usize;
        (
            i,
            (i + 1).min(from as usize - 1),
            ((f - i as f32) * 256.).round() as u32,
        )
    };
    let xmap: Vec<_> = (0..tw).map(|x| map(x, sw, tw)).collect();
    for y in 0..th {
        let (i, j, fy) = map(y, sh, th);
        let (a, b) = (i * sw as usize * 4, j * sw as usize * 4);
        for (x, &(l, r, fx)) in xmap.iter().enumerate() {
            for c in 0..4 {
                let interp =
                    |row| s[row + l * 4 + c] as u32 * (256 - fx) + s[row + r * 4 + c] as u32 * fx;
                t[(y as usize * tw as usize + x) * 4 + c] =
                    ((interp(a) * (256 - fy) + interp(b) * fy + 32768) >> 16) as u8;
            }
        }
    }
}
fn resolve_2x(s: &[u32], width: usize, height: usize) -> Vec<u32> {
    let stride = width * 2;
    let mut out = Vec::with_capacity(width * height);
    for y in 0..height {
        let r = y * stride * 2;
        for x in 0..width {
            let i = r + x * 2;
            let [a, b, c, d] = [s[i], s[i + 1], s[i + stride], s[i + stride + 1]];
            // Average packed channels independently, including rounding.
            let rb =
                (((a & 0xff00ff) + (b & 0xff00ff) + (c & 0xff00ff) + (d & 0xff00ff) + 0x20002)
                    >> 2)
                    & 0xff00ff;
            let g =
                (((a & 0xff00) + (b & 0xff00) + (c & 0xff00) + (d & 0xff00) + 0x200) >> 2) & 0xff00;
            out.push(rb | g);
        }
    }
    out
}
unsafe fn rasterize(key: &PaintKey, dc: HDC) -> Option<Vec<u32>> {
    let (w, h) = key.size;
    let (sw, sh) = (w * 2, h * 2);
    let off = CreateCompatibleDC(dc);
    if off.is_null() {
        return None;
    }
    let info = bitmap_info(sw, sh);
    let mut bits = std::ptr::null_mut();
    let bitmap = CreateDIBSection(
        off,
        &info,
        DIB_RGB_COLORS,
        &mut bits,
        std::ptr::null_mut(),
        0,
    );
    if bitmap.is_null() || bits.is_null() {
        if !bitmap.is_null() {
            DeleteObject(bitmap as _);
        }
        DeleteDC(off);
        return None;
    }
    let old = SelectObject(off, bitmap as _);
    let result = if old.is_null() || old as isize == -1 {
        None
    } else {
        paint_art(
            off,
            key.section,
            &key.text[0],
            &key.text[1],
            &key.text[2],
            sw,
            sh,
        );
        GdiFlush();
        let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), (sw * sh) as usize);
        let output = resolve_2x(pixels, w as usize, h as usize);
        SelectObject(off, old);
        Some(output)
    };
    DeleteObject(bitmap as _);
    DeleteDC(off);
    result
}
pub unsafe fn paint(
    hwnd: HWND,
    dc: HDC,
    section: Section,
    context: &str,
    ticket_label: &str,
    ticket_value: &str,
) {
    let mut rc: RECT = std::mem::zeroed();
    if GetClientRect(hwnd, &mut rc) == 0 || rc.right <= 0 || rc.bottom <= 0 {
        return;
    }
    let (w, h) = (rc.right, rc.bottom);
    // Limit the temporary buffer to 32 MiB even for abnormal client geometry.
    let painted = w as i64 * h as i64 <= 2_097_152
        && ART_CACHE.with(|cache| {
            let Ok(mut cache) = cache.try_borrow_mut() else {
                return false;
            };
            let matches = cache.as_ref().is_some_and(|art| {
                art.key.size == (w, h)
                    && art.key.section == section
                    && art.key.text == [context, ticket_label, ticket_value]
            });
            if !matches {
                let key = PaintKey {
                    size: (w, h),
                    section,
                    text: [context.into(), ticket_label.into(), ticket_value.into()],
                };
                *cache = rasterize(&key, dc).map(|pixels| CachedArt { key, pixels });
            }
            cache.as_ref().is_some_and(|a| {
                SetDIBitsToDevice(
                    dc,
                    0,
                    0,
                    w as u32,
                    h as u32,
                    0,
                    0,
                    0,
                    h as u32,
                    a.pixels.as_ptr().cast(),
                    &bitmap_info(w, h),
                    DIB_RGB_COLORS,
                ) != 0
            })
        });
    if !painted {
        paint_art(dc, section, context, ticket_label, ticket_value, w, h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn antialias_mixes_channels_and_keeps_neighboring_pixels_separate() {
        let src = [
            0xff0000,
            0x00ff00,
            0xff40_72ab,
            0xff40_72ab,
            0x0000ff,
            0xffffff,
            0xff40_72ab,
            0xff40_72ab,
        ];
        assert_eq!(resolve_2x(&src, 2, 1), [0x808080, 0x4072ab]);
    }
}

unsafe fn paint_art(
    dc: HDC,
    section: Section,
    context: &str,
    ticket_label: &str,
    ticket_value: &str,
    pixel_width: i32,
    pixel_height: i32,
) {
    let farm = matches!(section, Section::Farm);
    let w = if farm { 550 } else { 1010 };
    let h = if farm {
        810
    } else if matches!(section, Section::Filters) {
        554
    } else {
        666
    };
    let c = Canvas {
        dc,
        sx: pixel_width as f32 / w as f32,
        sy: pixel_height as f32 / h as f32,
    };
    let saved = SaveDC(dc);
    c.rect(0, 0, w, h, NIGHT);
    if farm {
        c.label(20, 26, context, 14, PAPER, false, 0);
        c.rect(20, 54, 530, 149, 0xb92025);
        c.label(33, 61, "FARM JOURNAL", 42, PAPER, true, 0);
        c.label(396, 72, ticket_value, 31, PAPER, true, 0);
        c.label(36, 119, ticket_label, 14, PAPER, false, 0);
        c.rect(20, 616, 530, 770, PAPER);
        RestoreDC(dc, saved);
        return;
    }
    let settings = matches!(section, Section::Settings);
    c.rect(0, 0, 1010, 46, HEADER);
    c.rect(0, 46, 1010, 47, 0x6b5650);
    c.poly(&[(23, 13), (135, 5), (131, 31), (19, 39)], PAPER);
    c.label(28, 13, "ANIMORI POE", 17, INK, true, 35);
    c.label(158, 16, "BLACK MARKET PRESS", 12, TAUPE, false, 0);
    if matches!(section, Section::Filters) {
        let hero = &[(19, 187), (41, 81), (982, 58), (979, 170)];
        c.poly(hero, CRIMSON);
        c.poly(&[(568, 176), (698, 65), (887, 60), (734, 174)], 0x81202a);
        c.dash(hero);
        c.poly(&[(47, 93), (589, 75), (581, 141), (37, 166)], PAPER);
        c.label(62, 102, "ANIMORI SOUND PACK", 40, INK, true, 16);
        c.poly(&[(37, 202), (978, 193), (979, 519), (37, 519)], PAPER);
        c.poly(&[(66, 225), (70, 222), (91, 222), (87, 225)], CRIMSON);
        c.label(101, 218, "DROP SOUNDS", 14, 0x674f47, false, 0);
        RestoreDC(dc, saved);
        return;
    }
    let hero = &[
        (16, 376),
        (136, 307),
        (328, 206),
        (718, 59),
        (839, 83),
        (1010, 51),
        (1010, 333),
        (925, 370),
        (386, 370),
        (448, 321),
        (256, 370),
    ];
    c.poly(hero, CRIMSON);
    c.dash(hero);
    let (cx, cy, r) = if settings {
        (647, 168, 124)
    } else {
        (555, 201, 145)
    };
    let burst: Vec<_> = (0..42)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 42.0;
            let radius = if i % 2 == 0 { r } else { r * 73 / 100 } as f32;
            (
                cx + (a.cos() * radius) as i32,
                cy + (a.sin() * radius) as i32,
            )
        })
        .collect();
    c.poly(&burst, PAPER);
    if !c.brand(cx, cy, r) {
        // Fallback traces the existing Animori A mark, not game art.
        let span = r * 76 / 100;
        let logo = |pts: &[(i32, i32)]| -> Vec<(i32, i32)> {
            pts.iter()
                .map(|&(x, y)| (cx + (x - 64) * span / 53, cy + (y - 64) * span / 53))
                .collect()
        };
        c.poly(
            &logo(&[
                (7, 13),
                (104, 7),
                (123, 24),
                (124, 103),
                (106, 122),
                (6, 123),
            ]),
            0x100d0d,
        );
        c.poly(
            &logo(&[(10, 16), (103, 10), (119, 25), (119, 46), (9, 55)]),
            0xa7242a,
        );
        c.poly(
            &logo(&[(9, 100), (119, 96), (119, 102), (105, 117), (9, 118)]),
            0x8d2228,
        );
        c.poly(
            &logo(&[
                (28, 94),
                (60, 31),
                (81, 30),
                (99, 93),
                (79, 93),
                (69, 45),
                (47, 94),
            ]),
            PAPER,
        );
        c.poly(&logo(&[(52, 70), (85, 67), (88, 81), (47, 86)]), PAPER);
        c.poly(&logo(&[(48, 86), (102, 71), (97, 79), (45, 92)]), CRIMSON);
    }
    if settings {
        c.label(55, 107, "PREFERENCES  /  01", 13, PAPER, false, 52);
        c.poly(&[(69, 123), (437, 83), (450, 190), (66, 232)], PAPER);
        c.label(78, 117, "SETTINGS", 83, INK, true, 63);
        c.poly(&[(781, 154), (889, 161), (883, 227), (777, 220)], PAPER);
        c.label(793, 163, "Scan window", 15, INK, false, -39);
        c.label(787, 185, ticket_value, 31, CRIMSON, true, -39);
        c.poly(
            &[
                (20, 286),
                (170, 281),
                (412, 284),
                (578, 278),
                (990, 283),
                (988, 525),
                (970, 530),
                (20, 530),
            ],
            PAPER,
        );
        c.rect(506, 301, 507, 505, 0xac9585);
        for y in [371, 411, 451, 491] {
            c.rect(51, y, 481, y + 1, 0xbca998);
            c.rect(527, y, 958, y + 1, 0xbca998);
        }
        c.label(52, 292, "PRICING", 22, INK, true, 0);
        c.label(527, 292, "HOTKEYS", 22, INK, true, 0);
    } else {
        c.label(55, 111, context, 13, PAPER, false, 55);
        c.label(65, 123, "LOOT", 86, PAPER, true, 63);
        c.poly(&[(81, 233), (369, 201), (382, 308), (76, 343)], PAPER);
        c.label(87, 227, "LEDGER", 86, INK, true, 60);
        c.label(
            741,
            65,
            "RITUAL  /  EXPEDITION  /  STASH",
            14,
            PAPER,
            false,
            0,
        );
        c.poly(&[(770, 193), (879, 201), (874, 276), (764, 268)], PAPER);
        c.label(783, 199, ticket_label, 14, INK, false, -39);
        c.label(780, 218, ticket_value, 32, CRIMSON, true, -39);
        c.poly(
            &[
                (20, 372),
                (154, 369),
                (350, 371),
                (580, 364),
                (990, 369),
                (987, 582),
                (970, 592),
                (20, 592),
            ],
            PAPER,
        );
        c.label(43, 376, if context.starts_with("ISLAND RUMOURS"){"ROUTES"}else{"PRICE SHEET"}, 23, INK, true, 0);
    }
    RestoreDC(dc, saved);
}

pub(crate) unsafe fn tools_banner(dc:HDC,scale:f64,caption:&str,num:i32){
 let c=Canvas{dc,sx:scale as f32,sy:scale as f32};
 let old=SaveDC(dc);
 c.rect(0,48,1010,125,NIGHT);
 let shape=&[(14,61),(592,50),(843,61),(915,112),(158,118),(8,103)];
 c.poly(shape,0x981721);
 c.dash(shape);
 c.poly(&[(178,50),(635,65),(574,107),(29,114)],CRIMSON);
 c.poly(&[(593,54),(816,58),(755,108),(542,114),(632,84)],0x1e1516);
 c.poly(&[(33,63),(407,55),(434,98),(26,111)],PAPER);
 c.label(51,62,caption,31,INK,true,12);
 c.label(630,69,"ANIMORI POE",21,PAPER,true,-18);
 c.label(802,68,&format!("/ 0{num}"),25,PAPER,true,0);
 c.brand(949,84,36);
 RestoreDC(dc,old);
}

/// Both the actual result surface and the ledger use the same Ink drawing.
pub(crate) unsafe fn max_win(dc:HDC, width:i32, height:i32, award:&crate::ritual::Prize, ledger:bool) {
    if width<200 || height<100 {return}
    let h=if ledger {666} else {566};
    let c=Canvas {dc,sx:width as f32/1010.,sy:height as f32/h as f32};
    let save=SaveDC(dc);
    c.rect(0,0,1010,h,NIGHT);
    c.rect(0,0,1010,46,HEADER);
    c.rect(0,46,1010,47,0x6b5650);
    c.poly(&[(23,13),(135,5),(131,31),(19,39)],PAPER);
    c.label(28,13,"ANIMORI POE",17,INK,true,35);
    c.label(158,16,"BLACK MARKET PRESS",12,TAUPE,false,0);
    let hero=&[(0,242),(228,158),(688,76),(837,99),(1010,52),(1010,425),(854,454),(455,464),(498,416),(0,478)];
    c.poly(hero,CRIMSON); c.dash(hero);
    c.poly(&[(0,439),(370,291),(258,433),(0,520)],0x82212b);
    c.poly(&[(565,167),(964,105),(999,392),(530,442)],PAPER);
    c.poly(&[(546,197),(982,155),(981,392),(535,420)],INK);
    let (x,y,tw)=(c.x(556),c.y(181),c.x(410));
    let th=(tw*award.height/award.width).min(c.y(214));
    let mut temp=vec![0u8;(tw*th*4) as usize];
    resample_bgra(&award.pixels,award.width,award.height,&mut temp,tw,th);
    SetDIBitsToDevice(dc,x,y,tw as u32,th as u32,0,0,0,th as u32,temp.as_ptr().cast(),
        &bitmap_info(tw,th),DIB_RGB_COLORS);
    c.label(54,94,"RITUAL FAVOURS    /    HIGH-VALUE REWARD",16,PAPER,false,56);
    c.label(48,104,"MAX",154,PAPER,true,59);
    c.poly(&[(54,317),(502,263),(478,431),(28,487)],PAPER);
    c.label(88,282,"WIN",150,INK,true,63);
    c.poly(&[(396,466),(1004,419),(990,508),(361,552)],PAPER);
    c.label(467,455,&award.name.to_ascii_uppercase(),59,INK,true,44);
    if ledger {
        c.rect(35,581,976,582,0x6b5650);
        c.label(44,608,"RITUAL    /    SEEN IN FAVOURS",19,PAPER,true,0);
        c.label(382,612,"ESC    /    BACK TO REWARDS",14,TAUPE,false,0);
    } else {c.label(30,521,"ESC   /   DISMISS",14,TAUPE,false,0);}
    RestoreDC(dc,save);
}
