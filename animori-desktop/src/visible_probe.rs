#![allow(unsafe_op_in_unsafe_fn)]
use std::{
    path::Path,
    ptr::{null, null_mut},
    sync::atomic::{AtomicUsize, Ordering},
};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::StationsAndDesktops::*, UI::WindowsAndMessaging::*,
};

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(hwnd: HWND, dc: HDC, flags: u32) -> i32;
}

thread_local! { static PRIVATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

pub(crate) fn is_private() -> bool {
    PRIVATE.with(|p| p.get())
}
pub fn isolated(f: impl FnOnce() -> Result<(), String> + Send + 'static) -> Result<(), String> {
    own_desktop(f,0)
}
pub fn test_hotkeys() -> Result<(),String> {
    // This flag applies only to a new, invisible test desktop, never to
    // the user's input desktop. Nothing is typed or recorded.
    own_desktop(crate::win::review_hotkeys,DESKTOP_HOOKCONTROL)
}
fn own_desktop(f: impl FnOnce() -> Result<(), String> + Send + 'static, extra:u32) -> Result<(), String> {
    let name: Vec<u16> = format!("AnimoriInkFixture{}", std::process::id())
        .encode_utf16()
        .chain([0])
        .collect();
    // No desktop switch. A fresh thread has no windows or hooks to transfer.
    let desk = unsafe {
        CreateDesktopW(
            name.as_ptr(),
            null(),
            null(),
            0,
            DESKTOP_CREATEWINDOW | DESKTOP_CREATEMENU | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS | extra,
            null(),
        )
    };
    if desk.is_null() {
        return Err(format!(
            "Private desktop unavailable: {}",
            std::io::Error::last_os_error()
        ));
    }
    let handle = desk as usize;
    let result = std::thread::spawn(move || {
        if unsafe { SetThreadDesktop(handle as _) } == 0 {
            return Err(format!(
                "Private desktop attach failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        PRIVATE.with(|p| p.set(true));
        f()
    })
    .join()
    .unwrap_or_else(|_| Err("Private desktop fixture panicked".into()));
    unsafe {
        CloseDesktop(desk);
    }
    result
}

pub unsafe fn show_capture(hwnd: HWND, path: &Path, paints: &AtomicUsize,
    after_reveal:impl FnOnce()->Result<(),String>) -> Result<(), String> {
    if !PRIVATE.with(|p| p.get()) {
        return Err("Refusing to show fixture outside private desktop".into());
    }
    let verify = || {
        let before = paints.load(Ordering::Relaxed);
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
        if IsWindowVisible(hwnd) == 0 || paints.load(Ordering::Relaxed) <= before {
            return Err("Shown fixture did not complete a WM_PAINT".to_string());
        }
        Ok(())
    };
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    verify()?;
    ShowWindow(hwnd, SW_HIDE);
    if IsWindowVisible(hwnd) != 0 {
        return Err("Fixture did not hide".into());
    }
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    verify()?;
    let mut outer: RECT = std::mem::zeroed();
    if GetWindowRect(hwnd, &mut outer) == 0 {
        return Err("No fixture bounds".into());
    }
    let (w, h) = (outer.right - outer.left, outer.bottom - outer.top);
    for dw in [-29, 0] {
        if SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            w + dw,
            h,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        ) == 0
        {
            return Err("Resize failed".into());
        }
        verify()?;
    }
    after_reveal()?;
    let mut rc: RECT = std::mem::zeroed();
    if GetClientRect(hwnd, &mut rc) == 0
        || !(100..=2500).contains(&rc.right)
        || !(100..=1800).contains(&rc.bottom)
    {
        return Err("Invalid fixture capture geometry".into());
    }
    let (w, h) = (rc.right, rc.bottom);
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return Err("Cannot create capture DC".into());
    }
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let image = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if image.is_null() || bits.is_null() {
        DeleteDC(dc);
        return Err("Cannot create capture image".into());
    }
    let old = SelectObject(dc, image as _);
    // PW_CLIENTONLY: send the actual HWNDs their WM_PRINT/WM_PRINTCLIENT
    // synchronously; do not reuse a compositor frame after earlier resize.
    let ok = PrintWindow(hwnd, dc, 1);
    GdiFlush();
    let p = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize);
    let variegated = p.chunks_exact(4).any(|c| c[..3] != p[..3]);
    // Non-window cutouts show neutral backing, not the printer's white page.
    // Proof captures no real desktop. Copy every actual window pixel as-is.
    let region=CreateRectRgn(0,0,1,1);
    let shaped=!region.is_null() && GetWindowRgn(hwnd,region)!=0;
    let rgb:Vec<u8>=p.chunks_exact(4).enumerate().flat_map(|(i,c)| {
        if shaped && PtInRegion(region,(i % w as usize) as i32,(i / w as usize) as i32)==0 {
            [0x20,0x1d,0x1e]
        } else {[c[2],c[1],c[0]]}
    }).collect();
    if !region.is_null(){DeleteObject(region);}
    SelectObject(dc, old);
    DeleteObject(image as _);
    DeleteDC(dc);
    if ok == 0 || !variegated {
        return Err(
            "PrintWindow did not capture meaningful app pixels; no desktop capture attempted"
                .into(),
        );
    }
    let file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(file, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .and_then(|mut e| e.write_image_data(&rgb))
        .map_err(|e| e.to_string())?;
    ShowWindow(hwnd, SW_HIDE);
    Ok(())
}
