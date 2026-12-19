use crate::{ritual::Ritual, ritual_model::{Cell,Rect}, scan::Line};

const HEADER: &str = "favours";
const FOOTER: &str = "offer tribute to the king";
pub fn detect(lines: &[Line], width: u32, height: u32, origin: (i32, i32)) -> Option<Ritual> {
    let w = i32::try_from(width).ok()?;
    let h = i32::try_from(height).ok()?;
    let k = f64::from(h) / 540.;
    if !(0.8..=10.).contains(&k) || w < h || lines.len() > 1000 { return None; }
    let px = |n: f64| (n * k).round() as i32;
    let canvas = Rect { x: 0, y: 0, w, h };
    let xy = |l: &Line| -> Option<Rect> {
        let r = Rect { x: l.rect.x.checked_sub(origin.0)?, y: l.rect.y.checked_sub(origin.1)?, ..l.rect };
        (canvas.contains(r) && r.h >= px(3.) && r.h <= px(23.)
            && r.x.checked_add(r.w)? < w * 6 / 10).then_some(r)
    };
    let mut heads = Vec::new();
    let mut tributes = Vec::new();
    let mut footers = Vec::new();
    for l in lines {
        let Some(r) = xy(l) else { continue; };
        let normalized = l.text.trim().to_ascii_lowercase();
        let normalized = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
        if normalized == HEADER || normalized == "favors" {
            heads.push(r);
        } else if normalized == FOOTER {
            footers.push(r);
        } else if let Some(number) = normalized.strip_suffix(" tribute").map(str::trim)
            && number.bytes().any(|b| b.is_ascii_digit())
            && number.bytes().all(|b| b.is_ascii_digit() || matches!(b, b' ' | b',' | b'.'))
        {
            tributes.push(r);
        }
    }
    let [footer] = footers.as_slice() else { return None; };
    let cx = |r: Rect| r.x + r.w / 2;
    let tribute = match tributes.as_slice() { [r] => Some(*r), [] => None, _ => return None };
    // Either the ornate title or the balance can be hidden by the item
    // tooltip. Without the balance, require confirmed visual matches as
    // independent evidence; without the title, the balance is mandatory.
    let head = match heads.as_slice() {
        [r] => *r,
        [] => Rect { x: cx(*footer) - px(25.), y: tribute?.y - px(33.),
            w: px(50.), h: px(10.) },
        _ => return None,
    };
    let x = cx(head);
    if x < px(155.) || x > w * 5 / 10
        || head.y < px(28.) || head.y > h / 3
        || (cx(*footer) - x).abs() > px(25.)
        || !(px(250.)..=px(430.)).contains(&(footer.y - head.y))
        || tribute.is_some_and(|balance| (cx(balance) - x).abs() > px(32.)
            || !(px(15.)..=px(76.)).contains(&(balance.y - head.y)))
    { return None; }
    // If the counter is unreadable, require the independent title, footer
    // and a match from the slot classifier before presenting a board.
    if tribute.is_none() && !cfg!(feature="review-search") { return None; }
    // Only inspect the interior of the rewards panel. No mouse events, tooltip
    // iteration, stored account state, or attempt to read the player's inventory.
    let pane=Rect{x:cx(*footer)-px(159.),y:footer.y-px(306.),w:px(318.),h:px(265.)};
    if !canvas.contains(pane)||pane.x+pane.w>=w*6/10 {return None;}
    let mut cells=Vec::new();
    for line in lines {
        let Some(rect)=xy(line).filter(|r|pane.contains(*r)) else {continue};
        let Some(name)=animori_market::reward_name(&line.text) else {continue};
        if cells.iter().any(|c:&Cell|c.rect==rect) {continue;}
        cells.push(Cell{name:Some(name.to_owned()),rect,confidence:1.});
    }
    let found=cells.iter().filter_map(|c|c.name.clone()).collect();
    Some(Ritual{prize:None,families:vec![],found,cells,placement:Some(pane),corroborated:tribute.is_some()})
}

#[test]
fn visible_names_are_exact_and_restricted_to_the_confirmed_panel(){
    fn line(text:&str,x:i32,y:i32)->Line{
        Line{text:text.to_owned(),rect:Rect{x,y,w:80,h:10}}
    }
    let lines=[
        line("Favours",270,72),line("4,074 Tribute",270,108),
        line("Offer Tribute to the King",270,431),
        line("Ming's Heart",172,155),line("Aurseize",276,225),
        line("Grip of Winter",655,182),line("Gold Ring",179,271),
        line("Ming's Hearts",167,330),line("Omen of Greater Exaltation",170,310),line("Divine Orb",200,275),
    ];
    let b=detect(&lines,960,540,(0,0)).unwrap();
    assert_eq!(b.found, vec!["Ming's Heart","Aurseize","Omen of Greater Exaltation","Divine Orb"]);
    assert!(detect(&lines[2..],960,540,(0,0)).is_none());
    assert!(detect(&lines[..2],960,540,(0,0)).is_none());
    assert!(detect(&lines[..3],960,540,(0,0)).unwrap().found.is_empty());
}
