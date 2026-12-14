//! Work-area placement and explicit reveal, shared by the real UI and its
//! private desktop tests. These functions change only our window, never the game.
#![allow(unsafe_op_in_unsafe_fn)]
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    UI::WindowsAndMessaging::*,
};

#[derive(Clone, Copy)]
pub struct Placement {
    pub rect: RECT,
    pub scale: f64,
}

pub fn usable(work: RECT) -> RECT {
    let mx = if work.right - work.left >= 24 { 6 } else { 0 };
    let my = if work.bottom - work.top >= 24 { 6 } else { 0 };
    RECT {
        left: work.left + mx,
        right: work.right - mx,
        top: work.top + my,
        bottom: work.bottom - my,
    }
}

pub fn place(
    work: RECT,
    size: (i32, i32),
    fit_height: i32,
    scale: f64,
    prior: Option<(i32, i32)>,
) -> Placement {
    let r = usable(work);
    let aw = (r.right - r.left).max(1);
    let ah = (r.bottom - r.top).max(1);
    let scale = scale
        .min(aw as f64 / size.0.max(1) as f64)
        .min(ah as f64 / fit_height.max(size.1).max(1) as f64)
        .max(f64::EPSILON);
    let w = ((size.0 as f64 * scale).round() as i32).clamp(1, aw);
    let h = ((size.1 as f64 * scale).round() as i32).clamp(1, ah);
    let (x, y) = prior.unwrap_or((r.left + (aw - w) / 2, r.top + (ah - h) / 2));
    let (x, y) = (
        x.clamp(r.left, r.left + aw - w),
        y.clamp(r.top, r.top + ah - h),
    );
    Placement {
        rect: RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        },
        scale,
    }
}

pub unsafe fn root_rect(root: HWND) -> Option<RECT> {
    let mut rect: RECT = std::mem::zeroed();
    (IsWindow(root) != 0
        && GetWindowRect(root, &mut rect) != 0
        && rect.right > rect.left
        && rect.bottom > rect.top)
        .then_some(rect)
}
pub unsafe fn game_frame(game: HWND) -> Option<(POINT, RECT)> {
    let mut r: RECT = std::mem::zeroed();
    let mut p: POINT = std::mem::zeroed();
    if game.is_null()
        || IsWindow(game) == 0
        || IsIconic(game) != 0
        || GetClientRect(game, &mut r) == 0
        || ClientToScreen(game, &mut p) == 0
    {
        return None;
    }
    // Map both client endpoints. The HWND delta, one-shot desktop crop, and
    // layered popup share physical screen pixels even on negative monitors.
    let mut br = POINT { x: r.right, y: r.bottom };
    if ClientToScreen(game, &mut br) == 0 {
        return None;
    }
    let (w, h) = (br.x.checked_sub(p.x)?, br.y.checked_sub(p.y)?);
    (w > 0 && h > 0).then_some((p, RECT { left: 0, top: 0, right: w, bottom: h }))
}
/// Only explicit tray/shortcut visibility. No key sends or foreground-lock workarounds.
pub unsafe fn reveal(root: HWND, topmost: bool, rect: Option<RECT>, request_focus: bool) -> bool {
    let (x, y, w, h, geometry_flags) = match rect {
        Some(r) => (r.left, r.top, r.right - r.left, r.bottom - r.top, 0),
        None => (0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE),
    };
    if IsIconic(root) != 0 {
        ShowWindow(root, SW_SHOWNOACTIVATE);
    }
    let inserted = if topmost {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    if SetWindowPos(
        root,
        inserted,
        x,
        y,
        w,
        h,
        geometry_flags | SWP_NOACTIVATE | SWP_SHOWWINDOW,
    ) == 0
    {
        return false;
    }
    if request_focus && GetForegroundWindow() != root {
        // Windows can decline the request. The visible Price window remains
        // clickable; not explicitly failing focus is not a reason to close it.
        let _ = SetForegroundWindow(root);
    }
    IsWindowVisible(root) != 0 && IsIconic(root) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn negative_offset_and_small_work_areas_fit_both_prices() {
        let areas = [
            RECT {
                left: -1690,
                top: -850,
                right: -440,
                bottom: 0,
            },
            RECT {
                left: 1920,
                top: 80,
                right: 2732,
                bottom: 540,
            },
            RECT {
                left: -200,
                top: 28,
                right: 180,
                bottom: 250,
            },
        ];
        for work in areas {
            let compact = place(work, (960, 458), 682, 1.5, Some((-10_000, 20_000)));
            let expanded = place(
                work,
                (960, 682),
                682,
                1.5,
                Some((compact.rect.left, compact.rect.top)),
            );
            assert_eq!(compact.scale, expanded.scale);
            let r = expanded.rect;
            assert!(
                r.left >= work.left
                    && r.right <= work.right
                    && r.top >= work.top
                    && r.bottom <= work.bottom
            );
        }
    }
}
