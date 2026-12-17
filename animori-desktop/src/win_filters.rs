//! Win32 Filters page with genuine controls over the native Ink paint.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::filter_workspace::{
    Input, MANAGED_FILE, SourceEntry, SourceScan, TierRow, Workspace, list_source_filters,
};
use anyhow::{Context, Result, ensure};
use std::{
    ffi::{OsString, c_void},
    fs,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows_sys::Win32::UI::Shell::{
    BFFM_INITIALIZED, BFFM_SETOKTEXT, BFFM_SETSELECTIONW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS,
    BROWSEINFOW, FOLDERID_Documents, KF_FLAG_DONT_VERIFY, SHBrowseForFolderW, SHGetKnownFolderPath,
    SHGetPathFromIDListW,
};

use crate::desk_ink;
pub(super) const F_NAV: i32 = 3000;
unsafe fn file_dialog(owner: HWND, caption: &str, filter: &str) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let cap = w(caption);
    // Win32 requires internal NUL separators plus a double-NUL tail.
    let spec: Vec<u16> = filter.encode_utf16().chain([0, 0]).collect();
    let mut ofn: OPENFILENAMEW = std::mem::zeroed();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = cap.as_ptr();
    ofn.lpstrFilter = spec.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER | OFN_NOCHANGEDIR;
    if GetOpenFileNameW(&mut ofn) == 0 {
        return None;
    }
    let last = buf.iter().position(|&c| c == 0)?;
    (last > 0).then(|| PathBuf::from(OsString::from_wide(&buf[..last])))
}
unsafe extern "system" fn folder_dialog_ready(
    hwnd: HWND,
    msg: u32,
    _: LPARAM,
    fixture: LPARAM,
) -> i32 {
    if msg == BFFM_INITIALIZED {
        SendMessageW(hwnd, BFFM_SETOKTEXT, 0, w("Save").as_ptr() as LPARAM);
        if fixture != 0 {
            SendMessageW(hwnd, BFFM_SETSELECTIONW, 1, fixture);
            let save = GetDlgItem(hwnd, IDOK);
            if !save.is_null() && window_text(save) == "Save" {
                PostMessageW(save, BM_CLICK, 0, 0);
            } else {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
    }
    0
}

pub(super) unsafe fn folder_dialog(owner: HWND, caption: &str, fixture: Option<&Path>) -> Option<PathBuf> {
    let initialized = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    if initialized < 0 {
        return None;
    }
    let result = (|| {
        let mut disp = [0u16; 260];
        let mut b: BROWSEINFOW = std::mem::zeroed();
        b.hwndOwner = owner;
        b.pszDisplayName = disp.as_mut_ptr();
        let title = w(caption);
        b.lpszTitle = title.as_ptr();
        b.ulFlags = BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS;
        let selected = fixture.map(|path| w(&path.to_string_lossy()));
        b.lpfn = Some(folder_dialog_ready);
        b.lParam = selected.as_ref().map_or(0, |wide| wide.as_ptr() as LPARAM);
        let path = SHBrowseForFolderW(&b);
        if path.is_null() {
            return None;
        }
        let mut name = [0u16; 260];
        let ok = SHGetPathFromIDListW(path, name.as_mut_ptr());
        CoTaskMemFree(path.cast::<c_void>());
        if ok == 0 {
            return None;
        }
        let i = name.iter().position(|&c| c == 0)?;
        Some(PathBuf::from(OsString::from_wide(&name[..i])))
    })();
    CoUninitialize();
    result
}
pub(super) const F_SOURCE: i32 = 3001;
const F_BROWSE: i32 = 3005;
const F_FOLDER: i32 = 3006;
const F_DOWNLOAD: i32 = 3009;
pub(super) const F_PACK_RESULT: u32 = WM_APP + 42;
pub(super) const F_SOURCES: i32 = 3008;
pub(super) const F_PICK_SOURCE: u32 = WM_APP + 39;
pub(super) const F_SOURCE_RESULT: u32 = WM_APP + 41;
const SOURCE_ROW: i32 = 32;
const SOURCE_MAX_VISIBLE: i32 = 7;
pub(super) const SOURCE_PANEL: u32 = 0x292020;
const F_UPDATE: i32 = 3002;
const F_PREV: i32 = 3003;
pub(super) const F_NEXT: i32 = 3004;
pub(super) const F_ROWS: i32 = 3007;
pub(super) const F_PICK_TIER: u32 = WM_APP + 37;
pub(super) const F_SCROLL_TIER: u32 = WM_APP + 38;
const VISIBLE_ROWS: i32 = 4;
pub(super) const FILTER_HEIGHT: i32 = 554;
const ROW_H: i32 = 51;
pub(super) const CREAM: u32 = 0xf0e2ce;
const INK: u32 = 0x231b18;
const MUTE: u32 = 0x674f47;
const RULE: u32 = 0xc4ad94;

#[derive(Default)]
pub(super) struct FiltersUi {
    work: Option<Workspace>,
    pub const_sample: Option<Input>,
    folder: Option<PathBuf>,
    source: HWND,
    source_list: HWND,
    source_actions: Vec<SourceChoice>,
    source_open: bool,
    source_job: Option<SourceJob>,
    source_directory: Option<PathBuf>,
    download: HWND,
    pack_job: Option<mpsc::Receiver<Result<(u32, PathBuf), String>>>,
    pack_source_at_start: Option<PathBuf>,
    source_fixture_dir: Option<tempfile::TempDir>,
    rows_hwnd: HWND,
    note: HWND,
    counter: HWND,
    prev: HWND,
    next: HWND,
    update: HWND,
    rows: Vec<TierRow>,
    status: String,
    test: Option<TestPaths>,
    fixture_dir: Option<tempfile::TempDir>,
}
#[derive(Clone)]
enum SourceChoice {
    File(SourceEntry),
    Notice(String),
    UseDocuments,
    Rollback,
}
impl SourceChoice {
    fn label(&self) -> String {
        match self {
            Self::File(entry) => entry.label(),
            Self::Notice(note) => note.clone(),
            Self::UseDocuments => "Use PoE 2 Documents folder".into(),
            Self::Rollback => "Restore previous managed copy".into(),
        }
    }
}

struct SourceJob {
    stop: Arc<AtomicBool>,
    rx: mpsc::Receiver<Result<SourceScan, String>>,
    custom: bool,
}
impl Drop for SourceJob {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

#[derive(Clone)]
struct TestPaths {
    source: PathBuf,
    folder: PathBuf,
    sound: PathBuf,
}

impl FiltersUi {
    pub(super) fn install_id(id: i32) -> bool {
        id == F_UPDATE
    }
    pub(super) fn context(&self) -> String {
        String::new()
    }
}

fn documents_filter_folder() -> Option<PathBuf> {
    unsafe {
        let mut result = std::ptr::null_mut();
        let hr = SHGetKnownFolderPath(
            &FOLDERID_Documents,
            KF_FLAG_DONT_VERIFY as u32,
            null_mut(),
            &mut result,
        );
        if hr < 0 || result.is_null() {
            CoTaskMemFree(result.cast());
            return None;
        }
        let mut n = 0;
        while *result.add(n) != 0 {
            n += 1;
        }
        let dir = PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(result, n)));
        CoTaskMemFree(result.cast());
        Some(dir.join("My Games").join("Path of Exile 2"))
    }
}

fn local_name(p: &Path) -> String {
    let s = p.to_string_lossy();
    s.strip_prefix(r"\\?\").unwrap_or(&s).into()
}

pub(super) fn visible_sample() -> Result<Input> {
    if let Some(p) = std::env::var_os("ANIMORI_PROOF_FILTER").filter(|p| !p.is_empty()) {
        return Input::local(Path::new(&p));
    }
    let authored = b"# View fixture only\nShow # tier: S\n    Class \"Rings\"\n    PlayAlertSound 6 100\nShow # tier: A\n    Class \"Belts\"\n    PlayAlertSound 11 100\nShow # tier: B\n    Class \"Gloves\"\n    PlayAlertSound 2 100\nShow # tier: C\n    Class \"Boots\"\n";
    let dir = tempfile::tempdir()?;
    let p = dir.path().join("Fixture.filter");
    std::fs::write(&p, authored)?;
    let mut i = Input::local(&p)?;
    i.label = "Synthetic tier fixture".into();
    Ok(i)
}

fn tier_badge(label: &str) -> (String, u32) {
    let last = label
        .split_whitespace()
        .last()
        .unwrap_or(label)
        .trim_matches(['-', '_', ':']);
    let code: String = last.chars().take(3).collect();
    let color = match last.to_ascii_uppercase().as_str() {
        "S" => 0xa56b1e,
        "A" => 0x9f2931,
        "B" => 0x6e4a77,
        "C" => 0x45596e,
        _ => 0x5e4d46,
    };
    (code.to_uppercase(), color)
}
fn display_sfx(row: &TierRow, custom: Option<&str>) -> String {
    if !row.editable {
        return "Disabled by rule".into();
    }
    if let Some(c) = custom {
        return c.into();
    }
    match row.sounds.as_slice() {
        [] => "Silent".into(),
        [one] if row.silent_blocks == 0 => one.clone(),
        [one] => format!("{one} + silent"),
        many => format!(
            "{} + {} more",
            many[0],
            many.len() - 1 + usize::from(row.silent_blocks > 0)
        ),
    }
}

unsafe fn cut(dc: HDC, r: RECT, skew: i32, color: u32, background: u32) {
    let height = r.bottom - r.top;
    if height <= 0 || r.right - r.left <= skew + 2 {
        return;
    }
    let brush = CreateSolidBrush(desk::rgb(color));
    if brush.is_null() {
        return;
    }
    // The fill stays native. Only the two fractional edge pixels per scanline
    // are composited, so little controls never allocate high-resolution buffers.
    let blend = |covered: u32| {
        let channel = |shift: u32| {
            (((color >> shift & 255) * covered
                + (background >> shift & 255) * (256 - covered)
                + 128)
                / 256)
                << shift
        };
        desk::rgb(channel(16) | channel(8) | channel(0))
    };
    for y in 0..height {
        let offset = (128 * skew * (2 * y + 1)) / height;
        let left = r.left + skew - (offset + 255) / 256;
        let right = r.right - (offset + 255) / 256;
        let frac = (offset % 256) as u32;
        let left_body = left + i32::from(frac != 0);
        FillRect(
            dc,
            &RECT {
                left: left_body,
                top: r.top + y,
                right,
                bottom: r.top + y + 1,
            },
            brush,
        );
        if frac != 0 {
            SetPixelV(dc, left, r.top + y, blend(frac));
            SetPixelV(dc, right, r.top + y, blend(256 - frac));
        }
    }
    DeleteObject(brush as HGDIOBJ);
}
unsafe fn stroke(dc: HDC, points: &[POINT], color: u32, width: i32) {
    let pen = CreatePen(PS_SOLID, width.max(1), desk::rgb(color));
    if pen.is_null() {
        return;
    }
    let old = SelectObject(dc, pen as HGDIOBJ);
    Polyline(dc, points.as_ptr(), points.len() as i32);
    SelectObject(dc, old);
    DeleteObject(pen as HGDIOBJ);
}

/// Only Filters' masthead/CTA buttons need this custom treatment. Keep the
/// native focus/disabled/button activation paths and original styling elsewhere.
pub(super) unsafe fn editorial_button(d: &DRAWITEMSTRUCT, font: HFONT, id: i32) -> bool {
    if !theme::filter_mode()
        || ![
            F_NAV, F_UPDATE, F_SOURCE, F_BROWSE, F_FOLDER, F_DOWNLOAD, F_PREV, F_NEXT, UI_MODE, BTN_MODE,
            BSETTINGS, BMIN, BCLOSE,
        ]
        .contains(&id)
    {
        return false;
    }
    let r = d.rcItem;
    let enabled = d.itemState & ODS_DISABLED == 0;
    let hot = theme::is_hot(d.hwndItem);
    let pressed = d.itemState & ODS_SELECTED != 0;
    let tiny = id == F_PREV || id == F_NEXT;
    let on_paper = [F_UPDATE, F_SOURCE, F_BROWSE, F_FOLDER, F_DOWNLOAD].contains(&id);
    let background = if on_paper {
        CREAM
    } else if tiny {
        CREAM
    } else {
        desk_ink::HEADER
    };
    price_ui::fill(d.hDC, r, background);
    let label = window_text(d.hwndItem);
    let mut rc = r;
    // Before a source exists, Download is the only valid primary action.
    // Keep its command ID and position stable when it becomes secondary.
    let onboarding = id == F_DOWNLOAD
        && GetWindowLongW(GetDlgItem(GetParent(d.hwndItem), F_UPDATE), GWL_STYLE) as u32 & WS_VISIBLE == 0;
    let fg = if id == F_NAV || id == F_UPDATE || onboarding {
        let tone = if !enabled {
            0xa99083
        } else if pressed {
            0x742128
        } else if hot {
            0x9f2931
        } else {
            0x94252d
        };
        cut(
            d.hDC,
            r,
            ((r.bottom - r.top) * 25 / 100).max(2),
            tone,
            background,
        );
        if id == F_UPDATE {
            let h = r.bottom - r.top;
            let cx = r.left + h / 2;
            let cy = (r.top + r.bottom) / 2;
            let rad = h / 5;
            let p = |x, y| POINT {
                x: cx + x * rad / 5,
                y: cy + y * rad / 5,
            };
            stroke(
                d.hDC,
                &[
                    p(-4, -1),
                    p(-4, -5),
                    p(0, -5),
                    p(4, -2),
                    p(5, 1),
                    p(3, 4),
                    p(0, 5),
                    p(-3, 4),
                ],
                0xffefd4,
                (h / 19).max(1),
            );
            stroke(
                d.hDC,
                &[p(-6, -4), p(-4, -1), p(-1, -3)],
                0xffefd4,
                (h / 19).max(1),
            );
            rc.left += h / 2 + 8;
        }
        0xffefd4
    } else if id == F_SOURCE {
        price_ui::fill(d.hDC, r, if hot { 0xe6d4b9 } else { 0xeaddc8 });
        price_ui::fill(
            d.hDC,
            RECT {
                top: r.bottom - 1,
                ..r
            },
            RULE,
        );
        let cy = (r.top + r.bottom) / 2;
        let cx = r.right - (r.bottom - r.top) / 2;
        let c = |x, y| POINT {
            x: cx + x,
            y: cy + y,
        };
        stroke(d.hDC, &[c(-5, -2), c(0, 3), c(5, -2)], MUTE, 1);
        rc.left += 12;
        rc.right = cx - 12;
        INK
    } else if on_paper || tiny {
        if hot && enabled {
            price_ui::fill(d.hDC, r, 0xe3d2b7);
        }
        if enabled { MUTE } else { 0x9d8374 }
    } else {
        if hot {
            price_ui::fill(d.hDC, r, 0x2f2223);
        }
        0xe7d5c0
    };
    desk::literal(
        d.hDC,
        font,
        &label,
        rc,
        fg,
        (if id == F_SOURCE { DT_LEFT } else { DT_CENTER })
            | DT_SINGLELINE
            | DT_VCENTER
            | DT_END_ELLIPSIS
            | DT_NOPREFIX,
    );
    if d.itemState & ODS_FOCUS != 0 {
        let z = RECT {
            left: r.left + 3,
            top: r.top + 3,
            right: r.right - 3,
            bottom: r.bottom - 3,
        };
        DrawFocusRect(d.hDC, &z);
    }
    true
}

unsafe extern "system" fn tier_list_proc(
    h: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(tier_list_proc), id);
    }
    if msg == WM_GETDLGCODE && lparam != 0 {
        let trigger = &*(lparam as *const MSG);
        if trigger.message == WM_KEYDOWN
            && (trigger.wParam == VK_RETURN as usize || trigger.wParam == VK_SPACE as usize)
        {
            return DefSubclassProc(h, msg, wparam, lparam) | DLGC_WANTMESSAGE as isize;
        }
    }
    if msg == WM_KEYDOWN && (wparam == VK_RETURN as usize || wparam == VK_SPACE as usize) {
        PostMessageW(GetParent(h), F_PICK_TIER, h as usize, 0);
        return 0;
    }
    if msg == WM_MOUSEWHEEL {
        let top = SendMessageW(h, LB_GETTOPINDEX, 0, 0) as i32;
        let count = SendMessageW(h, LB_GETCOUNT, 0, 0) as i32;
        let delta = ((wparam >> 16) as i16 as i32) / 120;
        let next = (top - delta.saturating_mul(2)).clamp(0, (count - VISIBLE_ROWS).max(0));
        SendMessageW(h, LB_SETTOPINDEX, next as usize, 0);
        PostMessageW(GetParent(h), F_SCROLL_TIER, h as usize, 0);
        return 0;
    }
    let result = DefSubclassProc(h, msg, wparam, lparam);
    if msg == WM_LBUTTONUP {
        let x = lparam as i16 as i32;
        let mut r: RECT = std::mem::zeroed();
        if GetClientRect(h, &mut r) != 0 && x > r.right * 69 / 100 {
            PostMessageW(GetParent(h), F_PICK_TIER, h as usize, 0);
        }
    }
    if msg == WM_KEYDOWN {
        PostMessageW(GetParent(h), F_SCROLL_TIER, h as usize, 0);
    }
    result
}

unsafe extern "system" fn source_list_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(source_list_proc), id);
    }
    let activate = |key| [VK_SPACE, VK_RETURN, VK_ESCAPE].contains(&(key as u16));
    if msg == WM_GETDLGCODE && lp != 0 {
        let trigger = &*(lp as *const MSG);
        if trigger.message == WM_KEYDOWN && activate(trigger.wParam) {
            return DefSubclassProc(hwnd, msg, wp, lp) | DLGC_WANTMESSAGE as isize;
        }
    }
    if msg == WM_KEYDOWN && activate(wp) {
        PostMessageW(
            GetParent(hwnd),
            F_PICK_SOURCE,
            hwnd as usize,
            isize::from(wp == VK_ESCAPE as usize),
        );
        return 0;
    }
    if msg == WM_MOUSEWHEEL {
        let top = SendMessageW(hwnd, LB_GETTOPINDEX, 0, 0) as i32;
        let limit = (SendMessageW(hwnd, LB_GETCOUNT, 0, 0) as i32 - SOURCE_MAX_VISIBLE).max(0);
        let step = ((wp >> 16) as i16 as i32) / 120;
        SendMessageW(
            hwnd,
            LB_SETTOPINDEX,
            (top - 2 * step).clamp(0, limit) as usize,
            0,
        );
        return 0;
    }
    let result = DefSubclassProc(hwnd, msg, wp, lp);
    if msg == WM_LBUTTONUP {
        let hit = SendMessageW(hwnd, LB_ITEMFROMPOINT, 0, lp) as u32;
        if hit >> 16 == 0 {
            PostMessageW(GetParent(hwnd), F_PICK_SOURCE, hwnd as usize, 0);
        }
    }
    result
}

impl App {
    pub(super) unsafe fn build_filters(&mut self) {
        KillTimer(self.root, STATUS_TIMER);
        self.mode = Mode::Filters;
        self.clear_offers();
        self.resize(false);
        self.plain_reset("Animori Poe Native | Animori Sound Pack");
        self.btn(crate::filter_workspace::SOUND_PACK, F_NAV, 422, 8, 142);
        self.btn("Loot Ledger", UI_MODE, 570, 8, 110);
        self.btn("Farm Journal", BTN_MODE, 691, 8, 108);
        self.btn("Settings", BSETTINGS, 807, 8, 83);
        self.btn("–", BMIN, 895, 8, 43);
        self.btn("×", BCLOSE, 953, 8, 31);
        if self.filter_ui.work.is_none() {
            let path = if self.fixture {
                if let Some(d) = &self.filter_ui.fixture_dir {
                    Ok(d.path().to_owned())
                } else {
                    tempfile::tempdir()
                        .map(|d| {
                            let p = d.path().to_path_buf();
                            self.filter_ui.fixture_dir = Some(d);
                            p
                        })
                        .map_err(Into::into)
                }
            } else {
                self.store.filters_directory()
            };
            match path.and_then(|p| Workspace::open(&p)) {
                Ok(ws) => {
                    self.filter_ui.folder = ws.profile.destination.clone();
                    self.filter_ui.work = Some(ws);
                }
                Err(e) => self.filter_ui.status = format!("Cannot open Animori Sound Pack: {e}"),
            }
        }
        // Only refresh the already chosen file; no traversal or networking
        // occurs while opening this page. Per-rule overrides are in the saved
        // workspace, keyed by that same source path, and remain untouched.
        self.refresh_selected_source();
        self.filter_ui.rows_hwnd = self.control(
            "LISTBOX",
            "Drop sound tiers",
            F_ROWS,
            WS_TABSTOP
                | WS_CLIPSIBLINGS
                | LBS_OWNERDRAWFIXED as u32
                | LBS_HASSTRINGS as u32
                | LBS_NOTIFY as u32
                | LBS_NOINTEGRALHEIGHT as u32,
            69,
            247,
            872,
            ROW_H * VISIBLE_ROWS,
        );
        SetWindowSubclass(self.filter_ui.rows_hwnd, Some(tier_list_proc), 149, 0);
        SendMessageW(
            self.filter_ui.rows_hwnd,
            LB_SETITEMHEIGHT,
            0,
            self.sp(ROW_H) as isize,
        );
        self.filter_ui.note = self.label("", 80, 272, 808, 52);
        self.filter_ui.source = self.btn("Choose filter", F_SOURCE, 69, 478, 178);
        self.filter_ui.download = self.btn("Download filter + sounds", F_DOWNLOAD, 253, 478, 190);
        EnableWindow(self.filter_ui.download, self.filter_ui.pack_job.is_none() as i32);
        self.btn("Browse…", F_BROWSE, 449, 478, 73);
        self.btn("Folder…", F_FOLDER, 524, 478, 72);
        self.filter_ui.counter = self.label("", 603, 484, 62, 24);
        self.filter_ui.prev = self.btn("‹", F_PREV, 664, 473, 29);
        self.filter_ui.next = self.btn("›", F_NEXT, 694, 473, 29);
        self.filter_ui.update = self.btn("Update Sound Pack", F_UPDATE, 744, 473, 197);
        self.place(self.filter_ui.update, 744, 474, 197, 40);
        self.c.status = self.label("", 69, 529, 870, 23);
        self.filter_ui.source_open = false;
        self.filter_ui.source_job = None;
        self.filter_ui.source_actions.clear();
        self.filter_ui.source_list = self.control(
            "LISTBOX",
            "Local filters",
            F_SOURCES,
            WS_TABSTOP
                | WS_CLIPSIBLINGS
                | LBS_OWNERDRAWFIXED as u32
                | LBS_HASSTRINGS as u32
                | LBS_NOINTEGRALHEIGHT as u32
                | LBS_NOTIFY as u32,
            69,
            249,
            351,
            SOURCE_ROW * SOURCE_MAX_VISIBLE,
        );
        SetWindowSubclass(self.filter_ui.source_list, Some(source_list_proc), 150, 0);
        ShowWindow(self.filter_ui.source_list, SW_HIDE);
        self.refresh_filter_rows(false);
    }

    fn refresh_selected_source(&mut self) {
        let Some(path) = self.filter_ui.work.as_ref().and_then(|w| w.source_path()) else {
            return;
        };
        match Input::local(path) {
            Ok(candidate) => {
                let old = self.filter_ui.const_sample.as_ref();
                let same = old.is_some_and(|prev| {
                    prev.source_path == candidate.source_path && prev.hash() == candidate.hash()
                });
                if !same {
                    self.filter_ui.status = if old.is_some() {
                        "Source refreshed. Review its tiers; the installed copy is unchanged."
                            .into()
                    } else {
                        "Saved source loaded. The installed copy is unchanged.".into()
                    };
                    self.filter_ui.const_sample = Some(candidate);
                }
            }
            Err(_) => {
                self.filter_ui.status =
                    "The last source is unavailable. Choose it again; no installed copy changed."
                        .into();
                self.filter_ui.const_sample = None;
            }
        }
    }

    unsafe fn refresh_filter_rows(&mut self, keep: bool) {
        let previous = if keep {
            SendMessageW(self.filter_ui.rows_hwnd, LB_GETCURSEL, 0, 0) as i32
        } else {
            -1
        };
        let top = if keep {
            SendMessageW(self.filter_ui.rows_hwnd, LB_GETTOPINDEX, 0, 0) as i32
        } else {
            0
        };
        self.filter_ui.rows = self
            .filter_ui
            .const_sample
            .as_ref()
            .map(Input::tiers)
            .unwrap_or_default();
        let h = self.filter_ui.rows_hwnd;
        SendMessageW(h, LB_RESETCONTENT, 0, 0);
        for row in &self.filter_ui.rows {
            let current = self
                .filter_ui
                .work
                .as_ref()
                .and_then(|ws| ws.tier_sound(&row.id));
            let text = format!("{} — {}", row.label, display_sfx(row, current));
            SendMessageW(h, LB_ADDSTRING, 0, w(&text).as_ptr() as LPARAM);
        }
        if previous >= 0 && (previous as usize) < self.filter_ui.rows.len() {
            SendMessageW(h, LB_SETCURSEL, previous as usize, 0);
        }
        SendMessageW(
            h,
            LB_SETTOPINDEX,
            top.clamp(0, (self.filter_ui.rows.len() as i32 - VISIBLE_ROWS).max(0)) as usize,
            0,
        );
        let input = self.filter_ui.const_sample.as_ref();
        if !self.filter_ui.source_open {
            self.place_filter_tiers(VISIBLE_ROWS, true);
        }
        show(
            self.filter_ui.note,
            if input.is_some() {
                "No explicit sound tiers in this filter. Update keeps the original rules and sounds."
            } else {
                "New here? Download filter + sounds. In PoE 2, select Animori Sound Pack - Official.\r\nAlready have a filter? Choose filter to edit its tier sounds in a separate copy."
            },
        );
        EnableWindow(
            self.filter_ui.update,
            (input.is_some() && self.filter_ui.work.is_some()) as i32,
        );
        ShowWindow(self.filter_ui.update, if input.is_some() { SW_SHOWNA } else { SW_HIDE });
        show(self.filter_ui.download, if self.filter_ui.pack_job.is_some() {
            "Downloading..."
        } else { "Download filter + sounds" });
        InvalidateRect(self.filter_ui.download, null(), 0);
        let has_overrides = self.official_overrides();
        show(self.filter_ui.update, if has_overrides { "Apply my sounds" } else { "Update Sound Pack" });
        let selected = input
            .map(|source| {
                if source.label.ends_with(" (account cache)") {
                    source.label.clone()
                } else {
                    source
                        .source_path
                        .as_ref()
                        .and_then(|path| {
                            self.filter_ui
                                .source_directory
                                .as_deref()
                                .and_then(|root| {
                                    path.strip_prefix(root).ok().map(|r| r.as_os_str())
                                })
                                .or_else(|| path.file_name())
                        })
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| source.label.clone())
                }
            })
            .unwrap_or_else(|| "Choose filter".into());
        show(self.filter_ui.source, &selected);
        InvalidateRect(self.filter_ui.source, null(), 0);
        show(self.c.status, &self.filter_ui.status);
        self.refresh_filter_scroll();
        self.publish_style();
        theme::redraw(self.root);
    }

    pub(super) unsafe fn verify_pack_onboarding(&self) -> Result<()> {
        let visible = |h| GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0;
        ensure!(self.fixture && self.filter_ui.const_sample.is_none());
        ensure!(visible(self.filter_ui.download) && !visible(self.filter_ui.update)
            && window_text(self.filter_ui.download) == "Download filter + sounds");
        Ok(())
    }

    pub(super) unsafe fn filter_pick(&mut self, h: HWND) {
        if !matches!(self.mode, Mode::Filters) || h != self.filter_ui.rows_hwnd {
            return;
        }
        if let Err(e) = self.choose_tier(None) {
            self.filter_status(&format!("Cannot change sound: {e}"));
        }
        self.refresh_filter_rows(true);
    }

    pub(super) unsafe fn filter_scrolled(&mut self, h: HWND) {
        if matches!(self.mode, Mode::Filters) && h == self.filter_ui.rows_hwnd {
            self.refresh_filter_scroll();
        }
    }

    unsafe fn refresh_filter_scroll(&mut self) {
        let count = self.filter_ui.rows.len() as i32;
        let top = SendMessageW(self.filter_ui.rows_hwnd, LB_GETTOPINDEX, 0, 0).max(0) as i32;
        let shown = count > VISIBLE_ROWS;
        for h in [
            self.filter_ui.prev,
            self.filter_ui.next,
            self.filter_ui.counter,
        ] {
            ShowWindow(h, if shown { SW_SHOW } else { SW_HIDE });
        }
        if shown {
            show(
                self.filter_ui.counter,
                &format!(
                    "{}–{} / {}",
                    top + 1,
                    (top + VISIBLE_ROWS).min(count),
                    count
                ),
            );
            EnableWindow(self.filter_ui.prev, (top > 0) as i32);
            EnableWindow(self.filter_ui.next, (top + VISIBLE_ROWS < count) as i32);
        }
        InvalidateRect(self.filter_ui.rows_hwnd, null(), 1);
    }

    unsafe fn filter_status(&mut self, desc: &str) {
        self.filter_ui.status = desc.into();
        show(self.c.status, desc);
    }

    unsafe fn small_menu(&self, anchor: HWND, choices: &[(usize, String, bool)]) -> u32 {
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return 0;
        }
        for (id, label, enabled) in choices {
            AppendMenuW(
                popup,
                MF_STRING | if *enabled { MF_ENABLED } else { MF_GRAYED },
                *id,
                w(label).as_ptr(),
            );
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(anchor, &mut r);
        let y = if anchor == self.filter_ui.rows_hwnd {
            let index = SendMessageW(anchor, LB_GETCURSEL, 0, 0);
            let mut item: RECT = std::mem::zeroed();
            if index >= 0
                && SendMessageW(
                    anchor,
                    LB_GETITEMRECT,
                    index as usize,
                    (&mut item as *mut RECT) as isize,
                ) >= 0
            {
                r.top + item.bottom
            } else {
                r.bottom
            }
        } else {
            r.bottom
        };
        let x = if anchor == self.filter_ui.rows_hwnd {
            r.right - self.sp(224)
        } else {
            r.left
        };
        let item = TrackPopupMenu(
            popup,
            TPM_LEFTALIGN | TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            x,
            y,
            0,
            self.root,
            null(),
        );
        DestroyMenu(popup);
        item as u32
    }

    unsafe fn choose_tier(&mut self, forced: Option<u32>) -> Result<()> {
        let i = SendMessageW(self.filter_ui.rows_hwnd, LB_GETCURSEL, 0, 0) as usize;
        let Some(row) = self.filter_ui.rows.get(i).cloned().filter(|r| r.editable) else {
            return Ok(());
        };
        let ws = self
            .filter_ui
            .work
            .as_ref()
            .context("No Animori Sound Pack workspace")?;
        let saved = ws.tier_sound(&row.id).is_some();
        let original = if row.sounds.is_empty() {
            "Silent".into()
        } else {
            if row.silent_blocks > 0 {
                format!("{}, and silent rules", row.sounds.join(", "))
            } else {
                row.sounds.join(", ")
            }
        };
        let original: String = original.chars().take(94).collect();
        let picked = forced.unwrap_or_else(|| {
            self.small_menu(
                self.filter_ui.rows_hwnd,
                &[
                    (1, "Choose sound file…".into(), true),
                    (2, format!("Restore original · {original}"), saved),
                ],
            )
        });
        match picked {
            1 => {
                let path = self
                    .filter_ui
                    .test
                    .as_ref()
                    .map(|x| x.sound.clone())
                    .or_else(|| {
                        file_dialog(
                            self.root,
                            "Choose a sound for this tier",
                            "Sound files (*.wav;*.mp3;*.ogg)\0*.wav;*.mp3;*.ogg",
                        )
                    });
                let Some(path) = path else { return Ok(()) };
                let input = self
                    .filter_ui
                    .const_sample
                    .as_ref()
                    .context("Choose a filter first")?;
                let name = self
                    .filter_ui
                    .work
                    .as_mut()
                    .unwrap()
                    .select_tier_sound(input, &row.id, &path)?;
                self.filter_status(&format!(
                    "{name} selected for {}. Use {} to save your copy.",
                    row.label, if self.official_overrides() { "Apply my sounds" } else { "Update Sound Pack" }
                ));
            }
            2 => {
                self.filter_ui
                    .work
                    .as_mut()
                    .unwrap()
                    .reset_tier_sound(&row.id)?;
                self.filter_status(
                    "Original sound selected for this tier. Save your copy to apply it.",
                );
            }
            _ => (),
        }
        Ok(())
    }

    unsafe fn place_filter_tiers(&self, max: i32, note_allowed: bool) {
        let count = self.filter_ui.rows.len().min(VISIBLE_ROWS as usize) as i32;
        let rows = count.min(max);
        let height = self.sp(ROW_H) * rows;
        if rows > 0 {
            SetWindowPos(
                self.filter_ui.rows_hwnd,
                null_mut(),
                self.sp(69),
                self.sp(247),
                self.sp(872),
                height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else {
            ShowWindow(self.filter_ui.rows_hwnd, SW_HIDE);
        }
        ShowWindow(
            self.filter_ui.note,
            if count == 0 && note_allowed {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
    }

    pub(super) unsafe fn close_filter_sources(&mut self, restore_focus: bool) {
        self.filter_ui.source_job = None;
        let list = self.filter_ui.source_list;
        if !list.is_null() && self.filter_ui.source_open {
            self.filter_ui.source_open = false;
            ShowWindow(list, SW_HIDE);
            self.place_filter_tiers(VISIBLE_ROWS, true);
            if restore_focus {
                SetFocus(self.filter_ui.source);
            }
            show(self.c.status, &self.filter_ui.status);
        }
    }

    pub(super) unsafe fn toggle_filter_sources(&mut self) {
        let list = self.filter_ui.source_list;
        if list.is_null() {
            return;
        }
        if self.filter_ui.source_open {
            self.close_filter_sources(true);
            return;
        }
        self.open_filter_sources();
    }

    unsafe fn open_filter_sources(&mut self) {
        self.close_filter_sources(false);
        let ws = self.filter_ui.work.as_ref();
        let (directory, custom) = match ws.map(|w| w.source_folder()).transpose() {
            Ok(Some(Some(path))) => (Some(path), true),
            Ok(_) => (
                if self.fixture {
                    None
                } else {
                    documents_filter_folder()
                },
                false,
            ),
            Err(_) => (None, true),
        };
        self.filter_ui.source_directory = directory.clone();
        self.filter_ui.source_open = true;
        let Some(dir) = directory else {
            self.finish_source_scan(None, custom);
            return;
        };
        self.render_source_choices(
            vec![SourceChoice::Notice(
                "Searching this folder and its subfolders…".into(),
            )],
            "Looking for filters…",
        );
        let root = self.root as isize;
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, rx) = mpsc::channel();
        let created = std::thread::Builder::new()
            .name("poe-filter-discovery".into())
            .spawn(move || {
                let result = list_source_filters(&dir, &stop)
                    .map_err(|_| "Folder not available. Use Folder or Browse.".to_owned());
                if !stop.load(Ordering::Acquire) && tx.send(result).is_ok() {
                    unsafe {
                        PostMessageW(root as HWND, F_SOURCE_RESULT, 0, 0);
                    }
                }
            });
        if created.is_ok() {
            self.filter_ui.source_job = Some(SourceJob {
                stop: cancel,
                rx,
                custom,
            });
        } else {
            self.finish_source_scan(
                Some(Err(
                    "Could not start the folder scan. Use Browse or retry.".into()
                )),
                custom,
            );
        }
    }

    pub(super) unsafe fn read_filter_scan(&mut self) {
        let Some(job) = &self.filter_ui.source_job else {
            return;
        };
        let custom = job.custom;
        let answer = match job.rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("Folder scan ended before returning any results.".into())
            }
        };
        self.filter_ui.source_job = None;
        self.finish_source_scan(Some(answer), custom);
    }

    unsafe fn finish_source_scan(
        &mut self,
        result: Option<Result<SourceScan, String>>,
        custom: bool,
    ) {
        if !matches!(self.mode, Mode::Filters) || !self.filter_ui.source_open {
            return;
        }
        let (mut items, caption) = match result {
            Some(Ok(scan)) => {
                self.filter_ui.source_directory = Some(scan.root);
                let count = scan.files.len();
                let mut status = format!("{count} filters in this folder and subfolders");
                if scan.limited || scan.inaccessible > 0 {
                    status.push_str(" · partial results");
                }
                let mut found = Vec::new();
                if scan.limited || scan.inaccessible > 0 {
                    found.push(SourceChoice::Notice(format!(
                        "Partial scan: {} unreadable{}.",
                        scan.inaccessible,
                        if scan.limited {
                            ", safety limit reached"
                        } else {
                            ""
                        }
                    )));
                }
                if count == 0 {
                    found.push(SourceChoice::Notice(
                        "No filters found here. Use Folder or Browse.".into(),
                    ));
                }
                if scan.links > 0 {
                    status.push_str(&format!(" · {} linked entries skipped", scan.links));
                }
                if scan.rejected_cache > 0 {
                    status.push_str(&format!(
                        " · {} unrecognized cache files skipped",
                        scan.rejected_cache
                    ));
                }
                found.extend(scan.files.into_iter().map(SourceChoice::File));
                (found, status)
            }
            Some(Err(notice)) => (
                vec![SourceChoice::Notice(notice)],
                "No filter source folder could be read.".into(),
            ),
            None => (
                vec![SourceChoice::Notice(
                    "No filter folder selected. Use Folder or Browse.".into(),
                )],
                "Choose a local PoE 2 filter folder.".into(),
            ),
        };
        if custom {
            items.push(SourceChoice::UseDocuments);
        }
        if self
            .filter_ui
            .work
            .as_ref()
            .and_then(Workspace::current)
            .is_some()
        {
            items.push(SourceChoice::Rollback);
        }
        self.render_source_choices(items, &caption);
    }

    unsafe fn render_source_choices(&mut self, items: Vec<SourceChoice>, desc: &str) {
        let list = self.filter_ui.source_list;
        let selected = self
            .filter_ui
            .const_sample
            .as_ref()
            .and_then(|s| s.source_path.as_ref());
        let key = items.iter().position(
            |s| matches!(s, SourceChoice::File(source) if Some(&source.path) == selected),
        );
        let had_focus = GetFocus() == list;
        self.filter_ui.source_actions = items;
        let rows = self
            .filter_ui
            .source_actions
            .len()
            .max(1)
            .min(SOURCE_MAX_VISIBLE as usize) as i32;
        let h = self.sp(SOURCE_ROW) * rows;
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        SendMessageW(list, LB_SETITEMHEIGHT, 0, self.sp(SOURCE_ROW) as LPARAM);
        for row in &self.filter_ui.source_actions {
            SendMessageW(list, LB_ADDSTRING, 0, w(&row.label()).as_ptr() as LPARAM);
        }
        if let Some(i) = key {
            SendMessageW(list, LB_SETCURSEL, i, 0);
            SendMessageW(list, LB_SETTOPINDEX, i.saturating_sub(rows as usize - 1), 0);
        }
        let space = (self.sp(474) - h - self.sp(247)).max(0);
        self.place_filter_tiers(space / self.sp(ROW_H), self.sp(474) - h >= self.sp(326));
        SetWindowPos(
            list,
            HWND_TOP,
            self.sp(69),
            self.sp(474) - h,
            self.sp(351),
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        InvalidateRect(list, null(), 0);
        let focus = GetFocus();
        if !self.fixture
            && GetForegroundWindow() == self.root
            && (had_focus
                || focus == self.filter_ui.source
                || focus == GetDlgItem(self.root, F_FOLDER))
        {
            SetFocus(list);
        }
        show(self.c.status, desc);
    }

    unsafe fn wait_picker_fixture(&mut self) -> Result<()> {
        if let Some(job) = &self.filter_ui.source_job {
            let custom = job.custom;
            let outcome = job.rx.recv_timeout(Duration::from_secs(12))?;
            self.filter_ui.source_job = None;
            self.finish_source_scan(Some(outcome), custom);
        }
        Ok(())
    }
    unsafe fn choose_source_folder(&mut self, fixture: Option<&Path>) -> Result<()> {
        if let Some(dir) = folder_dialog(
            self.root,
            "Choose a PoE 2 folder to search, including its subfolders",
            fixture,
        ) {
            self.filter_ui
                .work
                .as_ref()
                .context("No Animori Sound Pack workspace")?
                .set_source_folder(Some(&dir))?;
            self.filter_status("Source folder saved. The selected filter was not changed.");
            self.open_filter_sources();
        }
        Ok(())
    }

    pub(super) unsafe fn filter_select_source(&mut self, hwnd: HWND, cancel: bool) {
        if !matches!(self.mode, Mode::Filters)
            || hwnd != self.filter_ui.source_list
            || !self.filter_ui.source_open
        {
            return;
        }
        if cancel {
            self.close_filter_sources(true);
            return;
        }
        let index = SendMessageW(hwnd, LB_GETCURSEL, 0, 0) as usize;
        let Some(choice) = self.filter_ui.source_actions.get(index).cloned() else {
            return;
        };
        let result = match choice {
            SourceChoice::File(entry) => {
                self.close_filter_sources(true);
                self.select_local_filter(&entry.path)
            }
            SourceChoice::Notice(_) => return,
            SourceChoice::UseDocuments => {
                self.close_filter_sources(true);
                self.filter_ui
                    .work
                    .as_ref()
                    .context("No Animori Sound Pack workspace")
                    .and_then(|ws| ws.set_source_folder(None))
                    .map(|()| self.filter_status("Using the Windows PoE 2 Documents folder."))
            }
            SourceChoice::Rollback => {
                self.close_filter_sources(true);
                self.roll_back_filter()
            }
        };
        if let Err(error) = result {
            self.filter_status(&format!("{error}"));
        }
        self.refresh_filter_rows(false);
    }

    pub(super) unsafe fn draw_filter_source(&self, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let dc = d.hDC;
        let row = self.filter_ui.source_actions.get(d.itemID as usize);
        let selected = d.itemState & ODS_SELECTED != 0;
        price_ui::fill(dc, r, if selected { 0x70272e } else { SOURCE_PANEL });
        price_ui::fill(
            dc,
            RECT {
                top: r.bottom - 1,
                ..r
            },
            0x60453f,
        );
        let Some(row) = row else {
            return;
        };
        let color = if matches!(row, SourceChoice::Notice(_)) {
            0xd6bfac
        } else if matches!(row, SourceChoice::File(_)) {
            0xffedd5
        } else {
            0xe6c49e
        };
        desk::literal(
            dc,
            self.font,
            &row.label(),
            RECT {
                left: r.left + self.sp(12),
                right: r.right - self.sp(9),
                ..r
            },
            color,
            DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }

    unsafe fn load_filter_source(&mut self) -> Result<()> {
        let path = self
            .filter_ui
            .test
            .as_ref()
            .map(|x| x.source.clone())
            .or_else(|| {
                file_dialog(
                    self.root,
                    "Choose a local PoE 2 filter",
                    "PoE 2 filter (*.filter)\0*.filter",
                )
            });
        let Some(path) = path else { return Ok(()) };
        self.select_local_filter(&path)
    }

    unsafe fn select_local_filter(&mut self, path: &Path) -> Result<()> {
        let input = Input::local(path)?;
        let ws = self
            .filter_ui
            .work
            .as_mut()
            .context("No Animori Sound Pack workspace")?;
        ws.remember_source(&input)?;
        self.filter_status("Source loaded. No installed filter changed.");
        self.filter_ui.const_sample = Some(input);
        Ok(())
    }

    fn official_overrides(&self) -> bool {
        let Some(input) = self.filter_ui.const_sample.as_ref() else { return false; };
        let Some(work) = self.filter_ui.work.as_ref() else { return false; };
        input.source_path.as_deref().and_then(Path::file_name)
            .is_some_and(|name| name.eq_ignore_ascii_case(crate::official_filter::FILE))
            && self.filter_ui.rows.iter().any(|row| row.editable && work.tier_sound(&row.id).is_some())
    }

    unsafe fn apply_filter(&mut self) -> Result<()> {
        let input = self
            .filter_ui
            .const_sample
            .as_ref()
            .context("Choose a filter first")?;
        let candidate = if let Some(source) = &input.source_path {
            Input::local(source)?
        } else {
            input.clone()
        };
        if candidate.hash() != input.hash() {
            self.filter_ui.const_sample = Some(candidate);
            self.filter_status(
                "Source changed. Review its tiers, then press Update Sound Pack again.",
            );
            return Ok(());
        }
        let dest = self
            .filter_ui
            .folder
            .clone()
            .or_else(|| self.filter_ui.test.as_ref().map(|x| x.folder.clone()))
            .or_else(|| {
                folder_dialog(
                    self.root,
                    "Choose a destination for Animori Sound Pack.filter",
                    None,
                )
            });
        let Some(dest) = dest else { return Ok(()) };
        let target = self
            .filter_ui
            .work
            .as_ref()
            .context("No Animori Sound Pack workspace")?
            .install_target(&dest)?;
        if self.filter_ui.test.is_none() && MessageBoxW(self.root,
            w(&format!("Write Animori's managed copy here?\n\n{}\n\nThe source stays untouched. The game filter selection does not change.",local_name(&target))).as_ptr(),
            w("Update Sound Pack").as_ptr(),MB_ICONQUESTION|MB_YESNO|MB_DEFBUTTON2)!=IDYES {return Ok(())}
        self.filter_ui
            .work
            .as_mut()
            .context("No Animori Sound Pack workspace")?
            .install(&candidate, &dest)?;
        self.filter_ui.folder = Some(dest);
        let name = target.file_stem().unwrap_or_default().to_string_lossy();
        self.filter_status(&format!("Saved your copy. Choose {name} in PoE 2, then reload it. The source is unchanged."));
        Ok(())
    }

    unsafe fn roll_back_filter(&mut self) -> Result<()> {
        let ws = self
            .filter_ui
            .work
            .as_mut()
            .context("No Animori Sound Pack workspace")?;
        let state = ws.current().context("No managed installation")?;
        if self.filter_ui.test.is_none()
            && MessageBoxW(
                self.root,
                w(&format!(
                    "Restore the previous managed copy in {}?",
                    local_name(&state.folder)
                ))
                .as_ptr(),
                w("Restore previous filter").as_ptr(),
                MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2,
            ) != IDYES
        {
            return Ok(());
        }
        ws.rollback()?;
        self.filter_status("Restored the previous verified copy.");
        Ok(())
    }

    unsafe fn begin_official_filter(&mut self) -> Result<()> {
        if self.filter_ui.pack_job.is_some() { return Ok(()); }
        self.filter_ui.pack_source_at_start = self.filter_ui.const_sample.as_ref()
            .and_then(|i| i.source_path.clone());
        if self.fixture {
            let Some(test) = self.filter_ui.test.as_ref() else { return Ok(()); };
            let (tx, rx) = mpsc::channel();
            let _ = tx.send(crate::official_filter::fixture_install(&test.folder).map_err(|e|e.to_string()));
            self.filter_ui.pack_job = Some(rx);
            self.read_official_filter();
            return Ok(());
        }
        let configured = self.filter_ui.work.as_ref().and_then(|ws| ws.source_folder().ok().flatten())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("Path of Exile 2")));
        let folder = configured
            .or_else(|| documents_filter_folder().filter(|p| p.is_dir()))
            .or_else(|| folder_dialog(self.root, "Select your Path of Exile 2 Documents folder", None));
        let Some(folder) = folder else { return Ok(()); };
        ensure!(folder.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("Path of Exile 2")),
            "Choose the main Path of Exile 2 Documents folder, not a subfolder.");
        let (tx, rx) = mpsc::channel();
        let hwnd = self.root as isize;
        std::thread::Builder::new().name("official-filter-download".into()).spawn(move || {
            let result = crate::official_filter::fetch_install(&folder).map_err(|e|format!("{e:#}"));
            if tx.send(result).is_ok() {
                unsafe { PostMessageW(hwnd as HWND, F_PACK_RESULT, 0, 0); }
            }
        })?;
        self.filter_ui.pack_job = Some(rx);
        EnableWindow(self.filter_ui.download, 0);
        self.filter_status("Downloading the official filter and sounds from GitHub...");
        Ok(())
    }

    pub(super) unsafe fn read_official_filter(&mut self) {
        let Some(job) = &self.filter_ui.pack_job else { return; };
        let answer = match job.try_recv() {
            Ok(answer) => answer,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Filter download ended unexpectedly.".into()),
        };
        self.filter_ui.pack_job = None;
        let old = self.filter_ui.pack_source_at_start.take();
        let status = match answer {
            Ok((v, path)) => {
                let now = self.filter_ui.const_sample.as_ref().and_then(|i| i.source_path.as_ref());
                if old.as_ref() != now {
                    format!("Installed v{v}. Kept the filter you selected while downloading.")
                } else if let Ok(input) = Input::local(&path)
                    && let Some(ws) = self.filter_ui.work.as_mut()
                    && ws.remember_source(&input).is_ok()
                {
                    let saved = input.tiers().iter().any(|row| row.editable && ws.tier_sound(&row.id).is_some());
                    if self.filter_ui.folder.is_none() {
                        self.filter_ui.folder = path.parent().map(Path::to_owned);
                    }
                    self.filter_ui.const_sample = Some(input);
                    if saved {
                        format!("Installed official v{v}. Your copy is unchanged. Use Apply my sounds to update it with your saved choices.")
                    } else {
                        format!("Installed v{v}. In PoE 2, choose Animori Sound Pack - Official, then reload it.")
                    }
                } else {
                    format!("Installed v{v}. Could not load its tiers. Choose Animori Sound Pack - Official in PoE 2.")
                }
            }
            Err(error) => error,
        };
        self.filter_ui.status = status;
        if matches!(self.mode, Mode::Filters) {
            EnableWindow(self.filter_ui.download, 1);
            self.refresh_filter_rows(false);
        }
    }

    pub(super) unsafe fn filter_command(&mut self, id: i32) {
        match id {
            UI_MODE => {
                self.close_filter_sources(false);
                self.home();
                return;
            }
            BTN_MODE => {
                self.close_filter_sources(false);
                self.farm();
                return;
            }
            BSETTINGS => {
                self.close_filter_sources(false);
                self.build_settings();
                return;
            }
            F_ROWS => {
                self.refresh_filter_scroll();
                return;
            }
            F_SOURCES => {
                let i = SendMessageW(self.filter_ui.source_list, LB_GETCURSEL, 0, 0) as usize;
                if let Some(SourceChoice::File(entry)) = self.filter_ui.source_actions.get(i) {
                    show(self.c.status, &entry.label());
                }
                return;
            }
            F_PREV | F_NEXT => {
                self.close_filter_sources(false);
                let h = self.filter_ui.rows_hwnd;
                let current = SendMessageW(h, LB_GETTOPINDEX, 0, 0) as i32;
                let k = if id == F_PREV {
                    -VISIBLE_ROWS
                } else {
                    VISIBLE_ROWS
                };
                SendMessageW(
                    h,
                    LB_SETTOPINDEX,
                    (current + k).clamp(0, (self.filter_ui.rows.len() as i32 - VISIBLE_ROWS).max(0))
                        as usize,
                    0,
                );
                self.refresh_filter_scroll();
                return;
            }
            _ => (),
        }
        let res = match id {
            F_SOURCE => {
                self.toggle_filter_sources();
                return;
            }
            F_BROWSE => {
                self.close_filter_sources(false);
                self.load_filter_source()
            }
            F_FOLDER => {
                self.close_filter_sources(false);
                if let Err(error) = self.choose_source_folder(None) {
                    self.filter_status(&format!("{error}"));
                }
                return;
            }
            F_DOWNLOAD => {
                self.close_filter_sources(false);
                self.begin_official_filter()
            }
            F_UPDATE => {
                self.close_filter_sources(false);
                self.apply_filter()
            }
            _ => return,
        };
        if let Err(e) = res {
            self.filter_status(&format!("{e}"));
        }
        self.refresh_filter_rows(id != F_BROWSE);
    }

    pub(super) unsafe fn draw_tier_row(&self, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let Some(row) = self.filter_ui.rows.get(d.itemID as usize) else {
            price_ui::fill(d.hDC, r, CREAM);
            return;
        };
        let focused = d.itemState & ODS_SELECTED != 0 && GetFocus() == d.hwndItem;
        let dc = d.hDC;
        price_ui::fill(dc, r, if focused { 0xe6d5b9 } else { CREAM });
        price_ui::fill(
            dc,
            RECT {
                top: r.bottom - 1,
                ..r
            },
            RULE,
        );
        let x = r.left;
        let y = r.top;
        let p = |n| self.sp(n);
        let (badge, color) = tier_badge(&row.label);
        let b = RECT {
            left: x + p(6),
            right: x + p(55),
            top: y + p(10),
            bottom: r.bottom - p(10),
        };
        cut(dc, b, p(7), color, if focused { 0xe6d5b9 } else { CREAM });
        desk::literal(
            dc,
            self.font,
            &badge,
            b,
            0xffefd4,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        desk::literal(
            dc,
            self.font,
            &row.label,
            RECT {
                left: x + p(69),
                right: r.right - p(247),
                ..r
            },
            INK,
            DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        let label = display_sfx(
            row,
            self.filter_ui
                .work
                .as_ref()
                .and_then(|ws| ws.tier_sound(&row.id)),
        );
        let cx = r.right - p(213);
        let cy = (r.top + r.bottom) / 2;
        let t = |u, v| POINT {
            x: cx + p(u),
            y: cy + p(v),
        };
        stroke(
            dc,
            &[
                t(-8, -3),
                t(-4, -3),
                t(0, -7),
                t(0, 7),
                t(-4, 3),
                t(-8, 3),
                t(-8, -3),
            ],
            MUTE,
            p(1),
        );
        stroke(dc, &[t(3, -4), t(5, -2), t(5, 2), t(3, 4)], MUTE, p(1));
        desk::literal(
            dc,
            self.font,
            &label,
            RECT {
                left: cx + p(17),
                right: r.right - p(30),
                ..r
            },
            MUTE,
            DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        let q = |u, v| POINT {
            x: r.right - p(16) + p(u),
            y: cy + p(v),
        };
        if row.editable {
            stroke(dc, &[q(-4, -2), q(0, 2), q(4, -2)], MUTE, p(2));
        }
        if focused {
            let f = RECT {
                left: r.left + p(2),
                top: r.top + p(2),
                right: r.right - p(2),
                bottom: r.bottom - p(2),
            };
            DrawFocusRect(dc, &f);
        }
    }

    /// Render the actual picker against entirely disposable files.
    pub(super) unsafe fn picker_proof(&mut self, missing: bool) -> Result<()> {
        let temp = tempfile::tempdir()?;
        let source_folder = temp.path().join("PoE 2 Filters");
        fs::create_dir(&source_folder)?;
        self.build_filters();
        let first = source_folder.join("League").join("Demo Example.filter");
        let second = source_folder.join("Archive").join("Demo Example.filter");
        let ws = self
            .filter_ui
            .work
            .as_ref()
            .context("No Animori Sound Pack workspace")?;
        ws.set_source_folder(Some(&source_folder))?;
        if missing {
            fs::remove_dir(&source_folder)?;
        } else {
            fs::create_dir(first.parent().unwrap())?;
            fs::create_dir(second.parent().unwrap())?;
            fs::create_dir(source_folder.join("OnlineFilters"))?;
            fs::write(
                source_folder.join("OnlineFilters").join("Demo1234"),
                "# Synthetic cache\n#name:Example account filter\n#version:1.0.0\n#realm:poe2\nShow # tier: Stream\n    PlayAlertSound 3 90\n",
            )?;
            fs::write(
                &first,
                "Show # tier: S\n    PlayAlertSound 6 90\nShow # tier: A\n    PlayAlertSound 11 80\n",
            )?;
            fs::write(&second, "Show # tier: Strict\n    PlayAlertSound 3 90\n")?;
            self.select_local_filter(&first)?;
            self.refresh_filter_rows(false);
        }
        self.filter_ui.source_fixture_dir = Some(temp);
        self.command(F_SOURCE, 0);
        self.wait_picker_fixture()?;
        ensure!(self.filter_ui.source_open, "Source picker did not open");
        Ok(())
    }

    unsafe fn picker_fixture_test(&mut self) -> Result<()> {
        let temp = tempfile::tempdir()?;
        let folder = temp.path().join("Stand-alone filters");
        let cache = folder.join("OnlineFilters");
        let a = folder.join("Archive").join("Today.filter");
        let b = folder.join("League").join("Today.filter");
        let c = folder.join("Library").join("Saved").join("Today.FILTER");
        let d = cache.join("Standalone.filter");
        let remote = cache.join("Abcd1234");
        for path in [&a, &b, &c, &d] {
            fs::create_dir_all(path.parent().unwrap())?;
        }
        let ab = b"Show # tier: Gold\r\n    PlayAlertSound 6 100\r\n";
        let bb = b"Show # tier: Violet\r\n    PlayAlertSound 11 100\r\n";
        let rb = b"# Synthetic cache\r\n#name:Example fixture\r\n#version:1.0.0\r\n#realm:poe2\r\nShow # tier: Server\r\n    PlayAlertSound 3 90\r\n";
        fs::write(&a, ab)?;
        fs::write(&b, bb)?;
        fs::write(&c, ab)?;
        fs::write(&d, bb)?;
        fs::write(&remote, rb)?;
        fs::write(folder.join("Other.txt"), b"no")?;
        fs::write(folder.join(MANAGED_FILE), b"output, not a source")?;
        fs::write(cache.join("Badx1234"), b"#name:fake\nNo actual filter data")?;
        fs::write(cache.join("Ordinary.mp3"), b"not a source")?;
        self.build_filters();
        let ws = self
            .filter_ui
            .work
            .as_ref()
            .context("No Animori Sound Pack workspace")?;
        let old_profile = ws.profile.destination.clone();
        self.choose_source_folder(Some(&folder))?;
        ensure!(
            self.filter_ui
                .work
                .as_ref()
                .unwrap()
                .source_folder()?
                .as_deref()
                == Some(fs::canonicalize(&folder)?.as_path()),
            "The native Save button did not persist the picked folder"
        );
        self.wait_picker_fixture()?;
        let list = self.filter_ui.source_list;
        ensure!(self.filter_ui.source_open, "Source selector not open");
        ensure!(
            SendMessageW(list, LB_GETCOUNT, 0, 0) == 6,
            "Expected 5 nested real sources and the reset action"
        );
        let mut previous: Option<PathBuf> = None;
        for (relative, tier, sound) in [
            (r"Archive\Today.filter", "Gold", "Built-in 6"),
            (r"League\Today.filter", "Violet", "Built-in 11"),
            (r"Library\Saved\Today.FILTER", "Gold", "Built-in 6"),
            (r"OnlineFilters\Standalone.filter", "Violet", "Built-in 11"),
            (r"OnlineFilters\Abcd1234", "Server", "Built-in 3"),
        ] {
            if !self.filter_ui.source_open {
                self.command(F_SOURCE, 0);
                self.wait_picker_fixture()?;
            }
            if let Some(prior) = &previous {
                let selected = SendMessageW(list, LB_GETCURSEL, 0, 0) as usize;
                ensure!(
                    matches!(self.filter_ui.source_actions.get(selected), Some(SourceChoice::File(e)) if &e.relative == prior),
                    "Reopen did not remember the exact selected file"
                );
            }
            let rel = PathBuf::from(relative);
            let index = self
                .filter_ui
                .source_actions
                .iter()
                .position(
                    |candidate| matches!(candidate, SourceChoice::File(e) if e.relative == rel),
                )
                .context("A nested filter is missing")?;
            let text = self.filter_ui.source_actions[index].label();
            ensure!(
                text.contains(relative),
                "The UI lost the relative path or conflated duplicates"
            );
            if tier == "Server" {
                ensure!(text.starts_with("Example fixture"));
            }
            SendMessageW(list, LB_SETCURSEL, index, 0);
            SendMessageW(list, WM_KEYDOWN, VK_RETURN as usize, 0);
            let mut msg: MSG = std::mem::zeroed();
            ensure!(
                PeekMessageW(&mut msg, self.root, F_PICK_SOURCE, F_PICK_SOURCE, PM_REMOVE) != 0,
                "Keyboard activation did not reach the native picker command"
            );
            self.filter_select_source(msg.wParam as HWND, msg.lParam != 0);
            ensure!(
                !self.filter_ui.source_open,
                "Picker did not dismiss on selection"
            );
            let row = self
                .filter_ui
                .rows
                .first()
                .context("Selected filter has no tiers")?;
            ensure!(
                row.label == tier && row.sounds.first().map(String::as_str) == Some(sound),
                "Stale tiers/sounds shown after changing source"
            );
            previous = Some(rel);
        }
        let missing = folder.join("Moved folder");
        fs::create_dir(&missing)?;
        self.filter_ui
            .work
            .as_ref()
            .unwrap()
            .set_source_folder(Some(&missing))?;
        fs::remove_dir(&missing)?;
        self.command(F_SOURCE, 0);
        self.wait_picker_fixture()?;
        ensure!(
            matches!(&self.filter_ui.source_actions[0], SourceChoice::Notice(n) if n.contains("not available"))
        );
        SendMessageW(list, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        let mut msg: MSG = std::mem::zeroed();
        ensure!(PeekMessageW(&mut msg, self.root, F_PICK_SOURCE, F_PICK_SOURCE, PM_REMOVE) != 0);
        self.filter_select_source(msg.wParam as HWND, msg.lParam != 0);
        ensure!(
            !self.filter_ui.source_open && self.filter_ui.rows[0].label == "Server",
            "Esc/missing folder changed selected filter"
        );
        let ws = self.filter_ui.work.as_ref().unwrap();
        let reopened = Workspace::open(self.filter_ui.fixture_dir.as_ref().unwrap().path())?;
        ensure!(
            reopened.source_path() == Some(fs::canonicalize(&remote)?.as_path()),
            "The cache source was not remembered"
        );
        ensure!(
            reopened.source_folder()? == Some(fs::canonicalize(&folder)?.join("Moved folder")),
            "Missing folder preference was lost"
        );
        ensure!(
            ws.profile.destination == old_profile && ws.current().is_none(),
            "Choosing a folder/file wrote output"
        );
        let mut isolated = Workspace::open(temp.path())?;
        let cache_input = Input::local(&remote)?;
        let dest = folder.join("Managed output");
        fs::create_dir(&dest)?;
        ensure!(
            isolated.install(&cache_input, &cache).is_err(),
            "Game cache was accepted as an update destination"
        );
        let managed_copy = isolated.install(&cache_input, &dest)?;
        ensure!(
            fs::read(managed_copy)? == rb,
            "Read-only account cache did not export an exact managed copy"
        );
        ensure!(
            fs::read(&a)? == ab
                && fs::read(&b)? == bb
                && fs::read(&c)? == ab
                && fs::read(&remote)? == rb
                && fs::read(folder.join(MANAGED_FILE))? == b"output, not a source"
                && !cache.join(MANAGED_FILE).exists(),
            "Selection or export modified a source or cache"
        );
        ws.set_source_folder(None)?;
        if let Some(tree) = std::env::var_os("ANIMORI_FILTER_JUNCTION_FIXTURE").filter(|p| !p.is_empty()) {
            let folder = PathBuf::from(tree);
            ws.set_source_folder(Some(&folder))?;
            self.command(F_SOURCE, 0);
            self.wait_picker_fixture()?;
            ensure!(
                matches!(&self.filter_ui.source_actions[0], SourceChoice::File(e) if e.relative.ends_with("Included.filter"))
                    && !self
                        .filter_ui
                        .source_actions
                        .iter()
                        .any(|item| item.label().contains("NEVER-OUTSIDE")),
                "Picker followed a real directory junction"
            );
            self.close_filter_sources(false);
            self.filter_ui
                .work
                .as_ref()
                .unwrap()
                .set_source_folder(None)?;
        }
        Ok(())
    }
    /// Application actions run against disposable input, audio, and destination.
    pub(super) unsafe fn filters_fixture_test(&mut self) -> Result<()> {
        self.picker_fixture_test()?;
        let sandbox = tempfile::tempdir()?;
        let source = sandbox.path().join("AuthorExport.filter");
        let dest = sandbox.path().join("DisposableDestination");
        let sample = sandbox.path().join("Mine.wav");
        fs::create_dir(&dest)?;
        fs::write(&sample,b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x02\0\0\0\0\0")?;
        let hello = dest.join("Unmanaged.filter");
        fs::write(&hello, b"untouched")?;
        let original=b"Show # tier: X\n    Class \"Rings\"\n    PlayAlertSound 1 110\n    Continue\nShow # tier: Q\n    Class \"Belts\"\n    PlayAlertSound 1 110\n";
        fs::write(&source, original)?;
        self.filter_ui.test = Some(TestPaths {
            source: source.clone(),
            folder: dest.clone(),
            sound: sample,
        });
        self.command(F_NAV, 0);
        ensure!(matches!(self.mode, Mode::Filters), "Filters did not open");
        self.command(F_BROWSE, 0);
        ensure!(
            self.filter_ui.rows.len() == 2,
            "Real tiers not found: {}",
            self.filter_ui.status
        );
        ensure!(
            self.filter_ui.rows[0].label.contains('X')
                && self.filter_ui.rows[1].label.contains('Q'),
            "Unexpected tier IDs"
        );
        self.command(F_UPDATE, 0);
        let installed = dest.join(MANAGED_FILE);
        ensure!(
            fs::read(&installed)? == original,
            "Install: {}",
            self.filter_ui.status
        );
        SendMessageW(self.filter_ui.rows_hwnd, LB_SETCURSEL, 0, 0);
        self.choose_tier(Some(1))?;
        self.refresh_filter_rows(true);
        ensure!(
            self.filter_ui
                .work
                .as_ref()
                .unwrap()
                .tier_sound(&self.filter_ui.rows[1].id)
                .is_none(),
            "Shared original sample changed another tier"
        );
        self.command(F_UPDATE, 0);
        let text = fs::read_to_string(&installed)?;
        ensure!(
            text.contains("AnimoriSounds/")
                && text.contains("Continue")
                && text.matches("PlayAlertSound 1 110").count() == 2,
            "Sound-only update missing or changed another rule: {text}"
        );
        self.roll_back_filter()?;
        ensure!(fs::read(&installed)? == original, "Rollback changed bytes");
        ensure!(
            fs::read(&source)? == original && fs::read(&hello)? == b"untouched",
            "Unmanaged bytes changed"
        );
        let identical = sandbox.path().join("IdenticalButSeparate.filter");
        fs::write(&identical, original)?;
        self.filter_ui.test.as_mut().unwrap().source = identical.clone();
        self.command(F_BROWSE, 0);
        ensure!(
            self.filter_ui
                .work
                .as_ref()
                .unwrap()
                .tier_sound("x")
                .is_none(),
            "A sound override leaked to a byte-identical second filter"
        );
        self.command(F_UPDATE, 0);
        ensure!(
            fs::read(&installed)? == original && fs::read(&identical)? == original,
            "Updating second filter modified its source or inherited first filter's sound"
        );
        self.filter_ui.test.as_mut().unwrap().source = source.clone();
        self.command(F_BROWSE, 0);
        ensure!(
            self.filter_ui.work.as_ref().unwrap().tier_sound("x") == Some("Mine.wav"),
            "Original filter did not restore its choice after switching back"
        );
        // A fresh workspace remembers the explicit source after the next launch.
        self.filter_ui.const_sample = None;
        self.filter_ui.work = None;
        self.command(UI_MODE, 0);
        self.command(F_NAV, 0);
        ensure!(
            window_text(self.root).contains("Animori Sound Pack")
                && window_text(self.filter_ui.update).contains("Update Sound Pack")
        );
        ensure!(
            self.filter_ui.rows.len() == 2
                && self.filter_ui.work.as_ref().unwrap().tier_sound("x") == Some("Mine.wav")
                && self.filter_ui.status.contains("Saved source loaded")
        );
        let new_source = [
            original.as_slice(),
            b"Show # tier: Fresh\n    Rarity Rare\n    PlayAlertSound 2 90\n",
        ]
        .concat();
        let before = fs::read(&installed)?;
        fs::write(&source, &new_source)?;
        self.command(UI_MODE, 0);
        self.command(F_NAV, 0);
        ensure!(
            self.filter_ui.rows.len() == 3
                && self.filter_ui.status.contains("Source refreshed")
                && self.filter_ui.work.as_ref().unwrap().tier_sound("x") == Some("Mine.wav")
        );
        ensure!(
            fs::read(&installed)? == before
                && fs::read(&source)? == new_source
                && fs::read(&hello)? == b"untouched",
            "Opening the page mutated the selected source or generated copy"
        );
        let no_tier = sandbox.path().join("Plain.filter");
        fs::write(
            &no_tier,
            b"Show\n  Class \"Rings\"\n  PlayAlertSound 1 110\n",
        )?;
        self.filter_ui.test.as_mut().unwrap().source = no_tier;
        self.command(F_BROWSE, 0);
        ensure!(
            self.filter_ui.rows.is_empty()
                && window_text(self.filter_ui.note).contains("No explicit"),
            "Plain filter incorrectly invents tiers"
        );
        let path = dest.join("Animori Sound Pack - Official.filter");
        ensure!(window_text(self.filter_ui.download) == "Download filter + sounds"
            && GetWindowLongW(self.filter_ui.update, GWL_STYLE) as u32 & WS_VISIBLE != 0,
            "Active source requires separate download and update actions");
        self.command(F_DOWNLOAD, BN_CLICKED as usize);
        ensure!(path.is_file()
            && dest.join("AnimoriOfficialSounds/v1/demo.mp3").is_file()
            && fs::read_to_string(&path)?.contains("AnimoriOfficialSounds/v1/demo.mp3")
            && self.filter_ui.rows.len() == 1
            && self.filter_ui.status.contains("Installed v1"), "Official download UI fixture failed: {}",self.filter_ui.status);
        ensure!(fs::read(&installed)? == before && fs::read(&hello)? == b"untouched", "Official pack changed local outputs");
        SendMessageW(self.filter_ui.rows_hwnd, LB_SETCURSEL, 0, 0);
        self.choose_tier(Some(1))?;
        self.refresh_filter_rows(true);
        self.command(F_UPDATE, 0);
        let mine_v1 = fs::read_to_string(&installed)?;
        ensure!(mine_v1.contains("AnimoriSounds/") && !mine_v1.contains("Exalted Orb"), "v1 override did not persist");
        let new = crate::official_filter::fixture_version(&dest, 2)?;
        let (tx, rx) = mpsc::channel();
        self.filter_ui.pack_source_at_start = self.filter_ui.const_sample.as_ref().and_then(|i| i.source_path.clone());
        tx.send(Ok(new.clone())).unwrap();
        self.filter_ui.pack_job = Some(rx);
        self.read_official_filter();
        ensure!(self.filter_ui.status.contains("Apply my sounds")
            && window_text(self.filter_ui.update) == "Apply my sounds"
            && self.filter_ui.rows.len() == 2
            && fs::read_to_string(&installed)? == mine_v1, "v2 must offer, not silently overwrite: {}", self.filter_ui.status);
        self.command(F_UPDATE, 0);
        let mine_v2 = fs::read_to_string(&installed)?;
        ensure!(mine_v2.contains("AnimoriSounds/") && mine_v2.contains("Exalted Orb")
            && mine_v2.contains("AnimoriOfficialSounds/v2/demo.mp3")
            && !fs::read_to_string(&path)?.contains("AnimoriSounds/"), "v2 tier refresh lost old sound or altered official pack");
        self.roll_back_filter()?;
        ensure!(fs::read_to_string(&installed)? == mine_v1, "Previous personal copy failed to roll back");
        self.filter_ui.pack_source_at_start = self.filter_ui.const_sample.as_ref().and_then(|i| i.source_path.clone());
        self.select_local_filter(&source)?;
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(new)).unwrap();
        self.filter_ui.pack_job = Some(rx);
        self.read_official_filter();
        ensure!(self.filter_ui.status.contains("Kept the filter") && self.filter_ui.work.as_ref().unwrap()
            .tier_sound("x") == Some("Mine.wav"), "Slow download stole the user's new selection");
        self.filter_ui.test = None;
        Ok(())
    }
}
