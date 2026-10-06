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
mod upload;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use bms_adapters::SqliteStore;
use clap::Parser;
use time::UtcOffset;
use tower_http::compression::CompressionLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use crate::state::AppState;

/// Default log level; raise it with `RUST_LOG=debug`.
const DEFAULT_LOG: &str = "info";

/// Largest statement upload accepted, in bytes.
///
/// A quarter of statement is tens of kilobytes; this is room for a year of
/// them at once and still small enough that a stray upload cannot fill memory.
const UPLOAD_LIMIT: usize = 32 * 1024 * 1024;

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

fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    // Read before the runtime exists: `time` will not read the time zone from
    // a program that already has threads, and a backup is named for the hour
    // a person took it.
    let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
    let store = SqliteStore::open(&cli.db)
        .with_context(|| format!("opening database `{}`", cli.db.display()))?;
    let state = AppState::new(store, cli.db.clone(), offset);

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("starting the runtime")?
        .block_on(serve(state, cli.addr))
}

/// Listen on `addr` until the terminal asks the server to stop.
///
/// # Errors
///
/// Returns an error if the address cannot be bound.
async fn serve(state: AppState, addr: SocketAddr) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("listening on {addr}"))?;
    tracing::info!("bms is at http://{addr}");

    axum::serve(listener, router(state))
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
        .route("/api/transactions.csv", get(api::export))
        .route("/api/transactions/category", post(api::pin_category))
        .route("/api/transactions/manual", post(api::add_transaction))
        .route(
            "/api/transactions/{fingerprint}",
            put(api::edit_transaction).delete(api::remove_transaction),
        )
        .route("/api/backup", post(api::backup))
        .route(
            "/api/import",
            post(api::import).layer(DefaultBodyLimit::max(UPLOAD_LIMIT)),
        )
        .route("/api/categories", get(api::categories))
        .route("/api/descriptions", get(api::descriptions))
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
            Source::demo(),
            datetime!(2026-07-19 10:15:00),
            Money::from_minor_units(-2000, currency),
            "MARKETPAY*FRESH",
        )
        .build();
        bms_app::TransactionRepository::save_all(&store, &[transaction])
            .expect("the batch is storable");
        router(AppState::new(
            store,
            PathBuf::from("bms.db"),
            UtcOffset::UTC,
        ))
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
        sent("POST", uri, payload)
    }

    /// A PUT of `payload` to `uri`.
    fn put(uri: &str, payload: &str) -> Request<Body> {
        sent("PUT", uri, payload)
    }

    /// A DELETE of `uri`.
    fn delete(uri: &str) -> Request<Body> {
        Request::builder()
            .method("DELETE")
            .uri(uri)
            .body(Body::empty())
            .expect("the request is well formed")
    }

    /// A request carrying a JSON body.
    fn sent(method: &str, uri: &str, payload: &str) -> Request<Body> {
        Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(payload.to_owned()))
            .expect("the request is well formed")
    }

    /// The row added by hand that the editing tests work on.
    const BY_HAND: &str = r#"{"date":"03/10/2026","source":"Наличные","description":"Рынок",
        "category":"Продукты","kind":"expense","amount":"12,50","currency":"EUR"}"#;

    /// Add [`BY_HAND`] and answer with its fingerprint.
    async fn written_by_hand(router: &Router) -> String {
        let (status, body) = call(router.clone(), post("/api/transactions/manual", BY_HAND)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let row: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(row["manual"], true, "the page needs to know it may edit it");
        row["fingerprint"]
            .as_str()
            .expect("a fingerprint")
            .to_owned()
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
    async fn a_filter_holding_several_values_keeps_any_of_them() {
        let router = served();
        // Two rows by hand, so there are three banks and three currencies.
        for body in [
            r#"{"date":"03/10/2026","source":"Наличные","description":"Рынок",
                "category":"Продукты","kind":"expense","amount":"12,50","currency":"EUR"}"#,
            r#"{"date":"04/12/2026","source":"sample","description":"Зарплата",
                "category":"Доход","kind":"income","amount":"1000","currency":"RUB"}"#,
        ] {
            call(router.clone(), post("/api/transactions/manual", body)).await;
        }

        // Lines, which is what the chips on the page send.
        let (status, body) = call(
            router.clone(),
            get(
                "/api/transactions?source=%D0%BD%D0%B0%D0%BB%D0%B8%D1%87%D0%BD%D1%8B%D0%B5%0Asample",
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let rows: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(rows.as_array().expect("an array").len(), 2, "{body}");

        // One value without a line break is still one value, so a request
        // written by hand reads as it always did.
        let (_, one) = call(router.clone(), get("/api/transactions?currency=RUB")).await;
        assert!(one.contains("Зарплата") && !one.contains("Рынок"), "{one}");

        // The lists are combined with "and".
        let (_, none) = call(
            router.clone(),
            get("/api/transactions?currency=RUB&category=%D0%9F%D1%80%D0%BE%D0%B4%D1%83%D0%BA%D1%82%D1%8B"),
        )
        .await;
        assert_eq!(none, "[]", "a Продукты row in roubles does not exist");

        // And one unusable line is still a bad request.
        let (status, said) = call(router, get("/api/transactions?currency=RUB%0Aeuro")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(said.contains("euro"), "{said}");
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

    /// One BankA-Bank record, as the extraction lays it out.
    const STATEMENT: &str = "\
22.07.2026 15:00:00

19.07.2026 10:15:00

Безналичная
оплата

MARKETPAY*FRESH - 600000.00
VND

- 20.00
EUR

280.00 EUR

VNM HA
NOI

9399
";

    /// A `multipart/form-data` upload of one statement.
    ///
    /// Written out by hand rather than with a client library: the point of the
    /// test is that the handler reads what a browser actually sends.
    fn upload(source: &str, name: &str, statement: &str) -> Request<Body> {
        const EDGE: &str = "bmsbmsbms";
        let body = [
            format!("--{EDGE}\r\n"),
            "Content-Disposition: form-data; name=\"source\"\r\n\r\n".to_owned(),
            format!("{source}\r\n"),
            format!("--{EDGE}\r\n"),
            format!("Content-Disposition: form-data; name=\"files\"; filename=\"{name}\"\r\n"),
            "Content-Type: text/plain\r\n\r\n".to_owned(),
            format!("{statement}\r\n"),
            format!("--{EDGE}--\r\n"),
        ]
        .concat();
        Request::builder()
            .method("POST")
            .uri("/api/import")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={EDGE}"),
            )
            .body(Body::from(body))
            .expect("the request is well formed")
    }

    #[tokio::test]
    async fn an_uploaded_statement_is_imported_once() {
        let router = served();

        let (status, body) = call(router.clone(), upload("demo", "BankA-Bank.txt", STATEMENT)).await;

        assert_eq!(status, StatusCode::OK, "{body}");
        let report: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(report["inserted"], 1);
        assert_eq!(report["files"][0]["name"], "BankA-Bank.txt");
        assert_eq!(report["files"][0]["parsed"], 1);
        // Nothing can be asked of a browser, so the description is reported.
        assert_eq!(report["unresolved"][0], "MARKETPAY*FRESH");

        // The same file again adds nothing: the fingerprints are already
        // stored, exactly as a second `bms import` would find.
        let (_, again) = call(router, upload("demo", "BankA-Bank.txt", STATEMENT)).await;
        let report: serde_json::Value = serde_json::from_str(&again).expect("valid JSON");
        assert_eq!(report["inserted"], 0);
        assert_eq!(report["duplicates"], 1);
    }

    #[tokio::test]
    async fn an_import_without_a_bank_or_a_file_is_refused() {
        // A bank nobody has a parser for is a perfectly good source for a row
        // added by hand, and no use at all for a statement file.
        let (status, body) = call(served(), upload("horsebank", "x.txt", STATEMENT)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("no parser registered"), "{body}");

        let empty = Request::builder()
            .method("POST")
            .uri("/api/import")
            .header("content-type", "multipart/form-data; boundary=edge")
            .body(Body::from("--edge--\r\n"))
            .expect("the request is well formed");
        let (status, body) = call(served(), empty).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("no bank"), "{body}");
    }

    #[tokio::test]
    async fn the_export_is_a_semicolon_file_of_the_filtered_rows() {
        let router = served();
        let response = router
            .clone()
            .oneshot(get("/api/transactions.csv"))
            .await
            .expect("the router answers");

        assert_eq!(response.status(), StatusCode::OK);
        let disposition = response
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        assert!(disposition.starts_with("attachment;"), "{disposition}");
        let body = response
            .into_body()
            .collect()
            .await
            .expect("the body is readable")
            .to_bytes();
        let csv = String::from_utf8_lossy(&body);

        // A byte order mark, so a spreadsheet reads the Cyrillic as UTF-8.
        assert!(csv.starts_with('\u{feff}'));
        let rows: Vec<&str> = csv.lines().collect();
        assert!(rows[0].ends_with("mcc;in_analytics"), "{}", rows[0]);
        assert!(
            rows[1].contains("demo;;;MARKETPAY*FRESH;;;-20.00;EUR;"),
            "{}",
            rows[1]
        );

        // The filters narrow the file the same way they narrow the ledger.
        let (_, filtered) = call(router, get("/api/transactions.csv?exclude=marketpay")).await;
        assert_eq!(filtered.lines().count(), 1, "the header and nothing else");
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
    async fn a_pinned_row_answers_to_nobody_but_the_page() {
        let router = served();
        let (_, body) = call(router.clone(), get("/api/transactions")).await;
        let rows: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        let fingerprint = rows[0]["fingerprint"].as_str().expect("a fingerprint");
        assert_eq!(rows[0]["pinned"], false);

        let (status, body) = call(
            router.clone(),
            post(
                "/api/transactions/category",
                &format!(r#"{{"fingerprint":"{fingerprint}","category":"Услуги"}}"#),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let pinned: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(pinned["category"], "Услуги");

        // A rule for the same description leaves it where it is.
        let (_, change) = call(
            router.clone(),
            post(
                "/api/rules",
                r#"{"description":"MARKETPAY*FRESH","category":"Подписки"}"#,
            ),
        )
        .await;
        let change: serde_json::Value = serde_json::from_str(&change).expect("valid JSON");
        assert_eq!(change["updated"], 0);
        let (_, body) = call(router.clone(), get("/api/transactions")).await;
        let rows: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(rows[0]["category"], "Услуги");
        assert_eq!(rows[0]["pinned"], true);

        // Released, and the rule reaches it.
        let (_, released) = call(
            router.clone(),
            post(
                "/api/transactions/category",
                &format!(r#"{{"fingerprint":"{fingerprint}"}}"#),
            ),
        )
        .await;
        assert!(released.contains(r#""pinned":false"#), "{released}");
        call(
            router.clone(),
            post(
                "/api/rules",
                r#"{"description":"MARKETPAY*FRESH","category":"Подписки"}"#,
            ),
        )
        .await;
        let (_, body) = call(router, get("/api/transactions")).await;
        assert!(body.contains(r#""category":"Подписки""#), "{body}");
    }

    #[tokio::test]
    async fn a_row_added_by_hand_lands_in_the_ledger() {
        let router = served();

        let (status, body) = call(
            router.clone(),
            post(
                "/api/transactions/manual",
                r#"{"date":"03/10/2026","source":"Наличные","description":"Рынок",
                    "category":"Продукты","kind":"expense","amount":"12,50","currency":"EUR"}"#,
            ),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{body}");
        let row: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(
            row["amount"]["text"], "-12.50",
            "the direction set the sign"
        );
        assert_eq!(
            row["source"], "наличные",
            "a bank nobody parses is still one"
        );
        assert_eq!(row["category"], "Продукты");

        // It is a transaction like any other: listed, and filtered by its bank.
        let (_, listed) = call(
            router.clone(),
            get("/api/transactions?source=%D0%BD%D0%B0%D0%BB%D0%B8%D1%87%D0%BD%D1%8B%D0%B5"),
        )
        .await;
        assert!(listed.contains("Рынок"), "{listed}");

        // And it is fingerprinted, so the same row twice is one row.
        let (status, again) = call(
            router,
            post(
                "/api/transactions/manual",
                r#"{"date":"03/10/2026","source":"Наличные","description":"Рынок",
                    "category":"Продукты","kind":"expense","amount":"12,50","currency":"EUR"}"#,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(again.contains("already stored"), "{again}");
    }

    #[tokio::test]
    async fn a_row_added_by_hand_can_be_corrected_and_taken_out_again() {
        let router = served();
        let fingerprint = written_by_hand(&router).await;

        let (status, body) = call(
            router.clone(),
            put(
                &format!("/api/transactions/{fingerprint}"),
                r#"{"date":"03/10/2026","source":"Наличные","description":"Рынок, зелень",
                    "category":"Продукты","kind":"expense","amount":"125,00","currency":"EUR"}"#,
            ),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{body}");
        let corrected: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(corrected["amount"]["text"], "-125.00");
        assert_eq!(corrected["description"], "Рынок, зелень");
        assert_eq!(corrected["manual"], true);
        let now = corrected["fingerprint"].as_str().expect("a fingerprint");
        assert_ne!(now, fingerprint, "a correction changes what the row is");

        // The ledger holds the correction and nothing else.
        let (_, listed) = call(router.clone(), get("/api/transactions")).await;
        assert!(listed.contains("Рынок, зелень"), "{listed}");
        assert_eq!(listed.matches("Рынок").count(), 1, "{listed}");

        // The old fingerprint names nothing now, which is a stale page rather
        // than a bad request.
        let (status, body) = call(
            router.clone(),
            delete(&format!("/api/transactions/{fingerprint}")),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

        let (status, body) =
            call(router.clone(), delete(&format!("/api/transactions/{now}"))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains("Рынок, зелень"), "it names what is gone");
        let (_, listed) = call(router, get("/api/transactions")).await;
        assert!(!listed.contains("Рынок"), "{listed}");
    }

    #[tokio::test]
    async fn a_row_a_bank_exported_is_not_editable() {
        let router = served();
        let (_, body) = call(router.clone(), get("/api/transactions")).await;
        let rows: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(rows[0]["manual"], false);
        let imported = rows[0]["fingerprint"].as_str().expect("a fingerprint");

        let (changed, said) = call(
            router.clone(),
            put(&format!("/api/transactions/{imported}"), BY_HAND),
        )
        .await;
        let (removed, _) = call(
            router.clone(),
            delete(&format!("/api/transactions/{imported}")),
        )
        .await;

        assert_eq!(changed, StatusCode::BAD_REQUEST);
        assert_eq!(removed, StatusCode::BAD_REQUEST);
        assert!(said.contains("came from a statement"), "{said}");
        // And it is still there.
        let (_, listed) = call(router, get("/api/transactions")).await;
        assert!(listed.contains("MARKETPAY"), "{listed}");
    }

    #[tokio::test]
    async fn correcting_a_row_into_one_that_exists_is_refused() {
        let router = served();
        let first = written_by_hand(&router).await;
        call(
            router.clone(),
            post(
                "/api/transactions/manual",
                r#"{"date":"03/10/2026","source":"Наличные","description":"Кофе",
                    "kind":"expense","amount":"3,00","currency":"EUR"}"#,
            ),
        )
        .await;

        let (status, body) = call(
            router.clone(),
            put(
                &format!("/api/transactions/{first}"),
                r#"{"date":"03/10/2026","source":"Наличные","description":"Кофе",
                    "kind":"expense","amount":"3,00","currency":"EUR"}"#,
            ),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("already stored"), "{body}");
        // Neither row was lost in the refusing.
        let (_, listed) = call(router, get("/api/transactions")).await;
        assert!(
            listed.contains("Рынок") && listed.contains("Кофе"),
            "{listed}"
        );
    }

    #[tokio::test]
    async fn the_descriptions_behind_a_label_are_what_a_split_asks_about() {
        let router = served();
        // Two rows carrying one bank label, as a statement would leave them.
        for (description, amount) in [("Ольга П.", "20,00"), ("Между своими счетами", "5,00")]
        {
            call(
                router.clone(),
                post(
                    "/api/transactions/manual",
                    &format!(
                        r#"{{"date":"03/10/2026","source":"demo","description":"{description}",
                            "category":"Переводы","kind":"income","amount":"{amount}",
                            "currency":"EUR"}}"#
                    ),
                ),
            )
            .await;
        }

        let (status, body) = call(
            router,
            get("/api/descriptions?label=%D0%BF%D0%B5%D1%80%D0%B5%D0%B2%D0%BE%D0%B4%D1%8B"),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{body}");
        let usage: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        let descriptions: Vec<&str> = usage
            .as_array()
            .expect("an array")
            .iter()
            .map(|entry| entry["description"].as_str().expect("a description"))
            .collect();
        assert_eq!(descriptions.len(), 2, "{body}");
        assert!(descriptions.contains(&"Ольга П."), "{body}");
        // The label is folded, so the spelling the page shows finds the rows.
        assert_eq!(usage[0]["totals"][0]["currency"], "EUR");
        assert!(usage[0]["transactions"].as_u64().is_some());
    }

    #[tokio::test]
    async fn a_fingerprint_nobody_could_mean_is_a_bad_request() {
        let (status, body) = call(
            served(),
            post(
                "/api/transactions/category",
                r#"{"fingerprint":"not a fingerprint","category":"Подписки"}"#,
            ),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("fingerprint"), "{body}");
    }

    #[tokio::test]
    async fn a_category_can_be_left_out_of_a_report() {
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
            router,
            get("/api/transactions?exclude_categories=%D0%B2%D0%B8%D0%B7%D1%8B"),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "[]", "the exclusion is folded, as every label is");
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
