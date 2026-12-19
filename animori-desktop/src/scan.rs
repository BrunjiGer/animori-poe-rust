#![allow(unsafe_op_in_unsafe_fn)]
use std::{fs::File, io::BufReader, path::Path, ptr::null_mut};
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
    core::HSTRING,
};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::GetForegroundWindow,
};

#[derive(Clone)]
pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub origin: (i32, i32),
}
pub unsafe fn once(game: HWND) -> Result<(crate::overlay::Frame, Shot), String> {
    let Some(frame) = crate::overlay::Frame::window(game).filter(|_| GetForegroundWindow() == game) else {
        return Err("The game window is not focused.".into());
    };
    let (w, h) = (frame.width, frame.height);
    if w < 100 || h < 100 || w as i64 * h as i64 > 20_000_000 {
        return Err("This game window size is not supported.".into());
    }
    let src = GetDC(null_mut());
    if src.is_null() {
        return Err("Can't access the game screen.".into());
    }
    let mem = CreateCompatibleDC(src);
    if mem.is_null() {
        ReleaseDC(null_mut(), src);
        return Err("Couldn't allocate the snapshot buffer.".into());
    }
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..std::mem::zeroed()
    };
    let mut pixels = null_mut();
    let bmp = CreateDIBSection(mem, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
    let result = if bmp.is_null() || pixels.is_null() {
        Err("Snapshot buffer unavailable.".into())
    } else {
        let old = SelectObject(mem, bmp);
        let frame = if GetForegroundWindow() == game
            && BitBlt(mem, 0, 0, w, h, src, frame.origin.0, frame.origin.1, SRCCOPY) != 0
            && GetForegroundWindow() == game
            // A DIB section is read through its pointer. Finish GDI writes
            // before accessing it directly, including on batched drivers.
            && GdiFlush() != 0
            && crate::overlay::matches_window_frame(game, frame)
        {
            let mut bgra = std::slice::from_raw_parts(
                pixels as *const u8, w as usize * h as usize * 4,
            ).to_vec();
            // BI_RGB's unused high byte is not an opacity channel.
            for a in bgra.iter_mut().skip(3).step_by(4) { *a = 255; }
            Ok((frame, Shot {
                origin: frame.origin,
                width: w as u32,
                height: h as u32,
                bgra,
            }))
        } else {
            Err("No snapshot captured. Try a focused, windowed game.".into())
        };
        SelectObject(mem, old);
        frame
    };
    if !bmp.is_null() {
        DeleteObject(bmp);
    }
    DeleteDC(mem);
    ReleaseDC(null_mut(), src);
    result
}
pub fn png(path: &Path) -> Result<Shot, String> {
    fn err(e: impl std::fmt::Display) -> String {
        e.to_string()
    }
    let mut dec = png::Decoder::new(BufReader::new(File::open(path).map_err(err)?));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = dec.read_info().map_err(err)?;
    let mut buf = vec![
        0;
        r.output_buffer_size()
            .filter(|x| *x <= 80_000_000)
            .ok_or("Fixture too large")?
    ];
    let out = r.next_frame(&mut buf).map_err(err)?;
    let mut bgra = Vec::with_capacity(out.width as usize * out.height as usize * 4);
    for b in buf[..out.buffer_size()].chunks_exact(out.color_type.samples()) {
        match out.color_type {
            png::ColorType::Rgb => bgra.extend([b[2], b[1], b[0], 255]),
            png::ColorType::Rgba => bgra.extend([b[2], b[1], b[0], b[3]]),
            png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha => {
                bgra.extend([b[0], b[0], b[0], 255])
            }
            _ => return Err("Unsupported screenshot color format".into()),
        }
    }
    Ok(Shot {
        origin: (0, 0),
        width: out.width,
        height: out.height,
        bgra,
    })
}
pub struct Line {
    pub text: String,
    pub rect: crate::ritual_model::Rect,
}
#[path = "scan_worker.rs"]
mod worker;
pub(crate) use worker::Reader;
pub fn recognize(shot: Shot) -> Result<Vec<Line>, String> {
    // In a replay without a worker the caller still needs a balanced
    // apartment. On the live worker this nests inside its lifetime guard.
    let _guard = worker::Apartment::enter()?;
    let engine = OcrEngine::TryCreateFromLanguage(
        &Language::CreateLanguage(&HSTRING::from("en-US")).map_err(|e| e.to_string())?,
    )
    .ok()
    .filter(|x| !windows::core::Interface::as_raw(x).is_null())
    .or_else(|| {
        OcrEngine::TryCreateFromUserProfileLanguages().ok()
    })
    .ok_or("Install the Windows English OCR language pack.")?;
    let limit = OcrEngine::MaxImageDimension().map_err(|e| e.to_string())?;
    let original = (shot.width, shot.height, shot.origin);
    let Shot {
        width,
        height,
        bgra,
        ..
    } = if shot.width.max(shot.height) > limit {
        let scale = limit as f64 / shot.width.max(shot.height) as f64;
        let w = (shot.width as f64 * scale).floor() as u32;
        let h = (shot.height as f64 * scale).floor() as u32;
        let mut bgra = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h {
            for x in 0..w {
                let i = ((y as f64 / scale) as usize * shot.width as usize
                    + (x as f64 / scale) as usize)
                    * 4;
                bgra.extend_from_slice(&shot.bgra[i..i + 4]);
            }
        }
        Shot {
            origin: shot.origin,
            width: w,
            height: h,
            bgra,
        }
    } else {
        shot
    };
    let buf = CryptographicBuffer::CreateFromByteArray(&bgra).map_err(|e| e.to_string())?;
    let image = SoftwareBitmap::CreateCopyFromBuffer(
        &buf,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
    )
    .map_err(|e| e.to_string())?;
    let result = engine
        .RecognizeAsync(&image)
        .and_then(|r| r.join())
        .map_err(|e| e.to_string())?;
    result
        .Lines()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter_map(|l| {
            let text = l.Text().ok()?.to_string_lossy();
            let boxes = l
                .Words()
                .ok()?
                .into_iter()
                .filter_map(|w| w.BoundingRect().ok())
                .collect::<Vec<_>>();
            if boxes.is_empty() {
                return None;
            }
            let sx = original.0 as f32 / width as f32;
            let sy = original.1 as f32 / height as f32;
            let left = boxes.iter().map(|b| b.X).fold(f32::INFINITY, f32::min);
            let top = boxes.iter().map(|b| b.Y).fold(f32::INFINITY, f32::min);
            let right = boxes.iter().map(|b| b.X + b.Width).fold(0.0, f32::max);
            let bottom = boxes.iter().map(|b| b.Y + b.Height).fold(0.0, f32::max);
            Some(Ok(Line {
                text,
                rect: crate::ritual_model::Rect {
                    x: (left * sx).round() as i32 + original.2.0,
                    y: (top * sy).round() as i32 + original.2.1,
                    w: ((right - left) * sx).round() as i32,
                    h: ((bottom - top) * sy).round() as i32,
                },
            }))
        })
        .collect()
}
pub enum Read {
    Ritual(crate::ritual::Ritual),
    Stash(crate::stash::Stash),
    Text(Vec<Line>),
    Recipes(Vec<Line>,Vec<crate::runeshape::Mark>),
    Chart(crate::voyage::Chart),
}
pub fn stash_image(shot:&Shot)->Option<crate::stash::Stash>{
    let fixed=crate::counts::detect(shot).or_else(||crate::fixed_tabs::detect(shot)).or_else(||crate::stash::identify(shot));
    #[cfg(feature="review-search")]
    // Slots may locate a crop, never identify what the player put there.
    let fixed=fixed.or_else(||crate::fixed_tabs::recognize_crop(shot))
        .map(|tab|crate::stack_icons::confirm(shot,tab))
        .or_else(||crate::stack_grid::stacks(shot));
    fixed
}
// Only fixed messages go to the overlay and diagnostic log. No OCR text.
pub(crate) fn failure_notice(error: &str) -> (&'static str, &'static str) {
    if error.starts_with("Empty capture") {
        ("blank_frame", "Empty game image. Check windowed mode and press Alt+F again.")
    } else if error.starts_with("Unclear recipes") {
        ("unread_recipes", "Runeshapes unclear. Keep the runes and reward text visible, then press Alt+F.")
    } else if error.starts_with("Ritual board") {
        ("unconfirmed_ritual", "Ritual unclear. Show all of Favours, hide tooltips and press Alt+F.")
    } else if error.starts_with("A category selector") {
        ("category_selector", "Open Expedition rewards, then press Alt+F.")
    } else if error.starts_with("No supported") {
        ("unknown_panel", "Panel not recognized. Show the full panel and press Alt+F.")
    } else {
        ("ocr_failed", "Text recognition failed. Check Windows English OCR and retry Alt+F.")
    }
}
#[test]
fn failure_messages_have_no_previous_values_or_recognized_text() {
    for (text, expected) in [
        ("No supported panel", "unknown_panel"),
        ("Empty capture", "blank_frame"),
        ("Unclear recipes", "unread_recipes"),
        ("Ritual board not confirmed", "unconfirmed_ritual"),
        ("A category selector is open", "category_selector"),
        ("untrusted OCR text", "ocr_failed"),
    ] {
        let (kind, msg) = failure_notice(text);
        assert_eq!(kind, expected);
        assert!(msg.contains("Alt+F") && !msg.contains("untrusted") && !msg.contains(" div"));
    }
}

pub fn read(shot: Shot) -> Result<Read, String> {
    let board_read = |mut b:crate::ritual::Ritual|{
        #[cfg(feature="review-search")]
        crate::ritual::confirm_belts(&shot,&mut b);
        Ok(Read::Ritual(b))
    };
    if let Some(s) = stash_image(&shot) {
        return Ok(Read::Stash(s));
    }
    let ritual = crate::ritual::identify(&shot);
    if ritual.as_ref().is_some_and(|r| r.corroborated) {
        return board_read(ritual.unwrap());
    }
    if ritual.is_none() && let Some((lines,marks))=crate::runeshape::read(&shot)?{return Ok(Read::Recipes(lines,marks));}
    if ritual.is_none() && let Some(items)=crate::expedition::read(&shot){return Ok(Read::Text(items));}
    if let Some(crop) = expedition_crop(&shot) {
        return recognize(crop).map(Read::Text);
    }
    if ritual.is_some() {
        return Err("Ritual board not confirmed. Show the full rewards panel and retry.".into());
    }
    let (width,height,origin)=(shot.width,shot.height,shot.origin);
    #[cfg(feature="review-search")]
    let lines=recognize(shot.clone())?;
    #[cfg(not(feature="review-search"))]
    let lines=recognize(shot)?;
    // Preserve the compact client's stronger selection check. At larger
    // scales, do not let the older footer-relative guess supersede an
    // independently measured board. No change to stash / recipe priority.
    #[cfg(feature="review-search")]
    if width>=height {
        if let Some(board)=crate::cropped_board::small_frame(&shot) {
            return board_read(board);
        }
        if let Some(board)=crate::cropped_board::frame::detect(&shot,&lines)? {
            return board_read(board);
        }
    }
    if let Some(mut board)=crate::board_names::detect(&lines,width,height,origin){
        #[cfg(feature="review-search")]
        crate::fingerprints::read(&shot,&mut board);
        if board.corroborated{return board_read(board);}
    }
    #[cfg(feature="review-search")]
    if let Some(items)=crate::expedition::cropped_rewards(&shot,&lines){return Ok(Read::Text(items))}
    #[cfg(feature="review-search")]
    if let Some(board)=crate::cropped_board::detect(&shot,&lines){return board_read(board)}
    #[cfg(feature="review-search")]
    if let Some(chart)=crate::voyage::tooltip(&shot,&lines){return Ok(Read::Chart(chart));}
    if let Some(chart)=crate::voyage::detect(&lines){return Ok(Read::Chart(chart));}
    // A reward list requires either the Expedition heading or multiple
    // different counted Expedition rewards in a narrow column.
    if lines.iter().filter(|l|matches!(l.text.trim().to_ascii_lowercase().as_str(),"currency"|"delirium"|"breach"|"fragments"|"essences"|"soul cores"|"omens")).count()>=3{
        return Err("A category selector is open. Show the Expedition rewards instead.".into())
    }
    // A title without verified rune geometry is a retry hint only.
    // In particular, a chat mention or diagram cannot produce any prices.
    if lines.iter().any(|l|l.text.trim().eq_ignore_ascii_case("Runeshape Combinations")){
        return Err("Unclear recipes".into());
    }
    let heading=lines.iter().find(|l|matches!(l.text.trim().to_ascii_lowercase().as_str(),
        "expedition"|"expedition rewards"|"verisium remnant"|"runeshaping"|"expedition remnant")).map(|l|l.rect);
    let mut items=Vec::new();
    let mut special=std::collections::HashSet::new();
    for line in lines {
        let (name,count)=crate::prices::reward_parts(&line.text);
        if let Some(h)=heading{
            if line.rect.y<h.y || (line.rect.x-h.x).abs()>h.h.max(10)*30 || line.rect.y-h.y>h.h.max(10)*48{continue}
        }else if count.is_none(){continue}
        if matches!(name.to_ascii_lowercase().as_str(),"adaptive alloy"|"ancient collarbone")&&count.is_some(){
            special.insert(name.to_ascii_lowercase());
        }else if heading.is_none() || count.is_none() && animori_market::reward_name(name).is_none(){continue}
        items.push(line);
    }
    if !items.is_empty() && (heading.is_some()||special.len()>=2&&items.iter().all(|l|(l.rect.x-items[0].rect.x).abs()<l.rect.h.max(10)*5)){
        return Ok(Read::Text(items));
    }
    Err("No supported Ritual, Expedition, island chart or stash panel detected".into())
}
fn expedition_crop(s: &Shot) -> Option<Shot> {
    static ANCHOR: std::sync::OnceLock<Option<Shot>> = std::sync::OnceLock::new();
    let a = ANCHOR
        .get_or_init(|| png(&crate::stash::root().join("runeshape-page.png")).ok())
        .as_ref()?;
    let scale = s.height as f64 / 1440.0;
    let (mut rank, mut bound) = (0.095, None);
    for (ax, ay, top, tall) in [(563, 128, 190, 705), (560, 280, 345, 745)] {
        for x in ax - 6..=ax + 6 {
            for y in ay - 16..=ay + 16 {
                let err = crate::ritual::anchor_error(s, a, x, y, scale, 4);
                if err < rank {
                    rank = err;
                    bound = Some((250 + x - ax, top + y - ay, 490, tall));
                }
            }
        }
    }
    let (x, y, w, h) = bound?;
    let (x, y, w, h) = (
        (x as f64 * scale).round() as usize,
        (y as f64 * scale).round() as usize,
        (w as f64 * scale).round() as usize,
        (h as f64 * scale).round() as usize,
    );
    if x + w > s.width as usize || y + h > s.height as usize {
        return None;
    }
    let mut bgra = Vec::with_capacity(w * h * 4);
    for j in y..y + h {
        let i = (j * s.width as usize + x) * 4;
        bgra.extend_from_slice(&s.bgra[i..i + w * 4]);
    }
    Some(Shot {
        origin: (x as i32, y as i32),
        width: w as u32,
        height: h as u32,
        bgra,
    })
}
