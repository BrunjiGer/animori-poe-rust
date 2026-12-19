//! Offline proof for the real HWND and drawing path; never capture the desktop.
use super::*;

pub(crate) fn proof_window(
    frame: Frame,
    shot: &crate::scan::Shot,
    pane: Rect,
    labels: Vec<Label>,
    path: &std::path::Path,
) -> Result<(), String> {
    if !crate::visible_probe::is_private() || labels.len() != 3 {
        return Err("Refusing to show the Ritual proof outside its private desktop, or with the wrong fixture".into());
    }
    let cells = labels.iter().map(|l| l.box_).collect::<Vec<_>>();
    let expected = cells.iter().map(|_| 0).collect::<Vec<_>>();
    unsafe {
        use windows_sys::Win32::UI::HiDpi::*;
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        present_scene(
            null_mut(),
            frame,
            labels,
            Some(Header {recipes:vec![],prize:None,
                at: (pane.x, pane.y),
                caption: "Ritual · 3/3 estimated · each".into(),
                pane: Some(pane),
            }),
            false,
        )?;
        struct Clean;
        impl Drop for Clean {
            fn drop(&mut self) {
                unsafe { hide() }
            }
        }
        let _cleanup = Clean;
        let h = SCENE.with(|s| s.borrow().as_ref().unwrap().hwnd);
        if SetWindowPos(
            h,
            HWND_TOPMOST,
            frame.origin.0,
            frame.origin.1,
            frame.width,
            frame.height,
            SWP_SHOWWINDOW | SWP_NOACTIVATE,
        ) == 0
            || IsWindowVisible(h) == 0
            || GetForegroundWindow() == h
        {
            return Err("Ritual's layered, nonactivating window was not shown.".into());
        }
        let (p, b) = crate::window_surface::game_frame(h)
            .ok_or("Ritual overlay had no physical client rectangle")?;
        if (p.x, p.y, b.right, b.bottom)
            != (frame.origin.0, frame.origin.1, frame.width, frame.height)
        {
            return Err("Ritual client coordinates did not map exactly to signed physical screen coordinates".into());
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = frame.width;
        info.bmiHeader.biHeight = -frame.height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err("Could not create proof DC".into());
        }
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            return Err("Could not create proof DIB".into());
        }
        let old = SelectObject(dc, bmp);
        SendMessageW(h, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
        GdiFlush();
        let pix = std::slice::from_raw_parts(
            bits.cast::<u8>(),
            (frame.width * frame.height * 4) as usize,
        );
        let col = MASK.to_le_bytes();
        let (mut report, mut outside) = (expected, false);
        let crop = raster_crop(frame, pane);
        let mut result = Vec::with_capacity((crop.w * crop.h * 3) as usize);
        for (i, pixel) in pix.chunks_exact(4).enumerate() {
            let (x, y) = ((i as i32) % frame.width, (i as i32) / frame.width);
            let touched = pixel[..3] != [col[2], col[1], col[0]];
            if touched {
                if x < pane.x || x >= pane.x + pane.w || y >= pane.y + pane.h {
                    outside = true;
                }
                for (j, c) in cells.iter().enumerate() {
                    if c.contains(Rect { x, y, w: 1, h: 1 }) {
                        report[j] += 1;
                    }
                }
            }
            if x >= crop.x && x < crop.x + crop.w && y >= crop.y && y < crop.y + crop.h {
                let q = if touched {
                    pixel
                } else {
                    &shot.bgra[(i * 4)..i * 4 + 4]
                };
                result.extend([q[2], q[1], q[0]]);
            }
        }
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        if outside || report.iter().any(|&n| n < 35) {
            return Err(format!(
                "Rendered outside the certified pane or left any slot without its chip: outside={outside}, pixels={report:?}"
            ));
        }
        // Let the genuine Windows timer dispatch to this temporary HWND. It
        // should tear down the surface on stale/focus-loss geometry, not merely
        // stop drawing. No watcher or simulated input is enabled in this test.
        if SetTimer(h, 124, 90, None) == 0 {
            return Err("Cannot create proof expiry timer".into());
        }
        let until = Instant::now() + Duration::from_millis(500);
        let mut msg: MSG = std::mem::zeroed();
        while IsWindow(h) != 0 && Instant::now() < until {
            if PeekMessageW(&mut msg, h, WM_TIMER, WM_TIMER, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            } else {
                std::thread::sleep(Duration::from_millis(12));
            }
        }
        if IsWindow(h) != 0 {
            return Err("Actual overlay HWND survived focus loss and its guard timer".into());
        }
        let file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        let mut png = png::Encoder::new(file, crop.w as u32, crop.h as u32);
        png.set_color(png::ColorType::Rgb);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()
            .and_then(|mut x| x.write_image_data(&result))
            .map_err(|e| e.to_string())
    }
}

fn raster_crop(frame: Frame, pane: Rect) -> Rect {
    let x = (pane.x - 35).max(0);
    let y = (pane.y - (40 * frame.dpi / 96) as i32).max(0);
    Rect {
        x,
        y,
        w: (pane.x + pane.w + 380).min(frame.width) - x,
        h: (pane.y + pane.h + 28).min(frame.height) - y,
    }
}
