#![allow(unsafe_op_in_unsafe_fn)]
use std::{fs::File, io::BufReader, path::Path, ptr::null_mut};
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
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
            && crate::overlay::matches_window_frame(game, frame)
        {
            Ok((frame, Shot {
                origin: frame.origin,
                width: w as u32,
                height: h as u32,
                bgra: std::slice::from_raw_parts(pixels as *const u8, w as usize * h as usize * 4)
                    .to_vec(),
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
pub fn recognize(shot: Shot) -> Result<Vec<Line>, String> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { RoUninitialize() }
        }
    }
    let _guard = Apartment;
    let engine = OcrEngine::TryCreateFromLanguage(
        &Language::CreateLanguage(&HSTRING::from("en-US")).map_err(|e| e.to_string())?,
    )
    .ok()
    .filter(|x| !windows::core::Interface::as_raw(x).is_null())
    .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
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
}
pub fn read(shot: Shot) -> Result<Read, String> {
    if let Some(s) = crate::stash::identify(&shot) {
        return Ok(Read::Stash(s));
    }
    let ritual = crate::ritual::identify(&shot);
    if ritual.as_ref().is_some_and(|r| r.corroborated) {
        return Ok(Read::Ritual(ritual.unwrap()));
    }
    if let Some(crop) = expedition_crop(&shot) {
        return recognize(crop).map(Read::Text);
    }
    if ritual.is_some() {
        return Err("Ritual board not confirmed. Show the full rewards panel and retry.".into());
    }
    if !crate::ritual::geometry::templates_present(){
        let (width,height,origin)=(shot.width,shot.height,shot.origin);
        let lines=recognize(shot)?;
        if let Some(board)=crate::board_names::detect(&lines,width,height,origin){
            return Ok(Read::Ritual(board));
        }
    }
    Err("Ritual, Expedition or supported stash tab not detected from this frame".into())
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
