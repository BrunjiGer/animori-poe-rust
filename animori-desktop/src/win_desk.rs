//! Render/control glue for the existing Ink desktop. Game logic, scanner,
//! search, persistence and tray remain in their own modules.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::desk_ink::{self, Section};

include!("win_bookmarks.rs");

const PAPER: u32 = 0xf0e2ce;
const INK: u32 = 0x231b18;
const MUTED: u32 = 0x64534a;

#[derive(Default)]
pub(super) struct Sheet {
    pub title: String,
    pub rows: Vec<RewardRow>,
    pub when: Option<chrono::DateTime<chrono::Utc>>,
    pub caption: String,
    pub is_fixture: bool,
    pub tablet_page: bool,
    pub chart: Option<(String,crate::voyage::Chart)>,
}
pub(super) struct RewardRow {
    pub name: String,
    pub qty: Option<u32>,
    pub price: Option<f64>,
    pub stale: Option<i64>,
}
impl RewardRow {
    fn stack(&self) -> Option<f64> {
        Some(self.price? * self.qty? as f64)
    }
    fn display(&self, price: f64, book: &crate::prices::Book, unit: &str) -> String {
        let base = book.format(price, unit);
        match self.stale {
            Some(m) => format!("~{base} ({m}m)"),
            None => base,
        }
    }
    fn order(&self) -> Option<f64> {
        self.stack().or(self.price)
    }
}
impl Sheet {
    pub fn sample() -> Self {
        Self {
            title: "EXPEDITION".into(),
            when: chrono::DateTime::from_timestamp(1_797_266_040, 0),
            is_fixture: true,
            tablet_page: false,
            chart: None,
            caption: "SAMPLE DATA   /   no game scan or live quotes".into(),
            rows: [
                ("Exalted Orb", Some(3), Some(2.4)),
                ("Adaptive Alloy", Some(5), Some(0.6)),
                ("Chaos Orb", Some(2), Some(1.0)),
                ("Ancient Collarbone", Some(1), None),
            ]
            .into_iter()
            .map(|(name, qty, price)| RewardRow {
                name: name.into(),
                qty,
                price,
                stale: None,
            })
            .collect(),
        }
    }
}
pub(super) fn rgb(hex: u32) -> u32 {
    ((hex & 0xff0000) >> 16) | (hex & 0xff00) | ((hex & 0xff) << 16)
}
pub(super) unsafe fn brush(dc: HDC, fg: u32, bg: u32) -> isize {
    SetBkColor(dc, rgb(bg));
    SetTextColor(dc, rgb(fg));
    SetDCBrushColor(dc, rgb(bg));
    GetStockObject(DC_BRUSH) as isize
}
pub(super) unsafe fn literal(dc: HDC, font: HFONT, s: &str, mut r: RECT, fg: u32, flags: u32) {
    if s.is_empty() {
        return;
    }
    let utf: Vec<u16> = s.encode_utf16().collect();
    let before = SelectObject(dc, font as HGDIOBJ);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, rgb(fg));
    DrawTextW(
        dc,
        utf.as_ptr(),
        utf.len() as i32,
        &mut r,
        DT_NOPREFIX | flags,
    );
    SelectObject(dc, before);
}
pub(super) unsafe fn font_at(px: i32, weight: i32, face: &str) -> HFONT {
    CreateFontW(
        -px,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        w(face).as_ptr(),
    )
}
impl App {
    pub(super) fn sp(&self, px: i32) -> i32 {
        (px as f64 * self.dpi).round() as i32
    }
    pub(super) unsafe fn place(&self, h: HWND, x: i32, y: i32, cx: i32, cy: i32) {
        MoveWindow(h, self.sp(x), self.sp(y), self.sp(cx), self.sp(cy), 1);
    }
    pub(super) unsafe fn rescale_font(&mut self, next: f64) {
        if (self.dpi - next).abs() < 0.001 {
            return;
        }
        self.dpi = next;
        let new = font_at(self.sp(14), FW_NORMAL as i32, "Segoe UI");
        if !new.is_null() {
            for &h in &self.c.children {
                SendMessageW(h, WM_SETFONT, new as usize, 0);
            }
            let old = self.font;
            self.font = new;
            if !old.is_null() {
                DeleteObject(old);
            }
        }
    }
    pub(super) unsafe fn plain_reset(&mut self, caption: &str) {
        self.save_farm_draft();
        self.publish_style();
        for h in self.c.children.drain(..) {
            DestroyWindow(h);
        }
        self.c = Controls::default();
        show(self.root, caption);
    }
    pub(super) unsafe fn panel_nav(&mut self, settings: bool) {
        self.btn(crate::filter_workspace::SOUND_PACK, filter_panel::F_NAV, 369, 9, 132);
        self.btn("Loot Ledger", UI_MODE, 510, 9, 110);
        self.btn("Farm Journal", BTN_MODE, 634, 9, 110);
        self.btn("Settings", BSETTINGS, 758, 9, 100);
        self.btn("Exit", BQUIT, 871, 9, 50);
        self.btn("−", BMIN, 930, 9, 28);
        self.btn("×", BCLOSE, 963, 9, 28);
        let _ = settings;
    }
    pub(super) fn meets_price_floor(&self, total: f64) -> bool {
        let floor = self.settings.overlay_floor;
        let factor = if self.settings.overlay_floor_unit == "ex" {
            self.book.ex_per_chaos
        } else {
            1.0
        };
        !floor.is_finite() || floor <= 0.0 || factor <= 0.0 || total * factor >= floor
    }
    pub(super) fn fresh_book(&self) -> Option<&crate::prices::Book> {
        if self.book.league == self.settings.league()
            && self.book.source_at.is_some_and(|t| {
                let d = chrono::Utc::now().signed_duration_since(t);
                d.num_minutes() >= -5 && d.num_minutes() < 90
            })
        {
            Some(&self.book)
        } else {
            None
        }
    }
    fn below_floor(&self, r: &RewardRow) -> bool {
        let Some(value) = r.order() else {
            return false;
        };
        let floor = self.settings.overlay_floor;
        if !floor.is_finite() || floor <= 0.0 {
            return false;
        }
        let factor = if self.settings.overlay_floor_unit == "ex" {
            self.book.ex_per_chaos
        } else {
            1.0
        };
        factor > 0.0 && value * factor < floor
    }
    pub(super) unsafe fn build_home(&mut self) {
        KillTimer(self.root, STATUS_TIMER);
        self.mode = Mode::Home;
        self.clear_offers();
        self.resize(false);
        self.plain_reset("Animori Poe Native | Loot Ledger");
        self.panel_nav(false);
        if self.win_card.is_some() {
            self.btn("Show reward list",BACK_TO_LIST,785,608,183);
            InvalidateRect(self.root,null(),1);
            return;
        }
        self.c.table = self.control(
            "LISTBOX",
            "",
            HOME_ROWS,
            WS_VISIBLE | LBS_NOTIFY as u32
                | WS_VSCROLL
                | WS_TABSTOP
                | LBS_OWNERDRAWFIXED as u32
                | LBS_HASSTRINGS as u32
                | LBS_NOINTEGRALHEIGHT as u32,
            41,
            432,
            925,
            149,
        );
        SendMessageW(self.c.table, LB_SETITEMHEIGHT, 0, self.sp(35) as isize);
        if !self.bookmark_footer(){
        self.c.status = self.label("", 42, 608, 550, 42);
        if self.sheet.title=="RUNESHAPES"{self.btn("Reset chain",6988,602,602,132);}else{self.btn("Uniques  Alt+V",uniques::OPEN,602,602,132);}
        self.btn("Refresh prices", BREFRESH, 743, 602, 112);
        if self.sheet.title=="RUNESHAPES"{self.btn("Plan / Atlas",6989,865,602,115);}else{self.label(
            &format!("Rumours  {}",if KEY_RUMOUR.load(Ordering::Relaxed)==0 {"Key busy"}else{&self.settings.rumour_key}),
            865,
            605,
            133,
            23,
        );
        self.label(
            &format!("Scan window  {}", self.settings.toggle_key),
            865,
            633,
            133,
            24,
        );}
        }
        self.refresh_sheet();
        InvalidateRect(self.root, null(), 1);
    }
    pub(super) unsafe fn refresh_sheet(&mut self) {
        if self.win_card.is_some(){InvalidateRect(self.root,null(),1);return}
        show(GetDlgItem(self.root,BREFRESH),if self.sheet.chart.is_some(){"Mark owned"}else if self.sheet.title=="RUNESHAPES"{"Carried +1"}else{"Refresh prices"});
        EnableWindow(GetDlgItem(self.root,BREFRESH),(self.sheet.chart.is_none() && !self.sheet.tablet_page) as i32);
        self.visible_rewards = self
            .sheet
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| self.sheet.title=="RUNESHAPES" || !self.below_floor(r))
            .map(|(i, _)| i)
            .collect();
        SendMessageW(self.c.table, LB_RESETCONTENT, 0, 0);
        for &i in &self.visible_rewards {
            let r = &self.sheet.rows[i];
            let each = r
                .price
                .map(|n| r.display(n, &self.book, &self.settings.price_unit))
                .unwrap_or("No quote".into());
            if self.sheet.chart.is_some(){self.table_add(&r.name);}
            else{self.table_add(&format!("{}: {each}", r.name));}
        }
        if self.visible_rewards.is_empty() {
            self.table_add(if self.sheet.title=="SCAN FAILED" {"Scan failed. No estimates for this screen."}else if self.sheet.when.is_some() {"No priceable rewards in the latest scan."}else{"No scan yet. Open Ritual, Expedition or a supported stash tab and press the scan hotkey."});
        }
        let text = if !self.sheet.caption.is_empty() {
            self.sheet.caption.clone()
        } else if self.fresh_book().is_none() {
            "Alt+F loads prices on the first recognized scan. You can also refresh here.".into()
        } else {
            format!("One manual snapshot per press. Farm Journal: Ctrl+Alt+P.")
        };
        self.status(&text);
        InvalidateRect(self.root, null(), 1);
    }
    pub(super) unsafe fn recipe_menu(&mut self,open:bool){
        let i=SendMessageW(self.c.table,LB_GETCURSEL,0,0) as usize;
        let Some(row)=self.visible_rewards.get(i).and_then(|&i|self.sheet.rows.get(i)) else {self.status("Select the row to inspect or plan first.");return};
        let Some(at)=self.sheet.when else{return};
        if self.chain.league!=self.settings.league() || !(0..900).contains(&(chrono::Utc::now()-at).num_seconds()){self.status("Scan a current remnant first.");return}
        let c=match self.chain.row_choice(&row.name,row.qty){Ok(c)=>c.clone(),Err(s)=>{self.status(s);return}};
        if !open{self.status(&c.positions());return}
        let menu=CreatePopupMenu();
        if menu.is_null(){self.status("Unable to open the recipe menu.");return}
        let put=|n:usize,text:&str,on:bool|{AppendMenuW(menu,if on {MF_STRING}else{MF_STRING|MF_GRAYED},n,w(text).as_ptr());};
        put(1,"Pin as reachable NEXT goal (then scan an earlier node)",c.second.is_none());
        put(2,"Clear next goal",self.chain.target.is_some());
        put(3,"Atlas: disable transfer on this map (clears chain)",!self.chain.off);
        put(0,"Local effects   /   > highlighted transfer",false);
        for (j,e) in c.slots.iter().enumerate(){
          let n=e.map(|e|e.name()).unwrap_or("unknown");
          let risk=e.map(|e|e.danger()).unwrap_or("Check tooltip");
          put(10+j,&format!("{}{}  {n}   /   {risk}",if j==c.cursor || c.second==Some(j){"> "}else{""},j+1),e.is_some());
        }
        let active=self.chain.active(self.settings.league());
        let held=active.iter().map(|e|e.name()).collect::<Vec<_>>().join(", ");
        put(0,&format!("Confirmed so far: {}",if held.is_empty(){"none"}else{&held}),false);
        if let Some(j)=c.second {
          let both=c.slots.get(j).is_some_and(Option::is_some) && c.slots.get(c.cursor).is_some_and(Option::is_some);
          put(4,"Confirm BOTH marked runes transferred after completion",both&&!self.chain.off&&!self.chain.strip().locked);
        }
        if c.second.is_none() && self.chain.can_extra(&c)&&!active.is_empty(){
         put(0,"Atlas extra   /   confirm only if actually transferred",false);
         for (j,e) in c.slots.iter().enumerate(){if j!=c.cursor && let Some(e)=e{
           put(100+j,&format!("Confirm extra {}   /   {}",j+1,e.name()),true)
         }}
        }
        let mut r:RECT=std::mem::zeroed();
        GetWindowRect(GetDlgItem(self.root,6989),&mut r);
        let choice=TrackPopupMenu(menu,TPM_RETURNCMD|TPM_NONOTIFY|TPM_RIGHTALIGN,r.right,r.top,0,self.root,null()) as usize;
        DestroyMenu(menu);
        if self.sheet.when!=Some(at)||self.chain.league!=self.settings.league() {return}
        match choice{
         4=>match self.chain.record_row(&c.name,c.qty,at,true){
            Ok(())=>self.status("Both marked runes confirmed for this chain."),
            Err(s)=>self.status(s)},
         1=>match self.chain.pin(&c.name,at){
            Ok(())=>self.status(&format!("Next goal: {}. Compare earlier choices with Alt+F. Assumes a normal carry.",c.name)),
            Err(s)=>self.status(s)},
         2=>{self.chain.target=None;self.status("Next goal cleared.")},
         3=>{self.chain.clear(true);self.status("Transfer off. Reset chain on the next map.")},
         10..=99=>if let Some(Some(e))=c.slots.get(choice-10){
           let (normal,power)=e.description();self.status(&format!("{} / {}. Power: {}",e.name(),normal,power))
         },
         100.. =>match self.chain.extra(&c.name,choice-100,at){
            Ok(e)=>self.status(&format!("Confirmed Atlas extra: {} / {}",e.name(),e.danger())),
            Err(s)=>self.status(s)},
         _=>{}
        }
    }
    pub(super) unsafe fn remnant_action(&mut self, reset:bool){
        if reset{self.chain.clear(false);self.status("New chain. No inherited runes recorded.");return}
        let i=SendMessageW(self.c.table,LB_GETCURSEL,0,0) as usize;
        let Some(row)=self.visible_rewards.get(i).and_then(|&i|self.sheet.rows.get(i)) else {self.status("Select the recipe you completed. Other choices are not counted.");return};
        let Some(at)=self.sheet.when else{return};
        if self.chain.league!=self.settings.league() || chrono::Utc::now()-at>chrono::Duration::minutes(15){self.status("Scan the current remnant first.");return}
        if self.chain.row_choice(&row.name,row.qty).is_ok_and(|r|r.second.is_some()){
            self.status("Two marked runes. Confirm both in Plan / Atlas only after they transfer.");return
        }
        match self.chain.record_row(&row.name,row.qty,at,false){
          Ok(())=>self.status(&format!("Confirmed / {}. Reset at the next expedition.",self.chain.strip().held)),
          Err(e)=>self.status(e)
        }
    }
    unsafe fn selected_route(&self)->Option<(usize,bool)>{
        let (league,chart)=self.sheet.chart.as_ref()?;
        if league!=self.settings.league(){return None}
        let pos=usize::try_from(SendMessageW(self.c.table,LB_GETCURSEL,0,0)).ok()?;
        let route=*chart.display_order().get(*self.visible_rewards.get(pos)?)?;
        Some((route,chart.held(route)?))
    }
    pub(super) unsafe fn rumour_action(&mut self,apply:bool){
        let btn=GetDlgItem(self.root,BREFRESH);
        let selected=self.selected_route();
        EnableWindow(btn,selected.is_some() as i32);
        let Some((i,held))=selected else{return};
        show(btn,if held{"Clear owned"}else{"Mark owned"});
        if !apply{return}
        let Some((league,mut c))=self.sheet.chart.clone()else{return};
        if c.toggle_ownership(self.store.data_dir(),&league,i).is_err(){
            self.status("Could not update this league. Scan the chart again.");
            return
        }
        self.replace_chart(c);
    }
    pub(super) unsafe fn remember_scan(&mut self, result: &Result<crate::scan::Read, String>) {
        match result {
            Ok(read) => self.remember_scan_read(read, chrono::Utc::now()),
            Err(e) => {
                // Never label a previous scan's values as the current result.
                // Persisted Wealth history and saved Rumours live separately.
                let rebuild = self.sheet.chart.is_some() || self.win_card.take().is_some() || self.sheet.title=="RUNESHAPES";
                self.visible_rewards.clear();
                self.sheet = Sheet {
                    title: "SCAN FAILED".into(),
                    when: Some(chrono::Utc::now()),
                    caption: e.clone(),
                    ..Default::default()
                };
                if matches!(self.mode, Mode::Home) {
                    if rebuild { self.build_home(); } else { self.refresh_sheet(); }
                }
            }
        }
    }
    pub(super) unsafe fn remember_scan_read(
        &mut self,
        read: &crate::scan::Read,
        stamp: chrono::DateTime<chrono::Utc>,
    ) {
        use crate::scan::Read;
        let now = chrono::Utc::now();
        let fallback = crate::prices::Book::default();
        let book = if self.book.league == self.settings.league() {
            &self.book
        } else {
            &fallback
        };
        let make = |name: String, qty: Option<u32>| {
            let quote = match read {
                Read::Text(_) | Read::Recipes(_,_) => crate::expedition_prices::quote(book,&name,now),
                Read::Stash(_) => book.stash_quote(&name, now),
                Read::Ritual(_) => book.ritual_quote(&name, now).map(|(q, _)| q),
                Read::Chart(_) => None,
            };
            RewardRow {
                name,
                qty,
                price: quote.as_ref().map(|q| q.value),
                stale: quote.filter(|q| !q.fresh).map(|q| q.age_minutes),
            }
        };
        let (title, mut rows, message) = match read {
            Read::Ritual(s) => (
                String::from("RITUAL"),
                s.found
                    .iter()
                    .map(|n| {
                        let mut row = make(n.clone(), None);
                        if let Some((q, true)) = book.ritual_quote(n, now) {
                            row.name = format!("{n} (base estimate)");
                            row.price = Some(q.value);
                            row.stale = (!q.fresh).then_some(q.age_minutes);
                        }
                        row
                    })
                    .chain(s.cells.iter().filter(|cell|cell.name.is_none()).map(|cell| {
                        let family=s.families.iter().find(|(area,_)|*area==cell.rect);
                        let item=family.map(|(_,label)|match *label {
                            "Omen" => "Omen (type unknown)".to_owned(),
                            name if name.starts_with("Guiding Palm of ") => format!("{name} (icon only)"),
                            name => format!("{name} (variant unknown)"),
                        })
                            .unwrap_or_else(|| if s.placement.is_some_and(|g| cell.rect.h * 5 > g.h) {
                                "Unidentified gear (check tooltip; no quote)".to_owned()
                            } else { "Unidentified item".to_owned() });
                        let name=if let Some(grid)=s.placement.filter(|g|g.w>0 && g.h>0 && g.contains(cell.rect)) {
                            let x=((cell.rect.x-grid.x)*12+grid.w/2)/grid.w;
                            let y=((cell.rect.y-grid.y)*10+grid.h/2)/grid.h;
                            format!("{}{} · {item}",char::from(b'A'+x.clamp(0,11) as u8),y+1)
                        } else {item};
                        RewardRow{name,qty:None,price:None,stale:None}
                    }))
                    .collect::<Vec<_>>(),
                if s.placement.is_some() {
                    "Ritual · ? needs identification · ~ base estimate"
                } else if !s.found.is_empty() {
                    "Only part of the Ritual grid could be verified. Confirmed rewards below; no on-screen labels."
                } else {
                    "Ritual grid not verified. Open Favours fully, move tooltips away, and press the scan key again."
                },
            ),
            Read::Stash(s) => (
                format!("{} STASH", s.tab.to_ascii_uppercase()),
                {
                    // Same grouping as Wealth Tracker. Keep unverified units visible,
                    // but never ask a feed to price an unrecognized stack or prefix.
                    let (items, _) = crate::counts::rows(s);
                    let mut rows: Vec<_> = items.into_iter()
                        .map(|entry| make(entry.name, Some(entry.qty))).collect();
                    let mut cropped = 0;
                    for (i, cell) in s.cells.iter().enumerate() {
                        let qty = s.counts.get(i).copied().flatten().filter(|&n| n > 0);
                        if cell.name.is_some() && qty.is_some() { continue; }
                        if cell.rect.w <= 0 || cell.rect.h <= 0 {
                            cropped += 1;
                            continue;
                        }
                        let name = cell.name.as_ref().map(|n| format!("{n} (quantity unread)"))
                            .unwrap_or_else(|| format!("Unidentified stack at {},{} (excluded)", cell.rect.x, cell.rect.y));
                        rows.push(RewardRow { name, qty, price: None, stale: None });
                    }
                    if cropped > 0 {
                        rows.push(RewardRow { name: format!("{cropped} clipped slots (excluded)"),
                            qty: None, price: None, stale: None });
                    }
                    rows
                },
                if s.cells.is_empty() { "No occupied slots detected. No subtotal." }
                else if s.tab=="Tablets (visible page)" { "Visible page only · One tablet per slot · Rolls unverified, no quote." }
                else { "Stash · Counted stacks grouped by item. Unread slots excluded." },
            ),
            Read::Chart(c)=>(
                "ISLAND RUMOURS".into(),
                c.rows().into_iter().map(|(_,_,name)| RewardRow{name,qty:None,price:None,stale:None}).collect(),
                if c.scope.is_some() {"Double-click to toggle owned."}else{"Optional bookmark. Confirm the point and active Sagas before saving."},
            ),
            // These rows have already passed the panel detector. Preserve
            // unpriced skill/support choices and explicitly unread rows.
            Read::Recipes(lines,_) => (
                "RUNESHAPES".into(),
                lines.iter().map(|line|{
                    let (name,qty)=crate::prices::reward_parts(&line.text);
                    make(name.into(),qty)
                }).collect(),
                if lines.iter().all(|l|crate::runeshape::gem_label(&l.text).is_some()){
                    "Skill and support rewards. No exact gem quotes. Select a row for rune details."
                }else{
                    "Select a row for slots. Plan / Atlas for details. Confirm only completed transfers. Reset on a new map."
                },
            ),
            Read::Text(lines) => (
                "EXPEDITION".into(),
                crate::prices::reward_lines(
                    &lines.iter().map(|x| x.text.clone()).collect::<Vec<_>>(),
                    book,
                )
                .into_iter()
                .map(|r| make(r.name, r.count_known.then_some(r.count)))
                .collect::<Vec<_>>(),
                "Expedition · Pick = highest fresh, counted stack.",
            ),
        };
        if let Read::Text(lines)=read && let Some(i)=crate::prices::top_stack(lines,book,now){
            let (name,count)=crate::prices::reward_parts(&lines[i].text);
            if let Some(row)=rows.iter_mut().find(|r|r.qty==count&&r.name.eq_ignore_ascii_case(name)){
                row.name=format!("Pick · {}",row.name);
            }
        }
        rows.sort_by(|a, b| match (a.order(), b.order()) {
            (Some(x), Some(y)) => y.total_cmp(&x),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        });
        if let Read::Chart(c)=read{
            let mut original:Vec<_>=rows.into_iter().map(Some).collect();
            rows=c.display_order().into_iter().filter_map(|i|original.get_mut(i)?.take()).collect();
        }
        let suffix = if matches!(read,Read::Chart(_)) || matches!(read,Read::Recipes(..)) && crate::price_flow::demand(read).is_empty(){""}else{self.pricing.state(Instant::now()).unwrap_or(
            if !rows.is_empty() && rows.iter().all(|r| r.price.is_none()) {
                "No usable quotes. Check the league or refresh prices."
            } else {
                ""
            },
        )};
        let age = rows.iter().filter_map(|r| r.stale).max();
        let stale = age
            .map(|m| format!(" Cached estimates up to {m}m old."))
            .unwrap_or_default();
        let caption=if let Read::Chart(c)=read {
            let (_,detail)=c.items.notes(book,self.settings.league(),&self.settings.price_unit,now,self.pricing.is_loading());
            if c.visible==0 {format!("Saved observations only. {message}")}
            else{format!("{detail} {message}")}
        }else if matches!(read,Read::Stash(s) if s.tab=="Tablets (visible page)"){
            message.into()
        }else if let Read::Stash(s)=read{
            let value=self.stash_summary(s,now);
            format!("{value}  {suffix}{stale}")
        }else{format!("{message} {suffix}{stale}")};
        let was_prize=self.win_card.is_some();
        if self.sheet.when!=Some(stamp) {
            self.win_card=match read {Read::Ritual(b)=>b.prize.clone(),_=>None};
        }
        if let Read::Recipes(lines,marks)=read{
            self.chain.observe(self.settings.league(),stamp,crate::runeshape::Choice::from_scan(lines,marks));
        }
        let rebuild=(self.sheet.title=="RUNESHAPES")!=matches!(read,Read::Recipes(..)) || was_prize!=self.win_card.is_some() || match (&self.sheet.chart,read) {
            (Some((_,old)),Read::Chart(c))=>self.sheet.when!=Some(stamp)||old.scope!=c.scope,
            (None,Read::Chart(_))|(Some(_),_)=>true,
            _=>self.sheet.when.is_none()&&!self.c.a.is_null(),
        };
        self.sheet = Sheet {
            title,
            rows,
            when: Some(stamp),
            caption,
            is_fixture: false,
            tablet_page: matches!(read,Read::Stash(s) if s.tab=="Tablets (visible page)"),
            chart: if let Read::Chart(c)=read{Some((self.settings.league().to_owned(),c.clone()))}else{None},
        };
        if matches!(self.mode, Mode::Home) {
            if rebuild{self.build_home()}else{self.refresh_sheet()}
        }
    }

    pub(super) unsafe fn build_settings(&mut self) {
        KillTimer(self.root, STATUS_TIMER);
        self.clear_offers();
        self.public_action = None;
        self.mode = Mode::Settings;
        self.resize(false);
        self.plain_reset("Animori Poe Native | Settings");
        self.panel_nav(true);
        self.label("League", 51, 343, 128, 24);
        self.c.a = self.combo(
            self.settings.league().to_owned(),
            &["Conquerors of Wraeclast", "Standard", "Hardcore"],
            true,
            234,
            336,
            246,
        );
        self.label("Prices in", 51, 383, 128, 24);
        self.c.exact = self.combo(
            self.settings.price_unit.clone(),
            &["chaos", "ex"],
            false,
            365,
            376,
            115,
        );
        self.label("Hide prices below", 51, 423, 153, 24);
        self.c.floor = self.edit(&self.settings.overlay_floor.to_string(), 323, 416, 57);
        self.c.floor_unit = self.combo(
            self.settings.overlay_floor_unit.clone(),
            &["chaos", "ex"],
            false,
            385,
            416,
            95,
        );
        self.label("Scans only · no manual item search",51,463,403,24);
        self.c.person = self.check(1044,self.settings.trade_in_person,461,461);
        ShowWindow(self.c.person,SW_HIDE);
        self.label("Scan window", 527, 343, 155, 24);
        self.c.d = self.edit(&self.settings.toggle_key.clone(), 786, 336, 166);
        self.label("Island Rumours",527,383,155,24);
        self.c.b=self.edit(&self.settings.rumour_key.clone(),786,376,166);
        SetWindowSubclass(self.c.b,Some(shortcut_field),1,0);
        SetWindowSubclass(self.c.d, Some(shortcut_field), 1, 0);
        self.label("Start with Windows", 527, 423, 161, 24);
        let startup = !self.fixture && crate::install::current_is_installed();
        let state = startup.then(crate::install::startup_configured).transpose();
        self.c.startup = self.check(
            STARTUP_TOGGLE,
            state.as_ref().ok().and_then(|v| *v).unwrap_or(false),
            938,
            421,
        );
        EnableWindow(self.c.startup, (startup && state.is_ok()) as i32);
        self.label("Change the key if another overlay uses it.", 527, 463, 412, 24);
        self.c.hideout = self.check(1042, false, 938, 461);
        EnableWindow(self.c.hideout,0);
        ShowWindow(self.c.hideout,SW_HIDE);
        self.label(
            "Manual capture · one frame per scan",
            42,
            555,
            295,
            24,
        );
        self.c.status = self.label(
            if KEY_RUMOUR.load(Ordering::Relaxed)==0 {BUSY_KEY}
            else if !self.settings_valid {
                "Settings could not be read; old file will be kept."
            } else {
                ""
            },
            42,
            584,
            580,
            28,
        );
        // The source’s Advanced button stays visible; it reveals only supported local controls.
        self.btn(
            if self.advanced {
                "Hide advanced"
            } else {
                "Advanced settings"
            },
            BADVANCED,
            644,
            568,
            149,
        );
        self.btn("Item tools",tools::RULES,344,548,132);
        self.btn("Wealth Tracker",tools::WEALTH,485,548,144);
        self.btn("Save settings", BSAVE, 812, 568, 151);
        // Keep the draft checkbox alive while Advanced is collapsed. Only Save
        // commits the user's choice; switching sheets abandons it as before.
        self.c.c = self.check(1041, self.settings.anonymous_listings, 42, 621);
        ShowWindow(self.c.c, SW_HIDE);
        if self.advanced {
            self.label("Scan estimates", 48, 621, 166, 25);
            self.btn("Refresh poe.ninja", BREFRESH, 238, 612, 155);
            if !self.fixture && crate::public_release::installed_launcher().is_some() {
                self.btn(if self.public_check.is_some() { "Checking..." } else { "Check for updates" }, UPDATE_PUBLIC, 410, 612, 160);
                self.btn("Restore prior version", ROLLBACK_PUBLIC, 585, 612, 177);
            }
        }
        self.label(option_env!("ANIMORI_RELEASE_TAG").unwrap_or("Source preview"), 775, 620, 203, 25);
        InvalidateRect(self.root, null(), 1);
    }
    unsafe fn combo(
        &mut self,
        value: String,
        choices: &[&str],
        editable: bool,
        x: i32,
        y: i32,
        cx: i32,
    ) -> HWND {
        let h = self.control(
            "COMBOBOX",
            "",
            0,
            WS_TABSTOP
                | WS_VSCROLL
                | if editable {
                    CBS_DROPDOWN as u32
                } else {
                    CBS_DROPDOWNLIST as u32
                },
            x,
            y,
            cx,
            135,
        );
        for (i, choice) in choices.iter().enumerate() {
            SendMessageW(h, CB_ADDSTRING, 0, w(choice).as_ptr() as isize);
            if *choice == value {
                SendMessageW(h, CB_SETCURSEL, i, 0);
            }
        }
        if editable {
            show(h, &value);
        } else if SendMessageW(h, CB_GETCURSEL, 0, 0) == CB_ERR as isize {
            SendMessageW(h, CB_SETCURSEL, 0, 0);
        }
        h
    }
    pub(super) unsafe fn check(&mut self, id: i32, on: bool, x: i32, y: i32) -> HWND {
        let h = self.control(
            "BUTTON",
            "",
            id,
            BS_AUTOCHECKBOX as u32 | WS_TABSTOP,
            x,
            y,
            23,
            23,
        );
        SendMessageW(h, BM_SETCHECK, if on { BST_CHECKED as usize } else { 0 }, 0);
        h
    }
    pub(super) unsafe fn build_farm(&mut self) {
        self.mode = Mode::Farm;
        self.clear_offers();
        self.resize(false);
        self.plain_reset("Animori Poe Native | Farm Journal");
        let active = self.ledger.active.clone();
        let name = active
            .as_ref()
            .map(|r| r.mechanic.as_str())
            .unwrap_or("Ritual");
        self.label(
            &format!("FARM JOURNAL   /   {}", active.as_ref().map(|run| run.league.as_str()).unwrap_or(self.settings.league())),
            20,
            27,
            380,
            22,
        );
        self.btn("Home", UI_MODE, 450, 10, 80);
        self.c.farm_time = self.label("", 388, 74, 127, 26);
        self.farm_timer();
        SetTimer(self.root, STATUS_TIMER, 1000, None);
        self.c.a = self.combo(
            name.to_owned(),
            &["Ritual", "Expedition", "Breach", "Abyss", "Other"],
            true,
            20,
            165,
            510,
        );
        self.label("Entry fee + supplies (Chaos)", 20, 207, 415, 20);
        self.c.b = self.edit(
            &active
                .as_ref()
                .map(|r| r.cost.to_string())
                .unwrap_or_else(|| "0".into()),
            20,
            229,
            508,
        );
        self.label(
            "Add a quoted item from poe.ninja: exact name × quantity",
            20,
            271,
            510,
            20,
        );
        self.c.reward_name = self.edit("", 20, 291, 300);
        self.c.reward_qty = self.edit("1", 326, 291, 50);
        self.btn("Add to loot", BQUOTE, 384, 289, 108);
        self.label("Loot kept · estimate (Chaos)", 20, 385, 395, 20);
        self.c.c = self.edit("", 20, 407, 509);
        self.label("Sales received (Chaos, optional)", 20, 449, 395, 20);
        self.c.d = self.edit("", 20, 470, 509);
        EnableWindow(self.c.a, active.is_none() as i32);
        for field in [self.c.reward_name, self.c.reward_qty, self.c.c, self.c.d, GetDlgItem(self.root, BQUOTE)] {
            EnableWindow(field, active.is_some() as i32);
        }
        self.displayed_farm_run = active.as_ref().map(|run| run.start);
        if let (Some(run), Some((start, draft))) = (active.as_ref(), self.farm_draft.take())
            && run.start == start
        {
            for (h, text) in [self.c.b, self.c.reward_name, self.c.reward_qty, self.c.c, self.c.d].into_iter().zip(draft) {
                show(h, &text);
            }
        }
        self.btn(
            if active.is_some() {
                "FINISH RUN"
            } else {
                "START RUN"
            },
            BSAVE,
            20,
            510,
            510,
        );
        let league = active
            .as_ref()
            .map(|r| r.league.as_str())
            .unwrap_or(self.settings.league());
        let data = self.ledger.metrics(league, name);
        let mean = (data.count > 0).then(|| data.estimate / data.count as f64);
        let positive = self
            .ledger
            .runs
            .iter()
            .filter(|r| {
                r.entry.league == league
                    && r.entry.mechanic.eq_ignore_ascii_case(name)
                    && r.profit() >= 0.0
            })
            .count();
        let repr = |n: Option<f64>| n.map(|x| format!("{x:+.1}c")).unwrap_or("—".into());
        self.label(
            &format!(
                "Estimated · {} runs · Mean {} · Median {}",
                data.count,
                repr(mean),
                repr(data.median)
            ),
            20,
            550,
            510,
            20,
        );
        self.label(
            &format!(
                "Rate {} · break-even runs {positive}/{}",
                data.chaos_hour
                    .map(|n| format!("{n:.1} c/h"))
                    .unwrap_or("—".into()),
                data.count
            ),
            20,
            573,
            510,
            20,
        );
        self.label(
            &format!(
                "Recorded cash net {:+.1}c · {}/{} runs have sales entered",
                data.sold_net, data.sold_count, data.count
            ),
            20,
            596,
            510,
            20,
        );
        self.c.table = self.control(
            "LISTBOX",
            "",
            FARM_ROWS,
            WS_VSCROLL
                | WS_TABSTOP
                | LBS_OWNERDRAWFIXED as u32
                | LBS_HASSTRINGS as u32
                | LBS_NOTIFY as u32
                | LBS_NOINTEGRALHEIGHT as u32,
            20,
            644,
            510,
            121,
        );
        SendMessageW(self.c.table, LB_SETITEMHEIGHT, 0, self.sp(22) as isize);
        for r in self.ledger.runs.iter().rev() {
            self.table_add(&format!(
                "{}: {} ({:+.1} chaos)",
                r.end.format("%H:%M"),
                r.entry.mechanic,
                r.profit()
            ));
        }
        self.c.sale_edit = self.edit("", 20, 774, 94);
        self.btn("Update sales for this run", BADD, 122, 771, 195);
        self.c.status = self.label(
            if self.ledger_valid {
                ""
            } else {
                "Journal file unreadable. Old file kept."
            },
            20,
            341,
            512,
            37,
        );
        InvalidateRect(self.root, null(), 1);
    }
    pub(super) unsafe fn farm_timer(&self) {
        if self.c.farm_time.is_null() {
            return;
        }
        let secs = self
            .ledger
            .active
            .as_ref()
            .map(|a| {
                chrono::Utc::now()
                    .signed_duration_since(a.start)
                    .num_seconds()
                    .max(0)
            })
            .unwrap_or_default();
        let secs_s = format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60);
        show(self.c.farm_time, &secs_s);
    }
    pub(super) unsafe fn farm_quote(&mut self) {
        if self.ledger.active.as_ref().is_some_and(|run| run.league != self.settings.league()) {
            self.status("Switch back to the run's league before adding a quote.");
            return;
        }
        if self.ledger.active.is_none() {
            self.status("Start a run before adding loot.");
            return;
        }
        let Some(book) = self.fresh_book() else {
            self.status("Refresh poe.ninja prices from Loot Ledger first.");
            return;
        };
        let name = window_text(self.c.reward_name);
        let q = window_text(self.c.reward_qty)
            .parse::<u32>()
            .ok()
            .filter(|x| (1..=10000).contains(x));
        let Some(qt) = book.quote(&name, chrono::Utc::now()).filter(|q| q.fresh) else {
            self.status("No fresh quote for that exact name.");
            return;
        };
        let (name, unit) = (qt.name, qt.value);
        let Some(q) = q else {
            self.status("Enter a whole quantity between 1 and 10,000.");
            return;
        };
        let current = window_text(self.c.c);
        let old = if current.trim().is_empty() {
            0.0
        } else if let Some(n) = checked_number(&current) {
            n
        } else {
            self.status("Correct the manual loot estimate first.");
            return;
        };
        let value = unit * q as f64;
        show(self.c.c, &format!("{:.4}", old + value));
        self.status(&format!("{name} × {q} = {value:.2}c (poe.ninja estimate)"));
    }
    pub(super) fn paint_section(&self) -> Option<Section> {
        match self.mode {
            Mode::Home => Some(Section::Home),
            Mode::Settings => Some(Section::Settings),
            Mode::Filters => Some(Section::Filters),
            Mode::Farm => Some(Section::Farm),
            _ => None,
        }
    }
    pub(super) unsafe fn paint_desktop(&self, dc: HDC) {
        if matches!(self.mode,Mode::Tools|Mode::Uniques){self.paint_tools(dc);return;}
        let Some(kind) = self.paint_section() else {
            return;
        };
        match self.mode {
            Mode::Home => {
                if let Some(card)=&self.win_card {
                    let mut rc:RECT=std::mem::zeroed();
                    GetClientRect(self.root,&mut rc);
                    desk_ink::max_win(dc,rc.right,rc.bottom,card,true);
                    return;
                }
                let top = self
                    .visible_rewards
                    .first()
                    .and_then(|i| self.sheet.rows.get(*i));
                let chart=self.sheet.title=="ISLAND RUMOURS";
                let label=if self.sheet.title=="RUNESHAPES"{"CHOICES"}else if chart{"RUMOURS"}else if top.is_some_and(|r|r.qty.is_none()){"BEST UNIT"}else{"TOP STACK"};
                let value=if chart || self.sheet.title=="RUNESHAPES" {self.sheet.rows.len().to_string()}else{top
                    .and_then(|r|r.order().map(|p|r.display(p,&self.book,&self.settings.price_unit)))
                    .filter(|s|s.len()<=7).unwrap_or("—".into())};
                desk_ink::paint(
                    self.root,
                    dc,
                    kind,
                    &if self.sheet.title.is_empty() {
                        "NO SCAN YET".into()
                    } else {
                        if self.sheet.chart.as_ref().is_some_and(|(_,c)|c.visible==0){"ISLAND RUMOURS   /   HISTORY".into()}
                        else{format!("{}   /   LATEST SCAN", self.sheet.title)}
                    },
                    label,
                    &value,
                );
                for (s, x, z) in [
                    ("Rank", 45, 44),
                    (if chart{"Rumour / island"}else{"Reward"}, 100, 500),
                    (if chart{""}else{"Qty"}, 641, 74),
                    (if chart{""}else{"Per item"}, 751, 107),
                    (if chart{""}else{"Per stack"}, 870, 95),
                ] {
                    let r = RECT {
                        left: self.sp(x),
                        top: self.sp(407),
                        right: self.sp(x + z),
                        bottom: self.sp(431),
                    };
                    literal(dc, self.font, s, r, MUTED, DT_SINGLELINE | DT_VCENTER);
                }
                let title = if let Some((league,c))=&self.sheet.chart {
                    if c.visible==0 {"Saved routes".into()}
                    else if league==self.settings.league() {
                        c.items.notes(&self.book,league,&self.settings.price_unit,chrono::Utc::now(),self.pricing.is_loading()).0
                    }else{"Scan this league again".into()}
                }else if self.sheet.tablet_page {
                    "Icon scan · Base only".into()
                }else if self.sheet.is_fixture {
                    "Fixture scan".into()
                } else {
                    self.sheet
                        .when
                        .map(|t| format!("poe.ninja · Scanned {} UTC", t.format("%H:%M")))
                        .unwrap_or("Waiting for a manual scan".into())
                };
                literal(
                    dc,
                    self.font,
                    &title,
                    RECT {
                        left: self.sp(605),
                        top: self.sp(378),
                        right: self.sp(963),
                        bottom: self.sp(407),
                    },
                    MUTED,
                    DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
                );
                literal(
                    dc,
                    self.font,
                    &if let Some((_,c))=&self.sheet.chart{
                        format!("{} on screen · {} earlier",c.visible,c.stops.len()-c.visible)
                    }else if self.sheet.tablet_page {
                        "Visible page · No subtotal".into()
                    }else{format!(
                        "{} rewards · {}",
                        self.visible_rewards.len(),
                        self.settings.price_unit
                    )},
                    RECT {
                        left: self.sp(184),
                        top: self.sp(378),
                        right: self.sp(510),
                        bottom: self.sp(407),
                    },
                    MUTED,
                    DT_VCENTER | DT_SINGLELINE,
                );
            }
            Mode::Filters => {
                desk_ink::paint(self.root, dc, kind, &self.filter_ui.context(), "", "")
            }
            Mode::Settings => desk_ink::paint(
                self.root,
                dc,
                kind,
                "PREFERENCES   /   01",
                "Scan window",
                &self.settings.toggle_key,
            ),
            Mode::Farm => {
                let state = self
                    .ledger
                    .active
                    .as_ref()
                    .map(|a| format!("IN PROGRESS · {}", a.mechanic.to_ascii_uppercase()))
                    .unwrap_or("READY TO RUN".into());
                desk_ink::paint(self.root, dc, kind, "", &state, "");
                for (s, x, width) in [
                    ("Time", 25, 54),
                    ("Min", 80, 42),
                    ("Cost", 123, 58),
                    ("Loot est.", 182, 75),
                    ("Est. profit", 257, 80),
                    ("Sales", 339, 67),
                    ("Cash net", 407, 112),
                ] {
                    literal(
                        dc,
                        self.font,
                        s,
                        RECT {
                            left: self.sp(x),
                            top: self.sp(618),
                            right: self.sp(x + width),
                            bottom: self.sp(643),
                        },
                        MUTED,
                        DT_SINGLELINE | DT_VCENTER,
                    );
                }
            }
            _ => (),
        }
    }
    pub(super) unsafe fn draw_sheet_row(&self, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let i = d.itemID as usize;
        let col = if self.sheet.chart.is_some() && d.itemState & ODS_SELECTED != 0 {0xd7ac80}
        else if i == 0 && !self.visible_rewards.is_empty() {
            0xe8d5bf
        } else {
            PAPER
        };
        price_ui::fill(d.hDC, r, col);
        price_ui::fill(
            d.hDC,
            RECT {
                top: r.bottom - 1,
                ..r
            },
            0xb4a28e,
        );
        let txt = |s: &str, x: i32, cx: i32, more: u32| {
            literal(
                d.hDC,
                self.font,
                s,
                RECT {
                    left: r.left + self.sp(x),
                    top: r.top + 1,
                    right: r.left + self.sp(x + cx),
                    bottom: r.bottom - 1,
                },
                INK,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | more,
            );
        };
        if let Some(row) = self
            .visible_rewards
            .get(i)
            .and_then(|i| self.sheet.rows.get(*i))
        {
            txt(&format!("{:02}", i + 1), 5, 45, 0);
            if self.sheet.title=="ISLAND RUMOURS"{txt(&row.name,58,826,0);return}
            txt(&row.name, 58, 510, 0);
            txt(
                &row.qty.map(|v| v.to_string()).unwrap_or("—".into()),
                600,
                36,
                DT_RIGHT,
            );
            txt(
                &row.price
                    .map(|n| row.display(n, &self.book, &self.settings.price_unit))
                    .unwrap_or("No quote".into()),
                694,
                88,
                DT_RIGHT,
            );
            txt(
                &row.stack()
                    .map(|n| row.display(n, &self.book, &self.settings.price_unit))
                    .unwrap_or(if row.price.is_none() {
                        "No quote".into()
                    } else {
                        "—".into()
                    }),
                801,
                93,
                DT_RIGHT,
            );
        } else if i == 0 {
            txt(
                if self.sheet.title=="SCAN FAILED" { &self.sheet.caption }
                else if self.sheet.rows.is_empty() && self.sheet.title.ends_with(" STASH") {
                    "No occupied slots detected. No subtotal."
                } else if self.sheet.when.is_some() {
                    "No priced rows in this scan."
                } else {
                    "No scan yet. Open Ritual, Expedition or a supported stash tab and press the scan hotkey."
                },
                19,
                820,
                0,
            );
        }
    }
    pub(super) unsafe fn draw_farm_row(&self, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let col = if d.itemState & ODS_SELECTED != 0 {
            0xdcbba6
        } else {
            0xe8d9c3
        };
        price_ui::fill(d.hDC, r, col);
        let Some(record) = self.ledger.runs.iter().rev().nth(d.itemID as usize) else {
            return;
        };
        let rate = record
            .end
            .signed_duration_since(record.entry.start)
            .num_minutes();
        let fields = [
            (record.end.format("%H:%M").to_string(), 5, 54),
            (rate.to_string(), 60, 40),
            (format!("{:.1}", record.entry.cost), 102, 58),
            (format!("{:.1}", record.loot), 161, 73),
            (format!("{:+.1}", record.profit()), 237, 79),
            (
                record.sold.map(|s| format!("{s:.1}")).unwrap_or("—".into()),
                319,
                65,
            ),
            (
                record
                    .cash()
                    .map(|s| format!("{s:+.1}"))
                    .unwrap_or("—".into()),
                387,
                92,
            ),
        ];
        for (s, x, z) in fields {
            literal(
                d.hDC,
                self.font,
                &s,
                RECT {
                    left: r.left + self.sp(x),
                    top: r.top,
                    right: r.left + self.sp(x + z),
                    bottom: r.bottom,
                },
                INK,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
    }
}

impl App {
    pub(super) unsafe fn paint_price(&self, dc:HDC) {
        use crate::compact_price as paper;
        let (width,_)=self.price_shape();
        let height=self.view_size.1;
        let l=self.price_layout();
        let f=|x:i32,y:i32,wide:i32,tall:i32|RECT{
            left:self.sp(x),top:self.sp(y),right:self.sp(x+wide),bottom:self.sp(y+tall)
        };
        let draw=|x:i32,y:i32,wide:i32,tall:i32,col:u32|price_ui::fill(dc,f(x,y,wide,tall),col);
        let poly=|items:&[(i32,i32)],col| {
            let pts:Vec<_>=items.iter().map(|(x,y)| POINT{x:self.sp(*x),y:self.sp(*y)}).collect();
            let pen=SelectObject(dc,GetStockObject(NULL_PEN));
            let brush=SelectObject(dc,GetStockObject(DC_BRUSH));
            let old=SetDCBrushColor(dc,rgb(col));
            Polygon(dc,pts.as_ptr(),pts.len() as i32);
            SetDCBrushColor(dc,old);
            SelectObject(dc,brush);
            SelectObject(dc,pen);
        };
        draw(0,0,width,height,paper::NIGHT);
        desk_ink::price_nav(dc,self.dpi,width,self.show_rail());
        let panel_w=452;
        poly(&[(18,144),(140,141),(281,142),(panel_w,138),(panel_w-1,l.card_bottom-7),(panel_w-13,l.card_bottom),(18,l.card_bottom)],paper::PANEL);
        if self.show_rail(){
            draw(470,138,136,l.card_bottom-173,0x191516);
            draw(470,138,1,l.card_bottom-173,0x4b3935);
        }
        if let Some(card)=&self.card {
            let rarity=card.rarity.split_whitespace().next().unwrap_or("ITEM");
            let accent=price_view::item_rarity_accent(rarity);
            let label=if self.item["Category"].as_str().is_some_and(|c|c.contains("sword")) {
                format!("{rarity} SWORD")
            } else {card.rarity.clone()};
            let title=if self.profile==crate::evaluate::Profile::Craft && !card.subtitle.is_empty(){&card.subtitle}else{&card.title};
            let k=format!("{}\n{}\n{}\n{accent}",title,card.subtitle,label);
            let (x,y,aw,ah)=(self.sp(13),self.sp(47),self.sp(445),self.sp(86));
            if !desk_ink::price_tile(dc,x,y,aw,ah,1,&k,|off,_| {
                price_ui::fill(off,RECT{left:0,top:0,right:2*aw,bottom:2*ah},paper::NIGHT);
                chrome::evaluate_chrome(off,0,0,2*aw,2*ah,title,&card.subtitle,&label,accent);
            }) {
                chrome::evaluate_chrome(dc,x,y,aw,ah,title,&card.subtitle,&label,accent);
            }
        }
        let ui=price_ui::editorial_font(self.sp(12),FW_NORMAL as i32,"Segoe UI",false);
        let small=price_ui::editorial_font(self.sp(10),FW_NORMAL as i32,"Segoe UI",false);
        let big=price_ui::editorial_font(self.sp(21),FW_BOLD as i32,"Segoe UI",false);
        let center=DT_VCENTER|DT_SINGLELINE|DT_CENTER|DT_END_ELLIPSIS;
        let left=DT_VCENTER|DT_SINGLELINE|DT_LEFT|DT_END_ELLIPSIS;
        let right=DT_VCENTER|DT_SINGLELINE|DT_RIGHT|DT_END_ELLIPSIS;
        if self.show_rail() {
            literal(dc,small,"MIN",f(475,140,58,16),0xb4a69d,center);
            literal(dc,small,"MAX",f(538,140,58,16),0xb4a69d,center);
        }
        if let Some(note)=self.unique_index_note() {
            literal(dc,ui,&note,f(22,150,426,24),0x64534a,center);
        } else if self.price_reference_feeds().is_some() {
            literal(dc,ui,&window_text(self.c.inspector_note),f(22,150,426,24),0x64534a,center);
        }
        if let Some((text,on))=self.flag_visible_label(){
            if on {draw(154,l.condition+3,161,16,price_ui::ITEM_SELECTION);}
            literal(dc,ui,&if on{format!("◆  {text}")}else{text.to_string()},
                f(130,l.condition,212,22),price_ui::ITEM_INK,center);
        }
        draw(90,l.profile-1,290,1,0xbca998);
        draw(18,l.estimate,434,53,0x2b2422);
        draw(18,l.estimate,3,53,0xac242a);
        let pair=(!self.fixture).then(||crate::unique_reference::identity(&self.item)).flatten();
        let base=pair.and_then(|(name,ty,corr)|crate::unique_reference::lookup(
            &self.book,self.settings.league(),name,ty,corr,chrono::Utc::now()));
        let venue=base.as_ref().map(|p|format!("poe.ninja · {}m ago",p.minutes));
        desk_ink::price_stamp(dc,f(31,l.estimate+10,130,27),if pair.is_some(){"BASE VALUE"}else{"LISTED RANGE"},self.dpi,2,0x2b2422,0xf0e2ce,17);
        let mut ledger:RECT=std::mem::zeroed();
        let slots=if GetClientRect(self.c.table,&mut ledger)!=0 {ledger.bottom/self.sp(paper::OFFER_H).max(1)}else{0};
        let top=SendMessageW(self.c.table, LB_GETTOPINDEX, 0, 0).max(0) as usize;
        let span=self.offer_rows.iter().skip(top).take(slots as usize).filter_map(|r|self.offers.get(r.offer)).collect::<Vec<_>>();
        let sample=if pair.is_some(){venue.as_deref().unwrap_or("poe.ninja")}
            else if self.fixture{"SAMPLE LISTINGS"}else{"OFFICIAL TRADE"};
        let value=if pair.is_some(){
            base.map(|p|p.text).unwrap_or_else(||if self.pricing.is_loading(){"Checking...".into()}else{"No quote".into()})
        }else if let Some(first)=span.first() {
            if span.iter().any(|r|r.currency != first.currency) {
                "Mixed currencies".to_owned()
            } else if span.iter().all(|r|r.price.is_finite()&&r.price>0.) {
                let lo=span.iter().map(|r|r.price).fold(f64::INFINITY,f64::min);
                let hi=span.iter().map(|r|r.price).fold(f64::NEG_INFINITY,f64::max);
                let abbr=match first.currency.as_str(){"exalted"=>"ex","divine"=>"div","chaos"=>"c",v=>v};
                if lo==hi {format!("{lo} {abbr}")}else{format!("{lo}–{hi} {abbr}")}
            } else {"Unavailable".to_owned()}
        } else if self.market.is_some() {
            "Searching…".to_owned()
        } else if self.offer_error.is_some() {
            "Search failed".to_owned()
        } else if let Some(results)=&self.offer_window {
            if results.total==0 {"No matches".to_owned()} else {"No priced lots".to_owned()}
        } else {
            if self.fixture{"Not searched"}else{"PoE Trade"}.to_owned()
        };
        let value_font=if span.is_empty() || value.chars().count()>13{ui}else{big};
        literal(dc,value_font,&value,f(166,l.estimate+1,122,48),0xf0e2ce,left);
        literal(dc,small,sample,f(304,l.estimate+7,133,19),0xc6b3a4,right);
        literal(dc,small,if pair.is_some(){"Excludes rolls and sockets"}else if self.fixture{"Visible asks · Not a market estimate"}else{"Official site in a separate window"},f(236,l.estimate+28,201,18),0xc6b3a4,right);
        if let Some(results)=&self.offer_window {
            literal(dc,ui,&format!("{} / {}",span.len(),results.total),f(22,l.source,75,26),0xc6b3a4,left);
        }
        poly(&[(18,l.sheet+4),(135,l.sheet),(319,l.sheet+2),(452,l.sheet-2),(450,l.bottom-1),(440,l.bottom+4),(18,l.bottom+4)],paper::PAPER);
        desk_ink::price_stamp(dc,f(29,l.sheet+3,124,23),"PRICE SHEET",self.dpi,3,paper::PAPER,0x231b18,17);
        literal(dc,small,if self.fixture{"Sample Data"}else if self.stone(){"Build check"}else{"Trade website"},f(329,l.sheet+2,109,23),0x674f47,right);
        draw(25,l.header-2,414,1,0xbca998);
        if !self.price_advanced && self.full_offer.is_none() && !self.showing_raw && !self.showing_criteria && self.offer_rows.len()>slots as usize {
            let frac=slots as f64 / self.offer_rows.len() as f64;
            let track=(l.bottom-l.table).max(1);
            let bar=((frac*track as f64).round() as i32).max(12).min(track);
            let max_top=self.offer_rows.len().saturating_sub(slots as usize).max(1);
            let dy=((track-bar) as f64*top.min(max_top) as f64 / max_top as f64).round() as i32;
            draw(447,l.table,5,track,0xd3c4b4);
            draw(447,l.table+dy,5,bar,0x976b5c);
        }
        DeleteObject(ui);DeleteObject(small);DeleteObject(big);
    }

}
fn chord(vk: usize, alt: bool, ctrl: bool, shift: bool) -> Option<String> {
    if !(alt || ctrl || shift) {
        return None;
    }
    let name = match vk {
        0x30..=0x39 | 0x41..=0x5a => char::from_u32(vk as u32)?.to_string(),
        0x70..=0x7b => format!("F{}", vk - 0x6f),
        _ => return None,
    };
    let parts = [
        (ctrl, "Ctrl"),
        (alt, "Alt"),
        (shift, "Shift"),
        (true, name.as_str()),
    ];
    Some(
        parts
            .into_iter()
            .filter(|x| x.0)
            .map(|x| x.1)
            .collect::<Vec<_>>()
            .join("+"),
    )
}
unsafe extern "system" fn shortcut_field(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(shortcut_field), id);
    }
    if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && !(down(VK_RMENU) && down(VK_LCONTROL)) {
        if let Some(s) = chord(wp, down(VK_MENU), down(VK_CONTROL), down(VK_SHIFT)) {
            show(h, &s);
            SendMessageW(h, EM_SETSEL, 0, -1);
            return 0;
        }
    }
    DefSubclassProc(h, msg, wp, lp)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_capture_only_supported_combinations() {
        assert_eq!(
            chord(0x77, true, true, false).as_deref(),
            Some("Ctrl+Alt+F8")
        );
        assert_eq!(
            chord(b'X' as usize, true, false, false).as_deref(),
            Some("Alt+X")
        );
        assert!(chord(0x09, true, false, false).is_none());
        assert!(chord(0x77, false, false, false).is_none());
    }
}
