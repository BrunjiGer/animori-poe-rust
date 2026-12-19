//! Explicit confirmations are distinct from passive observations.
use super::*;
use crate::unique_log::{Journal, Kind, exact};
use chrono::Utc;
pub(super) const OPEN: i32 = 6980;
pub(super) const ROWS: i32 = 6981;
const PERIOD: i32 = 6982;
const LEAGUE: i32 = 6983;
const HISTORY: i32 = 6984;
const RECEIVE: i32 = 6985;
const UNDO: i32 = 6986;
const BANDS: i32 = 6987;

#[derive(Default)]
pub(super) struct View {
    journal: Journal,
    league: String,
    days: i64,
    rows: Vec<Option<String>>,
    history: bool,
    broken: bool,
    pending: Option<(String, bool)>,
    pub(super) missed: bool,
}
impl App {
    pub(super) unsafe fn open_uniques(&mut self) {
        self.dismiss_labels_now();
        self.unique_view.league = self.settings.league().to_string();
        self.unique_view.days = 21;
        self.unique_view.history = false;
        match Journal::load(self.store.data_dir()) {
            Ok(j) => {
                self.unique_view.journal = j;
                self.unique_view.broken = false
            }
            Err(_) => {
                self.unique_view.journal = Journal::default();
                self.unique_view.broken = true;
            }
        }
        self.unique_page();
    }
    unsafe fn unique_page(&mut self) {
        KillTimer(self.root, STATUS_TIMER);
        self.clear_offers();
        self.mode = Mode::Uniques;
        self.resize(false);
        self.plain_reset("Animori Poe | Unique Journal");
        self.btn("Loot Ledger", UI_MODE, 683, 8, 123);
        self.btn("Settings", BSETTINGS, 814, 8, 108);
        self.btn("x", BCLOSE, 950, 8, 41);
        self.unique_view.pending = None;
        self.unique_view.rows.clear();
        let v = &self.unique_view;
        let league = v.league.clone();
        let period = match v.days {
            7 => "Last 7 days",
            21 => "Last 21 days",
            _ => "All time",
        };
        let history = v.history;
        let at = Utc::now();
        let mut rows = Vec::new();
        if history {
            let undo = v.journal.receipts_undone();
            for (i, e) in v.journal.in_scope(&league, v.days, at).rev() {
                let stamp = e.at.format("%d %b %Y   %H:%M UTC");
                match &e.kind {
                    Kind::Receipt { name } => rows.push((
                        Some(name.clone()),
                        format!(
                            "{stamp}     /     {}     {name}",
                            if undo.contains(&i) {
                                "Cancelled"
                            } else {
                                "Received  +1"
                            }
                        ),
                    )),
                    Kind::Undo { .. } => {
                        rows.push((None, format!("{stamp}     /     Last receipt reversed")))
                    }
                    Kind::Scan {
                        source,
                        names,
                        baseline,
                    } => {
                        let title = format!(
                            "{stamp}     /     {source}{}",
                            if *baseline { "  (baseline)" } else { "" }
                        );
                        if names.is_empty() {
                            rows.push((None, format!("{title}    /    No confirmed unique")))
                        }
                        for (n, q) in names {
                            rows.push((Some(n.clone()), format!("{title}    /    {n}  x{q}")))
                        }
                    }
                }
            }
        } else {
            let mut items: Vec<_> = v
                .journal
                .summary(&league, v.days, at)
                .into_iter()
                .map(|(name, c)| {
                    let band = crate::unique_reference::market_band(&self.book, &league, &name, at);
                    (name, c, band)
                })
                .collect();
            items.sort_by_key(|(n, c, (b, _))| {
                (*b, std::cmp::Reverse((c.received, c.seen)), n.clone())
            });
            for (name, c, (b, age)) in items {
                let age = age.map(|x| format!("  {x}m")).unwrap_or_default();
                rows.push((
                    Some(name.clone()),
                    format!(
                        "  {}{age}     /     {name}     /     Seen  {}      /      Received  {}",
                        b.label(),
                        c.seen,
                        c.received
                    ),
                ));
            }
            if league == self.settings.league() {
                self.btn("Refresh bands", BANDS, 600, 143, 171);
            }
        }
        self.btn(&league, LEAGUE, 37, 143, 349);
        self.btn(period, PERIOD, 403, 143, 182);
        self.btn(
            if history { "Summary" } else { "Scan history" },
            HISTORY,
            786,
            143,
            180,
        );
        self.label(if history{"Each manual scan is listed once. The first view of a stash is its baseline."}else{"poe.ninja price bands for clean bases only. Drop tier unknown. Seen = peak. Received = confirmed."},39,185,929,25);
        self.c.table = self.lines(ROWS, 37, 218, 931, 286, false);
        for (name, text) in rows {
            self.table_add(&text);
            self.unique_view.rows.push(name);
        }
        if self.unique_view.rows.is_empty() {
            self.table_add("No confirmed uniques in this period. Scan with Alt+F or enter an exact name below.")
        }
        self.label("Unique name", 39, 525, 136, 26);
        self.c.a = self.edit("", 177, 526, 308);
        self.btn("Record new copy", RECEIVE, 500, 520, 224);
        self.btn("Undo last receipt", UNDO, 735, 520, 232);
        self.label(
            "Skip transfers, old inventory and unpurchased rewards. Click a row to copy its name.",
            39,
            561,
            922,
            25,
        );
        self.c.status = self.label("", 38, 611, 932, 43);
        self.status(if self.unique_view.broken {
            "Could not read the log. Changes disabled. Existing file preserved."
        } else if self.unique_view.missed {
            "A scan could not be saved. Review your local journal."
        } else if league != self.settings.league() {
            "Past league. Read only."
        } else {
            "Local journal   /   No screenshots stored"
        });
        InvalidateRect(self.root, null(), 1);
    }
    pub(super) unsafe fn unique_action(&mut self, id: i32, notice: usize) {
        let v = &mut self.unique_view;
        if id == ROWS && notice == LBN_SELCHANGE as usize {
            let i = SendMessageW(self.c.table, LB_GETCURSEL, 0, 0) as usize;
            if let Some(Some(n)) = v.rows.get(i) {
                show(self.c.a, n);
            }
            v.pending = None;
            show(GetDlgItem(self.root, RECEIVE), "Record new copy");
            show(GetDlgItem(self.root, UNDO), "Undo last receipt");
            self.status("Only confirm a newly acquired copy.");
            return;
        }
        if notice != 0 {
            return;
        }
        match id {
            UI_MODE => self.home(),
            BSETTINGS => self.build_settings(),
            BANDS if !v.history && v.league == self.settings.league() => {
                if v.pending.is_some() {
                    self.status("Finish the pending confirmation first.");
                    return;
                }
                let mut feeds: Vec<_> = v
                    .journal
                    .summary(&v.league, v.days, Utc::now())
                    .keys()
                    .filter_map(|n| crate::unique_reference::category(n))
                    .collect();
                feeds.sort_unstable();
                feeds.dedup();
                if feeds.is_empty() {
                    self.status("No supported unique categories in this period.");
                    return;
                }
                self.request_prices(&feeds, true);
                if self.pricing.is_loading() {
                    self.status("Checking poe.ninja for this league...")
                } else {
                    self.unique_page();
                    self.status("Only fresh, unambiguous price bands shown. No quote includes stale or missing data.")
                }
            }
            HISTORY => {
                v.history = !v.history;
                self.unique_page();
            }
            PERIOD => {
                v.days = match v.days {
                    21 => 7,
                    7 => 0,
                    _ => 21,
                };
                self.unique_page();
            }
            LEAGUE => {
                let mut ls = vec![self.settings.league().to_string()];
                for e in &v.journal.events {
                    if !ls.contains(&e.league) {
                        ls.push(e.league.clone())
                    }
                }
                let i = ls.iter().position(|l| *l == v.league).unwrap_or(0);
                v.league = ls[(i + 1) % ls.len()].clone();
                self.unique_page();
                if ls.len() == 1 {
                    self.status("Only one league recorded.")
                }
            }
            RECEIVE | UNDO => {
                if v.broken || v.league != self.settings.league() {
                    self.status(
                        "Cannot change this journal. Check the selected league and local file.",
                    );
                    return;
                }
                let undo = id == UNDO;
                let name = if undo {
                    v.journal
                        .latest_receipt(&v.league)
                        .map(|(_, n)| n.to_string())
                } else {
                    exact(&window_text(self.c.a)).map(String::from)
                };
                let Some(name) = name else {
                    v.pending = None;
                    self.status(if undo {
                        "No receipt to undo."
                    } else {
                        "Choose a row or enter the exact name of a known unique."
                    });
                    return;
                };
                if v.pending.take() != Some((name.clone(), undo)) {
                    v.pending = Some((name.clone(), undo));
                    show(
                        GetDlgItem(self.root, RECEIVE),
                        if undo {
                            "Record new copy"
                        } else {
                            "Confirm  +1"
                        },
                    );
                    show(
                        GetDlgItem(self.root, UNDO),
                        if undo {
                            "Confirm undo"
                        } else {
                            "Undo last receipt"
                        },
                    );
                    self.status(&if undo {
                        format!("Undo the latest receipt for {name}?")
                    } else {
                        format!("New {name} received? Confirm once. Do not count a transfer.")
                    });
                    return;
                }
                match Journal::confirm(
                    self.store.data_dir(),
                    &v.league,
                    Utc::now(),
                    v.journal.events.len(),
                    &name,
                    undo,
                ) {
                    Ok(j) => {
                        v.journal = j;
                        self.unique_page();
                        self.status(&format!(
                            "{}    /    {name}",
                            if undo {
                                "Receipt reversed"
                            } else {
                                "Received  +1"
                            }
                        ));
                    }
                    Err(e) => self.status(&format!("Could not save. {e}")),
                }
            }
            _ => {}
        }
    }
    pub(super) unsafe fn bands_updated(&mut self, report: &str) {
        if self.unique_view.history
            || self.unique_view.pending.is_some()
            || self.unique_view.league != self.settings.league()
        {
            return;
        }
        let typed = window_text(self.c.a);
        self.unique_page();
        show(self.c.a, &typed);
        self.status(report);
    }
    pub(super) unsafe fn prove_unique(&mut self) -> Result<(), String> {
        if !self.fixture || !crate::visible_probe::is_private() {
            return Err("Requires isolated test desktop".into());
        }
        if key_command(1, b'V' as isize) != OPEN_UNIQUES
            || key_command(1, b'F' as isize) != SCAN
            || key_command(1, b'R' as isize) != RUMOURS
            || key_command(1, b'E' as isize) != 0
        {
            return Err("Key conflict".into());
        }
        let mut j = Journal::default();
        let l = self.settings.league().to_owned();
        for src in ["Ritual Favours", "Stash / A", "Stash / A", "Stash / B"] {
            j.scan(
                &l,
                Utc::now(),
                src.into(),
                [("Astramentis".into(), 1)].into(),
            );
        }
        crate::store::write(&self.store.data_dir().join(crate::unique_log::FILE), &j)
            .map_err(|e| e.to_string())?;
        self.home();
        self.command(OPEN, 0);
        for _ in 0..7 {
            SendMessageW(self.c.table, LB_SETCURSEL, 0, 0);
            self.command(ROWS, LBN_SELCHANGE as usize);
            self.command(RECEIVE, 0);
            self.command(RECEIVE, 0);
        }
        self.command(HISTORY, 0);
        if self.unique_view.rows.len() != 11 {
            return Err(format!("History rows {}", self.unique_view.rows.len()));
        }
        self.command(PERIOD, 0);
        self.command(PERIOD, 0);
        self.command(UI_MODE, 0);
        self.unique_view = Default::default();
        self.command(OPEN, 0);
        if std::env::var_os("ANIMORI_REVIEW_BANDS").is_some() {
            let refreshed = crate::prices::refresh(&l, &self.book, &["UniqueAccessories"]);
            self.book = refreshed.book;
            self.bands_updated("poe.ninja / clean base reference only");
            let (band, minutes) =
                crate::unique_reference::market_band(&self.book, &l, "Astramentis", Utc::now());
            println!(
                "Market band: {} / {:?} minutes / {} / {} updates",
                band.label(),
                minutes,
                l,
                refreshed.updated
            );
        }
        let counts = self.unique_view.journal.summary(&l, 21, Utc::now());
        if counts.get("Astramentis")
            != Some(&crate::unique_log::Counts {
                seen: 1,
                received: 7,
            })
        {
            return Err("Receipt error".into());
        }
        println!(
            "Unique journal / four observations, seven explicit receipts, Alt+V/F/R mapped, Alt+E off, reload verified."
        );
        Ok(())
    }
}
