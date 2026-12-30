// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::Context;
use tradoor_codec::Series;

use super::{Archive, CVD, DAY, MINUTE, SETTLE_MS, civil, days_from_civil};

impl Archive {
    pub(crate) async fn cvd_closed(&self) -> anyhow::Result<Option<i64>> {
        match tokio::fs::read_to_string(self.marker(&CVD)).await {
            Ok(text) => {
                let end: i64 = text.trim().parse()?;
                anyhow::ensure!(
                    end >= 0 && end % DAY == 0,
                    "invalid CVD archive cutoff {end}"
                );
                Ok(Some(end))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Keep a file and newly created parent directories durable before the
    /// corresponding database rows can be dropped.
    fn write_cvd_file(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
        let parent = path.parent().expect("CVD files have a parent");
        let mut existing = parent;
        while !existing.exists() {
            existing = existing
                .parent()
                .expect("CVD files have an existing ancestor");
        }
        std::fs::create_dir_all(parent)?;
        let tmp = path.with_extension("tmp");
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(tmp, path)?;
        for dir in parent.ancestors() {
            std::fs::File::open(dir)?.sync_all()?;
            if dir == existing {
                break;
            }
        }
        Ok(())
    }

    fn cvd_path(&self, coin: &str, day: i64) -> PathBuf {
        let (y, m, d) = civil(day.div_euclid(DAY));
        self.path(&CVD, coin, MINUTE, &format!("{y:04}-{m:02}-{d:02}"))
    }

    fn read_cvd_day(&self, coin: &str, day: i64) -> anyhow::Result<Option<Series>> {
        let path = self.cvd_path(coin, day);
        match std::fs::File::open(&path) {
            Ok(file) => {
                let rows = Series::decode_gz_bounded(
                    file,
                    (DAY / MINUTE) as usize,
                    crate::cvd::WIDTH as u8,
                )
                .with_context(|| format!("reading CVD minutes from {}", path.display()))?;
                anyhow::ensure!(
                    rows.step == MINUTE
                        && rows.cols.len() == crate::cvd::WIDTH
                        && rows
                            .time
                            .iter()
                            .all(|&t| t >= day && t - day < DAY && t % MINUTE == 0),
                    "invalid CVD minute file {}",
                    path.display()
                );
                Ok(Some(rows))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Stream one archived day at a time. Even a full-day request only uses
    /// minutes, since the coverage depends on which venues coexisted in them.
    pub(crate) fn visit_cvd_minutes(
        &self,
        coin: &str,
        from: i64,
        to: i64,
        closed: i64,
        mut visit: impl FnMut(&Series, std::ops::Range<usize>),
    ) -> anyhow::Result<Option<i64>> {
        let dir = match std::fs::read_dir(self.dir(&CVD, coin, MINUTE)) {
            Ok(dir) => dir,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let last_year = civil(closed / DAY).0;
        let first = dir
            .filter_map(|entry| {
                let file = entry.ok()?.file_name();
                let mut date = file.to_str()?.strip_suffix(".tds.gz")?.split('-');
                let (y, m, d) = (
                    date.next()?.parse::<i64>().ok()?,
                    date.next()?.parse::<i64>().ok()?,
                    date.next()?.parse::<i64>().ok()?,
                );
                if date.next().is_some()
                    || !(1970..=last_year).contains(&y)
                    || !(1..=12).contains(&m)
                    || !(1..=31).contains(&d)
                {
                    return None;
                }
                let day = days_from_civil(y, m, d).checked_mul(DAY)?;
                (day < closed).then_some(day)
            })
            .min();
        let Some(first) = first else { return Ok(None) };
        let to = to.min(closed);
        let mut visit_range = |rows: &Series| {
            let a = rows.time.partition_point(|&t| t < from);
            let b = rows.time.partition_point(|&t| t < to);
            if a < b {
                visit(rows, a..b);
            }
        };
        let mut since = None;
        if let Some(rows) = self.read_cvd_day(coin, first)? {
            since = rows.time.first().copied();
            visit_range(&rows);
        }
        let mut day = (from.max(0).div_euclid(DAY) * DAY).max(first + DAY);
        while day < to {
            if let Some(rows) = self.read_cvd_day(coin, day)? {
                since = since.or_else(|| rows.time.first().copied());
                visit_range(&rows);
            }
            day += DAY;
        }
        Ok(since)
    }
}

pub(crate) async fn close_cvd(
    pool: &deadpool_postgres::Pool,
    archive: &Archive,
    now: i64,
) -> anyhow::Result<()> {
    if archive.is_held(&CVD) {
        return Ok(());
    }
    let client = pool.get().await?;
    let Some(imported_until) = crate::cvd::imported_until(&client).await? else {
        return Ok(());
    };
    // The overlap is still eligible for updates. Every earlier minute has been
    // imported successfully, including after a failure in a running process.
    let seal_before = (imported_until - crate::cvd::REPLAY_MS)
        .min(now - SETTLE_MS)
        .div_euclid(DAY)
        * DAY;
    let old = archive.cvd_closed().await?;
    let mut cursor = old.unwrap_or(0);
    while cursor < seal_before {
        let Some(first) = client
            .query_one(
                "SELECT MIN(time) FROM cvd_minute WHERE time >= $1 AND time < $2",
                &[&cursor, &seal_before],
            )
            .await?
            .get::<_, Option<i64>>(0)
        else {
            break;
        };
        let day = first.div_euclid(DAY) * DAY;
        let rows = client
            .query(crate::cvd::DAY_QUERY, &[&day, &(day + DAY)])
            .await?;
        for rows in rows.chunk_by(|a, b| a.get::<_, &str>(0) == b.get::<_, &str>(0)) {
            let path = archive.cvd_path(rows[0].get(0), day);
            let mut series = Series::empty(MINUTE, CVD.scales);
            for row in rows {
                let values = crate::cvd::stored_row(row.get(2), row.get(3))
                    .with_context(|| format!("invalid CVD arrays for {}", path.display()))?;
                series.push(row.get(1), &values);
            }
            tokio::task::spawn_blocking(move || {
                Archive::write_cvd_file(&path, &series.encode_gz()?)
            })
            .await??;
        }
        cursor = day + DAY;
    }
    if seal_before > old.unwrap_or(0) {
        let _publication = archive.cvd_publication.write().await;
        let path = archive.marker(&CVD);
        tokio::task::spawn_blocking(move || {
            Archive::write_cvd_file(&path, seal_before.to_string().as_bytes())
        })
        .await??;
    }
    // Includes leftovers if the process stopped after publishing the marker.
    if let Some(end) = old
        .into_iter()
        .chain((seal_before > 0).then_some(seal_before))
        .max()
    {
        client
            .execute("DELETE FROM cvd_minute WHERE time < $1", &[&end])
            .await?;
    }
    Ok(())
}
