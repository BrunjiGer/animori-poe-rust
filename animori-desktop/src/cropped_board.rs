//! The focused reward pane can be a crop. Require the Tribute balance,
//! regularly spaced seams on BOTH axes, and an intact 12 by 10 grid.
use crate::{
    ritual::Ritual,
    ritual_model::Rect,
    scan::{Line, Shot},
};

#[path="favours_frame.rs"]
pub(crate) mod frame;

fn balance(lines: &[Line]) -> Option<Rect> {
    let mut found = None;
    for line in lines {
        let text = line.text.trim().to_ascii_lowercase();
        let Some(prefix) = text.strip_suffix(" tribute") else {
            continue;
        };
        if prefix.bytes().any(|v| v.is_ascii_digit())
            && prefix
                .bytes()
                .all(|v| v.is_ascii_digit() || matches!(v, b',' | b'.' | b' '))
        {
            if found.is_some() {
                return None;
            }
            found = Some(line.rect);
        }
    }
    found
}
fn fit(profile: &[f32], span: usize, cell: f32, start: f32, titled: bool) -> Option<(f32, f32)> {
    let upper = profile.len() as i32;
    let mut best = None;
    let get = |p: i32| profile[p as usize];
    for n in -45..=45 {
        let pitch = cell * (1. + n as f32 * 0.002);
        let tolerance = (cell * 0.28) as i32;
        let left = (start + (cell - pitch) * span as f32 / 2.).round() as i32;
        for offset in left - tolerance..=left + tolerance {
            if offset < 0 || offset + (pitch * span as f32).round() as i32 > upper {
                continue;
            }
            let mut score = 0.;
            let mut hits = 0;
            for k in 1..span {
                let center = offset + (k as f32 * pitch).round() as i32;
                let contrast = get(center) - (get(center - 3) + get(center + 3)) * 0.5;
                if contrast >= 10. {
                    hits += 1
                }
                score += contrast.clamp(-8., 45.);
            }
            if hits * 2 < span || (!titled && hits * 4 < (span - 1) * 3) {
                continue;
            }
            if best.is_none_or(|(s, _, _)| score > s) {
                best = Some((score, offset as f32, pitch))
            }
        }
    }
    best.map(|(_, offset, pitch)| (offset, pitch))
}
// Small crops sometimes join the tribute emblem to the digits. Isolate
// just the balance in the existing pixels, with both the numeric amount
// and "Tribute" still required. No screen, clipboard or second game read.
fn cropped_balance(s: &Shot, lines: &[Line]) -> Option<Line> {
    let mut titles = lines.iter().filter(|l| {
        matches!(
            l.text.trim().to_ascii_lowercase().as_str(),
            "favours" | "favors"
        ) && l.rect.y - s.origin.1 < s.height as i32 / 4
    });
    let title = titles.next()?.rect;
    if titles.next().is_some()
        || lines
            .iter()
            .filter(|l| balance(std::slice::from_ref(*l)).is_some())
            .count()
            > 1
    {
        return None;
    }
    let pitch = title.w as f32 / 1.81;
    if !(31.0..=150.).contains(&pitch) || !(12.5..=19.).contains(&(s.width as f32 / pitch)) {
        return None;
    }
    let unit = |v: f32| (v * pitch).round() as i32;
    let cx = title.x + title.w / 2 - s.origin.0;
    let x = cx - unit(1.10);
    let y = title.y - s.origin.1 + unit(1.20);
    let (w, h) = (unit(3.64), unit(0.76));
    if x < 0 || y < 0 || x + w > s.width as i32 || y + h > s.height as i32 {
        return None;
    }
    let k = if pitch < 55. { 3 } else { 2 };
    let mut bgra = Vec::with_capacity((w * h * k * k * 4) as usize);
    for v in 0..h * k {
        for u in 0..w * k {
            let p = ((y + v / k) as usize * s.width as usize + (x + u / k) as usize) * 4;
            let ink = 255 - s.bgra[p + 1].saturating_sub(60).saturating_mul(2);
            bgra.extend_from_slice(&[ink, ink, ink, 255]);
        }
    }
    let text = crate::scan::recognize(Shot {
        width: (w * k) as u32,
        height: (h * k) as u32,
        bgra,
        origin: (0, 0),
    })
    .ok()?;
    let rect = balance(&text)?;
    let line = text.into_iter().find(|l| l.rect == rect)?;
    Some(Line {
        text: line.text,
        rect: Rect {
            x: s.origin.0 + x + rect.x / k,
            y: s.origin.1 + y + rect.y / k,
            w: (rect.w + k / 2) / k,
            h: (rect.h + k / 2) / k,
        },
    })
}

pub fn detect(s: &Shot, lines: &[Line]) -> Option<Ritual> {
    if s.width * 10 > s.height * 14 {
        return wide_panel(s, lines);
    }
    let (w, h) = (s.width as i32, s.height as i32);
    if w * 10 < h * 7 || w * 10 > h * 14 {
        return None;
    }
    if let Some(board) = inspect_crop(s, lines) { return Some(board); }
    // A compact crop can lose a single heading at OCR resolution. Read only
    // missing labels in the already supplied raster. Require an independent
    // heading or numeric Tribute clue before doing any further OCR.
    let title = |l: &Line| matches!(l.text.trim().to_ascii_lowercase().as_str(), "favours"|"favors");
    let footer = |l: &Line| l.text.trim().eq_ignore_ascii_case("offer tribute to the king");
    let titled = lines.iter().any(title);
    let foot = lines.iter().any(footer);
    if (titled && foot) || w > 1800 || h > 2100
        || (!titled && !lines.iter().any(|l| l.rect.y - s.origin.1 < h / 3
            && l.text.trim().to_ascii_lowercase().ends_with(" tribute")
            && l.text.bytes().any(|b| b.is_ascii_digit()))) {
        return None;
    }
    let mut extended: Vec<_> = lines.iter().map(|l| Line { text:l.text.clone(), rect:l.rect }).collect();
    let mut append = |start: i32, end: i32, accept: fn(&Line)->bool| {
        let (left,width,start,end) = if start == 0 {
            // Letters on the golden title strip are dark. The surrounding
            // HUD and the "Ritual remaining" line use the opposite polarity.
            // Find the brightest strip above Tribute, then require its text.
            let unit = w/15;
            let center = lines.iter().find(|l| l.text.trim().to_ascii_lowercase().ends_with(" tribute")
                && l.rect.y - s.origin.1 < h/3)
                .map(|l| l.rect.x-s.origin.0+l.rect.w/2-unit*2/5)?;
            let left = center - unit*3/2;
            let width = 3*unit;
            if unit<26 || left<0 || left+width>w {return None;}
            let brightest = (unit/3..end-unit/3).max_by_key(|&y| {
                (0..width).step_by(3).map(|x| {
                    let levels=[-unit/6,0,unit/6].map(|dy| crate::counts::pixel(s,left+x,y+dy)[1] as i32);
                    levels.iter().sum::<i32>()
                }).sum::<i32>()
            })?;
            (left,width,brightest-unit/3,brightest+unit/3)
        } else { (w/4,w-2*(w/4),start,end) };
        let k = if width < 390 {3} else {2};
        let mut bgra = Vec::with_capacity((width*(end-start)*k*k*4) as usize);
        for y in 0..(end-start)*k {
            for x in 0..width*k {
                let g=crate::counts::pixel(s,left+x/k,start+y/k)[1];
                let g=if !titled && start<h/3 {g.saturating_sub(55).saturating_mul(2)}else{g};
                bgra.extend_from_slice(&[g,g,g,255]);
            }
        }
        let lines=crate::scan::recognize(Shot{width:(width*k) as u32,height:((end-start)*k) as u32,
            bgra,origin:(0,0)}).ok()?;
        let mut labels=lines.into_iter().filter(accept);
        let line=labels.next()?;
        if labels.next().is_some() {return None;}
        extended.push(Line{text:line.text,rect:Rect{
            x:s.origin.0+left+line.rect.x/k,y:s.origin.1+start+line.rect.y/k,
            w:(line.rect.w+k/2)/k,h:(line.rect.h+k/2)/k,
        }});
        Some(())
    };
    if !titled { append(0,h/4,title)?; }
    if !foot { let _=append(5*h/6,h,footer); }
    if extended.len()==lines.len() {return None;}
    inspect_crop(s,&extended)
}

// The real capture is the entire game client. Its aspect ratio, the
// location of the inventory and the presence of the King's button are not
// evidence for or against a Favours board. Localize by the heading and/or
// Tribute amount, then require the same two-axis grid and icon checks used
// for an isolated panel. All coordinates below are relative to this raster.
fn wide_panel(s: &Shot, lines: &[Line]) -> Option<Ritual> {
    let mut anchors = Vec::new();
    for l in lines {
        let r = l.rect;
        let (cx, y) = (r.x - s.origin.0 + r.w / 2, r.y - s.origin.1);
        if y < 0 || y > s.height as i32 / 3 { continue; }
        let (x, top, pitch) = if matches!(l.text.trim().to_ascii_lowercase().as_str(), "favours" | "favors") {
            let pitch = r.w as f32 / 1.81;
            (cx, y, pitch)
        } else if balance(std::slice::from_ref(l)).is_some() {
            let n = l.text.bytes().filter(u8::is_ascii_digit).count();
            let pitch = r.w as f32 / (1.92 + n as f32 * 0.24);
            (cx - (pitch * 0.58) as i32, y - (pitch * 1.4) as i32, pitch)
        } else { continue };
        if !(31.0..=150.).contains(&pitch) || pitch * 12.0 > s.height as f32 { continue; }
        anchors.push((x, top, pitch));
    }
    if anchors.is_empty() || anchors.len()>3 { return None; }
    let mut found: Option<Ritual> = None;
    for (cx, top, pitch) in anchors {
        let step = |n: f32| (n * pitch).round() as i32;
        if let Some(r) = found.as_ref().and_then(|a| a.placement)
            && (r.x + r.w/2 - cx).abs() < step(0.8)
            && (r.y - top - step(2.3)).abs() < step(0.75) { continue; }
        let x = (cx - step(7.3)).max(0);
        let y = (top - step(0.6)).max(0);
        let w = (cx + step(7.3)).min(s.width as i32) - x;
        let h = (top + step(14.6)).min(s.height as i32) - y;
        if w < step(12.5) || h < step(12.0) || w > 2200 || h > 2400 { continue; }
        let origin = (x + s.origin.0, y + s.origin.1);
        let local: Vec<_> = lines.iter().filter(|l| l.rect.x >= origin.0 &&
            l.rect.y >= origin.1 && l.rect.x+l.rect.w <= origin.0+w &&
            l.rect.y+l.rect.h <= origin.1+h).map(|l| Line { text: l.text.clone(), rect: l.rect }).collect();
        let mut bgra = Vec::with_capacity((w*h*4) as usize);
        for j in y..y+h {
            let start = (j as usize * s.width as usize + x as usize)*4;
            bgra.extend_from_slice(&s.bgra[start..start+4*w as usize]);
        }
        let crop = Shot {width:w as u32, height:h as u32, origin, bgra};
        let Some(mut board) = inspect_crop(&crop,&local) else { continue };
        let pane = board.placement?;
        if (pane.x+pane.w/2-(cx-x)).abs() > step(0.8) || found.is_some() { return None; }
        let shift = |r: &mut Rect| {r.x += x; r.y += y;};
        shift(board.placement.as_mut()?);
        for c in &mut board.cells { shift(&mut c.rect); }
        for (r,_) in &mut board.families { shift(r); }
        found=Some(board);
    }
    found
}

fn inspect_crop(s: &Shot, lines: &[Line]) -> Option<Ritual> {
    let (w,h)=(s.width as i32,s.height as i32);
    let recovered;
    let line = if let Some(r) = balance(lines) {
        lines.iter().find(|l| l.rect == r)?
    } else {
        recovered = cropped_balance(s, lines)?;
        &recovered
    };
    let r = line.rect;
    let count = line.text.bytes().filter(u8::is_ascii_digit).count();
    let pitch = r.w as f32 / (1.92 + count as f32 * 0.24);
    if !(31.0..=150.).contains(&pitch) || !(12.5..=19.).contains(&(w as f32 / pitch)) {
        return None;
    }
    let cx = (r.x + r.w / 2 - s.origin.0) as f32 - pitch * 0.58;
    let y = (r.y - s.origin.1) as f32 + pitch * 0.91;
    let x = cx - 6. * pitch;
    let mut xp = vec![0.; w as usize];
    let mut yp = vec![0.; h as usize];
    let xa = (x + pitch * 0.4).max(0.) as usize;
    let xb = ((x + 11.6 * pitch) as usize).min(w as usize);
    let ya = (y + pitch * 0.4).max(0.) as usize;
    let yb = ((y + 9.6 * pitch) as usize).min(h as usize);
    if xb <= xa || yb <= ya {
        return None;
    }
    for j in ya..yb {
        for i in 0..w as usize {
            xp[i] += s.bgra[(j * w as usize + i) * 4 + 1] as f32 / (yb - ya) as f32;
        }
    }
    for j in 0..h as usize {
        for i in xa..xb {
            yp[j] += s.bgra[(j * w as usize + i) * 4 + 1] as f32 / (xb - xa) as f32;
        }
    }
    // Dense rewards can obscure grid lines. A partial grid requires all
    // three independently read labels, including the aligned footer.
    let label = |query: &str, offset: f32| {
        lines.iter().any(|l| {
            l.text.trim().eq_ignore_ascii_case(query)
                && ((l.rect.x + l.rect.w / 2 - s.origin.0) as f32 - cx).abs() < pitch
                && ((l.rect.y - s.origin.1) as f32 - (y + offset * pitch)).abs() < pitch * 0.6
        })
    };
    let titled = label("Favours", -2.3) && label("Offer Tribute to the King", 11.6);
    let (left, sx) = fit(&xp, 12, pitch, x, titled)?;
    // The balance is anchored immediately above the pane, not its centre.
    let (top, sy) = fit(&yp, 10, sx, y, titled)?;
    if (sx - sy).abs() > sx * 0.015 || (top - y).abs() > sx * 0.18 {
        return None;
    }
    let pane = Rect {
        x: left as i32,
        y: top as i32,
        w: (12. * sx).round() as i32,
        h: (10. * sy).round() as i32,
    };
    let mut result = Ritual {
        prize: None,
        placement: Some(pane),
        cells: vec![],
        found: vec![],
        families: vec![],
        corroborated: false,
    };
    crate::fingerprints::read_grid(s, &mut result, true);
    if result.cells.is_empty() {
        return None;
    }
    let header = lines.iter().any(|l| {
        matches!(
            l.text.trim().to_ascii_lowercase().as_str(),
            "favours" | "favors"
        ) && (l.rect.x + l.rect.w / 2 - s.origin.0 - pane.x - pane.w / 2).abs() < pane.w / 12
            && (r.y - l.rect.y) as f32 > sx
            && ((r.y - l.rect.y) as f32) < sx * 2.
    });
    result.corroborated = header || !result.found.is_empty();
    result.corroborated.then_some(result)
}
#[test]
fn unrelated_columns_are_not_a_grid() {
    let mut v = vec![12.; 900];
    for i in 1..9 {
        v[50 + i * 60] = 44.
    }
    assert!(fit(&v, 12, 60., 50., false).is_none());
    for i in 9..12 {
        v[50 + i * 60] = 44.
    }
    assert!(fit(&v, 12, 60., 50., false).is_some());
    assert!(balance(&[]).is_none());
}

// A small, full game frame has very little ink left in the title. Only
// revisit the header in memory after finding both axes of the grid.
// No timer, second screen capture or external input is involved.
pub(crate) fn small_frame(s: &Shot) -> Option<Ritual> {
    if !(540..=960).contains(&s.height) || (s.width * 9).abs_diff(s.height * 16) > 12 {
        return None;
    }
    let sc = s.height as f64 / 1440.;
    let scaled = |x: f64| (x * sc).round() as i32;
    let grid = Rect {
        x: scaled(410.),
        y: scaled(356.),
        w: scaled(842.),
        h: scaled(702.),
    };
    let (l, r, t, b) = (grid.x, grid.x + grid.w, grid.y, grid.y + grid.h);
    let green = |x: i32, y: i32| f64::from(crate::counts::pixel(s, x, y)[1]);
    let pitch = 70.18 * sc;
    let contrast = |x: i32, y: i32, dx: i32, dy: i32| {
        green(x, y) - (green(x - dx, y - dy) + green(x + dx, y + dy)) * 0.5
    };
    let aligned = |horizontal: bool, n: i32| {
        let (from, begin, end) = if horizontal {
            (t, l + 5, r - 5)
        } else {
            (l, t + 5, b - 5)
        };
        let jump = scaled(7.);
        let line = from + (n as f64 * pitch).round() as i32;
        (-1..=1).any(|offset| {
            let mut sum = 0.;
            for j in begin..end {
                let u = line + offset;
                let c = if horizontal {
                    contrast(j, u, 0, jump)
                } else {
                    contrast(u, j, jump, 0)
                };
                sum += c.clamp(-18., 30.);
            }
            sum > f64::from(end - begin) * 7.5
        })
    };
    if (1..12).filter(|&n| aligned(false, n)).count() < 8
        || (1..10).filter(|&n| aligned(true, n)).count() < 7
    {
        return None;
    }
    let (x0, y0, x1, y1) = (scaled(570.), scaled(162.), scaled(1090.), scaled(330.));
    let k = if s.height < 720 { 3 } else { 2 };
    let (width, height) = ((x1 - x0) * k, (y1 - y0) * k);
    let mut bgra = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let [_, g, _] = crate::counts::pixel(s, x0 + x / k, y0 + y / k);
            let ink = if y >= height / 2 {
                g.saturating_sub(16).saturating_mul(2)
            } else {
                g
            };
            bgra.extend_from_slice(&[ink, ink, ink, 255]);
        }
    }
    let words = crate::scan::recognize(Shot {
        width: width as u32,
        height: height as u32,
        origin: (0, 0),
        bgra,
    })
    .ok()?;
    let title = words.iter().any(|w| {
        w.text.trim().eq_ignore_ascii_case("favours")
            && w.rect.y < height / 3
            && (w.rect.x + w.rect.w / 2 - width / 2).abs() < width / 6
    });
    let value = balance(&words)?;
    if !title || value.y < height / 2 || (value.x + value.w / 2 - width / 2).abs() > width / 4 {
        return None;
    }
    let mut board = Ritual {
        prize: None,
        placement: Some(grid),
        cells: vec![],
        found: vec![],
        families: vec![],
        corroborated: false,
    };
    crate::fingerprints::read_grid(s, &mut board, true);
    let names = board
        .found
        .iter()
        .collect::<std::collections::BTreeSet<_>>();
    if !board.corroborated || names.len() < 2 {
        return None;
    }
    group_selection(s, &mut board, grid);
    Some(board)
}

// A single selected item can tint a whole rectangle olive. In a small
// capture this can hide the art in one tile and split the rest. Only join
// a complete connected rectangle of tinted tiles. Never overwrite a name.
fn group_selection(s: &Shot, board: &mut Ritual, grid: Rect) {
    let pos = |x: i32, y: i32| {
        (
            grid.x + (x * grid.w + 6) / 12,
            grid.y + (y * grid.h + 5) / 10,
        )
    };
    let mut selected = Vec::new();
    let mut strong = 0;
    for j in 0..10 {
        for i in 0..12 {
            let (x0, y0) = pos(i, j);
            let (x1, y1) = pos(i + 1, j + 1);
            let area = (x1 - x0 - 2) * (y1 - y0 - 2);
            let mut olive = 0;
            for y in y0 + 1..y1 - 1 {
                for x in x0 + 1..x1 - 1 {
                    let [b, g, r] = crate::counts::pixel(s, x, y);
                    if (37..=104).contains(&r)
                        && (38..=104).contains(&g)
                        && b <= 30
                        && r.abs_diff(g) < 18
                        && r >= b + 25
                    {
                        olive += 1
                    }
                }
            }
            if olive * 100 >= area * 15 {
                selected.push((i, j));
                strong += i32::from(olive * 100 >= area * 60);
            }
        }
    }
    if !(2..=8).contains(&selected.len()) || strong < 2 {
        return;
    }
    let (mut minx, mut miny, mut maxx, mut maxy) = (12, 10, 0, 0);
    for &(x, y) in &selected {
        minx = minx.min(x);
        miny = miny.min(y);
        maxx = maxx.max(x);
        maxy = maxy.max(y);
    }
    if maxx - minx > 1
        || maxy - miny > 3
        || ((maxx - minx + 1) * (maxy - miny + 1)) as usize != selected.len()
    {
        return;
    }
    let (x, y) = pos(minx, miny);
    let (r, b) = pos(maxx + 1, maxy + 1);
    let area = Rect {
        x,
        y,
        w: r - x,
        h: b - y,
    };
    let mut total = 0;
    for c in &board.cells {
        let a = c.rect;
        if a.x < r && a.y < b && a.x + a.w > x && a.y + a.h > y {
            if c.name.is_some()
                || !area.contains(a)
                || a.w * 2 > grid.w / 6 + 2
                || a.h * 2 > grid.h / 5 + 2
            {
                return;
            }
            total += 1;
        }
    }
    if total < 2 || total + 1 < selected.len() {
        return;
    }
    board.cells.retain(|c| !area.contains(c.rect));
    board.cells.push(crate::ritual_model::Cell {
        rect: area,
        name: None,
        confidence: 0.,
    });
    board.cells.sort_by_key(|c| (c.rect.y, c.rect.x));
}

#[test]
fn require_unambiguous_numeric_tribute() {
    let rect = Rect {
        x: 20,
        y: 10,
        w: 160,
        h: 20,
    };
    let row = |v: &str| Line {
        text: v.to_owned(),
        rect,
    };
    assert!(balance(&[row("14 055 Tribute")]).is_some());
    assert!(balance(&[row("Tribute"), row("14 055"), row("14 055 coins")]).is_none());
    assert!(balance(&[row("14 055 Tribute"), row("127 Tribute")]).is_none());
}
