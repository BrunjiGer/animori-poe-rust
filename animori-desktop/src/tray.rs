#![allow(unsafe_op_in_unsafe_fn)]
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::*,
    UI::{
        Controls::{
            DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED, ODT_MENU,
        },
        HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi},
        Shell::*,
        WindowsAndMessaging::*,
    },
};

pub const CALLBACK: u32 = WM_APP + 20;
pub const SHOW: u32 = 20_101;
pub const JOURNAL: u32 = 20_102;
pub const EXIT: u32 = 20_103;
pub const SETTINGS: u32 = 20_104;
pub const SOUND_PACK: u32 = 20_105;
const STYLE_DATA: usize = 0xa710_0000;
pub const LAST_PRICE: u32 = 20_106;
pub const TOOLS:u32=20_107;
pub const WEALTH:u32=20_108;
const ITEMS: [(u32, &str); 8] = [
    (SHOW, "Loot Ledger"),
    (LAST_PRICE, "Last Price Check"),
    (TOOLS, "Item tools"),
    (WEALTH, "Wealth Tracker"),
    (JOURNAL, "Farm Journal"),
    (SOUND_PACK, "Animori Sound Pack"),
    (SETTINGS, "Settings"),
    (EXIT, "Exit"),
];
const ID: u32 = 1;
// NIN_KEYSELECT = NIN_SELECT | NINF_KEY in ShellAPI.h.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub struct Tray {
    data: NOTIFYICONDATAW,
    pub restart: u32,
    pub available: bool,
    pub modern: bool,
    owned: [HICON; 2],
}
impl Tray {
    pub unsafe fn create(window: HWND, register: bool) -> Self {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = window;
        data.uID = ID;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = CALLBACK;
        let dpi = GetDpiForSystem().max(96);
        let small = GetSystemMetricsForDpi(SM_CXSMICON, dpi).max(16) as u32;
        let big = GetSystemMetricsForDpi(SM_CXICON, dpi).max(32) as u32;
        let owned = [crate::tray_icon::load(small), crate::tray_icon::load(big)];
        data.hIcon = if owned[0].is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            owned[0]
        };
        // Exactly the same original A in the shell tray and the application.
        SendMessageW(
            window,
            WM_SETICON,
            ICON_SMALL as WPARAM,
            data.hIcon as LPARAM,
        );
        SendMessageW(
            window,
            WM_SETICON,
            ICON_BIG as WPARAM,
            if owned[1].is_null() {
                data.hIcon
            } else {
                owned[1]
            } as LPARAM,
        );
        let tip = wide("Animori Poe Native Preview");
        data.szTip[..tip.len()].copy_from_slice(&tip);
        let restart = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        let mut this = Self {
            data,
            restart,
            available: false,
            modern: false,
            owned,
        };
        if register {
            this.add();
        }
        this
    }
    pub unsafe fn add(&mut self) {
        self.available = Shell_NotifyIconW(NIM_ADD, &self.data) != 0;
        self.modern = false;
        if self.available {
            self.data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            self.modern = Shell_NotifyIconW(NIM_SETVERSION, &self.data) != 0;
        }
    }
    pub unsafe fn focus(&self) {
        if self.available {
            Shell_NotifyIconW(NIM_SETFOCUS, &self.data);
        }
    }
    // Version 4 supplies anchor coordinates for mouse/keyboard activation.
    pub unsafe fn menu(&self, wp: usize, have_price: bool) -> u32 {
        let owner = self.data.hWnd;
        let mut p: POINT = std::mem::zeroed();
        if self.modern {
            p.x = wp as u16 as i16 as i32;
            p.y = (wp >> 16) as u16 as i16 as i32;
        }
        if !self.modern || (p.x, p.y) == (-1, -1) {
            GetCursorPos(&mut p);
        }
        let menu = make_menu(true).or_else(|| make_menu(false));
        let Some(menu) = menu else {
            return 0;
        };
        if !have_price {
            EnableMenuItem(menu, LAST_PRICE, MF_BYCOMMAND | MF_GRAYED);
        }
        SetForegroundWindow(owner);
        let choice = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            owner,
            std::ptr::null(),
        ) as u32;
        PostMessageW(owner, WM_NULL, 0, 0);
        DestroyMenu(menu);
        if choice == 0 {
            self.focus();
        }
        choice
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        if self.available {
            // Remove only this app's icon, never touch other applications.
            unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data) };
        }
        unsafe {
            if IsWindow(self.data.hWnd) != 0 {
                SendMessageW(self.data.hWnd, WM_SETICON, ICON_SMALL as WPARAM, 0);
                SendMessageW(self.data.hWnd, WM_SETICON, ICON_BIG as WPARAM, 0);
            }
            for h in self.owned {
                if !h.is_null() {
                    DestroyIcon(h);
                }
            }
        }
    }
}

unsafe fn make_menu(styled: bool) -> Option<HMENU> {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return None;
    }
    let passed = ITEMS.iter().enumerate().all(|(i, (id, label))| {
        let mut name = wide(label);
        let entry = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_ID | MIIM_STRING | MIIM_FTYPE | MIIM_DATA,
            fType: if styled { MFT_OWNERDRAW } else { MFT_STRING },
            wID: *id,
            dwItemData: if styled { STYLE_DATA + i } else { 0 },
            dwTypeData: name.as_mut_ptr(),
            cch: (name.len() - 1) as u32,
            ..std::mem::zeroed()
        };
        // MIIM_STRING keeps the real command name available to Windows even
        // though we're drawing the visuals. Native menu tracks keyboard/Escape.
        InsertMenuItemW(menu, i as u32, 1, &entry) != 0
    });
    if !passed {
        DestroyMenu(menu);
        return None;
    }
    SetMenuDefaultItem(menu, SHOW, 0);
    Some(menu)
}

fn record(data: usize, id: u32) -> Option<(u32, &'static str)> {
    data.checked_sub(STYLE_DATA)
        .and_then(|i| ITEMS.get(i))
        .filter(|r| r.0 == id)
        .copied()
}

pub unsafe fn themed_message(msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if wp != 0 || lp == 0 {
        return None;
    }
    let dpi = GetDpiForSystem().max(96);
    let scale = |v: i32| (v * dpi as i32 + 48) / 96;
    if msg == WM_MEASUREITEM {
        let m = &mut *(lp as *mut MEASUREITEMSTRUCT);
        if m.CtlType != ODT_MENU {
            return None;
        }
        record(m.itemData, m.itemID)?;
        m.itemWidth = scale(215) as u32;
        m.itemHeight = scale(35) as u32;
        return Some(1);
    }
    if msg != WM_DRAWITEM {
        return None;
    }
    let d = &*(lp as *const DRAWITEMSTRUCT);
    if d.CtlType != ODT_MENU {
        return None;
    }
    let (_, label) = record(d.itemData, d.itemID)?;
    popup_row(d, label, scale);
    Some(1)
}

unsafe fn popup_row(d: &DRAWITEMSTRUCT, title: &str, p: impl Fn(i32) -> i32) {
    use crate::price_ui::{editorial_font, fill, polygon, rgb};
    let r = d.rcItem;
    let (l, t, z, b) = (r.left, r.top, r.right, r.bottom);
    let selected = d.itemState & ODS_SELECTED != 0;
    let main = d.itemID == SHOW;
    let bg = if selected { 0x712126 } else { 0x191516 };
    fill(d.hDC, r, bg);
    if main {
        polygon(
            d.hDC,
            &[
                (l + p(8), t + p(5)),
                (z - p(9), t + p(5)),
                (z - p(16), b - p(5)),
                (l + p(4), b - p(5)),
            ],
            if selected { 0xd23c47 } else { 0xb0232d },
        );
    } else if selected {
        fill(
            d.hDC,
            RECT {
                right: l + p(3),
                ..r
            },
            0xe8c294,
        );
    }
    fill(
        d.hDC,
        RECT {
            left: l + p(12),
            right: z - p(11),
            top: b - p(1),
            ..r
        },
        0x4b3935,
    );
    let foreground = if d.itemState & ODS_DISABLED != 0 {
        0xb4a69d
    } else {
        0xf5e8d1
    };
    let mut rect = RECT {
        left: l + p(16),
        right: z - p(11),
        ..r
    };
    let text = wide(title);
    let font = editorial_font(
        p(14),
        if main { FW_BOLD } else { FW_NORMAL } as i32,
        "Segoe UI",
        main,
    );
    let old = SelectObject(d.hDC, font);
    SetBkMode(d.hDC, TRANSPARENT as i32);
    SetTextColor(d.hDC, rgb(foreground));
    DrawTextW(
        d.hDC,
        text.as_ptr(),
        (text.len() - 1) as i32,
        &mut rect,
        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
    SelectObject(d.hDC, old);
    DeleteObject(font);
    if d.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(
            d.hDC,
            &RECT {
                left: l + p(6),
                right: z - p(6),
                top: t + p(2),
                bottom: b - p(2),
            },
        );
    }
}

/// Actual menu records and DRAWITEM handlers rendered to an app-owned bitmap.
pub unsafe fn prove(root: HWND, path: &std::path::Path) -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    ensure!(crate::visible_probe::is_private() && IsWindowVisible(root) == 0);
    ensure!(
        SendMessageW(root, WM_GETICON, ICON_SMALL as usize, 0) != 0
            && SendMessageW(root, WM_GETICON, ICON_BIG as usize, 0) != 0,
        "Window did not receive app icons"
    );
    for themed in [true, false] {
        let menu = make_menu(themed).context("Native menu allocation")?;
        let status = (|| -> anyhow::Result<()> {
            ensure!(GetMenuItemCount(menu) == ITEMS.len() as i32);
            for (id, label) in ITEMS {
                let mut chars = [0u16; 96];
                let mut info = MENUITEMINFOW {
                    cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_FTYPE | MIIM_DATA | MIIM_STRING | MIIM_ID,
                    dwTypeData: chars.as_mut_ptr(),
                    cch: chars.len() as u32,
                    ..std::mem::zeroed()
                };
                ensure!(GetMenuItemInfoW(menu, id, 0, &mut info) != 0);
                ensure!(
                    String::from_utf16_lossy(&chars[..info.cch as usize]) == label,
                    "Native accessible item name missing for {id}"
                );
                ensure!((info.fType & MFT_OWNERDRAW != 0) == themed);
                if themed {
                    let mut m = MEASUREITEMSTRUCT {
                        CtlType: ODT_MENU,
                        itemID: id,
                        itemData: info.dwItemData,
                        ..std::mem::zeroed()
                    };
                    ensure!(
                        SendMessageW(
                            root,
                            WM_MEASUREITEM,
                            0,
                            &mut m as *mut MEASUREITEMSTRUCT as LPARAM
                        ) != 0
                            && m.itemHeight >= 35
                    );
                }
            }
            Ok(())
        })();
        DestroyMenu(menu);
        status?;
    }
    let (w, h) = (510, 360);
    let dc = CreateCompatibleDC(null_mut());
    ensure!(!dc.is_null());
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let mut bits = null_mut();
    let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if dib.is_null() || bits.is_null() {
        DeleteDC(dc);
        anyhow::bail!("Tray proof surface unavailable");
    }
    let old = SelectObject(dc, dib);
    let display = (|| -> anyhow::Result<Vec<u8>> {
        use crate::price_ui::fill;
        fill(
            dc,
            RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            },
            0x141416,
        );
        fill(
            dc,
            RECT {
                left: 15,
                top: 14,
                right: w - 15,
                bottom: 54,
            },
            0xb0232d,
        );
        let out = |phrase: &str, x: i32, y: i32| {
            let text = wide(phrase);
            let prior = SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, crate::price_ui::rgb(0xf6e8cc));
            TextOutW(dc, x, y, text.as_ptr(), (text.len() - 1) as i32);
            SelectObject(dc, prior);
        };
        out("ANIMORI POE  /  TRAY PROOF", 28, 26);
        for (i, (id, _)) in ITEMS.iter().enumerate() {
            let y = 69 + i as i32 * 37;
            let mut draw = DRAWITEMSTRUCT {
                CtlType: ODT_MENU,
                itemID: *id,
                itemAction: 1,
                itemState: if *id == SOUND_PACK { ODS_SELECTED } else { 0 },
                hDC: dc,
                rcItem: RECT {
                    left: 15,
                    top: y,
                    right: 259,
                    bottom: y + 37,
                },
                itemData: STYLE_DATA + i,
                ..std::mem::zeroed()
            };
            ensure!(
                SendMessageW(
                    root,
                    WM_DRAWITEM,
                    0,
                    &mut draw as *mut DRAWITEMSTRUCT as LPARAM
                ) != 0
            );
        }
        for (n, x, y) in [
            (16, 292, 131),
            (20, 336, 127),
            (24, 379, 123),
            (32, 427, 115),
        ] {
            let icon = crate::tray_icon::load(n);
            ensure!(!icon.is_null(), "No native {n}px icon");
            let actual = DrawIconEx(dc, x, y, icon, n as i32, n as i32, 0, null_mut(), DI_NORMAL);
            DestroyIcon(icon);
            ensure!(actual != 0);
            out(&format!("{n}px"), x, 159);
        }
        let big = crate::tray_icon::load(32);
        ensure!(!big.is_null());
        let actual = DrawIconEx(dc, 357, 188, big, 62, 62, 0, null_mut(), DI_NORMAL);
        DestroyIcon(big);
        ensure!(actual != 0);
        out("Native command rows + shared window & tray glyph", 16, 262);
        GdiFlush();
        Ok(
            std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize)
                .chunks_exact(4)
                .flat_map(|p| [p[2], p[1], p[0]])
                .collect(),
        )
    })();
    SelectObject(dc, old);
    DeleteObject(dib);
    DeleteDC(dc);
    let file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    let mut enc = png::Encoder::new(file, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&display?)?;
    println!("Actual taskbar icon raster and accessible menu rows; main window remained hidden.");
    Ok(())
}
pub fn event(wp: usize, lp: isize, modern: bool) -> Option<u32> {
    if modern && ((lp as usize >> 16) & 65535) as u32 != ID {
        return None;
    }
    if !modern && wp != ID as usize {
        return None;
    }
    let e = (lp as usize & 65535) as u32;
    match e {
        NIN_SELECT | NIN_KEYSELECT => Some(SHOW),
        WM_LBUTTONUP if !modern => Some(SHOW),
        WM_CONTEXTMENU => Some(0),
        WM_RBUTTONUP if !modern => Some(0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mouse_keyboard_menu_and_unknown_icon() {
        let current = |e| ((ID << 16) | e) as isize;
        assert_eq!(event(0, current(NIN_KEYSELECT), true), Some(SHOW));
        assert_eq!(event(0, current(WM_CONTEXTMENU), true), Some(0));
        assert_eq!(event(0, current(WM_RBUTTONUP), true), None);
        assert_eq!(event(0, (NIN_KEYSELECT | (2 << 16)) as isize, true), None);
        assert_eq!(event(ID as usize, WM_RBUTTONUP as isize, false), Some(0));
    }
}
