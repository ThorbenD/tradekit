// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

use super::*;
use axum::http::{HeaderValue, header};

const KEY: &str = "97a7d7e036273ee5a41db5bb92b2086b7bb17d204fd2606094ed677ed77b1a31";
const ISSUER: &str = "https://identity.example.test";
const LEGACY_OWNER: &str = "pocket-id-test-existing-owner";
const GUEST: &str = "pocket-id-test-guest-owner";

fn request(subject: &'static str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-user", HeaderValue::from_static(subject));
    headers.insert("x-tradoor-pocket-proxy", HeaderValue::from_static(KEY));
    headers.insert(crate::api::OWNER_HEADER, HeaderValue::from_static(GUEST));
    headers
}

#[test]
fn only_the_configured_proxy_can_pass_one_subject() {
    let mut headers = request("169e175a-1361-4f97-bf0f-ee6d9fc049dd");
    let proxy = Proxy::new(ISSUER, KEY).unwrap().unwrap();
    assert_eq!(
        proxy.subject(&headers).as_deref(),
        Some("https://identity.example.test\n169e175a-1361-4f97-bf0f-ee6d9fc049dd")
    );

    headers.append("x-forwarded-user", HeaderValue::from_static("someone-else"));
    assert_eq!(proxy.subject(&headers), None);
    headers.insert("x-forwarded-user", HeaderValue::from_static("subject, someone-else"));
    assert_eq!(proxy.subject(&headers), None);
    headers.insert("x-forwarded-user", HeaderValue::from_static("someone-else"));
    headers.append("x-tradoor-pocket-proxy", HeaderValue::from_static(KEY));
    assert_eq!(proxy.subject(&headers), None);
    headers.remove("x-tradoor-pocket-proxy");
    assert_eq!(proxy.subject(&headers), None);
    headers.insert("x-tradoor-pocket-proxy", HeaderValue::from_static("wrong"));
    assert_eq!(proxy.subject(&headers), None);
}

#[test]
fn incomplete_proxy_configuration_is_rejected() {
    assert!(Proxy::new("", "").unwrap().is_none());
    assert!(Proxy::new(ISSUER, "").is_err());
    assert!(Proxy::new("", KEY).is_err());
    assert!(Proxy::new(ISSUER, "weak").is_err());
    assert!(Proxy::new("https://user@identity.example.test/path#fragment", KEY).is_err());
    assert!(Proxy::new("https://identity.example.test\n", KEY).is_err());
}

#[tokio::test]
async fn pocket_id_requires_explicit_creation_or_a_live_session_to_link() {
    let Some(pool) = crate::test_database().await else { return };
    let client = pool.get().await.unwrap();
    client
        .execute("DELETE FROM account_merge_offer WHERE this_owner = $1", &[&LEGACY_OWNER])
        .await
        .unwrap();
    client
        .execute(
            "DELETE FROM account_session WHERE owner = $1 OR owner IN (SELECT owner FROM account WHERE subject LIKE $2)",
            &[&LEGACY_OWNER, &"https://identity.example.test\naddon-%"],
        )
        .await
        .unwrap();
    client
        .execute(
            "DELETE FROM account WHERE owner = $1 OR subject LIKE $2",
            &[&LEGACY_OWNER, &"https://identity.example.test\naddon-%"],
        )
        .await
        .unwrap();
    client
        .execute(
            "INSERT INTO account (provider, subject, owner, since) VALUES ('telegram', 'test-pocket-legacy', $1, 0)",
            &[&LEGACY_OWNER],
        )
        .await
        .unwrap();
    let sessions = Sessions::load(pool.clone()).await.unwrap();
    let legacy_token = sessions.open(LEGACY_OWNER, "telegram", None, None).await.unwrap();
    let proxy = Proxy::new(ISSUER, KEY).unwrap().unwrap();
    let mut headers = request("addon-existing");
    headers.insert(crate::api::OWNER_HEADER, HeaderValue::from_static(LEGACY_OWNER));
    assert_eq!(
        exchange(&pool, &sessions, &proxy, &headers, Mode::Link).await.unwrap_err().0,
        StatusCode::FORBIDDEN
    );
    headers.insert(crate::session::SESSION_HEADER, HeaderValue::from_static("not-a-live-session"));
    assert_eq!(
        exchange(&pool, &sessions, &proxy, &headers, Mode::Link).await.unwrap_err().0,
        StatusCode::FORBIDDEN
    );
    headers.insert(crate::session::SESSION_HEADER, (&legacy_token).try_into().unwrap());
    let linked = exchange(&pool, &sessions, &proxy, &headers, Mode::Link).await.unwrap();
    assert!(linked.headers().get(header::SET_COOKIE).is_none());
    assert_eq!(sessions.owner_of(&legacy_token).as_deref(), Some(LEGACY_OWNER));

    let signed_in = exchange(&pool, &sessions, &proxy, &request("addon-existing"), Mode::Signin)
        .await
        .unwrap();
    let cookie = signed_in.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.contains("; HttpOnly; SameSite=Strict; Secure"));
    let token = cookie.strip_prefix("tradoor_session=").unwrap().split(';').next().unwrap();
    assert_eq!(sessions.owner_of(token).as_deref(), Some(LEGACY_OWNER));
    let provider: String = client
        .query_one(
            "SELECT provider FROM account_session WHERE token_hash = $1",
            &[&crate::session::hash(token)],
        )
        .await
        .unwrap()
        .get(0);
    assert_eq!(provider, "pocket-id");

    let guest = request("addon-new");
    assert_eq!(
        exchange(&pool, &sessions, &proxy, &guest, Mode::Signin).await.unwrap_err().0,
        StatusCode::CONFLICT
    );
    let (a, b) = tokio::join!(
        exchange(&pool, &sessions, &proxy, &guest, Mode::Create),
        exchange(&pool, &sessions, &proxy, &guest, Mode::Create)
    );
    assert!(a.unwrap().headers().contains_key(header::SET_COOKIE));
    assert!(b.unwrap().headers().contains_key(header::SET_COOKIE));
    let owner: String = client
        .query_one(
            "SELECT owner FROM account WHERE provider = 'pocket-id' AND subject LIKE '%addon-new'",
            &[],
        )
        .await
        .unwrap()
        .get(0);
    assert_ne!(owner, GUEST);
    assert_ne!(owner, LEGACY_OWNER);
    assert!(sessions.is_account(&owner));
    assert_eq!(
        client
            .query_one("SELECT count(*) FROM account_session WHERE owner = $1", &[&owner])
            .await
            .unwrap()
            .get::<_, i64>(0),
        2
    );

    // Both sides must be proved again if a second account was already made.
    headers.insert("x-forwarded-user", HeaderValue::from_static("addon-new"));
    let response = exchange(&pool, &sessions, &proxy, &headers, Mode::Link).await.unwrap();
    let body = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
    let result: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(result["state"], "elsewhere");
    let offer = result["offer"].as_str().unwrap();
    let row = client
        .query_one(
            "SELECT provider, session_hash, this_owner, other_owner FROM account_merge_offer WHERE token = $1",
            &[&offer],
        )
        .await
        .unwrap();
    assert_eq!(row.get::<_, String>(0), "pocket-id");
    assert_eq!(row.get::<_, String>(1), crate::session::hash(&legacy_token));
    assert_eq!(row.get::<_, String>(2), LEGACY_OWNER);
    assert_eq!(row.get::<_, String>(3), owner);
}

const ADMIN: &str = "5c1f3a52-admin-subject";

#[test]
fn admin_subjects_need_pocket_id_and_are_bound_to_its_issuer() {
    let none: [String; 0] = [];
    assert!(Proxy::configured("", "", &none).unwrap().is_none());
    assert!(Proxy::configured("", "", &[String::new()]).unwrap().is_none(), "the default of an unset list");
    assert!(Proxy::configured("", "", &[ADMIN.into()]).is_err(), "admins without the gate are refused, not ignored");
    assert!(Proxy::configured(ISSUER, KEY, &["two words".into()]).is_err());
    assert!(Proxy::configured(ISSUER, KEY, &["x".repeat(256)]).is_err());

    assert!(Proxy::configured(ISSUER, KEY, &none).unwrap().unwrap().admins.is_empty(), "no admin by default");
    let proxy = Proxy::configured(ISSUER, KEY, &[format!(" {ADMIN} "), String::new(), "second".into()]).unwrap().unwrap();
    assert_eq!(proxy.admins, [format!("{ISSUER}\n{ADMIN}"), format!("{ISSUER}\nsecond")]);
}

/// Subjects of the admin test, each a Pocket ID user of its own; `admintest-l*` are listed.
const LISTED: [&str; 5] = ["admintest-la", "admintest-la2", "admintest-lm", "admintest-ln", "admintest-lp"];
const OTHER_ISSUER: &str = "https://other-identity.example.test";
const ADMIN_KEY: &str = "admin-test-key-0123456789abcdef0123456789";

async fn forget_admin_test(client: &deadpool_postgres::Object) {
    let like = "%\nadmintest-%";
    client
        .execute("DELETE FROM account_session WHERE owner IN (SELECT owner FROM account WHERE subject LIKE $1)", &[&like])
        .await
        .unwrap();
    client.execute("DELETE FROM account_merge_offer WHERE this_owner IN (SELECT owner FROM account WHERE subject LIKE $1)", &[&like]).await.unwrap();
    client.execute("DELETE FROM account WHERE subject LIKE $1", &[&like]).await.unwrap();
}

/// The session a sign-in handed over, from its cookie.
fn handed(response: &Response) -> String {
    let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
    cookie.strip_prefix("tradoor_session=").unwrap().split(';').next().unwrap().to_owned()
}

/// A request as the middleware passes it on: the session's token and its account.
fn of_session(sessions: &Sessions, token: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(crate::session::SESSION_HEADER, HeaderValue::from_str(token).unwrap());
    if let Some(owner) = sessions.owner_of(token) {
        headers.insert(crate::api::OWNER_HEADER, HeaderValue::from_str(&owner).unwrap());
    }
    headers
}

/// `mode` at the Pocket ID gate as `subject`, from the browser holding `session`, if any.
async fn at_gate(pool: &deadpool_postgres::Pool, sessions: &Sessions, proxy: &Proxy, subject: &'static str, session: Option<&str>, mode: Mode) -> Response {
    let mut headers = request(subject);
    if let Some(token) = session {
        for (name, value) in &of_session(sessions, token) {
            headers.insert(name, value.clone());
        }
    }
    exchange(pool, sessions, proxy, &headers, mode).await.unwrap()
}

async fn state_of(response: Response) -> serde_json::Value {
    let body = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
    serde_json::from_slice::<serde_json::Value>(&body).unwrap()["state"].clone()
}

/// Two accounts joined as `account::merge` joins them after a Pocket ID link:
/// `drop`'s keys moved to `keep`, its sessions ended, and, when this browser's
/// account is the one dropped, the session it opens of the kept one.
async fn join(client: &deadpool_postgres::Object, sessions: &Sessions, keep: &str, drop: &str, this_dropped: bool) -> Option<String> {
    client.execute("UPDATE account SET owner = $1 WHERE owner = $2", &[&keep, &drop]).await.unwrap();
    sessions.close_all(drop).await.unwrap();
    if !this_dropped {
        return None;
    }
    Some(sessions.open(keep, PROVIDER, None, None).await.unwrap())
}

async fn is_admin(admins: &crate::presence::Admins<'_>, token: &str) -> bool {
    admins.session(&of_session(admins.sessions, token), true).await
}

#[tokio::test]
async fn only_a_session_opened_as_a_listed_subject_is_the_admins() {
    let Some(pool) = crate::test_database().await else { return };
    let client = pool.get().await.unwrap();
    forget_admin_test(&client).await;
    let sessions = Sessions::load(pool.clone()).await.unwrap();
    let listed: Vec<String> = LISTED.iter().map(|s| s.to_string()).collect();
    let proxy = Proxy::configured(ISSUER, KEY, &listed).unwrap().unwrap().prepare(&pool).await.unwrap();
    let elsewhere = Proxy::configured(OTHER_ISSUER, KEY, &listed).unwrap().unwrap().prepare(&pool).await.unwrap();
    let unlisted = Proxy::new(ISSUER, KEY).unwrap().unwrap();
    let presence = crate::presence::Presence::with_key(ADMIN_KEY);
    let limits = crate::limits::Limits::default();
    let admins = |proxy| crate::presence::Admins { local: false, sessions: &sessions, pool: &pool, pocket_id: Some(proxy), presence: &presence, limits: &limits };
    let (checks, unlisted_checks) = (admins(&proxy), admins(&unlisted));
    let bound = |token: String| {
        let client = &client;
        async move { client.query_opt("SELECT 1 FROM pocket_id_session WHERE token_hash = $1", &[&crate::session::hash(&token)]).await.unwrap().is_some() }
    };

    // An account of an unlisted subject; a listed one linked to it later.
    let b = handed(&at_gate(&pool, &sessions, &proxy, "admintest-b", None, Mode::Create).await);
    let account = sessions.owner_of(&b).unwrap();
    assert!(!is_admin(&checks, &b).await, "before the link");
    let linked = at_gate(&pool, &sessions, &proxy, "admintest-la", Some(&b), Mode::Link).await;
    assert_eq!(state_of(linked).await, "linked");
    assert!(!is_admin(&checks, &b).await, "the session the unlisted subject opened, once a listed one is the account's key too");
    let a = handed(&at_gate(&pool, &sessions, &proxy, "admintest-la", None, Mode::Signin).await);
    assert_eq!(sessions.owner_of(&a).as_deref(), Some(account.as_str()));
    assert!(is_admin(&checks, &a).await, "signed in as the listed subject");
    assert!(!is_admin(&checks, &b).await, "and the other session of the same account still not");

    // Two listed subjects of one account: each session is its own subject's.
    let linked = at_gate(&pool, &sessions, &proxy, "admintest-la2", Some(&a), Mode::Link).await;
    assert_eq!(state_of(linked).await, "linked");
    let a2 = handed(&at_gate(&pool, &sessions, &proxy, "admintest-la2", None, Mode::Signin).await);
    assert!(is_admin(&checks, &a).await && is_admin(&checks, &a2).await, "two listed keys of one account");

    // A session from before the list, or opened another way, has no subject.
    let before = sessions.open(&account, PROVIDER, None, None).await.unwrap();
    assert!(!is_admin(&checks, &before).await, "a session without the subject it was opened with");
    let no_list = handed(&at_gate(&pool, &sessions, &unlisted, "admintest-la", None, Mode::Signin).await);
    assert!(!bound(no_list.clone()).await, "nothing written with nobody listed");
    assert!(!is_admin(&checks, &no_list).await, "signed in while nobody was listed: sign in again");
    assert!(!is_admin(&unlisted_checks, &a).await, "nobody listed: nobody");

    // The same subject, asserted by another issuer, is another user.
    let foreign = handed(&at_gate(&pool, &sessions, &elsewhere, "admintest-la", None, Mode::Create).await);
    assert_ne!(sessions.owner_of(&foreign).as_deref(), Some(account.as_str()));
    assert!(!is_admin(&checks, &foreign).await, "a listed subject of another issuer");
    assert!(is_admin(&admins(&elsewhere), &foreign).await, "the list is bound to the issuer configured");

    // Joined, keeping this account: the listed key moves in, the session of this one stays unlisted.
    let m = handed(&at_gate(&pool, &sessions, &proxy, "admintest-lm", None, Mode::Create).await);
    let d = handed(&at_gate(&pool, &sessions, &proxy, "admintest-d", None, Mode::Create).await);
    let (m_account, d_account) = (sessions.owner_of(&m).unwrap(), sessions.owner_of(&d).unwrap());
    assert_eq!(state_of(at_gate(&pool, &sessions, &proxy, "admintest-lm", Some(&d), Mode::Link).await).await, "elsewhere");
    join(&client, &sessions, &d_account, &m_account, false).await;
    assert!(!is_admin(&checks, &d).await, "the kept account's session, once it holds the listed key");
    assert!(!is_admin(&checks, &m).await, "the joined account's session ended");
    let m = handed(&at_gate(&pool, &sessions, &proxy, "admintest-lm", None, Mode::Signin).await);
    assert_eq!(sessions.owner_of(&m).as_deref(), Some(d_account.as_str()));
    assert!(is_admin(&checks, &m).await, "signed in afresh as the listed subject");

    // Joined, keeping the other account: the session the join opens has no subject.
    let n = handed(&at_gate(&pool, &sessions, &proxy, "admintest-ln", None, Mode::Create).await);
    let e = handed(&at_gate(&pool, &sessions, &proxy, "admintest-e", None, Mode::Create).await);
    let (n_account, e_account) = (sessions.owner_of(&n).unwrap(), sessions.owner_of(&e).unwrap());
    assert_eq!(state_of(at_gate(&pool, &sessions, &proxy, "admintest-ln", Some(&e), Mode::Link).await).await, "elsewhere");
    let opened = join(&client, &sessions, &n_account, &e_account, true).await.unwrap();
    assert!(!is_admin(&checks, &opened).await, "the join's session: sign in afresh for the admin's rights");
    assert!(is_admin(&checks, &n).await, "the kept account's own session of the listed subject");

    // A listed session joins an unlisted account and keeps that one: its listed key moves over, its sessions do not.
    let p = handed(&at_gate(&pool, &sessions, &proxy, "admintest-lp", None, Mode::Create).await);
    let q = handed(&at_gate(&pool, &sessions, &proxy, "admintest-q", None, Mode::Create).await);
    let (p_account, q_account) = (sessions.owner_of(&p).unwrap(), sessions.owner_of(&q).unwrap());
    assert!(is_admin(&checks, &p).await);
    assert_eq!(state_of(at_gate(&pool, &sessions, &proxy, "admintest-q", Some(&p), Mode::Link).await).await, "elsewhere");
    let opened = join(&client, &sessions, &q_account, &p_account, true).await.unwrap();
    assert!(!is_admin(&checks, &q).await, "the kept account's session of the unlisted subject");
    assert!(!is_admin(&checks, &opened).await && !is_admin(&checks, &p).await);
    let p = handed(&at_gate(&pool, &sessions, &proxy, "admintest-lp", None, Mode::Signin).await);
    assert!(is_admin(&checks, &p).await);

    // The admin pages: the gate, and a protected route with the right and a wrong key.
    let bearer = |token: &str, key: &str| {
        let mut headers = of_session(&sessions, token);
        headers.insert(header::AUTHORIZATION, HeaderValue::from_str(&format!("Bearer {key}")).unwrap());
        headers
    };
    assert_eq!(checks.gate(&of_session(&sessions, &a)).await.status(), StatusCode::OK);
    assert_eq!(checks.gate(&of_session(&sessions, &b)).await.status(), StatusCode::FORBIDDEN);
    assert!(checks.refused(&bearer(&a, ADMIN_KEY)).await.is_none(), "the listed subject's session with the key");
    assert_eq!(checks.refused(&bearer(&a, "wrong-key-0123456789abcdef0123456789")).await.unwrap().status(), StatusCode::UNAUTHORIZED);
    assert_eq!(checks.refused(&bearer(&b, ADMIN_KEY)).await.unwrap().status(), StatusCode::FORBIDDEN, "the key, from the account's unlisted session");
    assert_eq!(checks.refused(&HeaderMap::new()).await.unwrap().status(), StatusCode::FORBIDDEN);

    // The order system: the admin subject trades as any account does, not on the exchanges still being tried out.
    assert!(checks.may_trade(&of_session(&sessions, &a), Some("bybit")).await);
    assert!(checks.may_trade(&of_session(&sessions, &a), None).await);
    for exchange in crate::presence::TRIED_EXCHANGES {
        assert!(!checks.may_trade(&of_session(&sessions, &a), Some(exchange)).await, "{exchange}");
    }

    // With one connection in the pool, no check waits for a second.
    if let Ok(url) = std::env::var("TRADOOR_TEST_DATABASE_URL") {
        let one = crate::pool(&url, 1, None).unwrap();
        let narrow = crate::presence::Admins { pool: &one, ..admins(&proxy) };
        let quick = std::time::Duration::from_secs(5);
        assert!(tokio::time::timeout(quick, narrow.session(&of_session(&sessions, &a), true)).await.unwrap());
        assert_eq!(tokio::time::timeout(quick, narrow.gate(&of_session(&sessions, &a))).await.unwrap().status(), StatusCode::OK);
        assert!(tokio::time::timeout(quick, narrow.refused(&bearer(&a, ADMIN_KEY))).await.unwrap().is_none());
        assert!(!tokio::time::timeout(quick, narrow.may_trade(&of_session(&sessions, &a), Some("binance"))).await.unwrap());
    }

    // Signed out, the subject unlinked, or every session of the key ended: no longer the admin's.
    assert!(bound(a2.clone()).await);
    assert!(sessions.close(&a2).await.unwrap());
    assert!(!is_admin(&checks, &a2).await, "a signed-out session");
    assert!(!bound(a2.clone()).await, "its subject goes with it");
    client
        .execute("DELETE FROM account WHERE provider = $1 AND subject = $2", &[&PROVIDER, &format!("{ISSUER}\nadmintest-la")])
        .await
        .unwrap();
    assert!(!is_admin(&checks, &a).await, "the subject no longer the account's key");
    let a2 = handed(&at_gate(&pool, &sessions, &proxy, "admintest-la2", None, Mode::Signin).await);
    assert!(is_admin(&checks, &a2).await, "the account's other listed key still is");
    sessions.close_via(&account, PROVIDER).await.unwrap();
    assert!(!is_admin(&checks, &a2).await, "a session ended with its key");
    assert!(!bound(a2).await);

    forget_admin_test(&client).await;
}
