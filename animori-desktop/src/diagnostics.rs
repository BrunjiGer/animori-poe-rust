//! Local count-only event log. No screen pixels, OCR text, copied items,
//! account identifiers, names, credentials, coordinates, or external calls.
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
pub struct Diagnostics(PathBuf);
pub enum Event {
    Started {
        keyboard: bool,
        clipboard: bool,
        cached: usize,
    },
    Scan {
        phase: &'static str,
        count: usize,
    },
    PriceCheck {
        phase: &'static str,
        count: usize,
    },
    ScanShown {
        phase: &'static str,
        quotes: usize,
        presented: bool,
    },
    Pricing {
        phase: &'static str,
        selected: usize,
        updated: usize,
        retained: usize,
        quotes: usize,
    },
    PricingFault {
        feed: &'static str,
        status: Option<u16>,
    },
    Reprice {
        rows: usize,
        overlay: bool,
    },
}
impl Diagnostics {
    pub fn new(dir: &Path) -> Self {
        Self(dir.join("price-diagnostics.log"))
    }
    pub fn log(&self, e: Event) {
        let Some(dir) = self.0.parent() else {
            return;
        };
        if fs::create_dir_all(dir).is_err() {
            return;
        }
        if fs::metadata(&self.0).is_ok_and(|m| m.len() > 256 * 1024)
            && fs::rename(&self.0, self.0.with_extension("previous.log")).is_err()
        {
            return;
        }
        let Ok(mut file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.0)
        else {
            return;
        };
        let line = match e {
            Event::Started {
                keyboard,
                clipboard,
                cached,
            } => format!(
                "startup hook={keyboard} clipboard_listener={clipboard} cache_rows={cached}"
            ),
            Event::Scan { phase, count } => {
                format!("manual_scan phase={phase} recognized_rows={count}")
            }
            Event::PriceCheck { phase, count } => format!("price_check phase={phase} rows={count}"),
            Event::ScanShown {
                phase,
                quotes,
                presented,
            } => format!(
                "snapshot_display phase={phase} quoted_rows={quotes} visible_surface={presented}"
            ),
            Event::Pricing {
                phase,
                selected,
                updated,
                retained,
                quotes,
            } => format!(
                "price_cache phase={phase} selected_feeds={selected} newly_loaded_or_revalidated={updated} retained_feeds={retained} usable_rows={quotes}"
            ),
            Event::PricingFault { feed, status } => format!(
                "price_feed_failure category={feed} http_status={}",
                status
                    .map(|s| s.to_string())
                    .unwrap_or("unavailable".into())
            ),
            Event::Reprice { rows, overlay } => {
                format!("snapshot_repriced visible_labels={rows} same_window_updated={overlay}")
            }
        };
        let _ = writeln!(
            file,
            "{} {line}",
            chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ")
        );
    }
}
