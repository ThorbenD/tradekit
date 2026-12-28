//! BTC inverse quarterly futures basis, weighted by USD open interest.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::Duration,
};

use axum::{
    Json,
    extract::{Query, State},
};
use serde::Deserialize;
use serde_json::{Value, json};
use tradoor_codec::series::Series;

use crate::{
    api::{ApiError, ApiResult, AppState},
    archive::{self, BASIS, DAY, HOUR, MINUTE},
    liquidations::now_ms,
    open_interest::{self as oi, Http},
    vol_index::{HISTORY_READS, HistoryCache, Params, floor, next_minute},
};

const BINANCE: &str = "https://dapi.binance.com";
const OKX_FAMILY: &str = "instType=FUTURES&instFamily=BTC-USD";
const TENORS: [&str; 2] = ["front", "next"];
const ROLL: i64 = 7 * DAY;
const BINANCE_OI_AGE: i64 = 5 * MINUTE;

pub(crate) const TABLE: &str = "CREATE TABLE IF NOT EXISTS basis_minute (
    coin text NOT NULL, venue text NOT NULL, tenor text NOT NULL, time bigint NOT NULL,
    mark float8 NOT NULL, index float8 NOT NULL, expiry bigint NOT NULL, oi_usd float8 NOT NULL,
    annual float8 NOT NULL, PRIMARY KEY (coin, venue, tenor, time)
);
CREATE INDEX IF NOT EXISTS basis_minute_time ON basis_minute (time)";

pub const DAY_QUERY: &str = "SELECT coin || '-' || tenor AS series, time,
    ROUND((SUM(annual * oi_usd) / SUM(oi_usd))::numeric, 4)::float8, COUNT(*)::float8, 0::float8
    FROM basis_minute WHERE time >= $1 AND time < $2 GROUP BY coin, tenor, time ORDER BY series, time";

pub fn annualised(mark: f64, index: f64, now_ms: i64, expiry_ms: i64) -> Option<f64> {
    let remaining = expiry_ms.checked_sub(now_ms)?;
    if remaining <= 0 || !mark.is_finite() || !index.is_finite() || index <= 0.0 {
        return None;
    }
    let value = (mark - index) / index * (36_500.0 * DAY as f64 / remaining as f64);
    value.is_finite().then_some(value)
}

pub fn tenors(expiries: &[i64], now_ms: i64) -> (Option<i64>, Option<i64>) {
    let Some(cutoff) = now_ms.checked_add(ROLL) else {
        return (None, None);
    };
    let front = expiries.iter().copied().filter(|&t| t >= cutoff).min();
    let next = front.and_then(|front| expiries.iter().copied().filter(|&t| t > front).min());
    (front, next)
}

#[derive(Clone, Copy)]
enum Venue {
    Binance,
    Deribit,
    Okx,
}

impl Venue {
    fn id(self) -> &'static str {
        match self {
            Self::Binance => "binance-usd",
            Self::Deribit => "deribit-usd",
            Self::Okx => "okx-usd",
        }
    }

    fn instruments(self) -> String {
        match self {
            Self::Binance => format!("{BINANCE}/dapi/v1/exchangeInfo"),
            Self::Deribit => format!(
                "{}/api/v2/public/get_instruments?currency=BTC&kind=future",
                oi::DERIBIT
            ),
            Self::Okx => format!("{}/api/v5/public/instruments?{OKX_FAMILY}", oi::OKX),
        }
    }
}

struct Contract {
    id: String,
    expiry: i64,
    multiplier: f64,
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
}

fn integer(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}

fn quarter_end(year: i64, month: i64) -> i64 {
    let (year, month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let last = archive::days_from_civil(year, month, 1) - 1;
    // 1970-01-02 was a Friday. Quarterly inverse futures settle at 08:00 UTC.
    (last - (last - 1).rem_euclid(7)) * DAY + 8 * HOUR
}

fn is_quarter(expiry: i64) -> bool {
    let (year, month, _) = archive::civil(expiry.div_euclid(DAY));
    month % 3 == 0 && expiry == quarter_end(year, month)
}

fn contracts(venue: Venue, data: &Value) -> Vec<Contract> {
    let items = match venue {
        Venue::Binance => data.as_array(),
        Venue::Deribit => data["result"].as_array(),
        Venue::Okx => data["data"].as_array(),
    };
    items
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let (id, expiry, multiplier) = match venue {
                Venue::Binance
                    if row["pair"] == "BTCUSD"
                        && row["contractStatus"] == "TRADING"
                        && matches!(
                            row["contractType"].as_str(),
                            Some("CURRENT_QUARTER" | "NEXT_QUARTER")
                        ) =>
                {
                    (
                        row["symbol"].as_str()?,
                        integer(&row["deliveryDate"])?,
                        number(&row["contractSize"])?,
                    )
                }
                Venue::Deribit
                    if row["settlement_period"] == "month"
                        && row["instrument_type"] == "reversed" =>
                {
                    let expiry = integer(&row["expiration_timestamp"])?;
                    if !is_quarter(expiry) {
                        return None;
                    }
                    (row["instrument_name"].as_str()?, expiry, 1.0)
                }
                Venue::Okx
                    if row["state"] == "live"
                        && row["instFamily"] == "BTC-USD"
                        && row["alias"].as_str()?.ends_with("quarter") =>
                {
                    (row["instId"].as_str()?, integer(&row["expTime"])?, 1.0)
                }
                _ => return None,
            };
            Some(Contract {
                id: id.into(),
                expiry,
                multiplier,
            })
        })
        .collect()
}

fn fresh(v: &Value, minute: i64, lag: i64) -> bool {
    integer(v).is_some_and(|t| (minute - lag..minute + MINUTE).contains(&t))
}

fn binance_prices(v: &Value, contract: &Contract, t: i64) -> Option<(f64, f64)> {
    let row = v
        .as_array()?
        .iter()
        .find(|r| r["symbol"] == contract.id && fresh(&r["time"], t, 0))?;
    Some((number(&row["markPrice"])?, number(&row["indexPrice"])?))
}

fn binance_oi(v: &Value, contract: &Contract, t: i64) -> Option<(i64, f64)> {
    (v["symbol"] == contract.id && fresh(&v["time"], t, BINANCE_OI_AGE)).then_some(())?;
    Some((
        integer(&v["time"])?,
        number(&v["openInterest"])? * contract.multiplier,
    ))
}

fn deribit_reading(v: &Value, contract: &Contract, t: i64) -> Option<(f64, f64, f64)> {
    let row = &v["result"];
    (row["instrument_name"] == contract.id
        && row["state"] == "open"
        && fresh(&row["timestamp"], t, 0))
    .then_some(())?;
    // Deribit's inverse futures OI is already in USD.
    Some((
        number(&row["mark_price"])?,
        number(&row["index_price"])?,
        number(&row["open_interest"])?,
    ))
}

fn okx_row<'a>(v: &'a Value, instrument: &str, t: i64) -> Option<&'a Value> {
    (v["code"] == "0").then_some(())?;
    v["data"]
        .as_array()?
        .iter()
        .find(|r| r["instId"] == instrument && fresh(&r["ts"], t, 0))
}

fn okx_reading(
    mark: &Value,
    index: &Value,
    oi: &Value,
    c: &Contract,
    t: i64,
) -> Option<(f64, f64, f64)> {
    Some((
        number(&okx_row(mark, &c.id, t)?["markPx"])?,
        number(&okx_row(index, "BTC-USD", t)?["idxPx"])?,
        number(&okx_row(oi, &c.id, t)?["oiUsd"])?,
    ))
}

async fn get(http: &Http, url: &str) -> anyhow::Result<Value> {
    http.get(url).await.map_err(anyhow::Error::msg)
}

struct Poller {
    venue: Venue,
    contracts: Vec<Contract>,
    refresh_after: i64,
    interest: HashMap<String, (i64, f64)>,
    refresh_oi_after: i64,
}

impl Poller {
    async fn read(&mut self, http: &Http, t: i64) -> anyhow::Result<Vec<Reading>> {
        if t >= self.refresh_after {
            self.refresh_after = t + 5 * MINUTE;
            let body = get(http, &self.venue.instruments()).await?;
            let rows = if matches!(self.venue, Venue::Binance) {
                &body["symbols"]
            } else {
                &body
            };
            let contracts = contracts(self.venue, rows);
            if contracts.is_empty() {
                anyhow::bail!("no BTC quarterly instruments returned");
            }
            self.contracts = contracts;
            self.refresh_after = t + HOUR;
        }
        let expiries: Vec<_> = self.contracts.iter().map(|c| c.expiry).collect();
        let (front, next) = tenors(&expiries, t);
        let selected = TENORS
            .into_iter()
            .zip([front, next])
            .filter_map(|(tenor, expiry)| {
                let expiry = expiry?;
                Some((tenor, self.contracts.iter().find(|c| c.expiry == expiry)?))
            })
            .collect::<Vec<_>>();
        if selected.is_empty() {
            return Ok(Vec::new());
        }

        let mut rows = Vec::new();
        match self.venue {
            Venue::Binance => {
                let mark = get(http, &format!("{BINANCE}/dapi/v1/premiumIndex")).await?;
                if t >= self.refresh_oi_after {
                    self.refresh_oi_after = t + 2 * MINUTE;
                    self.interest.clear();
                    for &(_, c) in &selected {
                        let url = format!("{BINANCE}/dapi/v1/openInterest?symbol={}", c.id);
                        match get(http, &url).await {
                            Ok(body) => {
                                if let Some(oi) = binance_oi(&body, c, t) {
                                    self.interest.insert(c.id.clone(), oi);
                                }
                            }
                            Err(error) => {
                                tracing::warn!(symbol = %c.id, %error, "reading Binance quarterly open interest")
                            }
                        }
                    }
                }
                for (tenor, c) in selected {
                    if let Some(((mark, index), &(oi_time, oi))) =
                        binance_prices(&mark, c, t).zip(self.interest.get(&c.id))
                        && oi_time >= t - BINANCE_OI_AGE
                    {
                        rows.push(Reading {
                            tenor,
                            expiry: c.expiry,
                            mark,
                            index,
                            oi,
                        });
                    }
                }
            }
            Venue::Deribit => {
                for (tenor, c) in selected {
                    let url = format!(
                        "{}/api/v2/public/ticker?instrument_name={}",
                        oi::DERIBIT,
                        c.id
                    );
                    match get(http, &url).await {
                        Ok(body) => {
                            if let Some((mark, index, oi)) = deribit_reading(&body, c, t) {
                                rows.push(Reading {
                                    tenor,
                                    expiry: c.expiry,
                                    mark,
                                    index,
                                    oi,
                                });
                            }
                        }
                        Err(error) => {
                            tracing::warn!(symbol = %c.id, %error, "reading Deribit quarterly ticker")
                        }
                    }
                }
            }
            Venue::Okx => {
                let marks = format!("{}/api/v5/public/mark-price?{OKX_FAMILY}", oi::OKX);
                let index = format!("{}/api/v5/market/index-tickers?instId=BTC-USD", oi::OKX);
                let interest = format!("{}/api/v5/public/open-interest?{OKX_FAMILY}", oi::OKX);
                let (marks, index, interest) =
                    tokio::try_join!(get(http, &marks), get(http, &index), get(http, &interest))?;
                for (tenor, c) in selected {
                    if let Some((mark, index, oi)) = okx_reading(&marks, &index, &interest, c, t) {
                        rows.push(Reading {
                            tenor,
                            expiry: c.expiry,
                            mark,
                            index,
                            oi,
                        });
                    }
                }
            }
        }
        Ok(rows)
    }
}

struct Reading {
    tenor: &'static str,
    expiry: i64,
    mark: f64,
    index: f64,
    oi: f64,
}

async fn write(
    pool: &deadpool_postgres::Pool,
    venue: Venue,
    time: i64,
    rows: Vec<Reading>,
) -> anyhow::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut client = pool.get().await?;
    let tx = client.transaction().await?;
    for r in rows {
        if let Some(annual) =
            annualised(r.mark, r.index, time, r.expiry).filter(|v| (v * r.oi).is_finite())
        {
            tx.execute("INSERT INTO basis_minute (coin, venue, tenor, time, mark, index, expiry, oi_usd, annual)
                VALUES ('BTC', $1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
                &[&venue.id(), &r.tenor, &time, &r.mark, &r.index, &r.expiry, &r.oi, &annual]).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

type Prices = BTreeMap<i64, f64>;
type History = [BTreeMap<i64, [f64; 3]>; 2];

fn quarters(from: i64, to: i64) -> Vec<i64> {
    let (year, _, _) = archive::civil(from.div_euclid(DAY));
    let (last, _, _) = archive::civil(to.div_euclid(DAY));
    (year..=last + 1)
        .flat_map(|year| [3, 6, 9, 12].map(|month| quarter_end(year, month)))
        .filter(|&t| t > from)
        .collect()
}

async fn history_get(http: &Http, url: &str) -> anyhow::Result<Value> {
    tokio::time::sleep(Duration::from_millis(250)).await;
    match get(http, url).await {
        Ok(body) => Ok(body),
        Err(_) => {
            tokio::time::sleep(Duration::from_secs(5)).await;
            get(http, url).await
        }
    }
}

fn close_prices(rows: &[Value], from: i64, to: i64, confirmed: bool) -> Prices {
    rows.iter()
        .filter_map(|row| {
            let t = integer(&row[0])?;
            (from <= t && t < to && t % HOUR == 0 && (!confirmed || row[5] == "1"))
                .then_some((t, number(&row[4])?))
        })
        .collect()
}

async fn binance_history(
    http: &Http,
    from: i64,
    to: i64,
    history: &mut History,
) -> anyhow::Result<()> {
    let expiries = quarters(from, to);
    for start in (from..to).step_by((14 * DAY) as usize) {
        let end = (start + 14 * DAY).min(to);
        let params = format!(
            "pair=BTCUSD&interval=1h&limit=336&startTime={start}&endTime={}",
            end - 1
        );
        let index = history_get(
            http,
            &format!("{BINANCE}/dapi/v1/indexPriceKlines?{params}"),
        )
        .await?;
        let index = close_prices(
            index
                .as_array()
                .ok_or_else(|| anyhow::anyhow!("Binance index history is not an array"))?,
            start,
            end,
            false,
        );
        for (nth, kind) in ["CURRENT_QUARTER", "NEXT_QUARTER"].into_iter().enumerate() {
            let body = history_get(
                http,
                &format!("{BINANCE}/dapi/v1/continuousKlines?{params}&contractType={kind}"),
            )
            .await?;
            let rows = body
                .as_array()
                .ok_or_else(|| anyhow::anyhow!("Binance quarterly history is not an array"))?;
            for (t, price) in close_prices(rows, start, end, false) {
                let sampled = t + HOUR - 1;
                let Some(expiry) = expiries.iter().copied().filter(|&e| e > sampled).nth(nth)
                else {
                    continue;
                };
                let (front, next) = tenors(&expiries, sampled);
                if let Some(i) = [front, next].iter().position(|&e| e == Some(expiry))
                    && let Some(value) = index
                        .get(&t)
                        .and_then(|&idx| annualised(price, idx, sampled, expiry))
                {
                    history[i].insert(t, [value, 1.0, 1.0]);
                }
            }
        }
    }
    Ok(())
}

async fn okx_prices(
    http: &Http,
    instrument: &str,
    path: &str,
    from: i64,
    to: i64,
) -> anyhow::Result<Prices> {
    let mut prices = Prices::new();
    let mut end = to;
    while end > from {
        let url = format!(
            "{}/api/v5/market/history-{path}-candles?instId={instrument}&bar=1H&limit=100&after={end}",
            oi::OKX
        );
        let body = history_get(http, &url).await?;
        if body["code"] == "51001" {
            break;
        } // Dated contract outside available history.
        anyhow::ensure!(body["code"] == "0", "OKX {path} history: {}", body["msg"]);
        let rows = body["data"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("OKX {path} history is not an array"))?;
        let Some(oldest) = rows.iter().filter_map(|row| integer(&row[0])).min() else {
            break;
        };
        anyhow::ensure!(oldest < end, "OKX {path} cursor did not move backwards");
        prices.extend(close_prices(rows, from, end, true));
        end = oldest;
    }
    Ok(prices)
}

async fn okx_history(http: &Http, from: i64, to: i64, history: &mut History) -> anyhow::Result<()> {
    let expiries = quarters(from, to);
    let index = okx_prices(http, "BTC-USD", "index", from, to).await?;
    // At most the two usual tenors and one extra quarter during the early roll.
    let wanted = (from..to)
        .step_by(HOUR as usize)
        .flat_map(|t| {
            let (front, next) = tenors(&expiries, t + HOUR - 1);
            [front, next].into_iter().flatten()
        })
        .collect::<std::collections::BTreeSet<_>>();
    for expiry in wanted {
        let (year, month, day) = archive::civil(expiry / DAY);
        let instrument = format!("BTC-USD-{:02}{month:02}{day:02}", year % 100);
        for (t, mark) in okx_prices(http, &instrument, "mark-price", from, to.min(expiry)).await? {
            let sampled = t + HOUR - 1;
            let (front, next) = tenors(&expiries, sampled);
            if let Some(i) = [front, next].iter().position(|&e| e == Some(expiry))
                && let Some(value) = index
                    .get(&t)
                    .and_then(|&idx| annualised(mark, idx, sampled, expiry))
            {
                history[i].insert(t, [value, 1.0, 2.0]);
            }
        }
    }
    Ok(())
}

async fn fill(
    pool: &deadpool_postgres::Pool,
    http: &Http,
    archive: &archive::Archive,
    today: i64,
) -> anyhow::Result<()> {
    let names = TENORS.map(|tenor| format!("BTC-{tenor}"));
    if names.iter().all(|name| archive.filled(&BASIS, name, HOUR)) {
        return Ok(());
    }
    let first: Option<i64> = pool
        .get()
        .await?
        .query_one("SELECT MIN(time) FROM basis_minute", &[])
        .await?
        .get(0);
    let to = first.map_or(today, |t| floor(t, DAY).min(today));
    let from = to - 180 * DAY;
    tokio::time::sleep(archive::HISTORY_WAIT).await;
    let _lane = archive::HISTORY_LANE.lock().await;
    let mut history = History::default();
    binance_history(http, from, to, &mut history).await?;
    // The venues do not publish matching contract OI throughout this period.
    // Use one venue per historical hour, preferring actual OKX mark prices.
    if let Err(error) = okx_history(http, to - 30 * DAY, to, &mut history).await {
        tracing::warn!(%error, "backfilling OKX mark prices; using Binance futures closes where available");
    }
    for (name, rows) in names.into_iter().zip(history) {
        anyhow::ensure!(
            !rows.is_empty(),
            "no quarterly history available for {name}"
        );
        let mut series = Series::empty(HOUR, BASIS.scales);
        for (t, row) in rows {
            series.push(t, &row);
        }
        archive.add(&BASIS, &name, HOUR, &series)?;
        archive.mark_filled(&BASIS, &name, HOUR)?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct BasisParams {
    coin: String,
    step: i64,
    from: i64,
    to: Option<i64>,
    tenor: Option<String>,
}

static ANSWERS: HistoryCache = HistoryCache::new();

pub async fn candles(
    State(state): State<AppState>,
    Query(p): Query<BasisParams>,
) -> ApiResult<Json<Value>> {
    if p.coin != "BTC" {
        return Err(ApiError::not_found(
            "quarterly futures basis is kept for BTC",
        ));
    }
    let tenor = p.tenor.as_deref().unwrap_or("front");
    if !TENORS.contains(&tenor) {
        return Err(ApiError::bad_request("tenor is front or next"));
    }
    let name = format!("{}-{tenor}", p.coin);
    let (from, to) = Params {
        coin: p.coin,
        step: p.step,
        from: p.from,
        to: p.to,
    }
    .range(now_ms())?;
    let key = (name.clone(), p.step, from, p.to);
    if let Some(answer) = ANSWERS.get(&key) {
        return Ok(Json(answer));
    }
    let _read = HISTORY_READS
        .acquire()
        .await
        .expect("history semaphore stays open");
    if let Some(answer) = ANSWERS.get(&key) {
        return Ok(Json(answer));
    }
    let rows = state
        .pool
        .get()
        .await?
        .query(DAY_QUERY, &[&from, &to])
        .await?;
    let values = tokio::task::spawn_blocking(move || {
        // See DVOL: read the DB first, then the marker that precedes DB deletion.
        let closed = state.archive.closed(&BASIS);
        // Basis is a point sample at the minute's timestamp, including when
        // the request ends partway through that minute.
        let archive_end = floor(to - 1, MINUTE) + MINUTE;
        let mut kept = state.archive.read_buckets(
            &BASIS,
            &name,
            p.step,
            from,
            closed.map_or(archive_end, |c| archive_end.min(c)),
        );
        let mut live = Series::empty(MINUTE, BASIS.scales);
        for row in rows {
            let time = row.get(1);
            if row.get::<_, &str>(0) == name && closed.is_none_or(|c| time >= c) {
                live.push(time, &[row.get(2), row.get(3), row.get(4)]);
            }
        }
        let live = archive::fold(&live, p.step, BASIS.fold);
        for i in 0..live.len() {
            kept.push(live.time[i], &live.row(i));
        }
        archive::fold(&kept, p.step, BASIS.fold)
    })
    .await
    .map_err(anyhow::Error::from)?;
    Ok(ANSWERS.put(key, json!({
        "time": values.time, "close": values.cols[0], "venues": values.cols[1], "source": values.cols[2],
    })))
}

pub fn start(
    pool: deadpool_postgres::Pool,
    archive: Arc<archive::Archive>,
    doh: &Arc<crate::dns::Doh>,
) -> anyhow::Result<()> {
    let http = Arc::new(Http::new(doh)?);
    let history = Http::history(doh)?;
    let holding = archive.hold_while(&[&BASIS]);
    let today = floor(now_ms(), DAY);
    for venue in [Venue::Binance, Venue::Deribit, Venue::Okx] {
        let pool = pool.clone();
        let http = http.clone();
        tokio::spawn(async move {
            let mut poller = Poller {
                venue,
                contracts: Vec::new(),
                refresh_after: 0,
                interest: HashMap::new(),
                refresh_oi_after: 0,
            };
            loop {
                next_minute().await;
                let t = floor(now_ms(), MINUTE);
                let result =
                    async { write(&pool, venue, t, poller.read(&http, t).await?).await }.await;
                if let Err(error) = result {
                    tracing::warn!(venue = venue.id(), %error, "recording quarterly futures basis");
                }
            }
        });
    }
    tokio::spawn(async move {
        let _holding = holding;
        if let Err(error) = fill(&pool, &history, &archive, today).await {
            tracing::warn!(%error, "backfilling quarterly futures basis");
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "needs a Postgres at DATABASE_URL"]
    async fn archive_keeps_the_live_oi_weighted_basis_and_venue_count() {
        let url = std::env::var("DATABASE_URL").unwrap();
        let pool = deadpool_postgres::Config {
            url: Some(url),
            ..Default::default()
        }
        .create_pool(
            Some(deadpool_postgres::Runtime::Tokio1),
            tokio_postgres::NoTls,
        )
        .unwrap();
        let mut client = pool.get().await.unwrap();
        client.batch_execute(TABLE).await.unwrap();
        let tx = client.transaction().await.unwrap();
        tx.batch_execute("INSERT INTO basis_minute (coin, venue, tenor, time, mark, index, expiry, oi_usd, annual)
            VALUES ('ZZBASIS', 'binance-usd', 'front', 60000, 101, 100, 6307260000, 100, 5),
            ('ZZBASIS', 'deribit-usd', 'front', 60000, 98, 100, 6307260000, 300, -10),
            ('ZZBASIS', 'okx-usd', 'front', 120000, 99, 100, 6307320000, 200, -5)").await.unwrap();
        let rows = tx.query(DAY_QUERY, &[&0_i64, &DAY]).await.unwrap();
        let mut series = Series::empty(MINUTE, BASIS.scales);
        for r in rows
            .iter()
            .filter(|r| r.get::<_, &str>(0) == "ZZBASIS-front")
        {
            series.push(r.get(1), &[r.get(2), r.get(3), r.get(4)]);
        }
        assert_eq!(series.row(0), [-6.25, 2.0, 0.0]);
        let dir = std::env::temp_dir().join(format!("tradoor-basis-{}", std::process::id()));
        let archive = archive::Archive::new(&dir);
        archive
            .close_day(&BASIS, "ZZBASIS-front", 0, &series)
            .unwrap();
        for (step, to, expected) in [
            (DAY, DAY, [-5.0, 1.0, 0.0]),
            (HOUR, 2 * MINUTE, [-6.25, 2.0, 0.0]),
        ] {
            assert_eq!(
                archive
                    .read_buckets(&BASIS, "ZZBASIS-front", step, 0, to)
                    .row(0),
                expected
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
        tx.rollback().await.unwrap();
    }

    #[test]
    fn annualises_positive_and_negative_basis_without_dividing_by_zero() {
        assert_eq!(annualised(101.0, 100.0, 0, 73 * DAY), Some(5.0));
        assert_eq!(annualised(99.0, 100.0, 0, 73 * DAY), Some(-5.0));
        assert_eq!(annualised(101.0, 100.0, 0, 0), None);
        assert_eq!(annualised(101.0, 0.0, 0, DAY), None);
        assert_eq!(annualised(f64::INFINITY, 100.0, 0, DAY), None);
        assert_eq!(annualised(101.0, 100.0, i64::MIN, i64::MAX), None);
    }

    #[test]
    fn tenors_roll_when_front_has_under_seven_days() {
        let expiries = [100 * DAY, 6 * DAY, 180 * DAY, 100 * DAY, -DAY];
        assert_eq!(tenors(&expiries, 0), (Some(100 * DAY), Some(180 * DAY)));
        assert_eq!(tenors(&expiries, -DAY), (Some(6 * DAY), Some(100 * DAY)));
        assert_eq!(tenors(&expiries, 174 * DAY), (None, None));
    }

    #[test]
    fn parses_binance_coin_m_mark_index_and_contract_oi() {
        let v: Value = serde_json::from_str(include_str!(
            "../../../.claude/docs/market-boards/fixtures/basis-binance.json"
        ))
        .unwrap();
        let contracts = contracts(Venue::Binance, &v["instruments"]);
        assert_eq!(contracts.len(), 2);
        let mar = contracts.iter().find(|c| c.id == "BTCUSD_270326").unwrap();
        let (mark, index) = binance_prices(&v["mark"], mar, 1798454640000).unwrap();
        assert_eq!(
            (mark, index, mar.expiry),
            (48565.50344190, 48111.13051850, 1806048000000)
        );
        let weight = |t| binance_oi(&v["oi"], mar, t).map(|(_, oi)| oi);
        assert_eq!(weight(1798454520000), Some(33_818_300.0));
        let minute = floor(integer(&v["oi"]["time"]).unwrap(), MINUTE);
        assert_eq!(
            weight(minute + 5 * MINUTE),
            Some(33_818_300.0),
            "Binance can return its last OI observation several minutes into the next snapshot"
        );
        assert_eq!(weight(minute + 6 * MINUTE), None);
    }

    #[test]
    fn parses_deribit_ticker_and_excludes_monthlies_and_perpetual() {
        let v: Value = serde_json::from_str(include_str!(
            "../../../.claude/docs/market-boards/fixtures/basis-deribit.json"
        ))
        .unwrap();
        let contracts = contracts(Venue::Deribit, &v["instruments"]);
        assert_eq!(contracts.len(), 2);
        let mar = contracts.iter().find(|c| c.id == "BTC-26MAR27").unwrap();
        assert_eq!(
            deribit_reading(&v["ticker"], mar, 1798454700000),
            Some((48538.85, 48125.0, 263673680.0))
        );
        assert!(deribit_reading(&v["ticker"], mar, 1798454760000).is_none());
    }

    #[test]
    fn parses_okx_mark_index_and_usd_oi_for_the_same_quarter() {
        let v: Value = serde_json::from_str(include_str!(
            "../../../.claude/docs/market-boards/fixtures/basis-okx.json"
        ))
        .unwrap();
        let contracts = contracts(Venue::Okx, &v["info"]);
        assert_eq!(contracts.len(), 4);
        let mar = contracts.iter().find(|c| c.id == "BTC-USD-270326").unwrap();
        let (mark, index, oi) =
            okx_reading(&v["mark"], &v["index"], &v["oi"], mar, 1798454700000).unwrap();
        assert_eq!((mark, index, oi), (48600.6, 48127.7, 74_605_600.0000000006));
    }
}
