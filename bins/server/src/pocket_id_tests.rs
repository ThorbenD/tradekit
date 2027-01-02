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

async fn admin(sessions: &Sessions, pool: &deadpool_postgres::Pool, proxy: Option<&Proxy>, headers: HeaderMap) -> bool {
    crate::presence::session_is_admin(false, sessions, pool, proxy, &headers).await
}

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

#[tokio::test]
async fn only_a_pocket_id_session_of_an_admin_subject_is_the_admins() {
    const ADMIN_OWNER: &str = "pocket-id-test-admin-owner";
    const OTHER_OWNER: &str = "pocket-id-test-other-owner";
    let Some(pool) = crate::test_database().await else { return };
    let client = pool.get().await.unwrap();
    for owner in [ADMIN_OWNER, OTHER_OWNER] {
        client.execute("DELETE FROM account_session WHERE owner = $1", &[&owner]).await.unwrap();
        client.execute("DELETE FROM account WHERE owner = $1", &[&owner]).await.unwrap();
    }
    let key = |owner: &str, provider: &str, subject: String| {
        let (client, owner, provider) = (&client, owner.to_owned(), provider.to_owned());
        async move {
            client
                .execute("INSERT INTO account (provider, subject, owner, since) VALUES ($1, $2, $3, 0)", &[&provider, &subject, &owner])
                .await
                .unwrap();
        }
    };
    key(ADMIN_OWNER, "pocket-id", format!("{ISSUER}\n{ADMIN}")).await;
    key(ADMIN_OWNER, "telegram", "test-pocket-admin-telegram".into()).await;
    key(OTHER_OWNER, "pocket-id", format!("{ISSUER}\nsomeone-else")).await;
    // The admin's subject, asserted by another issuer, is another user.
    key(OTHER_OWNER, "pocket-id", format!("https://other.example.test\n{ADMIN}")).await;

    let sessions = Sessions::load(pool.clone()).await.unwrap();
    let listed = sessions.open(ADMIN_OWNER, PROVIDER, None, None).await.unwrap();
    let via_telegram = sessions.open(ADMIN_OWNER, "telegram", None, None).await.unwrap();
    let other = sessions.open(OTHER_OWNER, PROVIDER, None, None).await.unwrap();
    let configured = Proxy::configured(ISSUER, KEY, &[ADMIN.into()]).unwrap().unwrap();
    let unlisted = Proxy::new(ISSUER, KEY).unwrap().unwrap();

    let with = |token: Option<&str>, cookie: Option<&str>| {
        let mut headers = HeaderMap::new();
        if let Some(token) = token {
            headers.insert(crate::session::SESSION_HEADER, HeaderValue::from_str(token).unwrap());
        }
        if let Some(cookie) = cookie {
            headers.insert(header::COOKIE, HeaderValue::from_str(&format!("tradoor_session={cookie}")).unwrap());
        }
        headers
    };
    let (configured, unlisted) = (Some(&configured), Some(&unlisted));

    assert!(admin(&sessions, &pool, configured, with(Some(&listed), None)).await, "the listed subject's Pocket ID session");
    assert!(!admin(&sessions, &pool, configured, with(Some(&other), None)).await, "another subject");
    assert!(!admin(&sessions, &pool, configured, with(Some(&via_telegram), None)).await, "the admin's account, opened another way");
    assert!(!admin(&sessions, &pool, unlisted, with(Some(&listed), None)).await, "no subject listed: nobody");
    assert!(!admin(&sessions, &pool, None, with(Some(&listed), None)).await, "no Pocket ID gate: nobody");
    assert!(!admin(&sessions, &pool, configured, with(None, None)).await, "no session");
    assert!(!admin(&sessions, &pool, configured, with(Some("not-a-live-session"), None)).await, "a made-up session");
    // Another site's request carries the cookie but cannot send the session
    // header: the cookie alone (or the page's word for it, unread) opens nothing.
    assert!(!admin(&sessions, &pool, configured, with(None, Some(&listed))).await, "the cookie without the header");
    assert!(!admin(&sessions, &pool, configured, with(Some(crate::session::FROM_COOKIE), Some(&listed))).await, "the header's word for a cookie the middleware did not read");

    // A signed-out session, and one ended by unlinking Pocket ID, no longer count.
    let later = sessions.open(ADMIN_OWNER, PROVIDER, None, None).await.unwrap();
    assert!(sessions.close(&listed).await.unwrap());
    assert!(!admin(&sessions, &pool, configured, with(Some(&listed), None)).await, "a signed-out session");
    assert!(admin(&sessions, &pool, configured, with(Some(&later), None)).await);
    client
        .execute("DELETE FROM account WHERE owner = $1 AND provider = $2", &[&ADMIN_OWNER, &PROVIDER])
        .await
        .unwrap();
    assert!(!admin(&sessions, &pool, configured, with(Some(&later), None)).await, "the subject no longer this account's key");
    sessions.close_via(ADMIN_OWNER, PROVIDER).await.unwrap();
    assert!(!admin(&sessions, &pool, configured, with(Some(&later), None)).await, "a session ended with its key");

    for owner in [ADMIN_OWNER, OTHER_OWNER] {
        client.execute("DELETE FROM account_session WHERE owner = $1", &[&owner]).await.unwrap();
        client.execute("DELETE FROM account WHERE owner = $1", &[&owner]).await.unwrap();
    }
}
