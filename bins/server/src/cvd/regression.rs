// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

use super::*;
use crate::archive::DAY;
use serde_json::{Value, json};

struct TestDir(std::path::PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let id = crate::liquidations::now_ms();
        let dir =
            std::env::temp_dir().join(format!("tradoor-cvd-{name}-{}-{id}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn request(coin: &str, step: i64, from: i64, to: Option<i64>) -> Params {
    Params {
        coin: coin.into(),
        step,
        from,
        to,
        venues: "binance-spot,coinbase-spot".into(),
    }
}

fn recorder(pool: deadpool_postgres::Pool, dir: &TestDir) -> Recorder {
    Recorder::new(pool, Arc::new(archive::Archive::new(&dir.0)))
}

fn minute_row(flow: &[(&str, f64, f64)], coin: &str) -> Row {
    let mut row = [f64::NAN; WIDTH];
    for &(market, buy, sell) in flow {
        if let Some((col, ticker)) = flow_market(market)
            && flow_coins(ticker).any(|ticker| ticker == coin)
        {
            add_market(&mut row, col, buy, sell);
        }
    }
    row
}

async fn get(recorder: &Recorder, p: Params) -> Value {
    let response = answer(recorder, &recorder.pool, p).await.unwrap();
    assert_eq!(response.headers()["content-type"], "application/json");
    serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), CACHE_BYTES)
            .await
            .unwrap(),
    )
    .unwrap()
}

async fn save(pool: &deadpool_postgres::Pool, coin: &str, rows: &[(i64, Row)]) {
    let client = pool.get().await.unwrap();
    write_rows(&**client, coin, rows).await.unwrap();
}

fn pool(url: String, schema: Option<&str>) -> deadpool_postgres::Pool {
    let options = schema.map(|schema| format!("-c search_path={schema}"));
    deadpool_postgres::Config {
        url: Some(url),
        options,
        ..Default::default()
    }
    .create_pool(
        Some(deadpool_postgres::Runtime::Tokio1),
        tokio_postgres::NoTls,
    )
    .unwrap()
}

async fn database(name: &str) -> deadpool_postgres::Pool {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let schema = format!("cvd_{name}_{}", std::process::id());
    pool(url.clone(), None)
        .get()
        .await
        .unwrap()
        .batch_execute(&format!("CREATE SCHEMA {schema}"))
        .await
        .unwrap();
    let pool = pool(url, Some(&schema));
    let client = pool.get().await.unwrap();
    client
        .batch_execute(include_str!("../../../../migrations/V11__flow.sql"))
        .await
        .unwrap();
    client.batch_execute(TABLE).await.unwrap();
    pool
}

async fn seed_flow(pool: &deadpool_postgres::Pool, market: &str, time: i64, buy: f64, sell: f64) {
    pool.get()
        .await
        .unwrap()
        .execute(
            "INSERT INTO flow_minute (market, minute, buy_usd, sell_usd, trades, price)
         VALUES ($1, $2, $3, $4, 1, 1)",
            &[&market, &time, &buy, &sell],
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn handler_rejects_an_extra_partial_bucket() {
    let dir = TestDir::new("limit");
    let recorder = recorder(
        pool("postgres://unused@127.0.0.1:1/unused".into(), None),
        &dir,
    );
    let to = HOUR * oi::MAX_BUCKETS + MINUTE;
    let error = answer(&recorder, &recorder.pool, request("BTC", HOUR, 0, Some(to)))
        .await
        .unwrap_err();
    assert_eq!(error.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn handler_rejects_overflow_at_rounding_and_spans() {
    let dir = TestDir::new("overflow");
    let recorder = recorder(
        pool("postgres://unused@127.0.0.1:1/unused".into(), None),
        &dir,
    );
    for (from, to) in [(i64::MIN, 0), (-MINUTE, i64::MAX)] {
        let error = answer(
            &recorder,
            &recorder.pool,
            request("BTC", MINUTE, from, Some(to)),
        )
        .await
        .unwrap_err();
        assert_eq!(error.0, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn handler_rejects_invalid_steps_venue_lists_coins_and_empty_windows() {
    let dir = TestDir::new("invalid");
    let recorder = recorder(
        pool("postgres://unused@127.0.0.1:1/unused".into(), None),
        &dir,
    );
    for params in [
        request("BTC", 0, MINUTE, Some(2 * MINUTE)),
        request("btc", MINUTE, MINUTE, Some(2 * MINUTE)),
        request("BTC", MINUTE, MINUTE, Some(MINUTE)),
        Params {
            venues: "binance-spot,kraken-spot".into(),
            ..request("BTC", MINUTE, MINUTE, Some(2 * MINUTE))
        },
        Params {
            venues: "".into(),
            ..request("BTC", MINUTE, MINUTE, Some(2 * MINUTE))
        },
    ] {
        let error = answer(&recorder, &recorder.pool, params).await.unwrap_err();
        assert_eq!(error.0, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
#[ignore = "needs a Postgres at DATABASE_URL"]
async fn handler_rounds_the_start_excludes_the_end_and_caches_only_implicit_ends() {
    let dir = TestDir::new("cache");
    let pool = database("cache").await;
    let recorder = recorder(pool.clone(), &dir);
    let minute = day_minute();
    let row = |buy| minute_row(&[("binance-spot:BTCUSDT", buy, 1.0)], "BTC");
    save(
        &pool,
        "BTC",
        &[(minute - MINUTE, row(5.5)), (minute, row(10.0))],
    )
    .await;

    let from = minute - MINUTE + 123;
    let explicit = get(&recorder, request("BTC", MINUTE, from, Some(minute))).await;
    assert_eq!(explicit["time"], json!([minute - MINUTE]));
    assert_eq!(explicit["delta"], json!([4.5]));
    let wide = get(
        &recorder,
        request(
            "BTC",
            MINUTE,
            minute - MINUTE * oi::MAX_BUCKETS,
            Some(minute),
        ),
    )
    .await;
    assert_eq!(
        explicit, wide,
        "exactly the maximum bucket count is accepted"
    );

    let first = get(&recorder, request("BTC", MINUTE, from, None)).await;
    save(&pool, "BTC", &[(minute - MINUTE, row(8.5))]).await;
    let reversed = Params {
        venues: "coinbase-spot,binance-spot,binance-spot".into(),
        ..request("BTC", MINUTE, from - 123, None)
    };
    let busy = recorder
        .reads
        .acquire_many(HISTORY_READS as u32)
        .await
        .unwrap();
    assert_eq!(get(&recorder, reversed).await, first);
    drop(busy);
    let explicit = get(&recorder, request("BTC", MINUTE, from, Some(minute))).await;
    assert_eq!(explicit["delta"], json!([7.5]));

    recorder.cache.lock().unwrap().0.front_mut().unwrap().1 -= ANSWER_FOR;
    let expired = get(&recorder, request("BTC", MINUTE, from, None)).await;
    assert_eq!(expired["delta"][0], 7.5);
}

fn day_minute() -> i64 {
    now_ms().div_euclid(MINUTE) * MINUTE
}

#[test]
fn selected_markets_use_the_stored_columns_and_skip_missing_minutes() {
    let rows = [
        minute_row(
            &[
                ("binance-perp:BTCUSDT", 10.0, 4.0),
                ("okx-perp:BTCUSDT", 1.0, 3.0),
                ("hyperliquid-perp:BTCUSD", 5.0, 5.0),
                ("coinbase-spot:BTCUSD", 9.0, 2.0),
                ("kraken-spot:BTCUSD", 100.0, 1.0),
                ("bybit-perp:ETHUSDT", 7.0, 1.0),
            ],
            "BTC",
        ),
        minute_row(&[("okx-spot:BTCUSDT", 3.0, 6.0)], "BTC"),
        minute_row(&[("binance-perp:BTCUSDT", 2.0, 1.0)], "BTC"),
    ];
    assert_eq!((rows[0][0], rows[0][N]), (10.0, 4.0));
    assert_eq!((rows[0][6], rows[0][6 + N]), (9.0, 2.0));
    assert!(rows[0][1].is_nan() && rows[0][N + 1].is_nan());
    assert_eq!(rows[0].iter().filter(|v| v.is_finite()).count(), 8);

    let cols = markets("binance-usdt,bybit-usdt,okx-usdt,deribit-usd,hyperliquid-usd").unwrap();
    let mut buckets = Buckets::default();
    for (i, row) in rows.iter().enumerate() {
        buckets.minute(i as i64 * MINUTE, MINUTE, &cols, |col| row[col]);
    }
    assert_eq!(buckets.time, [0, 2 * MINUTE]);
    assert_eq!(buckets.venues, [3, 1]);
    assert_eq!(buckets.buy, [16.0, 2.0]);
    assert_eq!(buckets.sell, [12.0, 1.0]);
}

#[tokio::test]
#[ignore = "needs a Postgres at DATABASE_URL"]
async fn handler_queues_a_small_burst_and_refuses_work_when_admission_is_full() {
    let dir = TestDir::new("busy");
    let recorder = recorder(database("busy").await, &dir);
    let active = recorder
        .reads
        .acquire_many(HISTORY_READS as u32)
        .await
        .unwrap();
    let mut waiting = Box::pin(answer(
        &recorder,
        &recorder.pool,
        request("BTC", MINUTE, 0, Some(MINUTE)),
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(10), waiting.as_mut())
            .await
            .is_err()
    );
    assert_eq!(recorder.admitted.available_permits(), HISTORY_ADMITTED - 1);
    drop(active);
    assert_eq!(waiting.await.unwrap().status(), StatusCode::OK);

    let _full = recorder
        .admitted
        .acquire_many(HISTORY_ADMITTED as u32)
        .await
        .unwrap();
    let error = answer(
        &recorder,
        &recorder.pool,
        request("BTC", MINUTE, 0, Some(MINUTE)),
    )
    .await
    .unwrap_err();
    assert_eq!(error.0, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
#[ignore = "needs a Postgres at DATABASE_URL"]
async fn db_and_archive_agree_at_minute_hour_and_day_boundaries() {
    let dir = TestDir::new("archive");
    let pool = database("archive").await;
    let recorder = recorder(pool.clone(), &dir);
    let day = DAY * 20_000;
    recorder.archive.mark_closed(&archive::CVD, day).unwrap();
    let rows = [
        (
            day + MINUTE,
            minute_row(&[("binance-spot:BTCUSDT", 10.999, 2.101)], "BTC"),
        ),
        (
            day + 2 * MINUTE,
            minute_row(&[("coinbase-spot:BTCUSD", 9.031, 1.969)], "BTC"),
        ),
        (
            day + 3 * MINUTE,
            minute_row(
                &[
                    ("binance-spot:BTCUSDT", 4.125, 1.0),
                    ("coinbase-spot:BTCUSD", 3.25, 2.0),
                ],
                "BTC",
            ),
        ),
        (
            day + 4 * MINUTE,
            minute_row(&[("binance-perp:BTCUSDT", 99.0, 0.0)], "BTC"),
        ),
        (
            day + HOUR,
            minute_row(&[("coinbase-spot:BTCUSD", 9.125, 3.0)], "BTC"),
        ),
        (
            day + DAY,
            minute_row(&[("coinbase-spot:BTCUSD", 7.041, 2.783)], "BTC"),
        ),
    ];
    save(&pool, "BTC", &rows).await;
    let mut before = Vec::new();
    for step in [MINUTE, HOUR, DAY] {
        for end in [
            day + 2 * MINUTE,
            day + 3 * MINUTE + 1,
            day + DAY,
            day + DAY + MINUTE,
        ] {
            let got = get(&recorder, request("BTC", step, day, Some(end))).await;
            assert_eq!(got["since"], day + MINUTE);
            before.push((step, end, got));
        }
    }
    let partial = get(
        &recorder,
        request("BTC", DAY, day, Some(day + 3 * MINUTE + 1)),
    )
    .await;
    assert_eq!(partial["time"], json!([day]));
    assert_eq!(partial["venues"], json!([1]));
    let buy: f64 = 10.999 + 9.031 + (4.125 + 3.25);
    let sell: f64 = 2.101 + 1.969 + (1.0 + 2.0);
    assert_eq!(partial["buy"], json!([buy]));
    assert_eq!(partial["sell"], json!([sell]));
    assert_eq!(partial["delta"], json!([buy - sell]));

    recorder.catch_up(day + DAY + HOUR).await.unwrap();
    archive::close_cvd(&pool, &recorder.archive, day + DAY + HOUR)
        .await
        .unwrap();
    assert_eq!(
        recorder.archive.cvd_closed().await.unwrap(),
        Some(day + DAY)
    );
    let left: i64 = pool
        .get()
        .await
        .unwrap()
        .query_one("SELECT COUNT(*) FROM cvd_minute", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(left, 1);
    for (step, end, expected) in before {
        let got = get(&recorder, request("BTC", step, day, Some(end))).await;
        assert_eq!(got, expected, "step={step}, end={end}");
    }
}

#[tokio::test]
#[ignore = "needs a Postgres at DATABASE_URL"]
async fn startup_and_later_imports_catch_up_after_midnight_and_a_gap() {
    let dir = TestDir::new("restart");
    let pool = database("restart").await;
    let recorder = recorder(pool.clone(), &dir);
    let day = now_ms().div_euclid(DAY) * DAY;
    let row = minute_row(&[("binance-spot:BTCUSDT", 1.0, 0.0)], "BTC");
    save(&pool, "BTC", &[(day - 2 * MINUTE, row)]).await;
    seed_flow(&pool, "binance-spot:BTCUSDT", day - MINUTE, 2.23, 0.11).await;
    seed_flow(&pool, "binance-spot:BTCUSDT", day + MINUTE, 3.51, 0.02).await;
    seed_flow(&pool, "binance-spot:BTCUSDT", day + 10 * MINUTE, 4.15, 0.04).await;
    recorder.catch_up(day).await.unwrap();
    let client = pool.get().await.unwrap();
    client
        .batch_execute(
            "ALTER TABLE cvd_minute ADD CONSTRAINT reject_new CHECK (time < 0) NOT VALID",
        )
        .await
        .unwrap();
    assert!(recorder.catch_up(day + MINUTE * 5).await.is_err());
    assert_eq!(imported_until(&client).await.unwrap(), Some(day));
    archive::close_cvd(&pool, &recorder.archive, day + HOUR)
        .await
        .unwrap();
    assert!(
        recorder
            .archive
            .cvd_closed()
            .await
            .unwrap()
            .is_none_or(|cutoff| cutoff < day)
    );
    client
        .batch_execute("ALTER TABLE cvd_minute DROP CONSTRAINT reject_new")
        .await
        .unwrap();
    recorder.catch_up(day + 10 * MINUTE).await.unwrap();
    assert_eq!(
        imported_until(&client).await.unwrap(),
        Some(day + 10 * MINUTE)
    );
    let got = get(
        &recorder,
        request("BTC", MINUTE, day - 2 * MINUTE, Some(day + 11 * MINUTE)),
    )
    .await;
    assert_eq!(
        got["time"],
        json!([day - 2 * MINUTE, day - MINUTE, day + MINUTE])
    );
    archive::close_cvd(&pool, &recorder.archive, day + HOUR)
        .await
        .unwrap();
    let filed = get(
        &recorder,
        request("BTC", MINUTE, day - 2 * MINUTE, Some(day + 11 * MINUTE)),
    )
    .await;
    assert_eq!(got, filed);
}

#[tokio::test]
#[ignore = "needs a Postgres at DATABASE_URL"]
async fn recorder_copies_btc_eth_and_additional_flow_coins() {
    let dir = TestDir::new("flow_coins");
    let pool = database("flow_coins").await;
    let recorder = recorder(pool.clone(), &dir);
    let minute = now_ms().div_euclid(MINUTE) * MINUTE;
    for coin in ["BTC", "ETH", "XRP"] {
        seed_flow(
            &pool,
            &format!("binance-spot:{coin}USDT"),
            minute - MINUTE,
            10.0,
            3.0,
        )
        .await;
    }
    seed_flow(&pool, "bybit-perp:1000PEPEUSDT", minute - MINUTE, 5.0, 4.0).await;
    seed_flow(&pool, "kraken-spot:TESTUSD", minute - MINUTE, 9.0, 1.0).await;
    recorder.catch_up(minute).await.unwrap();
    for coin in ["BTC", "ETH", "XRP"] {
        let got = get(
            &recorder,
            request(coin, MINUTE, minute - MINUTE, Some(minute)),
        )
        .await;
        assert_eq!(got["delta"], json!([7.0]));
    }
    for coin in ["PEPE", "1000PEPE"] {
        let params = Params {
            venues: "bybit-usdt".into(),
            ..request(coin, MINUTE, minute - MINUTE, Some(minute))
        };
        assert_eq!(get(&recorder, params).await["delta"], json!([1.0]));
    }
    let error = answer(
        &recorder,
        &pool,
        request("TEST", MINUTE, minute - MINUTE, Some(minute)),
    )
    .await
    .unwrap_err();
    assert_eq!(error.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[ignore = "needs a Postgres at DATABASE_URL"]
async fn reimporting_unchanged_arrays_keeps_the_row_version() {
    let pool = database("row_version").await;
    let row = minute_row(&[("binance-spot:BTCUSDT", 1.0, 0.0)], "BTC");
    let client = pool.get().await.unwrap();
    let version = "SELECT xmin::text FROM cvd_minute";
    save(&pool, "BTC", &[(MINUTE, row)]).await;
    let before: String = client.query_one(version, &[]).await.unwrap().get(0);
    save(&pool, "BTC", &[(MINUTE, row)]).await;
    let after: String = client.query_one(version, &[]).await.unwrap().get(0);
    assert_eq!(before, after);
    let late = minute_row(&[("binance-spot:BTCUSDT", 2.5, 0.0)], "BTC");
    save(&pool, "BTC", &[(MINUTE, late)]).await;
    let updated: String = client.query_one(version, &[]).await.unwrap().get(0);
    assert_ne!(after, updated);
    let buys: Vec<f64> = client
        .query_one("SELECT buy_usd FROM cvd_minute", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(buys[5], 2.5);
}

#[tokio::test]
#[ignore = "needs a Postgres at DATABASE_URL"]
async fn archiving_waits_for_readers_to_choose_the_db_snapshot() {
    let dir = TestDir::new("handover");
    let pool = database("handover").await;
    let recorder = recorder(pool.clone(), &dir);
    let day = DAY * 20_001;
    let row = minute_row(&[("binance-spot:BTCUSDT", 1.25, 0.125)], "BTC");
    save(&pool, "BTC", &[(day + MINUTE, row)]).await;
    let through = day + DAY + HOUR;
    recorder.catch_up(through).await.unwrap();
    let before = get(&recorder, request("BTC", DAY, day, Some(day + DAY))).await;
    let old_view = recorder.archive.cvd_publication.read().await;
    let archive_job = tokio::spawn({
        let (archive, pool) = (recorder.archive.clone(), pool.clone());
        async move { archive::close_cvd(&pool, &archive, through).await.unwrap() }
    });
    let (date, _, _) = archive::period(MINUTE, day);
    let staged = dir.0.join(format!("metrics/cvd/BTC/1m/{date}.tds.gz"));
    tokio::time::timeout(Duration::from_secs(5), async {
        while !staged.exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert!(recorder.archive.cvd_closed().await.unwrap().is_none());
    let mut client = pool.get().await.unwrap();
    let tx = client
        .build_transaction()
        .isolation_level(tokio_postgres::IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()
        .await
        .unwrap();
    let count = "SELECT COUNT(*) FROM cvd_minute";
    assert_eq!(tx.query_one(count, &[]).await.unwrap().get::<_, i64>(0), 1);
    drop(old_view);
    archive_job.await.unwrap();
    assert_eq!(tx.query_one(count, &[]).await.unwrap().get::<_, i64>(0), 1);
    tx.commit().await.unwrap();
    assert_eq!(
        client.query_one(count, &[]).await.unwrap().get::<_, i64>(0),
        0
    );
    let after = get(&recorder, request("BTC", DAY, day, Some(day + DAY))).await;
    assert_eq!(before, after);
}

#[test]
fn legacy_cvd_files_supply_original_minute_times_instead_of_rounded_rollups() {
    let dir = TestDir::new("legacy");
    let archive = archive::Archive::new(&dir.0);
    let day = DAY * 20_002;
    let mut legacy = tradoor_codec::Series::empty(MINUTE, &[0; WIDTH]);
    legacy.push(
        day + MINUTE,
        &minute_row(&[("binance-spot:BTCUSDT", 10.4, 2.1)], "BTC"),
    );
    legacy.push(
        day + 2 * MINUTE,
        &minute_row(&[("coinbase-spot:BTCUSD", 20.25, 3.125)], "BTC"),
    );
    archive
        .close_day(&archive::CVD, "BTC", day, &legacy)
        .unwrap();
    let mut buckets = Buckets::default();
    let since = archive
        .visit_cvd_minutes("BTC", day, day + 3 * MINUTE, day + DAY, |series, range| {
            for i in range {
                buckets.minute(series.time[i], DAY, &[5, 6], |col| series.cols[col][i]);
            }
        })
        .unwrap();
    assert_eq!(since, Some(day + MINUTE));
    assert_eq!(buckets.time, [day]);
    assert_eq!(buckets.buy, [30.0]);
    assert_eq!(buckets.sell, [5.0]);
    assert_eq!(buckets.venues, [1]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "manual history measurement with a local DATABASE_URL and 417 dense archive days"]
async fn measure_dense_history() {
    let dir = TestDir::new("measure");
    let recorder = recorder(database("measure").await, &dir);
    let first = DAY * 20_000;
    let days = 417;
    let end = first + days * DAY;
    let out = dir.0.join("metrics/cvd/BTC/1m");
    std::fs::create_dir_all(&out).unwrap();
    let mut random = 17u64;
    let mut bytes = 0;
    for day in (first..end).step_by(DAY as usize) {
        let mut series = tradoor_codec::Series::empty(MINUTE, &SCALES);
        for time in (day..day + DAY).step_by(MINUTE as usize) {
            let mut row = [f64::NAN; WIDTH];
            for col in 0..N {
                if (time / MINUTE + col as i64) % 17 != 0 {
                    for target in [col, col + N] {
                        random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
                        row[target] = (random >> 33) as f64 / (100.3 * (1 + col) as f64);
                    }
                }
            }
            series.push(time, &row);
        }
        let (date, _, _) = archive::period(MINUTE, day);
        let gzip = series.encode_gz().unwrap();
        bytes += gzip.len();
        std::fs::write(out.join(format!("{date}.tds.gz")), gzip).unwrap();
    }
    recorder.archive.mark_closed(&archive::CVD, end).unwrap();
    let window = 30 * MINUTE * oi::MAX_BUCKETS;
    println!(
        "{days} days, {} minutes, {bytes} compressed bytes",
        days * (DAY / MINUTE)
    );
    let started = Instant::now();
    let single = get(
        &recorder,
        request("BTC", 30 * MINUTE, end - window, Some(end)),
    )
    .await;
    println!("single 30m history: {:?}", started.elapsed());
    assert_eq!(
        single["time"].as_array().unwrap().len(),
        oi::MAX_BUCKETS as usize
    );
    let perps = Params {
        venues: "binance-usdt,bybit-usdt,okx-usdt,deribit-usd,hyperliquid-usd".into(),
        ..request("BTC", 30 * MINUTE, end - window, Some(end))
    };
    let started = Instant::now();
    let (a, b) = tokio::join!(
        get(
            &recorder,
            request("BTC", 30 * MINUTE, end - window, Some(end))
        ),
        get(&recorder, perps),
    );
    println!("two concurrent 30m histories: {:?}", started.elapsed());
    for result in [a, b] {
        assert_eq!(
            result["time"].as_array().unwrap().len(),
            oi::MAX_BUCKETS as usize
        );
    }
    let started = Instant::now();
    let day = get(&recorder, request("BTC", DAY, first, Some(end))).await;
    println!("single 1d history: {:?}", started.elapsed());
    assert_eq!(day["time"].as_array().unwrap().len(), days as usize);
}
