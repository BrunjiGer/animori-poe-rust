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
thread_local! {
    static SESSION: RefCell<crate::voyage::session::Session> = RefCell::new(Default::default());
    static PAGES: Cell<Pages> = Cell::new(Pages::default());
}

// Only physical Page Up / Page Down presses can create a ticket. A debounce
// may drop tickets but cannot mint another one. No cursor/wheel/idle scans.
#[derive(Default, Clone, Copy)]
struct Pages {
    owner: isize,
    until: Option<Instant>,
    due: Option<Instant>,
}
impl Pages {
    fn for_page(owner: isize, added: Option<usize>, now: Instant) -> Self {
        if owner == 0 || added.is_none() {
            return Self::default();
        }
        Self::arm(owner, now)
    }
    fn arm(owner: isize, now: Instant) -> Self {
        Self {
            owner,
            until: Some(now + Duration::from_secs(45)),
            due: None,
        }
    }
    fn valid(&self, game: isize, now: Instant) -> bool {
        game != 0 && game == self.owner && self.until.is_some_and(|end| now < end)
    }
    fn key(&mut self, foreground: isize, vk: u16, flags: isize, repeated: bool, now: Instant) {
        if !self.valid(foreground, now) {
            *self = Self::default();
        } else if flags == 0 && matches!(vk, VK_PRIOR | VK_NEXT) {
            if !repeated {
                self.due = Some(now + Duration::from_millis(185));
            }
        } else {
            *self = Self::default();
        }
    }
    fn take(&mut self, foreground: isize, now: Instant) -> bool {
        if !self.valid(foreground, now) {
            *self = Self::default();
            return false;
        }
        if let Some(due) = self.due
            && now >= due
        {
            *self = Self::default();
            return now.duration_since(due) < Duration::from_millis(450);
        }
        false
    }
}
pub(super) fn pause() {
    PAGES.set(Pages::default());
}
pub(super) unsafe fn physical_key(vk: u16, flags: isize, repeated: bool) {
    let mut gate = PAGES.get();
    if gate.owner == 0 {
        return;
    }
    let foreground = GetForegroundWindow() as isize;
    if vk == VK_ESCAPE
        && flags == 0
        && !repeated
        && gate.valid(foreground, Instant::now())
        && let Some(h) = popup()
    {
        // Close our popup only. The key itself still belongs to the game.
        PostMessageW(h, WM_CLOSE, 0, 0);
    }
    gate.key(foreground, vk, flags, repeated, Instant::now());
    PAGES.set(gate);
}
fn popup() -> Option<HWND> {
    PANEL.with(|p| p.try_borrow().ok()?.as_ref().map(|a| a.h))
}
pub(super) unsafe fn tick(root: HWND) -> Option<HWND> {
    let mut gate = PAGES.get();
    let game = GetForegroundWindow();
    if !popup().is_some_and(|h| IsWindowVisible(h) != 0 && IsIconic(h) == 0) {
        gate = Pages::default();
    }
    let fire = gate.take(game as isize, Instant::now());
    PAGES.set(gate);
    if gate.owner == 0 {
        KillTimer(root, RUMOUR_PAGE_TIMER);
        if let Some(h) = popup() {
            InvalidateRect(h, null(), 1);
        }
    }
    fire.then_some(game)
}

pub(super) unsafe fn league_changed() {
    pause();
    if let Some(h) = popup() {
        SendMessageW(h, WM_CLOSE, 0, 0);
    }
    SESSION.with(|s| s.borrow_mut().clear());
}

pub(super) unsafe fn busy_editing() -> bool {
    PANEL.with(|p| {
        if let Ok(mut borrow) = p.try_borrow_mut()
            && let Some(a) = borrow.as_mut()
            && a.editing
        {
            a.notice = "Finish or cancel binding before scanning.".into();
            InvalidateRect(a.h, null(), 1);
            return true;
        }
        false
    })
}

// GDI reads the game rectangle. Exclude this topmost panel so the previous
// results cannot be read back as a new page. Never activate it over PoE.
pub(super) unsafe fn without_panel<T>(read: impl FnOnce() -> T) -> T {
    let old = popup().filter(|&h| IsWindowVisible(h) != 0 && IsIconic(h) == 0);
    if let Some(h) = old {
        SetWindowPos(
            h,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_HIDEWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }
    let result = read();
    if let Some(h) = old {
        ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    result
}

#[cfg(test)]
mod page_tests {
    use super::*;
    #[test]
    fn no_passive_capture_no_repeat_no_stale_or_cross_window_reads() {
        let t = Instant::now();
        let after = |ms| t + Duration::from_millis(ms);
        assert_eq!(Pages::for_page(7, None, t).owner, 0);
        assert_eq!(Pages::for_page(0, Some(3), t).owner, 0);
        assert_eq!(Pages::for_page(7, Some(0), t).owner, 7);
        let mut gate = Pages::default();
        gate.key(7, VK_NEXT, 0, false, t);
        assert!(!gate.take(7, after(250)));
        gate = Pages::arm(7, t);
        for i in 0..100 {
            assert!(!gate.take(7, after(i * 50)));
        }
        gate.key(7, VK_NEXT, 0, false, after(5000));
        gate.key(7, VK_NEXT, 0, true, after(5110));
        assert!(gate.take(7, after(5190)));
        assert!(!gate.take(7, after(5290)));
        gate = Pages::arm(7, t);
        gate.key(7, VK_PRIOR, 0, false, t);
        gate.key(7, VK_NEXT, 0, false, after(90));
        assert!(!gate.take(7, after(200)));
        assert!(gate.take(7, after(300)));
        assert!(!gate.take(7, after(310)));
        for (key, flags) in [
            (VK_ESCAPE, 0),
            (VK_TAB, 0),
            (VK_PRIOR, 1),
            (VK_NEXT, 2),
            (VK_NEXT, 4),
        ] {
            let mut g = Pages::arm(7, t);
            g.key(7, VK_NEXT, 0, false, t);
            g.key(7, key, flags, false, after(20));
            assert!(!g.take(7, after(250)));
        }
        for (hw, when) in [(0, 250), (8, 250), (7, 1000), (7, 45001)] {
            let mut g = Pages::arm(7, t);
            g.key(7, VK_PRIOR, 0, false, t);
            assert!(!g.take(hw, after(when)));
            assert!(!g.take(7, after(when + 1)));
        }
    }
}

struct Panel {
    h: HWND,
    root: PathBuf,
    league: String,
    live: Option<Chart>,
    history: Vec<Chart>,
    browsing: bool,
    goal: usize,
    offset: usize,
    added: Option<usize>,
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
        text(17, 9, 137, 20, 900, PAPER, "RUMOURS");
        let count = self.rows().len();
        let total = if self.browsing {
            format!("{count} SAVED")
        } else {
            format!("{count} SEEN")
        };
        text(
            145,
            12,
            118,
            12,
            700,
            0xcbb6a5,
            &if count > MAX {
                format!("{total}   /   SCROLL")
            } else {
                total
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
            if self.browsing { "Session" } else { "History" },
        );
        text(361, 9, 21, 19, 700, PAPER, "×");
        let draft = !self.browsing && self.live.as_ref().is_some_and(|c| c.scope.is_none());
        if draft && !self.editing {
            text(319, 47, 60, 13, 700, 0xf0bb6d, "Reset");
        }
        let point = self
            .live
            .as_ref()
            .and_then(|c| c.scope.as_ref())
            .map(|v| format!("{} / {}", v.point, v.sagas))
            .unwrap_or_else(|| "Bind session to point  ›".into());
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
            if draft { 158 } else { 226 },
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
        let note = if self.editing && self.notice.is_empty() {
            "Choose a point and the active Saga set.".into()
        } else if !self.notice.is_empty() {
            self.notice.clone()
        } else if draft && PAGES.get().owner != 0 {
            format!(
                "+{} new   /   PgUp or PgDn scans once   /   Click = owned",
                self.added.unwrap_or(0)
            )
        } else if draft && self.added.is_some() && self.offset == 0 {
            format!(
                "+{} new   /   Session only   /   Click to mark owned",
                self.added.unwrap_or(0)
            )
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
        c.attach(&self.root, sc, None)
            .map_err(|_| "Could not save. Check the notebook.")?;
        SESSION.with(|s| s.borrow_mut().clear());
        self.editing = false;
        self.notice = "Saved to this point.".into();
        self.refresh().map_err(|_| "Saved. Reopen history.".into())
    }
    fn toggle(&mut self, pos: usize) -> Result<(), String> {
        let Some(&(g, i)) = self.rows().get(pos) else {
            return Ok(());
        };
        if !self.browsing && self.live.as_ref().is_some_and(|c| c.scope.is_none()) {
            let name = self.live.as_ref().unwrap().clue(i, 0).0;
            let chart = SESSION
                .with(|s| s.borrow_mut().mark(&self.league, i, name))
                .ok_or("Session changed. Reopen Rumours.")?;
            self.notice = if chart.held(i) == Some(true) {
                "Owned in this session. Bind to keep.".into()
            } else {
                "Seen only. Bind to keep.".into()
            };
            self.live = Some(chart);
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
                if x >= 307 {
                    SESSION.with(|s| s.borrow_mut().clear());
                    self.live = None;
                    self.added = None;
                    self.offset = 0;
                    self.focus = 0;
                    self.notice = "Session cleared. Saved points unchanged.".into();
                } else {
                    self.editing = true;
                }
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
        pause();
        DestroyWindow(h);
        PANEL.with(|p| {
            if let Ok(mut v) = p.try_borrow_mut() {
                *v = None;
            }
        });
        return 0;
    }
    if m == WM_MOUSEACTIVATE {
        pause();
        return MA_ACTIVATE as isize;
    }
    if m == WM_LBUTTONDOWN {
        pause();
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
pub(super) unsafe fn open(root: &Path, league: &str) -> Result<(), String> {
    pause();
    if resume_pending() {
        return Ok(());
    }
    present(root, league, false, None)
}

// A scan never activates a window or applies the previous point silently.
pub(super) unsafe fn scanned(
    root: &Path,
    league: &str,
    frame: Option<Chart>,
    game: HWND,
) -> Result<(), String> {
    pause();
    if busy_editing() {
        return Ok(());
    }
    let added = SESSION.with(|s| {
        frame
            .as_ref()
            .and_then(|c| s.borrow_mut().observe(league, c))
    });
    present(root, league, true, added)?;
    let gate = Pages::for_page(game as isize, added, Instant::now());
    if gate.owner != 0
        && GetForegroundWindow() == game
        && !crate::visible_probe::is_private()
        && SetTimer(hwnd(), RUMOUR_PAGE_TIMER, 65, None) != 0
    {
        PAGES.set(gate);
        if let Some(h) = popup() {
            InvalidateRect(h, null(), 1);
        }
    }
    Ok(())
}

unsafe fn present(
    root: &Path,
    league: &str,
    from_game: bool,
    added: Option<usize>,
) -> Result<(), String> {
    let live = SESSION.with(|s| s.borrow_mut().snapshot(league));
    // Keep the user's position while paging, and keep the index stable for
    // exact repeats. Newly discovered names go to the front.
    if from_game
        && PANEL.with(|p| {
            let mut v = p.borrow_mut();
            let Some(a) = v.as_mut() else {
                return false;
            };
            if a.league != league || a.root != root {
                return false;
            }
            if a.browsing || added != Some(0) || a.live.as_ref().is_some_and(|c| c.scope.is_some())
            {
                a.offset = 0;
                a.focus = 0;
            }
            a.browsing = false;
            a.live = live.clone();
            a.added = added;
            a.notice = if added.is_none() {
                "Menu unread. Session kept. Use the shortcut to retry.".into()
            } else {
                String::new()
            };
            a.layout();
            if !crate::visible_probe::is_private() {
                ShowWindow(a.h, SW_SHOWNOACTIVATE);
            }
            true
        })
    {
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
        added,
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
    if from_game && added.is_none() {
        a.notice = "Menu unread. Session kept. Use the shortcut to retry.".into();
    } else if a.live.is_none() && !a.history.is_empty() {
        a.browsing = true;
        a.notice = "No new observations. Showing saved entries.".into();
    }
    a.layout();
    PANEL.with(|p| *p.borrow_mut() = Some(a));
    if !crate::visible_probe::is_private() {
        if from_game {
            ShowWindow(h, SW_SHOWNOACTIVATE);
        } else {
            ShowWindow(h, SW_SHOWNORMAL);
            SetForegroundWindow(h);
        }
    }
    Ok(())
}
// Runs only on the existing invisible review desktop. Decode stored frames,
// never call capture_once, send input to a game or read a real desktop.
unsafe fn review_pages(input: &Path, out: &Path, more: &[PathBuf]) -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let root = dir.path();
    let league = "Fixture A";
    let mut expected = std::collections::BTreeSet::new();
    let mut same_window = None;
    let mut last_valid = false;
    let current = || PANEL.with(|p| p.borrow().as_ref().and_then(|a| a.live.clone()));
    let click = |h, x: i32, y: i32| {
        let k = PANEL.with(|p| p.borrow().as_ref().unwrap().k);
        SendMessageW(
            h,
            WM_LBUTTONUP,
            0,
            ((x as f64 * k).round() as isize) | (((y as f64 * k).round() as isize) << 16),
        );
    };
    let mut reads = 0;
    for (n, path) in std::iter::once(input)
        .chain(more.iter().map(|x| x.as_path()))
        .enumerate()
    {
        let from_page = last_valid;
        if from_page {
            let now = Instant::now();
            let mut gate = PAGES.get();
            let key = if n % 2 == 1 { VK_NEXT } else { VK_PRIOR };
            gate.key(7, key, 0, false, now);
            gate.key(7, key, 0, true, now + Duration::from_millis(40));
            if gate.take(7, now)
                || !gate.take(7, now + Duration::from_millis(200))
                || gate.take(7, now + Duration::from_millis(300))
            {
                return Err("Page key dispatch count".into());
            }
            PAGES.set(gate);
        } else if PAGES.get().owner != 0 || key_command(1, b'R' as isize) != RUMOURS {
            return Err("Manual retry not ready".into());
        }
        let before = expected.len();
        let shot = without_panel(|| {
            if popup().is_some_and(|h| IsWindowVisible(h) != 0) {
                return Err("Covering the fixture".into());
            }
            reads += 1;
            crate::scan::png(path)
        })?;
        let chart = match crate::scan::read(shot) {
            Ok(crate::scan::Read::Chart(c)) => Some(c),
            _ => None,
        };
        let visible = chart.as_ref().map_or(0, |c| c.visible);
        if let Some(c) = &chart {
            for i in 0..visible {
                expected.insert(c.clue(i, 0).0.to_string());
            }
        }
        let foreground = GetForegroundWindow();
        scanned(root, league, chart, null_mut())?;
        let h = popup().ok_or("No window after scan")?;
        if GetForegroundWindow() != foreground || same_window.is_some_and(|old| old != h) {
            return Err("Changed window or focus".into());
        }
        same_window = Some(h);
        let names = current()
            .map(|c| {
                (0..c.visible)
                    .map(|i| c.clue(i, 0).0.to_string())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let delta = PANEL.with(|p| p.borrow().as_ref().unwrap().added);
        if names.len() != expected.len()
            || names.iter().any(|name| !expected.contains(name))
            || current().is_some_and(|c| {
                c.scope.is_some() || (0..c.visible).any(|i| c.held(i) != Some(false))
            })
            || delta != (visible > 0).then_some(expected.len() - before)
            || !notebook::points(root, league)
                .map_err(|e| e.to_string())?
                .is_empty()
        {
            return Err(format!("Unexpected merge at page {n}"));
        }
        last_valid = visible > 0;
        PAGES.set(Pages::for_page(7, delta, Instant::now()));
        if (PAGES.get().owner != 0) != last_valid {
            return Err("Unexpected page state".into());
        }
        let png = if n == more.len() {
            out.to_path_buf()
        } else {
            out.with_extension(format!("page{n}.png"))
        };
        crate::visible_probe::show_capture(h, &png, &PAINTS, || Ok(()))?;
        println!(
            "page={n} source={} read={reads} visible={visible} new={} seen={} owned=0 points=0 armed={} names={names:?}",
            if from_page { "Page" } else { "Alt+R" },
            expected.len() - before,
            names.len(),
            last_valid
        );
    }
    if expected.is_empty() {
        return Err("No recognized input".into());
    }
    let h = popup().unwrap();
    if expected.len() > MAX {
        SendMessageW(h, WM_MOUSEWHEEL, (-120i32 << 16) as usize, 0);
        if PANEL.with(|p| p.borrow().as_ref().unwrap().offset) != 1 {
            return Err("Seventh row unreachable".into());
        }
        SendMessageW(h, WM_MOUSEWHEEL, (120i32 << 16) as usize, 0);
    }
    click(h, 71, TOP + 18);
    SendMessageW(h, WM_CLOSE, 0, 0);
    open(root, league)?;
    let h = popup().ok_or("Cannot reopen")?;
    if !current().is_some_and(|c| c.visible == expected.len() && c.held(0) == Some(true))
        || PAGES.get().owner != 0
    {
        return Err("Reopen lost state or still armed".into());
    }
    click(h, 202, 54);
    let (bottom, saga) = PANEL.with(|p| {
        let v = p.borrow();
        let a = v.as_ref().unwrap();
        (a.bottom(), a.saga)
    });
    click(h, 240, bottom + 66);
    if !notebook::points(root, league)
        .map_err(|e| e.to_string())?
        .is_empty()
    {
        return Err("Saved without confirming saga".into());
    }
    SendMessageW(saga, CB_SETCURSEL, 1, 0);
    click(h, 240, bottom + 66);
    let persisted = || notebook::history(root, league).map_err(|e| e.to_string());
    let saved = persisted()?;
    if saved.len() != 1
        || saved[0].stops.len() != expected.len()
        || (0..saved[0].stops.len())
            .filter(|&i| saved[0].held(i) == Some(true))
            .count()
            != 1
    {
        return Err("Binding did not preserve all sightings and exactly one manual mark".into());
    }
    let crate::scan::Read::Chart(c) = crate::scan::read(crate::scan::png(input)?)? else {
        return Err("Use recognized first frame".into());
    };
    scanned(root, league, Some(c.clone()), null_mut())?;
    if !current()
        .is_some_and(|v| v.scope.is_none() && v.visible == c.visible && v.held(0) == Some(false))
    {
        return Err("Old point auto-attached".into());
    }
    click(h, 342, 57);
    if current().is_some() || persisted()?.len() != 1 {
        return Err("Reset changed history".into());
    }
    scanned(root, league, Some(c), null_mut())?;
    league_changed();
    open(root, "Fixture B")?;
    if current().is_some()
        || !notebook::points(root, "Fixture B")
            .map_err(|e| e.to_string())?
            .is_empty()
    {
        return Err("League spillover".into());
    }
    SendMessageW(popup().unwrap(), WM_CLOSE, 0, 0);
    println!(
        "PASS reads={reads} session={} one window, focus unchanged, manual owned=1 after reopen + bind, fresh unbound scan, reset and league isolation",
        expected.len()
    );
    Ok(())
}

pub(super) unsafe fn review(input: &Path, out: &Path, more: &[PathBuf]) -> Result<(), String> {
    if !crate::visible_probe::is_private()
        || key_command(1, b'R' as isize) != RUMOURS
        || key_command(1, b'E' as isize) != 0
    {
        return Err("Expected isolated Alt+R.".into());
    }
    if !more.is_empty() {
        return review_pages(input, out, more);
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
    scanned(root, league, Some(chart.clone()), null_mut())?;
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
    if PANEL.with(|p| p.borrow().as_ref().unwrap().editing) {
        return Err("A mark opened binding".into());
    }
    click(h, 185, 55);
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
    if !first_mark {
        return Err("Manual mark was lost".into());
    }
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
    open(root, league)?;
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
        "Alt+R private window. Manual mark, bind session, toggle, undo, history, reopen, duplicate merged. {} rows.",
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
