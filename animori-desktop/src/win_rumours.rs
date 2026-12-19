//! Modeless map companion. The only input is the one frame taken by the
//! manual scan dispatcher. Opening history or changing goals never scans.
use super::*;
use crate::voyage::{
    Chart, GOALS,
    notebook::{self, Scope},
};
use std::path::PathBuf;
const WIDTH: i32 = 386;
const TOP: i32 = 78;
const STEP: i32 = 62;
const MAX: usize = 6;
static PAINTS: AtomicUsize = AtomicUsize::new(0);
thread_local! {static PANEL:RefCell<Option<Panel>>=const{RefCell::new(None)};}
struct Panel {
    h: HWND,
    root: PathBuf,
    league: String,
    live: Option<Chart>,
    history: Vec<Chart>,
    browsing: bool,
    goal: usize,
    offset: usize,
    selected: Option<usize>,
    editing: bool,
    point: HWND,
    saga: HWND,
    notice: String,
    k: f64,
    focus: usize,
}
pub(super) unsafe fn resume_pending() -> bool {
    PANEL.with(|p| {
        p.borrow().as_ref().is_some_and(|a| {
            if !a.editing {
                return false;
            }
            ShowWindow(a.h, SW_RESTORE);
            SetForegroundWindow(a.h);
            true
        })
    })
}
fn rgb(hex: u32) -> u32 {
    (hex & 255) << 16 | (hex & 0xff00) | hex >> 16
}
const INK: u32 = 0x1a171b;
const PAPER: u32 = 0xfcedd2;
const RED: u32 = 0xc62238;
impl Panel {
    fn px(&self, x: i32) -> i32 {
        (self.k * x as f64).round() as i32
    }
    fn rows(&self) -> Vec<(usize, usize)> {
        if self.browsing {
            self.history
                .iter()
                .enumerate()
                .flat_map(|(g, c)| (0..c.stops.len()).map(move |i| (g, i)))
                .collect()
        } else {
            (0..self.live.as_ref().map_or(0, |c| c.visible))
                .map(|i| (0, i))
                .collect()
        }
    }
    fn count(&self) -> usize {
        self.rows().len().clamp(2, MAX)
    }
    fn bottom(&self) -> i32 {
        TOP + self.count() as i32 * STEP + 6
    }
    unsafe fn layout(&self) {
        let h = self.bottom() + 37 + if self.editing { 84 } else { 0 };
        SetWindowPos(
            self.h,
            null_mut(),
            0,
            0,
            self.px(WIDTH),
            self.px(h),
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
        );
        for (i, ctrl) in [self.point, self.saga].into_iter().enumerate() {
            if self.editing {
                MoveWindow(
                    ctrl,
                    self.px(13 + 181 * i as i32),
                    self.px(self.bottom() + 26),
                    self.px(174),
                    self.px(235),
                    1,
                );
            }
            ShowWindow(
                ctrl,
                if self.editing {
                    SW_SHOWNOACTIVATE
                } else {
                    SW_HIDE
                },
            );
        }
        InvalidateRect(self.h, null(), 1);
    }
    unsafe fn draw(&self, dc: HDC) {
        let rect = |x, y, w, h| RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        };
        let fill = |x, y, w, h, col| {
            let br = CreateSolidBrush(rgb(col));
            FillRect(dc, &rect(x, y, w, h), br);
            DeleteObject(br as _);
        };
        SetBkMode(dc, TRANSPARENT as i32);
        let text = |x, y, len, sz, weight, col, txt: &str| {
            let hf = CreateFontW(
                -self.px(sz),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w("Segoe UI").as_ptr(),
            );
            let old = SelectObject(dc, hf as _);
            SetTextColor(dc, rgb(col));
            DrawTextW(
                dc,
                w(txt).as_ptr(),
                -1,
                &mut rect(x, y, len, sz + 6),
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(dc, old);
            DeleteObject(hf as _);
        };
        fill(0, 0, WIDTH, 640, INK);
        fill(0, 0, WIDTH, 4, RED);
        fill(0, 4, 9, 37, RED);
        text(17, 9, 180, 20, 900, PAPER, "RUMOURS");
        text(
            179,
            12,
            87,
            12,
            700,
            0xcbb6a5,
            if KEY_RUMOUR.load(Ordering::Relaxed) == R_KEY {
                "ALT + R"
            } else {
                "ISLANDS"
            },
        );
        fill(266, 10, 84, 26, RED);
        text(
            278,
            13,
            69,
            13,
            700,
            PAPER,
            if self.browsing {
                "On screen"
            } else {
                "History"
            },
        );
        text(361, 9, 21, 19, 700, PAPER, "×");
        let point = self
            .live
            .as_ref()
            .and_then(|c| c.scope.as_ref())
            .map(|v| format!("{} / {}", v.point, v.sagas))
            .unwrap_or_else(|| "Set Atlas point".into());
        text(
            16,
            47,
            123,
            14,
            700,
            0xf0bb6d,
            &format!("Goal   {}  ›", GOALS[self.goal]),
        );
        text(
            146,
            47,
            226,
            13,
            500,
            PAPER,
            if self.browsing { &self.league } else { &point },
        );
        let rows = self.rows();
        for (j, &(g, i)) in rows.iter().skip(self.offset).take(MAX).enumerate() {
            let c = if self.browsing {
                &self.history[g]
            } else {
                self.live.as_ref().unwrap()
            };
            let (name, clue, rank) = c.clue(i, self.goal);
            let held = c.held(i) == Some(true);
            let col = match rank {
                "Useful" => 0x7eddb4,
                "Situational" => 0xf7b965,
                _ => 0xbca6e8,
            };
            let y = TOP + j as i32 * STEP;
            fill(12, y, 362, 56, col);
            fill(14, y + 2, 358, 52, if held { 0x39312f } else { 0x262126 });
            fill(12, y, 5, 56, col);
            if self.selected == Some(i) && self.editing {
                fill(17, y, 355, 3, PAPER);
            }
            text(26, y + 5, 224, 16, 700, PAPER, name);
            text(266, y + 6, 100, 13, 700, col, rank);
            let desc = if self.browsing {
                let sc = c.scope.as_ref().unwrap();
                format!("{}  /  {}", sc.point, sc.sagas)
            } else {
                clue
            };
            text(
                26,
                y + 29,
                if held { 261 } else { 335 },
                13,
                400,
                0xecd9be,
                &desc,
            );
            if held {
                text(302, y + 29, 67, 12, 800, PAPER, "OWNED");
            }
        }
        if rows.is_empty() {
            text(
                19,
                94,
                344,
                16,
                700,
                PAPER,
                if self.browsing {
                    "No saved rumours in this league"
                } else {
                    "No observations yet"
                },
            );
            text(
                19,
                126,
                350,
                14,
                400,
                PAPER,
                "Use the shortcut over an island tooltip to add one.",
            );
        }
        let mut y = self.bottom();
        if self.editing {
            text(14, y, 170, 13, 700, PAPER, "Atlas point");
            text(196, y, 175, 13, 700, PAPER, "Active Saga set");
            fill(193, y + 56, 175, 25, RED);
            text(227, y + 57, 136, 14, 700, PAPER, "Save to point");
            text(16, y + 57, 120, 14, 600, PAPER, "Cancel");
            y += 84;
        }
        let note = if !self.notice.is_empty() {
            self.notice.clone()
        } else if rows.len() > MAX {
            format!(
                "{}–{} / {}    Scroll for more",
                self.offset + 1,
                (self.offset + MAX).min(rows.len()),
                rows.len()
            )
        } else {
            "Click to mark owned or undo".into()
        };
        text(16, y + 4, 354, 13, 500, 0xe9cdac, &note);
    }
    fn refresh(&mut self) -> std::io::Result<()> {
        self.history = notebook::history(&self.root, &self.league)?;
        Ok(())
    }
    unsafe fn attach(&mut self) -> Result<(), String> {
        let sc = Scope::new(
            &self.league,
            &window_text(self.point),
            &window_text(self.saga),
        )
        .map_err(|_| "Choose the point and active Saga set.")?;
        let c = self.live.as_mut().ok_or("No current scan.")?;
        c.attach(&self.root, sc, self.selected)
            .map_err(|_| "Could not save. Check the notebook.")?;
        self.selected = None;
        self.editing = false;
        self.notice = "Saved to this point.".into();
        self.refresh().map_err(|_| "Saved. Reopen history.".into())
    }
    fn toggle(&mut self, pos: usize) -> Result<(), String> {
        let Some(&(g, i)) = self.rows().get(pos) else {
            return Ok(());
        };
        if !self.browsing && self.live.as_ref().is_some_and(|c| c.scope.is_none()) {
            self.selected = Some(i);
            self.editing = true;
            self.notice = "Confirm once for this scan. No automatic merge.".into();
            return Ok(());
        }
        let c = if self.browsing {
            &mut self.history[g]
        } else {
            self.live.as_mut().unwrap()
        };
        let sc = c.scope.clone().ok_or("Select a marker.")?;
        let name = c.clue(i, 0).0;
        c.toggle_ownership(&self.root, &self.league, i)
            .map_err(|_| "History changed. Reopen before editing.")?;
        let held = c.held(i) == Some(true);
        if self.browsing
            && let Some(live) = &mut self.live
            && live.scope.as_ref() == Some(&sc)
        {
            *live = live.refreshed(&self.root).map_err(|_| "Reopen history.")?;
        }
        self.notice = format!("{name}  /  {}", if held { "Owned" } else { "Unmarked" });
        self.refresh().map_err(|_| "Saved. Reopen history.".into())
    }
    unsafe fn click(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.notice.clear();
        if y <= 41 && x >= 352 {
            PostMessageW(self.h, WM_CLOSE, 0, 0);
            return Ok(());
        }
        if self.editing {
            if y >= self.bottom() + 51 && y < self.bottom() + 84 {
                if x >= 190 {
                    return self.attach();
                }
                self.editing = false;
                self.selected = None;
            }
            return Ok(());
        }
        if y < 42 && x >= 260 {
            self.refresh()
                .map_err(|_| "Could not read history. Original kept.")?;
            self.browsing = !self.browsing;
            self.offset = 0;
            self.focus = 0;
        } else if (43..74).contains(&y) {
            if x < 140 {
                self.goal = (self.goal + 1) % GOALS.len();
            } else if !self.browsing && self.live.as_ref().is_some_and(|c| c.scope.is_none()) {
                self.editing = true;
            }
        } else if y >= TOP && y < self.bottom() - 6 {
            let j = ((y - TOP) / STEP) as usize;
            self.focus = self.offset + j;
            return self.toggle(self.focus);
        }
        Ok(())
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_CLOSE || m == WM_KEYDOWN && wp == VK_ESCAPE as usize {
        DestroyWindow(h);
        PANEL.with(|p| {
            if let Ok(mut v) = p.try_borrow_mut() {
                *v = None;
            }
        });
        return 0;
    }
    if m == WM_MOUSEACTIVATE {
        return MA_ACTIVATE as isize;
    }
    if m == WM_LBUTTONDOWN {
        SetCapture(h);
        return 0;
    }
    if m == WM_LBUTTONUP && GetCapture() == h {
        ReleaseCapture();
    }
    if m == WM_NCHITTEST {
        let mut pt = POINT {
            x: lp as i16 as i32,
            y: (lp >> 16) as i16 as i32,
        };
        ScreenToClient(h, &mut pt);
        if PANEL.with(|p| {
            p.try_borrow().ok().is_some_and(|a| {
                a.as_ref()
                    .is_some_and(|a| pt.y < a.px(40) && pt.x < a.px(255))
            })
        }) {
            return HTCAPTION as isize;
        }
    }
    if m == WM_PAINT {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(h, &mut ps);
        PANEL.with(|p| {
            if let Ok(s) = p.try_borrow()
                && let Some(a) = s.as_ref()
            {
                a.draw(dc);
            }
        });
        EndPaint(h, &ps);
        PAINTS.fetch_add(1, Ordering::Relaxed);
        return 0;
    }
    if m == WM_ERASEBKGND {
        return 1;
    }
    if matches!(m, WM_LBUTTONUP | WM_MOUSEWHEEL | WM_KEYDOWN) {
        PANEL.with(|p| {
            let Ok(mut v) = p.try_borrow_mut() else {
                return;
            };
            let Some(a) = v.as_mut() else { return };
            let result = if m == WM_LBUTTONUP {
                a.click(
                    (lp as i16 as f64 / a.k) as i32,
                    ((lp >> 16) as i16 as f64 / a.k) as i32,
                )
            } else if a.editing {
                Ok(())
            } else {
                let n = a.rows().len();
                if m == WM_MOUSEWHEEL {
                    a.offset = a
                        .offset
                        .saturating_add_signed(if (wp >> 16) as i16 > 0 { -1 } else { 1 })
                        .min(n.saturating_sub(MAX));
                    a.notice.clear();
                    Ok(())
                } else if wp == VK_RETURN as usize || wp == VK_SPACE as usize {
                    a.toggle(a.focus)
                } else {
                    Ok(())
                }
            };
            if let Err(e) = result {
                a.notice = e
            }
            a.layout()
        });
        return 0;
    }
    DefWindowProcW(h, m, wp, lp)
}
pub(super) unsafe fn open(root: &Path, league: &str, live: Option<Chart>) -> Result<(), String> {
    if resume_pending() {
        return Ok(());
    }
    let (last, goal) = PANEL.with(|p| {
        p.borrow_mut()
            .take()
            .map_or((null_mut(), 0), |v| (v.h, v.goal))
    });
    if !last.is_null() {
        DestroyWindow(last);
    }
    let instance = GetModuleHandleW(null());
    let class = w("AnimoriRumours");
    let cls = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        ..std::mem::zeroed()
    };
    RegisterClassW(&cls);
    let mut area: RECT = std::mem::zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as _, 0);
    let k = (GetDpiForSystem() as f64 / 96.)
        .min((area.bottom - area.top - 40) as f64 / 590.)
        .clamp(0.78, 1.8);
    let x = area.right - (k * (WIDTH + 22) as f64) as i32;
    let h = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        class.as_ptr(),
        w("Animori / Island Rumours").as_ptr(),
        WS_POPUP | WS_CLIPCHILDREN,
        x,
        area.top + 22,
        WIDTH,
        256,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if h.is_null() {
        return Err("Could not open Rumours.".into());
    }
    let combo = |editable: bool, items: &[String]| {
        let style = if editable {
            CBS_DROPDOWN
        } else {
            CBS_DROPDOWNLIST
        };
        let c = CreateWindowExW(
            0,
            w("COMBOBOX").as_ptr(),
            null(),
            WS_CHILD | WS_VSCROLL | WS_TABSTOP | style as u32,
            0,
            0,
            172,
            236,
            h,
            null_mut(),
            instance,
            null(),
        );
        SendMessageW(c, WM_SETFONT, GetStockObject(DEFAULT_GUI_FONT) as usize, 0);
        for item in items {
            SendMessageW(c, CB_ADDSTRING, 0, w(item).as_ptr() as isize);
        }
        SendMessageW(c, CB_SETCURSEL, 0, 0);
        c
    };
    let mut points = notebook::points(root, league).unwrap_or_default();
    points.insert(0, notebook::unused(&points));
    let mut a = Panel {
        h,
        root: root.to_owned(),
        league: league.into(),
        browsing: false,
        live,
        history: Vec::new(),
        goal,
        offset: 0,
        selected: None,
        editing: false,
        point: combo(true, &points),
        saga: combo(false, &notebook::choices()),
        notice: String::new(),
        k,
        focus: 0,
    };
    if a.refresh().is_err() {
        a.notice = "Unreadable history. Original file kept.".into()
    }
    if a.live.is_none() && !a.history.is_empty() {
        a.browsing = true;
        a.notice = "No new observations. Showing saved entries.".into();
    }
    a.layout();
    PANEL.with(|p| *p.borrow_mut() = Some(a));
    if !crate::visible_probe::is_private() {
        ShowWindow(h, SW_SHOWNORMAL);
        SetForegroundWindow(h);
    }
    Ok(())
}
pub(super) unsafe fn review(input: &Path, out: &Path) -> Result<(), String> {
    if !crate::visible_probe::is_private()
        || key_command(1, b'R' as isize) != RUMOURS
        || key_command(1, b'E' as isize) != 0
    {
        return Err("Expected isolated Alt+R.".into());
    }
    let crate::scan::Read::Chart(chart) = crate::scan::read(crate::scan::png(input)?)? else {
        return Err("No chart".into());
    };
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let root = dir.path();
    let league = "Conquerors of Wraeclast";
    for i in 0..chart.visible {
        println!("Screen {:?}", chart.clue(i, 0));
    }
    let first = chart.clue(0, 0).0;
    open(root, league, Some(chart.clone()))?;
    let (h, k, saga) = PANEL.with(|p| {
        let v = p.borrow();
        let a = v.as_ref().unwrap();
        (a.h, a.k, a.saga)
    });
    let click = |hw, x, y| {
        SendMessageW(
            hw,
            WM_LBUTTONUP,
            0,
            ((x as f64 * k).round() as isize) | (((y as f64 * k).round() as isize) << 16),
        );
    };
    crate::visible_probe::show_capture(h, out, &PAINTS, || Ok(()))?;
    click(h, 82, TOP + 21);
    let bottom = PANEL.with(|p| p.borrow().as_ref().unwrap().bottom());
    if !notebook::points(root, league).unwrap().is_empty() {
        return Err("Premature write".into());
    }
    SendMessageW(saga, CB_SETCURSEL, 1, 0);
    click(h, 280, bottom + 66);
    let status = || -> Result<bool, String> {
        let history = notebook::history(root, league).map_err(|e| e.to_string())?;
        let c = history.first().ok_or("No saved point")?;
        if history.len() != 1 || c.stops.len() != chart.visible {
            return Err("Unexpected history size".into());
        }
        let i = (0..c.stops.len())
            .find(|i| c.clue(*i, 0).0 == first)
            .ok_or("Missing first clue")?;
        c.held(i).ok_or("Unknown state".into())
    };
    let first_mark = status()?;
    click(h, 82, TOP + 21);
    if status()? == first_mark {
        return Err("Toggle failed".into());
    }
    click(h, 82, TOP + 21);
    if status()? != first_mark {
        return Err("Undo failed".into());
    }
    click(h, 290, 22);
    if !PANEL.with(|p| p.borrow().as_ref().unwrap().browsing) {
        return Err("History did not open".into());
    }
    SendMessageW(h, WM_CLOSE, 0, 0);
    open(root, league, None)?;
    let new = PANEL.with(|p| p.borrow().as_ref().unwrap().h);
    crate::visible_probe::show_capture(
        new,
        &out.with_extension("history.png"),
        &PAINTS,
        || Ok(()),
    )?;
    SendMessageW(new, WM_CLOSE, 0, 0);
    let mut dup = chart.clone();
    dup.attach(
        root,
        Scope::new(league, "Point 1", notebook::NONE).unwrap(),
        None,
    )
    .map_err(|e| e.to_string())?;
    if status()? != first_mark {
        return Err("Duplicate changed held".into());
    }
    println!(
        "Alt+R private window. First click pending, attach point, toggle, undo, history, reopen, duplicate merged. {} rows.",
        chart.visible
    );
    Ok(())
}

pub(super) unsafe fn escape(control: HWND) -> bool {
    let popup = PANEL.with(|p| p.try_borrow().ok().and_then(|v| v.as_ref().map(|a| a.h)));
    if let Some(h) = popup
        && (h == control || IsChild(h, control) != 0)
    {
        SendMessageW(h, WM_CLOSE, 0, 0);
        true
    } else {
        false
    }
}
