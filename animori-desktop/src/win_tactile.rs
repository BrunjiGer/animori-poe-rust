#![allow(unsafe_op_in_unsafe_fn)]
//! Local paint-only press feedback. Never sends commands or alters selections.
use super::*;

const SUBCLASS: usize = 1827;
const TIMER: usize = 1828;
const SETTLE_MS: u64 = 108;

#[derive(Clone, Copy)]
struct Press {
    row: Option<u32>,
    released: Option<Instant>,
}

thread_local! {
    static PRESSES: RefCell<std::collections::HashMap<HWND, Press>> = RefCell::new(Default::default());
}

fn strength(elapsed_ms: Option<u64>) -> u32 {
    match elapsed_ms {
        None => 255,
        Some(ms) if ms < SETTLE_MS => (216 * (SETTLE_MS - ms) / SETTLE_MS) as u32,
        _ => 0,
    }
}

fn get(h: HWND) -> Option<Press> {
    PRESSES.with(|s| s.borrow().get(&h).copied())
}
fn put(h: HWND, p: Option<Press>) {
    PRESSES.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(p) = p {
            s.insert(h, p);
        } else {
            s.remove(&h);
        }
    });
}

pub(super) unsafe fn attach(h: HWND, list: bool) {
    if !h.is_null() {
        SetWindowSubclass(h, Some(on_input), SUBCLASS, usize::from(list));
    }
}

unsafe fn row_hit(h: HWND, point: LPARAM) -> Option<u32> {
    let hit = SendMessageW(h, LB_ITEMFROMPOINT, 0, point) as usize;
    if hit >> 16 != 0 {
        return None;
    }
    let mut row: RECT = std::mem::zeroed();
    if SendMessageW(h, LB_GETITEMRECT, hit, &mut row as *mut RECT as LPARAM) == LB_ERR as isize {
        return None;
    }
    let y = (point >> 16) as i16 as i32;
    (row.top <= y && y < row.bottom).then_some(hit as u32)
}

unsafe fn repaint(h: HWND, p: Press) {
    if let Some(row) = p.row {
        let mut r: RECT = std::mem::zeroed();
        if SendMessageW(
            h,
            LB_GETITEMRECT,
            row as usize,
            &mut r as *mut RECT as LPARAM,
        ) != LB_ERR as isize
        {
            InvalidateRect(h, &r, 0);
        }
    } else {
        InvalidateRect(h, null(), 0);
    }
}

unsafe fn clear(h: HWND) {
    let old = get(h);
    put(h, None);
    KillTimer(h, TIMER);
    if let Some(old) = old {
        repaint(h, old);
    }
}

unsafe extern "system" fn on_input(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    list: usize,
) -> LRESULT {
    match msg {
        WM_NCDESTROY => {
            put(h, None);
            KillTimer(h, TIMER);
            RemoveWindowSubclass(h, Some(on_input), id);
        }
        WM_TIMER if wp == TIMER => {
            if let Some(p) = get(h) {
                if p.released
                    .is_some_and(|at| at.elapsed().as_millis() >= SETTLE_MS as u128)
                {
                    clear(h);
                } else {
                    repaint(h, p);
                }
            } else {
                KillTimer(h, TIMER);
            }
            return 0;
        }
        WM_LBUTTONDOWN if IsWindowEnabled(h) != 0 => {
            clear(h);
            let row = if list == 0 { None } else { row_hit(h, lp) };
            if list == 0 || row.is_some() {
                let p = Press {
                    row,
                    released: None,
                };
                put(h, Some(p));
                repaint(h, p);
            }
        }
        WM_LBUTTONUP => {
            if let Some(mut p) = get(h)
                && p.released.is_none()
            {
                let same = if let Some(row) = p.row {
                    row_hit(h, lp) == Some(row)
                } else {
                    let mut r: RECT = std::mem::zeroed();
                    GetClientRect(h, &mut r);
                    PtInRect(
                        &r,
                        POINT {
                            x: lp as i16 as i32,
                            y: (lp >> 16) as i16 as i32,
                        },
                    ) != 0
                };
                if same {
                    p.released = Some(Instant::now());
                    put(h, Some(p));
                    if SetTimer(h, TIMER, 17, None) == 0 {
                        clear(h);
                    } else {
                        repaint(h, p);
                    }
                } else {
                    clear(h);
                }
            }
        }
        WM_CAPTURECHANGED if get(h).is_some_and(|p| p.released.is_none()) => clear(h),
        WM_CANCELMODE | WM_MOUSEWHEEL | WM_VSCROLL | LB_SETTOPINDEX | LB_RESETCONTENT => {
            // Never carry the effect onto a different listing after scrolling.
            if list != 0 || msg == WM_CANCELMODE {
                clear(h);
            }
        }
        _ => {}
    }
    DefSubclassProc(h, msg, wp, lp)
}

fn blend(base: u32, edge: u32, strength: u32) -> u32 {
    [0, 8, 16].into_iter().fold(0, |color, shift| {
        let a = (base >> shift) & 255;
        let b = (edge >> shift) & 255;
        color | (((a * (255 - strength) + b * strength) / 255) << shift)
    })
}

pub(super) unsafe fn ink(d: &DRAWITEMSTRUCT, row: Option<u32>, active: bool, base: u32) {
    let Some(p) = get(d.hwndItem).filter(|p| p.row == row) else {
        return;
    };
    let amount = strength(p.released.map(|t| t.elapsed().as_millis() as u64));
    if amount == 0 || d.itemState & ODS_DISABLED != 0 {
        return;
    }
    let r = d.rcItem;
    let end = blend(base, if active { 0xe5bc9c } else { 0xac242a }, amount);
    if r.right - r.left < 14 || r.bottom - r.top < 8 {
        return;
    }
    // The content underneath does not move. A fine inset is explicit on
    // mouse-down and shrinks into the existing selection treatment.
    let inset = if p.released.is_none() { 3 } else { 2 };
    let len = if row.is_some() {
        9 + (12 * amount / 255) as i32
    } else {
        7 + (18 * amount / 255) as i32
    };
    for x in [r.left + inset, r.right - inset - len] {
        price_ui::fill(
            d.hDC,
            RECT {
                left: x,
                right: x + len,
                top: r.bottom - inset - 1,
                bottom: r.bottom - inset,
            },
            end,
        );
    }
}

// Tiny offscreen rendering of the exact owner-draw path. No screen read.
unsafe fn proof_ink_pixels(h:HWND)->(u32,u32) {
    let dc=CreateCompatibleDC(null_mut());
    if dc.is_null(){return (u32::MAX,u32::MAX);}
    let mut bmi:BITMAPINFO=std::mem::zeroed();
    bmi.bmiHeader.biSize=std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth=100;
    bmi.bmiHeader.biHeight=-20;
    bmi.bmiHeader.biPlanes=1;
    bmi.bmiHeader.biBitCount=32;
    let mut memory=null_mut();
    let bitmap=CreateDIBSection(dc,&bmi,DIB_RGB_COLORS,&mut memory,null_mut(),0);
    if bitmap.is_null(){
        DeleteDC(dc);
        return (u32::MAX,u32::MAX);
    }
    let prev=SelectObject(dc,bitmap as HGDIOBJ);
    let mut d:DRAWITEMSTRUCT=std::mem::zeroed();
    d.hwndItem=h;
    d.hDC=dc;
    d.rcItem=RECT{left:0,top:0,right:100,bottom:20};
    let base=0x292323;
    price_ui::fill(dc,d.rcItem,base);
    ink(&d,None,false,base);
    let points=(GetPixel(dc,8,16),GetPixel(dc,8,17));
    SelectObject(dc,prev);
    DeleteObject(bitmap as HGDIOBJ);
    DeleteDC(dc);
    points
}

/// Run only from Evaluate's isolated private-desktop fixture, never on
/// the actual search button. The inert child cannot issue WM_COMMAND.
pub(super) unsafe fn verify_fixture(root: HWND) -> anyhow::Result<()> {
    let child = CreateWindowExW(
        0,
        w("STATIC").as_ptr(),
        w("").as_ptr(),
        WS_CHILD,
        0,
        0,
        100,
        20,
        root,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    anyhow::ensure!(
        !child.is_null(),
        "Unable to create the tactile fixture control."
    );
    let result = (|| {
        attach(child, false);
        let point = (10 << 16) | 10;
        let blank=proof_ink_pixels(child);
        let expected=price_ui::rgb(0x292323);
        anyhow::ensure!(blank==(expected,expected), "Offscreen baseline {blank:x?} did not match COLORREF {expected:x}");
        SendMessageW(child, WM_LBUTTONDOWN, 0, point);
        anyhow::ensure!(get(child).is_some_and(|p| p.released.is_none()));
        let down=proof_ink_pixels(child);
        anyhow::ensure!(down.0!=blank.0 && down.1==blank.1,"Press ink did not render");
        SendMessageW(child, WM_LBUTTONUP, 0, point);
        anyhow::ensure!(get(child).is_some_and(|p| p.released.is_some()));
        let up=proof_ink_pixels(child);
        anyhow::ensure!(up.0==blank.0 && up.1!=blank.1 && down.0!=up.1,"Release ink did not settle");

        // Advance the synthetic clock without sleeping or pumping the real app.
        put(
            child,
            Some(Press {
                row: None,
                released: Instant::now().checked_sub(Duration::from_millis(SETTLE_MS + 1)),
            }),
        );
        SendMessageW(child, WM_TIMER, TIMER, 0);
        anyhow::ensure!(get(child).is_none() && proof_ink_pixels(child)==blank);
        println!("Tactile paint: press, release and settled pixels differ as expected (108 ms).");
        SendMessageW(child, WM_LBUTTONDOWN, 0, point);
        SendMessageW(child, WM_CANCELMODE, 0, 0);
        anyhow::ensure!(get(child).is_none());
        Ok(())
    })();
    DestroyWindow(child);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settle_is_monotone_and_bounded() {
        assert!((80..=140).contains(&SETTLE_MS));
        assert_eq!(strength(None), 255);
        assert!(strength(Some(0)) < strength(None));
        assert!(strength(Some(1)) > strength(Some(75)));
        assert_eq!(strength(Some(SETTLE_MS)), 0);
    }
}
