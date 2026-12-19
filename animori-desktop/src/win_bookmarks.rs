// Controls are scoped to the Loot Ledger. Never retain the last selected
// Atlas point for a new scan: neither the title nor the icon is unique.
impl App {
    unsafe fn bookmark_footer(&mut self) -> bool {
        use crate::voyage::notebook;
        if self.sheet.chart.is_none() && self.sheet.when.is_some() {
            return false;
        }
        let league = self.settings.league().to_owned();
        let points = notebook::points(self.store.data_dir(), &league);
        let blocked = points.is_err();
        let names = points.unwrap_or_default();
        let chart = self.sheet.chart.as_ref().map(|(_, c)| c);
        if chart.is_none() && names.is_empty() {
            return false;
        }
        let browse = chart.is_none_or(|c| c.visible == 0);
        let scope = chart.and_then(|c| c.scope.clone());
        let locked = !browse && scope.is_some();
        let mut choices = names;
        if !browse && !locked {
            choices.insert(0, notebook::unused(&choices));
        }
        let point = scope
            .as_ref()
            .map(|k| k.point.clone())
            .or_else(|| choices.first().cloned())
            .unwrap_or_default();
        let set = scope
            .as_ref()
            .map(|k| k.sagas.clone())
            .unwrap_or_else(|| notebook::PROMPT.to_owned());
        let sagas = notebook::choices();
        self.label("Atlas point", 41, 604, 79, 24);
        self.c.a = self.combo(
            point,
            &choices.iter().map(String::as_str).collect::<Vec<_>>(),
            !browse,
            124,
            603,
            202,
        );
        SendMessageW(self.c.a, CB_LIMITTEXT, 36, 0);
        self.label("Sagas", 339, 604, 46, 24);
        self.c.b = self.combo(
            set,
            &sagas.iter().map(String::as_str).collect::<Vec<_>>(),
            false,
            390,
            603,
            339,
        );
        let save = self.btn(
            if browse {
                "Load saved"
            } else if locked {
                "Saved"
            } else {
                "Save scan"
            },
            BOOKMARK,
            743,
            599,
            109,
        );
        self.btn("Mark owned", BREFRESH, 863, 599, 114);
        for h in [save, self.c.a, self.c.b] {
            EnableWindow(h, (!blocked && !locked) as i32);
        }
        self.c.status = self.label("", 42, 635, 934, 26);
        if blocked {
            self.sheet.caption =
                "Bookmark file unreadable. Saving is disabled to protect existing history.".into();
        } else if self.sheet.chart.is_none() {
            self.sheet.caption="Select an Atlas point and Saga set to load its history, or press Alt+F on a chart.".into();
        }
        true
    }
    pub(super) unsafe fn bookmark_action(&mut self) {
        use crate::voyage::{Chart, notebook::Scope};
        if !matches!(self.mode, Mode::Home) || self.c.a.is_null() || self.c.b.is_null() {
            return;
        }
        let league = self.settings.league().to_owned();
        let Ok(scope) = Scope::new(&league, &window_text(self.c.a), &window_text(self.c.b)) else {
            self.status(
                "Choose the active Sagas, or No active Saga. Use a point name of 1–36 characters.",
            );
            return;
        };
        if let Some((stored, c)) = &self.sheet.chart
            && c.visible > 0
        {
            if stored != &league || c.scope.is_some() {
                return;
            }
            let mut c = c.clone();
            if c.save_at(self.store.data_dir(), scope).is_err() {
                self.status(
                    "Could not save this point. History and the current scan were kept separate.",
                );
                return;
            }
            self.replace_chart(c);
        } else if self.sheet.chart.is_some() || self.sheet.when.is_none() {
            match Chart::reopen(self.store.data_dir(), scope) {
                Ok(c) => self.remember_scan_read(&crate::scan::Read::Chart(c), chrono::Utc::now()),
                Err(_) => self.status("No readable history for this Atlas point and Saga set."),
            }
        }
    }
    unsafe fn replace_chart(&mut self, c: crate::voyage::Chart) {
        let stamp = self.sheet.when.unwrap_or_else(chrono::Utc::now);
        // Do not let a late price response restore unbound or stale ownership.
        if let Some(snapshot) = &mut self.latest_scan
            && snapshot.league == self.settings.league()
            && snapshot.at == stamp
            && let crate::scan::Read::Chart(pending) = &mut snapshot.read
        {
            *pending = c.clone();
        }
        self.remember_scan_read(&crate::scan::Read::Chart(c), stamp);
    }
}

/// Runs only on the private --window-selftest desktop, with a disposable
/// profile and synthetic OCR lines. BM_CLICK enters the real WM_COMMAND path.
pub(super) unsafe fn bookmark_clicks(root: HWND) -> anyhow::Result<()> {
    use crate::{
        ritual_model::Rect,
        scan::{Line, Read},
        voyage,
    };
    use anyhow::ensure;
    ensure!(crate::visible_probe::is_private());
    let click = |id: i32| -> anyhow::Result<()> {
        let h = GetDlgItem(root, id);
        ensure!(
            !h.is_null() && IsWindowEnabled(h) != 0,
            "Missing enabled bookmark control {id}"
        );
        SendMessageW(h, BM_CLICK, 0, 0);
        Ok(())
    };
    let scan = |names: &[&str]| {
        let lines = std::iter::once("Island Rumours")
            .chain(names.iter().copied())
            .enumerate()
            .map(|(i, s)| Line {
                text: s.into(),
                rect: Rect {
                    x: 10,
                    y: (i as i32) * 22,
                    w: 120,
                    h: 18,
                },
            })
            .collect::<Vec<_>>();
        APP.with(|a| {
            let mut a = a.borrow_mut();
            let app = a.as_mut().unwrap();
            app.remember_scan_read(
                &Read::Chart(voyage::detect(&lines).unwrap()),
                chrono::Utc::now(),
            );
            if !matches!(app.mode, Mode::Home) {
                app.home()
            }
        })
    };
    let select = |point: usize, saga: usize| {
        APP.with(|a| {
            let app = a.borrow();
            let c = &app.as_ref().unwrap().c;
            SendMessageW(c.a, CB_SETCURSEL, point, 0);
            SendMessageW(c.b, CB_SETCURSEL, saga, 0);
        })
    };
    let current = || {
        APP.with(|a| {
            a.borrow()
                .as_ref()
                .unwrap()
                .sheet
                .chart
                .as_ref()
                .unwrap()
                .1
                .clone()
        })
    };
    scan(&["Fallen Stars", "Cold as ice"]);
    click(BOOKMARK)?;
    ensure!(current().scope.is_none(), "Unknown Saga set was assumed");
    select(0, 1);
    click(BOOKMARK)?;
    let first = current()
        .scope
        .ok_or_else(|| anyhow::anyhow!("First bookmark failed"))?;
    ensure!(first.point == "Point 1" && first.sagas == voyage::notebook::NONE);
    let list = APP.with(|a| a.borrow().as_ref().unwrap().c.table);
    SendMessageW(list, LB_SETCURSEL, 0, 0);
    SendMessageW(
        root,
        WM_COMMAND,
        HOME_ROWS as usize | ((LBN_SELCHANGE as usize) << 16),
        list as LPARAM,
    );
    click(BREFRESH)?;
    ensure!(current().held(0) == Some(true));
    scan(&["Cold as ice", "Reflective Waters"]);
    ensure!(current().scope.is_none() && current().stops.len() == 2);
    select(1, 1);
    click(BOOKMARK)?;
    let joined = current();
    ensure!(
        joined.scope.as_ref() == Some(&first) && joined.stops.len() == 3 && joined.visible == 2
    );
    ensure!(joined.held(2) == Some(true) && joined.overlay_rows().count() == 2);
    ensure!(joined.rows()[0].1.contains("seen") && joined.rows()[1].1.starts_with("Pick"));
    scan(&["Fallen Stars"]);
    select(1, 2);
    click(BOOKMARK)?;
    let other = current();
    ensure!(
        other.stops.len() == 1
            && other.held(0) == Some(false)
            && other
                .scope
                .as_ref()
                .is_some_and(|s| s.point == first.point && s.sagas != first.sagas)
    );
    scan(&["Fallen Stars"]);
    select(0, 1);
    click(BOOKMARK)?;
    let other = current();
    ensure!(
        other.stops.len() == 1
            && other.held(0) == Some(false)
            && other
                .scope
                .as_ref()
                .is_some_and(|s| s.point != first.point && s.sagas == first.sagas)
    );
    APP.with(|a| {
        let mut guard = a.borrow_mut();
        let app = guard.as_mut().unwrap();
        app.sheet = Sheet::default();
        app.home()
    });
    select(0, 1);
    click(BOOKMARK)?;
    let restored = current();
    ensure!(
        restored.scope.as_ref() == Some(&first)
            && restored.visible == 0
            && restored.stops.len() == 3
            && restored.overlay_rows().count() == 0
    );
    println!(
        "Rumours BM_CLICK: unknown refused, two + two = three unique, two visible, ownership saved, different Saga and point isolated, Load saved has zero on-screen labels."
    );
    Ok(())
}
