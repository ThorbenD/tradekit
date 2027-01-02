// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! The recorded metrics kept for good, in compressed files rather than the
//! database: `{data}/metrics/{kind}/{COIN}/{step}/{period}.tds.gz` (TDS1, see
//! docs/format.md). The finest step goes in day files, hours in month files,
//! days in year files. The database holds only what is not yet a closed day;
//! each day, once closed, is written here and rolled up into its hour and day.
//! History from before the recording (a one-time backfill) sits in the hour
//! and day files too, under what was recorded.

use std::{
    collections::hash_map::RandomState,
    hash::BuildHasher,
    path::{Path, PathBuf},
    time::Duration,
};

use tradoor_codec::Series;

mod cvd;
pub(crate) use cvd::close_cvd;

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 3_600_000;
pub const DAY: i64 = 86_400_000;

/// How a column folds into a longer step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    Sum,
    Mean,
    Last,
    Ohlc,
}

pub struct Kind {
    pub name: &'static str,
    /// The step it is recorded at.
    pub step: i64,
    pub scales: &'static [u8],
    pub fold: Fold,
}

/// Coins long, coins short, then the same in dollars, summed over the exchanges.
pub const LIQUIDATIONS: Kind = Kind { name: "liquidations", step: MINUTE, scales: &[4, 4, 2, 2], fold: Fold::Sum };
/// The percentage of accounts long on Binance, Bybit and OKX.
pub const LONG_SHORT: Kind = Kind { name: "long-short", step: 5 * MINUTE, scales: &[4, 4, 4], fold: Fold::Mean };
/// The open-interest-weighted funding rate, percent per eight hours.
pub const FUNDING: Kind = Kind { name: "funding", step: HOUR, scales: &[6], fold: Fold::Mean };
/// Each venue's open interest in coins, in `open_interest::OiVenue::ALL` order; files from
/// before a venue was added are narrower, and widen when they are next written.
pub const OPEN_INTEREST: Kind = Kind { name: "open-interest", step: HOUR, scales: &[4; crate::open_interest::OiVenue::ALL.len()], fold: Fold::Last };
/// Coins then dollars traded on each of `volume::Market::ALL`, summed.
pub const VOLUME: Kind = Kind { name: "volume", step: MINUTE, scales: &crate::volume::SCALES, fold: Fold::Sum };
/// Deribit's implied-volatility index, as candles.
pub const DVOL: Kind = Kind { name: "dvol", step: MINUTE, scales: &[2; 4], fold: Fold::Ohlc };
/// Quarterly futures' OI-weighted annualised basis, venue count and historical source.
pub const BASIS: Kind = Kind { name: "basis", step: MINUTE, scales: &[4, 0, 0], fold: Fold::Last };
/// Longs' and shorts' coins and dollars on each of Velo's eight perpetuals (`liquidations::VENUE_IDS`), summed.
pub const LIQUIDATIONS_VENUE: Kind = Kind { name: "liquidations-venue", step: MINUTE, scales: &crate::liquidations::VENUE_SCALES, fold: Fold::Sum };
/// Each of Velo's eight perpetuals' premium (percent) and funding (percent an hour), the minute's average.
pub const PERP_AVG: Kind = Kind { name: "perp-avg", step: MINUTE, scales: &crate::perp_metrics::AVG_SCALES, fold: Fold::Mean };
/// The same as the minute ended, and each one's index price.
pub const PERP_LAST: Kind = Kind { name: "perp-last", step: MINUTE, scales: &crate::perp_metrics::LAST_SCALES, fold: Fold::Last };
/// Takers' dollars bought and sold on each of `cvd::MARKETS`, by minute.
/// CVD folds the original minutes for each query's market selection.
pub const CVD: Kind = Kind { name: "cvd", step: MINUTE, scales: &crate::cvd::SCALES, fold: Fold::Sum };
/// Dollars bid and asked at each depth of each exchange, in `depth::VENUES` order.
pub const DEPTH: Kind = Kind { name: "depth", step: MINUTE, scales: &[0; crate::depth::WIDTH], fold: Fold::Last };

pub fn step_name(step: i64) -> String {
    match step {
        s if s % DAY == 0 => format!("{}d", s / DAY),
        s if s % HOUR == 0 => format!("{}h", s / HOUR),
        s => format!("{}m", s / MINUTE),
    }
}

/// Days from 1970-01-01 to a civil date, and back (Howard Hinnant's algorithm).
pub(crate) fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The file period holding `time` at `step`: its name, start and end.
pub fn period(step: i64, time: i64) -> (String, i64, i64) {
    let (y, m, d) = civil(time.div_euclid(DAY));
    if step < HOUR {
        let start = days_from_civil(y, m, d) * DAY;
        (format!("{y:04}-{m:02}-{d:02}"), start, start + DAY)
    } else if step < DAY {
        let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
        (format!("{y:04}-{m:02}"), days_from_civil(y, m, 1) * DAY, days_from_civil(ny, nm, 1) * DAY)
    } else {
        (format!("{y:04}"), days_from_civil(y, 1, 1) * DAY, days_from_civil(y + 1, 1, 1) * DAY)
    }
}

/// `rows` folded into steps of `step`: each row lands in the step holding it.
pub fn fold(rows: &Series, step: i64, how: Fold) -> Series {
    let mut out = Series::empty(step, &rows.scales);
    let width = rows.cols.len();
    let mut i = 0;
    while i < rows.len() {
        let b = rows.time[i] - rows.time[i].rem_euclid(step);
        let mut acc = vec![f64::NAN; width];
        let mut count = vec![0u32; width];
        while i < rows.len() && rows.time[i] - rows.time[i].rem_euclid(step) == b {
            for c in 0..width {
                let v = rows.cols[c][i];
                if !v.is_finite() {
                    continue;
                }
                acc[c] = match how {
                    Fold::Last => v,
                    Fold::Ohlc => match c {
                        0 if acc[c].is_finite() => acc[c],
                        1 => acc[c].max(v),
                        2 => acc[c].min(v),
                        _ => v,
                    },
                    _ if acc[c].is_finite() => acc[c] + v,
                    _ => v,
                };
                count[c] += 1;
            }
            i += 1;
        }
        if how == Fold::Mean {
            for c in 0..width {
                if count[c] > 0 {
                    acc[c] /= count[c] as f64;
                }
            }
        }
        out.push(b, &acc);
    }
    out
}

pub struct Archive {
    root: PathBuf,
    /// Kinds whose recorder has not yet caught up the days it was away for:
    /// none of their days is closed until it has (a restart past midnight).
    history: std::sync::Mutex<std::collections::HashMap<&'static str, HistoryState>>,
    released: tokio::sync::Notify,
    /// DVOL and basis repairs can resume after the closer has advanced their cutoff.
    history_write: tokio::sync::Mutex<()>,
    /// Readers choose the cutoff and take a DB snapshot under a read guard.
    /// CVD publishes its new cutoff under a write guard before deleting rows.
    pub(crate) cvd_publication: tokio::sync::RwLock<()>,
}

#[derive(Default)]
struct HistoryState {
    holds: usize,
    revision: i64,
}

/// Kinds held by a recorder still catching up, released when this is dropped.
pub struct Holding<'a> {
    archive: std::sync::Arc<Archive>,
    kinds: &'a [&'static Kind],
}

impl Drop for Holding<'_> {
    fn drop(&mut self) {
        for kind in self.kinds {
            self.archive.release(kind);
        }
    }
}

/// A catch-up that some exchange broke off is tried again this many times, a
/// HISTORY_WAIT apart, before its days close with what was read.
pub const CATCH_UP_ROUNDS: usize = 3;

/// One history read at a time across the fork's recorders: their catch-ups and
/// backfills take turns, never run side by side.
pub static HISTORY_LANE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// History reads start this long after the server, once open interest's backfill
/// (which weighs funding) has had its head start, as funding.rs waits.
pub const HISTORY_WAIT: Duration = Duration::from_secs(120);
const ARCHIVE_INTERVAL: Duration = Duration::from_secs(3_600);
const HISTORY_ATTEMPTS: u32 = 4;

pub(crate) async fn maintain_history<F>(
    archive: &std::sync::Arc<Archive>,
    kind: &'static Kind,
    coin: &str,
    mut fill: impl FnMut() -> F,
) where
    F: Future<Output = anyhow::Result<()>>,
{
    tokio::time::sleep(HISTORY_WAIT).await;
    while !fill_history(archive, kind, coin, &mut fill).await {
        tokio::time::sleep(ARCHIVE_INTERVAL).await;
    }
}

async fn fill_history<F>(
    archive: &std::sync::Arc<Archive>,
    kind: &'static Kind,
    coin: &str,
    mut fill: impl FnMut() -> F,
) -> bool
where
    F: Future<Output = anyhow::Result<()>>,
{
    for attempt in 1..=HISTORY_ATTEMPTS {
        let result = {
            let _lane = HISTORY_LANE.lock().await;
            archive.repair_history(kind, fill()).await
        };
        match result {
            Ok(()) => return true,
            Err(error) if attempt == HISTORY_ATTEMPTS => {
                tracing::warn!(kind = kind.name, coin, attempt, %error, retry_secs = ARCHIVE_INTERVAL.as_secs(),
                    "metric history attempts exhausted; deferring to the next hourly run");
            }
            Err(error) => {
                let base = HISTORY_WAIT.as_secs() * 2_u64.pow(attempt - 1);
                let jitter = RandomState::new().hash_one(()) % (base / 4 + 1);
                let retry_secs = base + jitter;
                tracing::warn!(kind = kind.name, coin, attempt, %error, retry_secs, "retrying metric history");
                tokio::time::sleep(Duration::from_secs(retry_secs)).await;
            }
        }
    }
    false
}

// Paused clocks in separate runtimes can advance while another test owns HISTORY_LANE.
#[cfg(test)]
static HISTORY_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
#[tokio::test(start_paused = true)]
async fn history_recovers_from_a_failed_pass_in_the_same_process() {
    let _serial = HISTORY_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let archive = std::sync::Arc::new(Archive::new(Path::new("unused")));
    let attempts = std::cell::Cell::new(0);
    let attempts = &attempts;
    let filled = fill_history(&archive, &DVOL, "BTC", || async move {
        attempts.set(attempts.get() + 1);
        anyhow::ensure!(attempts.get() > 1, "upstream temporarily unavailable");
        Ok(())
    })
    .await;
    assert!(filled);
    assert_eq!(attempts.get(), 2);
}

#[cfg(test)]
#[tokio::test(start_paused = true)]
async fn history_ends_a_failed_round_after_exponential_delays() {
    use std::cell::RefCell;
    use tokio::time::{Instant, timeout};

    let _serial = HISTORY_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let archive = std::sync::Arc::new(Archive::new(Path::new("unused")));
    let attempts = RefCell::new(Vec::new());
    let attempts = &attempts;
    let filled = timeout(
        Duration::from_secs(18 * 60),
        fill_history(&archive, &DVOL, "BTC", || async move {
            attempts.borrow_mut().push(Instant::now());
            anyhow::bail!("upstream unavailable");
        }),
    )
    .await
    .expect("a permanently failing round must return");

    assert!(!filled);
    let attempts = attempts.borrow();
    assert_eq!(attempts.len(), 4);
    for (pair, base) in attempts.windows(2).zip([120, 240, 480]) {
        let delay = pair[1] - pair[0];
        assert!(
            (Duration::from_secs(base)..=Duration::from_secs(base * 5 / 4)).contains(&delay),
            "delay was {delay:?}"
        );
    }
}

#[cfg(test)]
#[tokio::test(start_paused = true)]
async fn history_allows_closure_during_backoff_and_resumes_next_hour() {
    use std::cell::Cell;
    use tokio::{
        sync::Notify,
        time::{Instant, timeout},
    };

    let _serial = HISTORY_TESTS.lock().unwrap_or_else(|e| e.into_inner());
    let archive = &std::sync::Arc::new(Archive::new(Path::new("unused")));
    let attempts = &Cell::new(0);
    let attempted = &Notify::new();
    let fill = maintain_history(archive, &DVOL, "BTC", || async move {
        assert!(archive.is_held(&DVOL));
        assert!(archive.history_write.try_lock().is_err());
        attempts.set(attempts.get() + 1);
        attempted.notify_one();
        anyhow::ensure!(attempts.get() == 5, "upstream unavailable");
        Ok(())
    });
    let check = async {
        for _ in 0..4 {
            attempted.notified().await;
            assert!(!archive.is_held(&DVOL));
            assert!(archive.history_write.try_lock().is_ok());
        }
        let deferred = Instant::now();
        attempted.notified().await;
        assert_eq!(deferred.elapsed(), Duration::from_secs(3_600));
    };
    timeout(Duration::from_secs(90 * 60), async { tokio::join!(fill, check) })
        .await
        .expect("the next scheduled round must repair the transient failure");
    assert_eq!(attempts.get(), 5);
    assert!(!archive.is_held(&DVOL));
}

impl Archive {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join("metrics"),
            history: Default::default(),
            released: tokio::sync::Notify::new(),
            history_write: Default::default(),
            cvd_publication: Default::default(),
        }
    }

    /// No day of `kind` is closed until [`Archive::release`]: its recorder is still catching up.
    pub fn hold(&self, kind: &Kind) {
        self.history.lock().unwrap_or_else(|e| e.into_inner()).entry(kind.name).or_default().holds += 1;
    }

    /// Caught up: `kind`'s days may close, at once rather than at the next hour.
    pub fn release(&self, kind: &Kind) {
        let mut history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let state = history.entry(kind.name).or_default();
        state.holds = state.holds.saturating_sub(1);
        if state.holds == 0 {
            state.revision = crate::liquidations::now_ms().max(state.revision + 1);
            self.released.notify_one();
        }
    }

    pub fn is_held(&self, kind: &Kind) -> bool {
        self.history.lock().unwrap_or_else(|e| e.into_inner()).get(kind.name).is_some_and(|s| s.holds > 0)
    }

    /// Sample before reading rows so a response never announces data it did not read yet.
    pub fn history_revision(&self, kind: &Kind) -> i64 {
        self.history.lock().unwrap_or_else(|e| e.into_inner()).get(kind.name).map_or(0, |s| s.revision)
    }

    /// [`Archive::hold`] for as long as the guard lives: released when it is dropped,
    /// so a fill that ends early or panics never leaves its kinds' days open for good.
    pub fn hold_while<'a>(self: &std::sync::Arc<Self>, kinds: &'a [&'static Kind]) -> Holding<'a> {
        for kind in kinds {
            self.hold(kind);
        }
        Holding { archive: self.clone(), kinds }
    }

    pub(crate) async fn repair_history(
        self: &std::sync::Arc<Self>,
        kind: &'static Kind,
        repair: impl Future<Output = anyhow::Result<()>>,
    ) -> anyhow::Result<()> {
        let kinds = [kind];
        let holding;
        let result = {
            let _write = self.history_write.lock().await;
            holding = self.hold_while(&kinds);
            repair.await
        };
        // Wake the closer after the write lock has been released.
        drop(holding);
        result
    }

    fn dir(&self, kind: &Kind, coin: &str, step: i64) -> PathBuf {
        self.root.join(kind.name).join(coin).join(step_name(step))
    }

    fn path(&self, kind: &Kind, coin: &str, step: i64, name: &str) -> PathBuf {
        self.dir(kind, coin, step).join(format!("{name}.tds.gz"))
    }

    /// The steps kept for a kind: its own, then hours and days.
    pub fn levels(kind: &Kind) -> Vec<i64> {
        let mut out = vec![kind.step];
        for s in [HOUR, DAY] {
            if s > kind.step {
                out.push(s);
            }
        }
        out
    }

    fn marker(&self, kind: &Kind) -> PathBuf {
        self.root.join(kind.name).join("closed")
    }

    /// The end of the last day closed into the files, every coin's: the
    /// database holds what follows.
    pub fn closed(&self, kind: &Kind) -> Option<i64> {
        std::fs::read_to_string(self.marker(kind)).ok()?.trim().parse().ok()
    }

    pub fn mark_closed(&self, kind: &Kind, end: i64) -> anyhow::Result<()> {
        let marker = self.marker(kind);
        if let Some(dir) = marker.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = marker.with_extension("tmp");
        std::fs::write(&tmp, end.to_string())?;
        std::fs::rename(&tmp, &marker)?;
        Ok(())
    }

    fn filled_marker(&self, kind: &Kind, coin: &str, step: i64) -> PathBuf {
        self.dir(kind, coin, step).join("filled")
    }

    /// Whether a coin's history of `step` was once filled in whole from the exchanges.
    pub fn filled(&self, kind: &Kind, coin: &str, step: i64) -> bool {
        self.filled_marker(kind, coin, step).exists()
    }

    pub fn mark_filled(&self, kind: &Kind, coin: &str, step: i64) -> anyhow::Result<()> {
        let marker = self.filled_marker(kind, coin, step);
        if let Some(dir) = marker.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(marker, crate::liquidations::now_ms().to_string())?;
        Ok(())
    }

    fn read_file(path: &Path) -> Option<Series> {
        let bytes = std::fs::read(path).ok()?;
        match Series::decode_gz(&bytes) {
            Ok(s) => Some(s),
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "unreadable metric file left out");
                None
            }
        }
    }

    fn write_file(path: &Path, rows: &Series) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("gz.tmp");
        std::fs::write(&tmp, rows.encode_gz()?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// `rows` (all at `step`) merged into their files. Where a file has a row
    /// at the same time, `over` decides which wins: the new rows, or the kept.
    pub fn put(&self, kind: &Kind, coin: &str, step: i64, rows: &Series, over: bool) -> anyhow::Result<()> {
        let mut i = 0;
        while i < rows.len() {
            let (name, start, end) = period(step, rows.time[i]);
            let j = rows.time.partition_point(|&t| t < end);
            let part = rows.slice(start, end);
            let path = self.path(kind, coin, step, &name);
            let merged = match Self::read_file(&path) {
                Some(old) if over => part.merge(&old),
                Some(old) => old.merge(&part),
                None => part,
            };
            Self::write_file(&path, &merged)?;
            i = j.max(i + 1);
        }
        Ok(())
    }

    /// A closed day as recorded (rows at the kind's own step, all within the
    /// day): into its files over anything kept there, rolled into its hours
    /// and its day. The day is marked closed once every coin's is in.
    pub fn close_day(&self, kind: &Kind, coin: &str, day: i64, rows: &Series) -> anyhow::Result<()> {
        let rows = rows.slice(day, day + DAY);
        if !rows.is_empty() {
            if kind.step < HOUR {
                let (name, _, _) = period(kind.step, day);
                Self::write_file(&self.path(kind, coin, kind.step, &name), &rows)?;
            } else {
                self.put(kind, coin, kind.step, &rows, true)?;
            }
            for step in Self::levels(kind).into_iter().skip(1) {
                self.put(kind, coin, step, &fold(&rows, step, kind.fold), true)?;
            }
        }
        Ok(())
    }

    /// History from before the recording (a backfill): rows at `step` under
    /// anything kept, folded into the longer levels under what is kept there.
    pub fn add(&self, kind: &Kind, coin: &str, step: i64, rows: &Series) -> anyhow::Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        self.put(kind, coin, step, rows, false)?;
        // A recovered minute can change any of a kept candle's OHLC values.
        // Fold the complete days from their merged source rows in that case.
        let rebuild = kind.fold == Fold::Ohlc && step == MINUTE;
        let merged;
        let rows = if rebuild {
            let (_, from, _) = period(step, rows.time[0]);
            let (_, _, to) = period(step, *rows.time.last().expect("nonempty series"));
            merged = self.read_level(kind, coin, step, from, to);
            &merged
        } else {
            rows
        };
        for level in Self::levels(kind).into_iter().filter(|&l| l > step) {
            self.put(kind, coin, level, &fold(rows, level, kind.fold), rebuild)?;
        }
        Ok(())
    }

    fn read_level(&self, kind: &Kind, coin: &str, step: i64, from: i64, to: i64) -> Series {
        let mut out = Series::empty(step, kind.scales);
        let Ok(entries) = std::fs::read_dir(self.dir(kind, coin, step)) else { return out };
        let mut names: Vec<String> = entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter_map(|n| n.strip_suffix(".tds.gz").map(str::to_string)).collect();
        names.sort();
        for name in names {
            // A period's start from its name; files wholly outside the range are not opened.
            let start = match name.split('-').map(|p| p.parse::<i64>().ok()).collect::<Option<Vec<_>>>().as_deref() {
                Some([y]) => days_from_civil(*y, 1, 1) * DAY,
                Some([y, m]) => days_from_civil(*y, *m, 1) * DAY,
                Some([y, m, d]) => days_from_civil(*y, *m, *d) * DAY,
                _ => continue,
            };
            let (_, s, end) = period(step, start);
            if s != start || end <= from || start >= to {
                continue;
            }
            if let Some(part) = Self::read_file(&self.dir(kind, coin, step).join(format!("{name}.tds.gz"))) {
                out = out.merge(&part.slice(from, to));
            }
        }
        out
    }

    /// Full buckets use the archived rollup. A partial end uses only finer
    /// observations wholly within the range. Fold a file period at a time.
    pub fn read_buckets(&self, kind: &Kind, coin: &str, step: i64, from: i64, to: i64) -> Series {
        let mut out = Series::empty(step, kind.scales);
        let mut start = from;
        for level in Self::levels(kind).into_iter().rev().filter(|&level| level <= step) {
            let until = to - to.rem_euclid(level);
            while start < until {
                let (name, _, end) = period(level, start);
                let stop = end.min(until);
                if let Some(rows) = Self::read_file(&self.path(kind, coin, level, &name)) {
                    let rows = fold(&rows.slice(start, stop), step, kind.fold);
                    for i in 0..rows.len() {
                        out.push(rows.time[i], &rows.row(i));
                    }
                }
                start = stop;
            }
        }
        fold(&out, step, kind.fold)
    }

    /// The kept rows from `from` to `to`, for reading in steps of `want`: the
    /// longest level not longer than it, and where that level has not begun
    /// yet, the longer ones. Each row comes with the step it covers.
    pub fn read(&self, kind: &Kind, coin: &str, from: i64, to: i64, want: i64) -> Vec<(i64, i64, Vec<f64>)> {
        let levels = Self::levels(kind);
        let first = levels.iter().rposition(|&s| s <= want).unwrap_or(0);
        let mut out: Vec<(i64, i64, Vec<f64>)> = Vec::new();
        let mut begins = to;
        for &step in &levels[first..] {
            let rows = self.read_level(kind, coin, step, from, begins);
            // A longer row is used only where it lies wholly before the shorter level begins.
            let mut earliest = begins;
            for r in 0..rows.len() {
                let t = rows.time[r];
                if t + step <= begins {
                    out.push((t, step, rows.row(r)));
                    earliest = earliest.min(t);
                }
            }
            begins = earliest;
        }
        out.sort_by_key(|r| r.0);
        out
    }

    /// The same for a request, off the threads that answer everyone else: a span
    /// of years opens and unpacks hundreds of files.
    pub async fn read_aside(self: &std::sync::Arc<Self>, kind: &'static Kind, coin: &str, from: i64, to: i64, want: i64) -> crate::api::ApiResult<Vec<(i64, i64, Vec<f64>)>> {
        let (archive, coin) = (self.clone(), coin.to_string());
        crate::api::aside(move || archive.read(kind, &coin, from, to, want)).await
    }

    /// When the kept history begins, if any is kept.
    pub fn since(&self, kind: &Kind, coin: &str) -> Option<i64> {
        Self::levels(kind)
            .into_iter()
            .filter_map(|step| {
                let mut names: Vec<String> = std::fs::read_dir(self.dir(kind, coin, step)).ok()?.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| n.ends_with(".tds.gz")).collect();
                names.sort();
                names.iter().find_map(|n| Self::read_file(&self.dir(kind, coin, step).join(n)).and_then(|s| s.time.first().copied()))
            })
            .min()
    }
}

/// Where a kind's not-yet-closed rows live in the database, and how a day of
/// them is read: `(coin, time, columns…)` ordered by coin and time, or for
/// open interest `(coin, hour, venue, oi)` to be spread over the venues.
pub struct Source {
    pub kind: &'static Kind,
    pub day: &'static str,
    pub venues: bool,
    /// The table whose closed rows go once they are in the files.
    pub drop: Option<&'static str>,
}

pub const SOURCES: &[Source] = &[
    Source {
        kind: &LIQUIDATIONS,
        day: "SELECT coin, time, long_qty, short_qty, long_usd, short_usd FROM liquidation_minute WHERE time >= $1 AND time < $2 ORDER BY coin, time",
        venues: false,
        drop: Some("liquidation_minute"),
    },
    Source {
        kind: &LONG_SHORT,
        day: "SELECT coin, time, binance, bybit, okx FROM long_short WHERE time >= $1 AND time < $2 ORDER BY coin, time",
        venues: false,
        drop: Some("long_short"),
    },
    Source {
        kind: &FUNDING,
        day: "SELECT coin, (time / 3600000) * 3600000 AS h, AVG(rate) FROM funding WHERE time >= $1 AND time < $2 GROUP BY coin, h ORDER BY coin, h",
        venues: false,
        drop: None,
    },
    Source {
        kind: &OPEN_INTEREST,
        day: "SELECT DISTINCT ON (coin, venue, h) coin, (time / 3600000) * 3600000 AS h, venue, oi FROM open_interest WHERE time >= $1 AND time < $2 ORDER BY coin, venue, h, time DESC",
        venues: true,
        drop: None,
    },
    Source { kind: &VOLUME, day: crate::volume::DAY_QUERY, venues: false, drop: Some("volume_minute") },
    Source { kind: &DVOL, day: crate::vol_index::DAY_QUERY, venues: false, drop: Some("dvol_minute") },
    Source { kind: &BASIS, day: crate::basis::DAY_QUERY, venues: false, drop: Some("basis_minute") },
    Source { kind: &LIQUIDATIONS_VENUE, day: crate::liquidations::VENUE_DAY_QUERY, venues: false, drop: Some("liquidation_venue_minute") },
    // Both kinds come from one table: perp_metrics.rs drops its rows once both have the day.
    Source { kind: &PERP_AVG, day: crate::perp_metrics::DAY_QUERY_AVG, venues: false, drop: None },
    Source { kind: &PERP_LAST, day: crate::perp_metrics::DAY_QUERY_LAST, venues: false, drop: None },
    Source {
        kind: &DEPTH,
        day: "SELECT coin, time, data FROM depth_minute WHERE time >= $1 AND time < $2 ORDER BY coin, time",
        venues: false,
        drop: Some("depth_minute"),
    },
];

/// The tables the fork's kinds are filed from, made by their modules rather than by
/// migrations (spec §5.7b): all of them, so a day is never closed against a missing one.
pub async fn create_fork_tables(pool: &deadpool_postgres::Pool) -> anyhow::Result<()> {
    let client = pool.get().await?;
    client.batch_execute(crate::vol_index::TABLE).await?;
    client.batch_execute(crate::basis::TABLE).await?;
    for table in [crate::volume::TABLE, crate::perp_metrics::TABLE, crate::liquidations::VENUE_TABLE, crate::cvd::TABLE] {
        client.batch_execute(table).await?;
    }
    Ok(())
}

/// Late hits are still being added this long after a minute ends.
const SETTLE_MS: i64 = 20 * MINUTE;

/// Each kind's days, once closed, into the files, oldest first; checked hourly.
pub fn start(pool: deadpool_postgres::Pool, archive: std::sync::Arc<Archive>) {
    tokio::spawn(async move {
        let mut every = tokio::time::interval(ARCHIVE_INTERVAL);
        loop {
            tokio::select! {
                _ = every.tick() => {}
                _ = archive.released.notified() => {}
            }
            for source in SOURCES {
                if let Err(e) = close(&pool, &archive, source).await {
                    tracing::error!(kind = source.kind.name, error = %e, "closing days into the metric files");
                }
            }
            if let Err(e) = close_cvd(&pool, &archive, crate::liquidations::now_ms()).await {
                tracing::error!(error = %e, "closing CVD days into the metric files");
            }
            if let Err(e) = file_old_open_interest(&pool, &archive).await {
                tracing::error!(error = %e, "filing old open interest");
            }
        }
    });
}

/// Open interest's hourly rows past the database's five weeks, into the files and out of
/// the table: a day recorded here is in them already, a backfilled one goes in under it.
/// The chart reads the files before a venue's first row, the liquidation map the table.
async fn file_old_open_interest(pool: &deadpool_postgres::Pool, archive: &Archive) -> anyhow::Result<()> {
    let client = pool.get().await?;
    let before = crate::liquidations::now_ms() - crate::open_interest::KEEP_MS;
    let before = before - before.rem_euclid(DAY);
    // A coin at a time: the first run carries a year of every coin's hours.
    let coins: Vec<String> = client.query("SELECT DISTINCT coin FROM open_interest WHERE time < $1", &[&before]).await?.iter().map(|r| r.get(0)).collect();
    let width = OPEN_INTEREST.scales.len();
    let mut moved = 0;
    for coin in &coins {
        let rows = client.query("SELECT time, venue, oi FROM open_interest WHERE coin = $1 AND time < $2 AND time % 3600000 = 0 ORDER BY time", &[coin, &before]).await?;
        let mut series = Series::empty(HOUR, OPEN_INTEREST.scales);
        for r in &rows {
            let time: i64 = r.get(0);
            let venue: String = r.get(1);
            let Some(col) = crate::open_interest::OiVenue::ALL.iter().position(|v| v.id() == venue) else { continue };
            if series.time.last() != Some(&time) {
                series.push(time, &vec![f64::NAN; width]);
            }
            let at = series.len() - 1;
            series.cols[col][at] = r.get(2);
        }
        archive.add(&OPEN_INTEREST, coin, HOUR, &series)?;
        moved += client.execute("DELETE FROM open_interest WHERE coin = $1 AND time < $2", &[coin, &before]).await?;
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    if moved > 0 {
        tracing::info!(rows = moved, coins = coins.len(), "open interest past five weeks moved into the metric files");
    }
    Ok(())
}

async fn close(pool: &deadpool_postgres::Pool, archive: &Archive, source: &Source) -> anyhow::Result<()> {
    let kind = source.kind;
    // Keep the cutoff stable until the day's files, marker and DB deletion agree.
    let _history_write = if kind.name == DVOL.name || kind.name == BASIS.name {
        let Ok(write) = archive.history_write.try_lock() else { return Ok(()) };
        Some(write)
    } else {
        None
    };
    if archive.is_held(kind) {
        return Ok(());
    }
    let client = pool.get().await?;
    // The perp kinds share one table and drop nothing here: perp_metrics.rs trims it once both have the day.
    let table = source.drop.unwrap_or(if source.venues { "open_interest" } else if kind.name.starts_with("perp-") { "perp_minute" } else { "funding" });
    let mut day = match archive.closed(kind) {
        Some(end) => end,
        None => match client.query_one(&format!("SELECT MIN(time) FROM {table}"), &[]).await?.get::<_, Option<i64>>(0) {
            Some(t) => t - t.rem_euclid(DAY),
            None => return Ok(()),
        },
    };
    let now = crate::liquidations::now_ms();
    let mut closed = 0;
    while day + DAY + SETTLE_MS <= now {
        let rows = client.query(source.day, &[&day, &(day + DAY)]).await?;
        let width = kind.scales.len();
        let mut per_coin: Vec<(String, Series)> = Vec::new();
        for r in &rows {
            let coin: String = r.get(0);
            let time: i64 = r.get(1);
            if per_coin.last().is_none_or(|(c, _)| *c != coin) {
                per_coin.push((coin, Series::empty(kind.step, kind.scales)));
            }
            let series = &mut per_coin.last_mut().expect("just pushed").1;
            let row: Vec<f64> = if source.venues {
                let mut row = vec![f64::NAN; width];
                let venue: String = r.get(2);
                if let Some(i) = crate::open_interest::OiVenue::ALL.iter().position(|v| v.id() == venue) {
                    row[i] = r.get(3);
                }
                row
            } else if *r.columns()[2].type_() == tokio_postgres::types::Type::FLOAT8_ARRAY {
                r.get(2)
            } else {
                (0..width).map(|c| r.get::<_, Option<f64>>(c + 2).unwrap_or(f64::NAN)).collect()
            };
            let t = time - time.rem_euclid(kind.step);
            // Venue rows come venue by venue: a time already there takes the venue in.
            match series.time.iter().position(|&x| x == t) {
                Some(at) => {
                    for (c, v) in row.into_iter().enumerate() {
                        if v.is_finite() {
                            series.cols[c][at] = v;
                        }
                    }
                }
                None => series.push(t, &row),
            }
        }
        for (coin, mut series) in per_coin {
            if source.venues {
                let mut order: Vec<usize> = (0..series.len()).collect();
                order.sort_by_key(|&i| series.time[i]);
                series = Series { step: series.step, scales: series.scales.clone(), time: order.iter().map(|&i| series.time[i]).collect(), cols: series.cols.iter().map(|c| order.iter().map(|&i| c[i]).collect()).collect() };
            }
            archive.close_day(kind, &coin, day, &series)?;
        }
        day += DAY;
        archive.mark_closed(kind, day)?;
        closed += 1;
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    if let Some(table) = source.drop {
        client.execute(&format!("DELETE FROM {table} WHERE time < $1"), &[&day]).await?;
    }
    if closed > 0 {
        tracing::info!(kind = kind.name, days = closed, "days closed into the metric files");
    }
    Ok(())
}

/// Rows read back, folded into `step`: per column, `how` over the rows in each
/// step. Rows longer than `step` stand in the step they open.
pub fn buckets(rows: &[(i64, i64, Vec<f64>)], step: i64, width: usize, how: Fold) -> Vec<(i64, Vec<f64>)> {
    let mut s = Series::empty(1, &vec![0; width]);
    for (t, _, row) in rows {
        s.push(*t, row);
    }
    let folded = fold(&s, step, how);
    (0..folded.len()).map(|r| (folded.time[r], folded.row(r))).collect()
}

/// One column of rows read back as candles of `step`: open, high, low, close
/// and the mean, for rates and open interest.
pub fn candles(rows: &[(i64, i64, Vec<f64>)], col: usize, step: i64) -> Vec<(i64, [f64; 5])> {
    let mut out: Vec<(i64, [f64; 5])> = Vec::new();
    let mut count = 0.0;
    for (t, _, row) in rows {
        let v = row[col];
        if !v.is_finite() {
            continue;
        }
        let b = t - t.rem_euclid(step);
        match out.last_mut() {
            Some((at, c)) if *at == b => {
                c[1] = c[1].max(v);
                c[2] = c[2].min(v);
                c[3] = v;
                c[4] += v;
                count += 1.0;
            }
            _ => {
                if let Some((_, c)) = out.last_mut() {
                    c[4] /= count;
                }
                out.push((b, [v, v, v, v, v]));
                count = 1.0;
            }
        }
    }
    if let Some((_, c)) = out.last_mut() {
        c[4] /= count;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Old hourly open interest into the files and out of the table, newer rows left; needs
    /// DATABASE_URL with the schema applied. `cargo test -p tradoor-server -- --ignored`.
    #[tokio::test]
    #[ignore = "needs a Postgres at DATABASE_URL"]
    async fn old_open_interest_is_filed_then_dropped() {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let pool = deadpool_postgres::Config { url: Some(url), ..Default::default() }.create_pool(Some(deadpool_postgres::Runtime::Tokio1), tokio_postgres::NoTls).unwrap();
        let client = pool.get().await.unwrap();
        const C: &str = "ZZTEST";
        client.execute("DELETE FROM open_interest WHERE coin = $1", &[&C]).await.unwrap();
        let now = crate::liquidations::now_ms();
        let hour = |ago_days: i64| { let t = now - ago_days * DAY; t - t.rem_euclid(HOUR) };
        for (t, venue, oi) in [(hour(60), "binance-usdt", 10.0), (hour(60), "bybit-usdt", 20.0), (hour(50), "binance-usdt", 11.0), (hour(3), "binance-usdt", 12.0)] {
            client.execute("INSERT INTO open_interest (coin, venue, time, oi) VALUES ($1, $2, $3, $4)", &[&C, &venue, &t, &oi]).await.unwrap();
        }
        let dir = std::env::temp_dir().join(format!("tradoor-oi-files-{}", std::process::id()));
        let archive = Archive::new(&dir);
        file_old_open_interest(&pool, &archive).await.unwrap();

        let left: Vec<i64> = client.query("SELECT time FROM open_interest WHERE coin = $1", &[&C]).await.unwrap().iter().map(|r| r.get(0)).collect();
        client.execute("DELETE FROM open_interest WHERE coin = $1", &[&C]).await.unwrap();
        let filed = archive.read(&OPEN_INTEREST, C, 0, i64::MAX, HOUR);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(left, [hour(3)], "the recent row stays in the table");
        let at = |t: i64| filed.iter().find(|r| r.0 == t && r.1 == HOUR).map(|r| r.2.clone()).expect("filed");
        let (binance, bybit) = (0, crate::open_interest::OiVenue::ALL.iter().position(|v| *v == crate::open_interest::OiVenue::BybitUsdt).unwrap());
        assert_eq!((at(hour(60))[binance], at(hour(60))[bybit]), (10.0, 20.0));
        assert_eq!(at(hour(50))[binance], 11.0);
    }

    /// A day of perp minutes into both kinds of files, read from their own table.
    #[test]
    fn a_hold_ends_with_its_guard_even_when_the_fill_panics() {
        let dir = std::env::temp_dir().join(format!("tradoor-holding-{}", std::process::id()));
        let archive = std::sync::Arc::new(Archive::new(&dir));
        let holding = archive.hold_while(&[&VOLUME, &PERP_AVG]);
        assert!(archive.is_held(&VOLUME) && archive.is_held(&PERP_AVG));
        let fill = std::thread::spawn(move || {
            let _holding = holding;
            panic!("a fill that breaks");
        });
        assert!(fill.join().is_err());
        assert!(!archive.is_held(&VOLUME) && !archive.is_held(&PERP_AVG), "released by the unwinding");
    }

    /// I1: the server stopped at 22:00 and came back the next morning. The day it left
    /// must not be filed before the recorder has caught up its last two hours.
    #[tokio::test]
    #[ignore = "needs a Postgres at DATABASE_URL"]
    async fn a_day_is_not_closed_before_its_recorder_caught_up() {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let pool = deadpool_postgres::Config { url: Some(url), ..Default::default() }.create_pool(Some(deadpool_postgres::Runtime::Tokio1), tokio_postgres::NoTls).unwrap();
        let client = pool.get().await.unwrap();
        client.batch_execute(crate::volume::TABLE).await.unwrap();
        const C: &str = "ZZHOLD";
        client.execute("DELETE FROM volume_minute WHERE coin = $1", &[&C]).await.unwrap();
        let day = (crate::liquidations::now_ms() / DAY - 2) * DAY;
        let put = |t: i64| {
            let client = &client;
            async move {
                let row = vec![1.0; 12];
                client.execute("INSERT INTO volume_minute (coin, time, base, quote) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING", &[&C, &t, &row, &row]).await.unwrap();
            }
        };
        // Recorded until 22:00, then the server was away.
        put(day + 21 * HOUR).await;
        let dir = std::env::temp_dir().join(format!("tradoor-hold-files-{}", std::process::id()));
        let archive = Archive::new(&dir);
        archive.mark_closed(&VOLUME, day).unwrap();
        let source = SOURCES.iter().find(|s| s.kind.name == VOLUME.name).unwrap();
        // Started again: the recorder holds the kind until it has caught up.
        archive.hold(&VOLUME);
        close(&pool, &archive, source).await.unwrap();
        assert_eq!(archive.closed(&VOLUME), Some(day), "held: the day stays open");
        // The catch-up writes the minutes it was away for, then lets the day close.
        put(day + 23 * HOUR).await;
        archive.release(&VOLUME);
        close(&pool, &archive, source).await.unwrap();
        let filed: Vec<i64> = archive.read(&VOLUME, C, day, day + DAY, MINUTE).iter().map(|r| r.0).collect();
        let left: i64 = client.query_one("SELECT count(*) FROM volume_minute WHERE coin = $1", &[&C]).await.unwrap().get(0);
        client.execute("DELETE FROM volume_minute WHERE coin = $1", &[&C]).await.unwrap();
        let closed = archive.closed(&VOLUME);
        std::fs::remove_dir_all(&dir).ok();
        assert!(closed.unwrap() > day, "released: the day is closed");
        assert_eq!(filed, [day + 21 * HOUR, day + 23 * HOUR], "the hour caught up is in the file");
        assert_eq!(left, 0);
    }

    #[tokio::test]
    #[ignore = "needs a Postgres at DATABASE_URL"]
    async fn a_perp_day_is_filed_as_averages_and_lasts() {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let pool = deadpool_postgres::Config { url: Some(url), ..Default::default() }.create_pool(Some(deadpool_postgres::Runtime::Tokio1), tokio_postgres::NoTls).unwrap();
        let client = pool.get().await.unwrap();
        client.batch_execute(crate::perp_metrics::TABLE).await.unwrap();
        const C: &str = "ZZPDAY";
        client.execute("DELETE FROM perp_minute WHERE coin = $1", &[&C]).await.unwrap();
        let day = (crate::liquidations::now_ms() / DAY - 3) * DAY;
        let eight = |v: f64| vec![v; 8];
        for (i, p) in [0.1, 0.3].into_iter().enumerate() {
            client
                .execute(
                    "INSERT INTO perp_minute (coin, time, premium_avg, premium_last, funding_avg, funding_last, index_last, samples) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                    &[&C, &(day + i as i64 * MINUTE), &eight(p), &eight(p + 1.0), &eight(0.001), &eight(0.002), &eight(100.0), &eight(4.0)],
                )
                .await
                .unwrap();
        }
        let dir = std::env::temp_dir().join(format!("tradoor-perp-files-{}", std::process::id()));
        let archive = Archive::new(&dir);
        for source in SOURCES.iter().filter(|s| s.kind.name.starts_with("perp-")) {
            close(&pool, &archive, source).await.unwrap();
        }
        let left: i64 = client.query_one("SELECT count(*) FROM perp_minute WHERE coin = $1", &[&C]).await.unwrap().get(0);
        client.execute("DELETE FROM perp_minute WHERE coin = $1", &[&C]).await.unwrap();
        let avg = archive.read(&PERP_AVG, C, day, day + DAY, HOUR);
        let last = archive.read(&PERP_LAST, C, day, day + DAY, HOUR);
        let closed = (archive.closed(&PERP_AVG), archive.closed(&PERP_LAST));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(left, 2, "the table is trimmed by perp_metrics.rs, not here");
        let hour = |rows: &[(i64, i64, Vec<f64>)]| rows.iter().find(|r| r.1 == HOUR).map(|r| r.2.clone()).expect("an hour filed");
        assert!((hour(&avg)[0] - 0.2).abs() < 1e-6 && (hour(&avg)[8] - 0.001).abs() < 1e-8, "averages averaged: {:?}", hour(&avg));
        assert!((hour(&last)[0] - 1.3).abs() < 1e-6 && (hour(&last)[16] - 100.0).abs() < 1e-6, "lasts kept: {:?}", hour(&last));
        assert!(closed.0.is_some_and(|c| c > day) && closed.1.is_some_and(|c| c > day));
    }

    #[test]
    fn a_history_filled_in_whole_is_marked_per_coin_and_step() {
        let dir = std::env::temp_dir().join(format!("tradoor-archive-filled-{}", std::process::id()));
        let archive = Archive::new(&dir);
        assert!(!archive.filled(&VOLUME, "BTC", HOUR));
        archive.mark_filled(&VOLUME, "BTC", HOUR).unwrap();
        assert!(archive.filled(&VOLUME, "BTC", HOUR));
        assert!(!archive.filled(&VOLUME, "BTC", MINUTE) && !archive.filled(&VOLUME, "ETH", HOUR), "a stopped minute fill is done again");
        assert!(archive.since(&VOLUME, "BTC").is_none(), "the marker is not a file of rows");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Files written before a venue was added are fifteen columns wide: what is there stays,
    /// and the new venue's history goes in beside it, in the hours and the days.
    #[test]
    fn an_older_file_takes_a_new_venue() {
        let dir = std::env::temp_dir().join(format!("tradoor-widen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = Archive::new(&dir);
        let old = Kind { name: OPEN_INTEREST.name, step: HOUR, scales: &[4; 15], fold: Fold::Last };
        let (wide, gate, day) = (OPEN_INTEREST.scales.len(), 15, 20 * DAY);
        let mut kept = Series::empty(HOUR, old.scales);
        for h in 0..24 {
            let mut row: Vec<f64> = (0..15).map(|c| (h * 100 + c) as f64).collect();
            row[5] = f64::NAN;
            kept.push(day + h * HOUR, &row);
        }
        a.close_day(&old, "BTC", day, &kept).unwrap();

        let mut row = vec![f64::NAN; wide];
        let mut history = Series::empty(HOUR, OPEN_INTEREST.scales);
        for h in -24..24 {
            row[gate] = 1_000.0 + h as f64;
            history.push(day + h * HOUR, &row);
        }
        a.add(&OPEN_INTEREST, "BTC", HOUR, &history).unwrap();

        let hours = a.read(&OPEN_INTEREST, "BTC", 0, 30 * DAY, HOUR);
        assert_eq!(hours.len(), 48);
        for (t, _, row) in &hours {
            let h = (t - day) / HOUR;
            assert_eq!((row.len(), row[gate]), (wide, 1_000.0 + h as f64));
            for (c, v) in row[..15].iter().enumerate() {
                let was = if h < 0 || c == 5 { f64::NAN } else { (h * 100 + c as i64) as f64 };
                assert!(*v == was || v.is_nan() && was.is_nan(), "hour {h}, column {c}: {v}, not {was}");
            }
        }
        let days = a.read(&OPEN_INTEREST, "BTC", 0, 30 * DAY, DAY);
        assert_eq!(days.iter().map(|d| (d.0, d.2[0], d.2[gate])).skip(1).collect::<Vec<_>>(), [(day, 2300.0, 1023.0)]);
        assert_eq!(days[0].2[gate], 999.0);
        // The next day recorded, sixteen wide, goes over a file as it was.
        let mut next = Series::empty(HOUR, OPEN_INTEREST.scales);
        next.push(day + DAY, &vec![7.0; wide]);
        a.close_day(&OPEN_INTEREST, "BTC", day + DAY, &next).unwrap();
        assert_eq!(a.read(&OPEN_INTEREST, "BTC", day, 30 * DAY, HOUR).len(), 25);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn periods_are_days_months_and_years() {
        // 2026-12-08 10:41 UTC.
        let t = 1_796_726_460_000;
        assert_eq!(period(MINUTE, t), ("2026-12-08".into(), 1_796_688_000_000, 1_796_774_400_000));
        assert_eq!(period(HOUR, t).0, "2026-12");
        assert_eq!(period(HOUR, t).2, days_from_civil(2027, 1, 1) * DAY);
        assert_eq!(period(DAY, t).0, "2026");
        assert_eq!(civil(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert_eq!([step_name(MINUTE), step_name(5 * MINUTE), step_name(HOUR), step_name(DAY)], ["1m", "5m", "1h", "1d"]);
    }

    #[test]
    fn folding_sums_averages_or_keeps_the_last() {
        let mut s = Series::empty(MINUTE, &[2]);
        s.push(0, &[1.0]);
        s.push(MINUTE, &[f64::NAN]);
        s.push(2 * MINUTE, &[3.0]);
        s.push(HOUR, &[5.0]);
        assert_eq!(fold(&s, HOUR, Fold::Sum).cols[0], [4.0, 5.0]);
        assert_eq!(fold(&s, HOUR, Fold::Mean).cols[0], [2.0, 5.0]);
        assert_eq!(fold(&s, HOUR, Fold::Last).cols[0], [3.0, 5.0]);
    }

    #[test]
    fn closed_days_roll_up_and_older_history_fills_in_behind_them() {
        let dir = std::env::temp_dir().join(format!("tradoor-archive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = Archive::new(&dir);
        let day = 20 * DAY;
        // A backfilled day before the recording, and hours that the recording will overwrite.
        let mut old = Series::empty(DAY, LIQUIDATIONS.scales);
        old.push(19 * DAY, &[10.0, 20.0, 1000.0, 2000.0]);
        a.put(&LIQUIDATIONS, "BTC", DAY, &old, false).unwrap();
        let mut hours = Series::empty(HOUR, LIQUIDATIONS.scales);
        hours.push(day, &[99.0, 99.0, 99.0, 99.0]);
        a.put(&LIQUIDATIONS, "BTC", HOUR, &hours, false).unwrap();

        let mut minutes = Series::empty(MINUTE, LIQUIDATIONS.scales);
        minutes.push(day + MINUTE, &[1.0, 0.0, 100.0, 0.0]);
        minutes.push(day + 2 * MINUTE, &[0.5, 2.0, 50.0, 200.0]);
        a.close_day(&LIQUIDATIONS, "BTC", day, &minutes).unwrap();
        assert_eq!(a.closed(&LIQUIDATIONS), None);
        a.mark_closed(&LIQUIDATIONS, day + DAY).unwrap();
        assert_eq!(a.closed(&LIQUIDATIONS), Some(day + DAY));
        // An hourly kind's day goes into its month file beside the days already there.
        let mut f = Series::empty(HOUR, FUNDING.scales);
        f.push(day + HOUR, &[0.01]);
        a.close_day(&FUNDING, "BTC", day, &f).unwrap();
        let mut f = Series::empty(HOUR, FUNDING.scales);
        f.push(day + DAY + HOUR, &[0.02]);
        a.close_day(&FUNDING, "BTC", day + DAY, &f).unwrap();
        assert_eq!(a.read(&FUNDING, "BTC", 0, 30 * DAY, HOUR).iter().map(|r| r.2[0]).collect::<Vec<_>>(), [0.01, 0.02]);

        // Hours: the recorded hour replaced the kept one; the backfilled day stands before it.
        let read = a.read(&LIQUIDATIONS, "BTC", 0, 30 * DAY, HOUR);
        assert_eq!(read.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), [(19 * DAY, DAY), (day, HOUR)]);
        assert_eq!(read[1].2, [1.5, 2.0, 150.0, 200.0]);
        // Minutes where recorded; the day before them from its day file.
        let read = a.read(&LIQUIDATIONS, "BTC", 0, 30 * DAY, MINUTE);
        assert_eq!(read.iter().map(|r| r.0).collect::<Vec<_>>(), [19 * DAY, day + MINUTE, day + 2 * MINUTE]);
        assert_eq!(buckets(&read, DAY, 4, Fold::Sum), [(19 * DAY, vec![10.0, 20.0, 1000.0, 2000.0]), (day, vec![1.5, 2.0, 150.0, 200.0])]);
        assert_eq!(a.since(&LIQUIDATIONS, "BTC"), Some(19 * DAY));
        let rows = [(0, HOUR, vec![2.0]), (HOUR, HOUR, vec![f64::NAN]), (2 * HOUR, HOUR, vec![4.0]), (DAY, DAY, vec![1.0])];
        assert_eq!(candles(&rows, 0, DAY), [(0, [2.0, 4.0, 2.0, 4.0, 3.0]), (DAY, [1.0, 1.0, 1.0, 1.0, 1.0])]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
