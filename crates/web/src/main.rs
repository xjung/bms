//! Driving adapter: a local web interface over the same use cases as the CLI.
//!
//! Nothing here decides anything about money. Every route hands its work to
//! [`bms_app`] and reshapes the answer for the browser, which is why the page
//! and the command line can never disagree about what a category means.
//!
//! The page itself is compiled into the binary, so the server is one file with
//! no assets to install beside it.

mod api;
mod error;
mod state;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use axum::Router;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use bms_adapters::SqliteStore;
use clap::Parser;
use tower_http::compression::CompressionLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use crate::state::AppState;

/// Default log level; raise it with `RUST_LOG=debug`.
const DEFAULT_LOG: &str = "info";

/// Longest a request may take before it is abandoned.
///
/// Every handler is one indexed query against a local file, so anything near
/// this is a bug rather than a slow disk.
const TIMEOUT: Duration = Duration::from_secs(15);

/// The page, compiled in so the binary needs nothing beside it.
const INDEX: &str = include_str!("../assets/index.html");

/// Its stylesheet.
const STYLES: &str = include_str!("../assets/app.css");

/// Its script.
const SCRIPT: &str = include_str!("../assets/app.js");

/// Serve the budget database over a local web interface.
#[derive(Debug, Parser)]
#[command(name = "bms-web", version, about, long_about = None)]
struct Cli {
    /// Path of the SQLite database; it is created if missing.
    #[arg(
        long,
        env = "BMS_DB",
        default_value = "bms.sqlite",
        value_name = "PATH"
    )]
    db: PathBuf,

    /// Address to listen on.
    ///
    /// The default is loopback on purpose: the database is a person's whole
    /// financial history and this server asks nobody who they are.
    #[arg(long, env = "BMS_ADDR", default_value = "127.0.0.1:8642")]
    addr: SocketAddr,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    let store = SqliteStore::open(&cli.db)
        .with_context(|| format!("opening database `{}`", cli.db.display()))?;

    let listener = tokio::net::TcpListener::bind(cli.addr)
        .await
        .with_context(|| format!("listening on {}", cli.addr))?;
    tracing::info!("bms is at http://{}", cli.addr);

    axum::serve(listener, router(AppState::new(store)))
        .with_graceful_shutdown(shutdown())
        .await
        .context("serving")
}

/// Every route, with the middleware they share.
fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/app.css", get(styles))
        .route("/app.js", get(script))
        .route("/api/meta", get(api::meta))
        .route("/api/transactions", get(api::transactions))
        .route("/api/summary", get(api::summary))
        .route("/api/categories", get(api::categories))
        .route("/api/categories/rename", post(api::rename_category))
        .route("/api/categories/remove", post(api::remove_category))
        .route("/api/rules", get(api::rules).post(api::set_rule))
        .route("/api/rules/remove", post(api::remove_rule))
        .layer((
            TraceLayer::new_for_http(),
            CompressionLayer::new(),
            TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, TIMEOUT),
        ))
        .with_state(state)
}

/// Serve a compiled-in asset with its media type.
///
/// Nothing is cached: the page ships inside the binary, so a rebuilt server
/// must never be read through a browser still holding yesterday's script. The
/// cost is a request over loopback.
fn asset(content_type: &'static str, body: &'static str) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-store, must-revalidate"),
            ),
        ],
        body,
    )
}

/// The page.
async fn index() -> impl IntoResponse {
    asset("text/html; charset=utf-8", INDEX)
}

/// Its stylesheet.
async fn styles() -> impl IntoResponse {
    asset("text/css; charset=utf-8", STYLES)
}

/// Its script.
async fn script() -> impl IntoResponse {
    asset("text/javascript; charset=utf-8", SCRIPT)
}

/// Resolve when the terminal asks the server to stop.
async fn shutdown() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("stopping");
}

/// Send diagnostics to standard error, as the command line does.
fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG)),
        )
        .with_target(false)
        .with_writer(std::io::stderr)
        .init();
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use bms_domain::{Money, Source, Transaction};
    use http_body_util::BodyExt;
    use time::macros::datetime;
    use tower::ServiceExt;

    use super::*;

    /// A router over an in-memory database holding one euro payment.
    fn served() -> Router {
        let store = SqliteStore::in_memory().expect("in-memory database opens");
        let currency = bms_domain::Currency::new("EUR").expect("EUR is a code");
        let transaction = Transaction::builder(
            Source::CardBank,
            datetime!(2026-07-19 10:15:00),
            Money::from_minor_units(-2000, currency),
            "MARKETPAY*FRESH",
        )
        .build();
        bms_app::TransactionRepository::save_all(&store, &[transaction])
            .expect("the batch is storable");
        router(AppState::new(store))
    }

    /// Send one request and read the status and the body back.
    async fn call(router: Router, request: Request<Body>) -> (StatusCode, String) {
        let response = router.oneshot(request).await.expect("the router answers");
        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("the body is readable")
            .to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    /// A GET of `uri`.
    fn get(uri: &str) -> Request<Body> {
        Request::builder()
            .uri(uri)
            .body(Body::empty())
            .expect("the request is well formed")
    }

    /// A POST of `payload` to `uri`.
    fn post(uri: &str, payload: &str) -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(payload.to_owned()))
            .expect("the request is well formed")
    }

    #[tokio::test]
    async fn the_page_is_served_without_being_cached() {
        let response = served()
            .oneshot(get("/"))
            .await
            .expect("the router answers");

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|value| value.to_str().ok()),
            Some("no-store, must-revalidate"),
            "a rebuilt binary must not be read through a stale script"
        );
    }

    #[tokio::test]
    async fn transactions_carry_both_amounts_and_their_direction() {
        let (status, body) = call(served(), get("/api/transactions")).await;

        assert_eq!(status, StatusCode::OK);
        let rows: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(rows[0]["description"], "MARKETPAY*FRESH");
        assert_eq!(rows[0]["amount"]["minor"], -2000);
        assert_eq!(rows[0]["amount"]["text"], "-20.00");
        assert_eq!(rows[0]["kind"], "expense");
        assert_eq!(rows[0]["category"], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn a_description_the_filter_excludes_is_left_out() {
        let (_, kept) = call(served(), get("/api/transactions?exclude=marketpay")).await;
        assert_eq!(kept, "[]", "matching is folded, so `marketpay` finds `MARKETPAY*`");

        let (_, blank) = call(served(), get("/api/transactions?exclude=%20")).await;
        assert!(
            blank.contains("MARKETPAY"),
            "an empty box must not exclude everything"
        );
    }

    #[tokio::test]
    async fn a_period_is_read_in_every_form_the_program_accepts() {
        let router = served();
        // The date control sends the last of these; the other two are what a
        // person writes by hand, and what the command line takes.
        for period in [
            "from=19/07/2026&to=19/07/2026",
            "from=19.07.2026&to=19.07.2026",
            "from=2026-07-19&to=2026-07-19",
        ] {
            let (status, body) =
                call(router.clone(), get(&format!("/api/transactions?{period}"))).await;
            assert_eq!(status, StatusCode::OK, "{period}");
            assert!(body.contains("MARKETPAY"), "{period} found nothing: {body}");
        }

        // Day and month are never the other way round: there is no 13th month.
        let (_, july) = call(router.clone(), get("/api/transactions?from=07/19/2026")).await;
        assert!(july.contains("not a date"), "{july}");

        let (_, august) = call(router, get("/api/transactions?from=01/08/2026")).await;
        assert_eq!(august, "[]", "the row is in July, so August is after it");
    }

    #[tokio::test]
    async fn a_filter_nobody_could_mean_is_a_bad_request() {
        let (status, body) = call(served(), get("/api/transactions?from=yesterday")).await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("not a date"), "{body}");

        let (status, body) = call(served(), get("/api/summary?group_by=weekday")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("not a grouping"), "{body}");
    }

    #[tokio::test]
    async fn a_pattern_rule_categorises_what_it_covers() {
        let router = served();
        let (status, body) = call(
            router.clone(),
            post(
                "/api/rules",
                r#"{"description":"MARKETPAY.*","category":"Подписки","regex":true}"#,
            ),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        let change: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(change["rule"]["matching"], "pattern");
        assert_eq!(change["updated"], 1);

        let (_, rows) = call(router, get("/api/transactions")).await;
        assert!(rows.contains("Подписки"), "the stored row took the category");
    }

    #[tokio::test]
    async fn a_pattern_that_does_not_compile_is_a_bad_request() {
        let (status, body) = call(
            served(),
            post(
                "/api/rules",
                r#"{"description":"MARKETPAY[","category":"Подписки","regex":true}"#,
            ),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("not a valid pattern"), "{body}");
    }

    #[tokio::test]
    async fn renaming_a_label_answers_with_what_it_did() {
        let router = served();
        call(
            router.clone(),
            post(
                "/api/rules",
                r#"{"description":"MARKETPAY*FRESH","category":"Подписки"}"#,
            ),
        )
        .await;

        let (status, body) = call(
            router.clone(),
            post(
                "/api/categories/rename",
                r#"{"from":"Подписки","to":"Путешествия"}"#,
            ),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        let answer: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(answer["kind"], "category");
        assert_eq!(answer["updated"], 1);

        let (_, categories) = call(router, get("/api/categories")).await;
        assert!(categories.contains("Путешествия"), "{categories}");
    }
}
