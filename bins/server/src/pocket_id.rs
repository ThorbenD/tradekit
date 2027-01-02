// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

//! An account key earned at the Pocket ID gate in front of this server.
//!
//! The admin's rights can be bound to Pocket ID users as well: each by the
//! OIDC subject the gate passes (`TRADOOR_ADMIN_OIDC_SUBJECTS`), never by a
//! name or an address the user could change. Only a session opened through
//! Pocket ID, of the account that holds such a subject as its key, is the
//! admin's (`admin_session`). None is listed unless set.

use anyhow::{Context, ensure};
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use deadpool_postgres::GenericClient;
use serde::Deserialize;
use serde_json::json;
use subtle::ConstantTimeEq;
use tradoor_store::now_ms;

use crate::api::{ApiError, ApiResult, AppState, owner};
use crate::session::{self, Sessions};

const PROVIDER: &str = "pocket-id";
const PROXY_HEADER: &str = "x-tradoor-pocket-proxy";
const USER_HEADER: &str = "x-forwarded-user";

pub struct Proxy {
    issuer: String,
    key: String,
    /// The admin's Pocket ID keys, as `account.subject` holds them.
    admins: Vec<String>,
}

impl Proxy {
    /// The proxy as the server is configured: none without an issuer and a
    /// key, and admin subjects only with both.
    pub fn configured(issuer: &str, key: &str, admins: &[String]) -> anyhow::Result<Option<Self>> {
        let admins: Vec<&str> = admins.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
        let Some(mut proxy) = Self::new(issuer, key)? else {
            ensure!(admins.is_empty(), "TRADOOR_ADMIN_OIDC_SUBJECTS needs TRADOOR_POCKET_ID_ISSUER and TRADOOR_POCKET_ID_PROXY_KEY");
            return Ok(None);
        };
        for subject in admins {
            ensure!(valid_subject(subject), "TRADOOR_ADMIN_OIDC_SUBJECTS must list Pocket ID user IDs, separated by commas");
            proxy.admins.push(format!("{}\n{subject}", proxy.issuer));
        }
        Ok(Some(proxy))
    }

    pub fn new(issuer: &str, key: &str) -> anyhow::Result<Option<Self>> {
        if issuer.is_empty() && key.is_empty() {
            return Ok(None);
        }
        ensure!(
            key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()),
            "TRADOOR_POCKET_ID_PROXY_KEY must be 64 hex characters"
        );
        ensure!(
            issuer.bytes().all(|b| b.is_ascii_graphic()),
            "TRADOOR_POCKET_ID_ISSUER must be an HTTPS issuer URL"
        );
        let url = reqwest::Url::parse(issuer).context("TRADOOR_POCKET_ID_ISSUER must be an HTTPS issuer URL")?;
        ensure!(
            url.scheme() == "https"
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "TRADOOR_POCKET_ID_ISSUER must be an HTTPS issuer URL"
        );
        Ok(Some(Self {
            issuer: issuer.to_owned(),
            key: key.to_owned(),
            admins: Vec::new(),
        }))
    }

    fn subject(&self, headers: &HeaderMap) -> Option<String> {
        let key = single(headers, PROXY_HEADER)?;
        if !bool::from(self.key.as_bytes().ct_eq(key.as_bytes())) {
            return None;
        }
        // Pocket ID uses opaque ASCII user IDs. Reject header lists as well as duplicate fields.
        let subject = single(headers, USER_HEADER)?;
        if !valid_subject(subject) {
            return None;
        }
        Some(format!("{}\n{subject}", self.issuer))
    }
}

fn valid_subject(subject: &str) -> bool {
    (1..=255).contains(&subject.len()) && subject.bytes().all(|b| b.is_ascii_graphic() && b != b',')
}

/// Whether the live session `session_hash` was opened through Pocket ID by an
/// account that holds one of the admin subjects. Nothing is read when none is set.
pub async fn admin_session(proxy: Option<&Proxy>, client: &impl GenericClient, session_hash: &str) -> anyhow::Result<bool> {
    let Some(admins) = proxy.map(|p| &p.admins).filter(|a| !a.is_empty()) else {
        return Ok(false);
    };
    let row = client
        .query_opt(
            "SELECT 1 FROM account_session s JOIN account a ON a.owner = s.owner
             WHERE s.token_hash = $1 AND s.provider = $2 AND a.provider = $2 AND a.subject = ANY($3)",
            &[&session_hash, &PROVIDER, admins],
        )
        .await?;
    Ok(row.is_some())
}

fn single<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let values = headers.get_all(name);
    let mut values = values.iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Signin,
    Create,
    Link,
}

#[derive(Deserialize)]
pub struct Request {
    mode: Mode,
}

/// On a gated request only, report whether this Pocket ID can open a Tradoor account.
pub async fn available(proxy: Option<&Proxy>, client: &impl GenericClient, headers: &HeaderMap) -> ApiResult<Option<bool>> {
    let Some(subject) = proxy.and_then(|proxy| proxy.subject(headers)) else {
        return Ok(None);
    };
    Ok(Some(
        client
            .query_opt("SELECT 1 FROM account WHERE provider = $1 AND subject = $2", &[&PROVIDER, &subject])
            .await?
            .is_some(),
    ))
}

pub async fn sign_in(State(state): State<AppState>, headers: HeaderMap, Json(body): Json<Request>) -> ApiResult<Response> {
    let proxy = state
        .pocket_id
        .as_deref()
        .ok_or_else(|| ApiError::not_found("Pocket ID sign-in is disabled"))?;
    exchange(&state.pool, &state.sessions, proxy, &headers, body.mode).await
}

async fn exchange(pool: &deadpool_postgres::Pool, sessions: &Sessions, proxy: &Proxy, headers: &HeaderMap, mode: Mode) -> ApiResult<Response> {
    let subject = proxy
        .subject(headers)
        .ok_or_else(|| ApiError::forbidden("open TradeKit through the Pocket ID sign-in first"))?;
    let browser_owner = owner(headers)?;
    let session_hash = crate::account::session_hash(headers);
    let mut client = pool.get().await?;
    let tx = client.transaction().await?;

    let link_session = match mode {
        Mode::Link => {
            let key = session_hash
                .as_ref()
                .ok_or_else(|| ApiError::forbidden("sign in to your TradeKit account before linking Pocket ID"))?;
            // Check the database as well so a concurrent sign-out or merge cannot leave a link on a stale account.
            let live = tx
                .query_opt(
                    "SELECT 1 FROM account_session WHERE token_hash = $1 AND owner = $2 FOR SHARE",
                    &[key, &browser_owner],
                )
                .await?;
            let account = tx
                .query_opt("SELECT 1 FROM account WHERE owner = $1 LIMIT 1 FOR SHARE", &[&browser_owner])
                .await?;
            if live.is_none() || account.is_none() {
                return Err(ApiError::forbidden("sign in to your TradeKit account before linking Pocket ID"));
            }
            add_key(&tx, &subject, &browser_owner).await?;
            Some(key)
        }
        Mode::Create if session_hash.is_none() => {
            // Keep the new account independent of any guest ID supplied by the browser.
            add_key(&tx, &subject, &session::fresh_token()).await?;
            None
        }
        Mode::Signin if session_hash.is_none() => None,
        _ => {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "this browser already has an account: link Pocket ID to it or sign out first".into(),
            ));
        }
    };

    let owner: String = tx
        .query_opt(
            "SELECT owner FROM account WHERE provider = $1 AND subject = $2 FOR SHARE",
            &[&PROVIDER, &subject],
        )
        .await?
        .ok_or_else(|| {
            ApiError(
                StatusCode::CONFLICT,
                "this Pocket ID has no TradeKit account yet: link an existing account or create one".into(),
            )
        })?
        .get(0);

    let response = if let Some(key) = link_session {
        let result = if owner == browser_owner {
            json!({ "state": "linked" })
        } else {
            let offer = crate::account::offer(&tx, key, &browser_owner, &owner, PROVIDER).await?;
            json!({ "state": "elsewhere", "offer": offer })
        };
        tx.commit().await?;
        Json(result).into_response()
    } else {
        let agent = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok());
        let token = Sessions::write_open(&tx, &owner, PROVIDER, None, agent).await?;
        tx.commit().await?;
        sessions.remember_open(&owner, &token);
        session::hand_over(&token, true, json!({ "state": "done" }))
    };
    Ok(([(header::CACHE_CONTROL, "no-store")], response).into_response())
}

async fn add_key(client: &impl GenericClient, subject: &str, owner: &str) -> ApiResult<()> {
    client
        .execute(
            "INSERT INTO account (provider, subject, owner, since, seen_at) VALUES ($1, $2, $3, $4, $4) ON CONFLICT (provider, subject) DO NOTHING",
            &[&PROVIDER, &subject, &owner, &now_ms()],
        )
        .await?;
    Ok(())
}

#[cfg(test)]
#[path = "pocket_id_tests.rs"]
mod tests;
