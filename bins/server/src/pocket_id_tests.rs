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
