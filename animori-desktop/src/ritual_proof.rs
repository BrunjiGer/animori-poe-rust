//! Offline proofs built from already-saved legacy reference frames. Never
//! accesses the current desktop, game clipboard, market, or real input hooks.
use crate::{
    ritual,
    ritual_model::Rect,
    scan::{self, Shot},
};
use std::path::Path;

fn blank(w: u32, h: u32) -> Shot {
    // Low-amplitude deterministic variation avoids an unrealistically flat
    // false-positive background while preserving clear distractor bounds.
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let c = (22 + ((x as u64 * 17 ^ y as u64 * 117) % 22)) as u8;
            bgra.extend([c, c.saturating_add(3), c.saturating_add(4), 255]);
        }
    }
    Shot {
        width: w,
        height: h,
        bgra,
        origin: (0, 0),
    }
}

fn put(dst: &mut Shot, src: &Shot, from: Rect, to: Rect) {
    assert!(
        to.x >= 0
            && to.y >= 0
            && to.x + to.w <= dst.width as i32
            && to.y + to.h <= dst.height as i32
    );
    assert!(
        from.x >= 0
            && from.y >= 0
            && from.x + from.w <= src.width as i32
            && from.y + from.h <= src.height as i32
    );
    let dim = |a: i32, b: i32, n: i32, off: i32| {
        let f = (((n as f64 + 0.5) * a as f64 / b as f64) - 0.5).clamp(0.0, (a - 1) as f64);
        let low = f.floor() as i32;
        (low + off, (low + 1).min(a - 1) + off, f - low as f64)
    };
    for y in 0..to.h {
        let (y0, y1, py) = dim(from.h, to.h, y, from.y);
        for x in 0..to.w {
            let (x0, x1, px) = dim(from.w, to.w, x, from.x);
            let ix = |x: i32, y: i32| (x as usize + src.width as usize * y as usize) * 4;
            let i = ((x + to.x) as usize + dst.width as usize * (y + to.y) as usize) * 4;
            let (a, b, c, d) = (ix(x0, y0), ix(x1, y0), ix(x0, y1), ix(x1, y1));
            for k in 0..4 {
                let p = ((1. - px) * src.bgra[a + k] as f64 + px * src.bgra[b + k] as f64)
                    * (1. - py)
                    + ((1. - px) * src.bgra[c + k] as f64 + px * src.bgra[d + k] as f64) * py;
                dst.bgra[i + k] = p.round() as u8;
            }
        }
    }
}

fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}
fn full(s: &Shot) -> Rect {
    r(0, 0, s.width as i32, s.height as i32)
}
fn shifted(src: &Shot, sc: f64) -> Shot {
    let mut out = blank(
        (src.width as f64 * sc).round() as u32,
        (src.height as f64 * sc).round() as u32,
    );
    let target = full(&out);
    put(&mut out, src, full(src), target);
    out
}

const NAMES: [&str; 3] = [
    "Omen of Chaotic Rarity",
    "Omen of Chaotic Rarity",
    "Omen of Chaotic Monsters",
];

fn assert_named(
    s: &Shot,
    scale: f64,
    x: i32,
    inventory: Option<i32>,
) -> Result<ritual::Ritual, String> {
    let Some(a) = ritual::identify_with(s, true) else {
        return Err(format!("Ritual not found at {scale}"));
    };
    let Some(p) = a.placement else {
        return Err(format!(
            "No trustworthy Ritual pane at {scale}; names={}",
            a.found.len()
        ));
    };
    if a.found != NAMES || (p.x - (x as f64 * scale).round() as i32).abs() > 3 {
        return Err(format!(
            "Unexpected Ritual ({scale}) pane={p:?}, named={:?}",
            a.found
        ));
    }
    if inventory.is_some_and(|edge| p.x + p.w >= (edge as f64 * scale).round() as i32)
        || a.cells.iter().any(|c| !p.contains(c.rect))
    {
        return Err(format!(
            "Model label crosses Ritual/inventory boundary at scale {scale}: {p:?}"
        ));
    }
    // The legacy small icon matcher is permanently fenced by the same proven
    // cells, even when its smaller recognition set has no matching item.
    let b = ritual::identify_with(s, false).ok_or("fallback missed the known board")?;
    if b.placement != a.placement
        || b.cells.iter().any(|c| !p.contains(c.rect))
        || b.cells
            .iter()
            .any(|c| c.rect.x >= ((x + 70) as f64 * scale).round() as i32 + 1)
    {
        return Err(format!(
            "Fallback accepted an outside lookalike at scale {scale}"
        ));
    }
    Ok(a)
}

pub fn run(base: &Path, legacy_ui: &Path, output: &Path) -> Result<(), String> {
    let reference = scan::png(base)?;
    if reference.width != 2560 || reference.height != 1440 {
        return Err("Use the deterministic existing 2560×1440 Ritual fixture.".into());
    }
    let ritual_rect = r(830, 356, 842, 702);
    let tribute = r(860, 1061, 80, 95);
    let reward = r(830, 426, 70, 70);

    // Legitimate board is shifted far left; plausible item lookalikes and a
    // second exact Tribute template exist under an open right inventory.
    let mut dual = blank(2560, 1440);
    let shifted_x = 764;
    put(
        &mut dual,
        &reference,
        ritual_rect,
        r(shifted_x, 356, 842, 702),
    );
    put(
        &mut dual,
        &reference,
        tribute,
        r(shifted_x + 30, 1061, 80, 95),
    );
    put(&mut dual, &reference, tribute, r(1688, 1061, 80, 95));
    // This inventory edge overlaps a few slots of the ritual on purpose.
    let inv_x = 1548;
    for (n, x, y) in [
        ("left-statue", 0, 470),
        ("right-statue", 790, 420),
        ("bottom-left", 60, 620),
        ("bottom-right", 760, 640),
    ] {
        let item = scan::png(&legacy_ui.join(format!("inventory-{n}.png")))?;
        let p = r(
            inv_x + ((x as f64) * 0.90).round() as i32,
            94 + ((y as f64) * 0.90).round() as i32,
            (item.width as f64 * 0.90).round() as i32,
            (item.height as f64 * 0.90).round() as i32,
        );
        put(&mut dual, &item, full(&item), p);
    }
    // One matching reward sits exactly in an excluded right-hand column of
    // the otherwise legitimate grid; four more sit beneath the decoy anchor.
    put(
        &mut dual,
        &reference,
        reward,
        r(shifted_x + 772, 426, 70, 70),
    );
    for (x, y) in [(1658, 426), (1728, 495), (1868, 567), (2078, 637)] {
        put(&mut dual, &reference, reward, r(x, y, 70, 70));
    }

    let mut phantom = blank(2560, 1440);
    put(&mut phantom, &reference, tribute, tribute);
    put(&mut phantom, &reference, reward, reward);
    for model in [true, false] {
        let got = ritual::identify_with(&phantom, model)
            .ok_or("Anchor-only safety fixture did not exercise old failing candidate")?;
        if got.placement.is_some() || !got.found.is_empty() || !got.cells.is_empty() {
            return Err("Anchor-only/world lookalike produced rewards or labels".into());
        }
    }

    let mut ambiguous = blank(2560, 1440);
    for x in [145, 1245] {
        put(&mut ambiguous, &reference, ritual_rect, r(x, 356, 842, 702));
        put(&mut ambiguous, &reference, tribute, r(x + 30, 1061, 80, 95));
    }
    for model in [true, false] {
        let a = ritual::identify_with(&ambiguous, model)
            .ok_or("Ambiguous safety frame did not match either candidate")?;
        if a.placement.is_some() || !a.found.is_empty() {
            return Err("Two plausible reward panes were priced".into());
        }
    }

    let mut partial = blank(2560, 1440);
    put(&mut partial, &reference, tribute, tribute);
    put(
        &mut partial,
        &reference,
        r(830, 356, 281, 702),
        r(830, 356, 281, 702),
    );
    let rows = ritual::identify_with(&partial, true).ok_or("Partial evidence missing")?;
    if rows.placement.is_some() || rows.found != NAMES {
        return Err(format!(
            "Partial evidence did not retain Ledger-only rows: {rows:?}"
        ));
    }

    for (percent, origin) in [
        (100, (-1600, 117)),
        (125, (171, -287)),
        (150, (-1999, -325)),
    ] {
        let scale = percent as f64 / 100.;
        let mut s = if percent == 100 {
            dual.clone()
        } else {
            shifted(&dual, scale)
        };
        s.origin = origin;
        let result = assert_named(&s, scale, shifted_x, Some(inv_x))?;
        if !matches!(scan::read(s.clone())?, scan::Read::Ritual(_)) {
            return Err("Actual manual scan route lost the independently validated panel".into());
        }
        let path = output.join(format!("ritual-safe-{percent}.png"));
        let pane = result.placement.unwrap();
        let labels: Vec<_> = result
            .cells
            .into_iter()
            .filter_map(|c| {
                c.name.is_some().then(|| crate::overlay::Label {
                    box_: c.rect,
                    caption: "7.20 c".into(),
                    outside: false,
                })
            })
            .collect();
        let frame = crate::overlay::Frame {
            origin,
            width: s.width as i32,
            height: s.height as i32,
            dpi: 96 * percent / 100,
        };
        crate::overlay::proof_window(frame, &s, pane, labels, &path)?;
    }
    println!(
        "Ritual: three correctly placed rewards; duplicate/partial/world anchors suppressed; both classifiers bounded; right inventory excluded; shown Win32 physical coordinates and 100/125/150% raster verified."
    );
    Ok(())
}

/// User-provided open and closed game frames, kept outside the source tree.
pub fn current_board(open: &Path, closed: &Path) -> Result<(), String> {
    let open = scan::png(open)?;
    let closed = scan::png(closed)?;
    let inventory_left = open.width as f64 * 0.64;
    for scale in [0.75, 1., 1.25, 1.5] {
        let frame = if scale == 1.0 {
            open.clone()
        } else {
            shifted(&open, scale)
        };
        let scan::Read::Ritual(board) = scan::read(frame)? else {
            return Err(format!(
                "Open Favours were classified as another panel at {scale}."
            ));
        };
        let pane = board
            .placement
            .ok_or_else(|| format!("No trusted Favours bounds at {scale}."))?;
        if board.found.is_empty()
            || pane.x < 0
            || pane.x + pane.w >= (inventory_left * scale) as i32
            || board.cells.iter().any(|cell| !pane.contains(cell.rect))
        {
            return Err(format!(
                "Missing names or a misplaced price label: {scale}, {pane:?}, names={:?}",
                board.found
            ));
        }
        if scale == 1.0
            && !board
                .found
                .iter()
                .any(|name| name == "Omen of Greater Exaltation")
        {
            return Err("The original reward reference no longer recognizes its Omen.".into());
        }
        println!("Recognized: {:?}, unknown cells: {}",board.found,board.cells.iter().filter(|c|c.name.is_none()).count());
        println!(
            "Favours at {scale:.2}x: {} named rewards, all within {pane:?}.",
            board.found.len()
        );
    }
    if let Ok(scan::Read::Ritual(result)) = scan::read(closed) {
        if result.placement.is_some() || !result.cells.is_empty() || !result.found.is_empty() {
            return Err("Closed Favours produced a price layer.".into());
        }
    }
    println!("Closed Favours: no prices attached to inventory/world.");
    Ok(())
}
