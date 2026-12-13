//! The HTTP adapter: the routes, the page, and the state they share.
//!
//! A library rather than only a binary, because there are two front doors onto
//! the same server. `bms-web` runs it as a command, prints where it is
//! listening and waits for Ctrl-C; the Windows desktop app runs the very same
//! router on a thread of its own and shows it in a window. Neither can
//! disagree with the other about what a route does, because there is only one
//! of each.

mod api;
mod error;
mod state;
mod upload;

use std::time::Duration;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use tower_http::compression::CompressionLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

pub use crate::error::AppError;
pub use crate::state::AppState;

const UPLOAD_LIMIT: usize = 32 * 1024 * 1024;

const TIMEOUT: Duration = Duration::from_secs(15);

const RATES_TIMEOUT: Duration = Duration::from_secs(15 * 60);

const INDEX: &str = include_str!("../assets/index.html");

const STYLES: &str = include_str!("../assets/app.css");

const ICON: &str = include_str!("../assets/bms.svg");

const SCRIPTS: [(&str, &str); 14] = [
    ("main.js", include_str!("../assets/js/main.js")),
    ("i18n.js", include_str!("../assets/js/i18n.js")),
    ("state.js", include_str!("../assets/js/state.js")),
    ("dom.js", include_str!("../assets/js/dom.js")),
    ("server.js", include_str!("../assets/js/server.js")),
    ("theme.js", include_str!("../assets/js/theme.js")),
    ("period.js", include_str!("../assets/js/period.js")),
    ("fields.js", include_str!("../assets/js/fields.js")),
    ("import.js", include_str!("../assets/js/import.js")),
    ("ledger.js", include_str!("../assets/js/ledger.js")),
    ("report.js", include_str!("../assets/js/report.js")),
    ("budget.js", include_str!("../assets/js/budget.js")),
    ("categories.js", include_str!("../assets/js/categories.js")),
    ("conditions.js", include_str!("../assets/js/conditions.js")),
];

const PICO: &str = include_str!("../assets/vendor/pico.min.css");

const FONTS: &str = include_str!("../assets/vendor/fonts.css");

const FACES: [(&str, &[u8]); 10] = [
    (
        "inter-latin.woff2",
        include_bytes!("../assets/vendor/fonts/inter-latin.woff2"),
    ),
    (
        "inter-latin-ext.woff2",
        include_bytes!("../assets/vendor/fonts/inter-latin-ext.woff2"),
    ),
    (
        "inter-cyrillic.woff2",
        include_bytes!("../assets/vendor/fonts/inter-cyrillic.woff2"),
    ),
    (
        "inter-cyrillic-ext.woff2",
        include_bytes!("../assets/vendor/fonts/inter-cyrillic-ext.woff2"),
    ),
    (
        "jetbrains-mono-latin.woff2",
        include_bytes!("../assets/vendor/fonts/jetbrains-mono-latin.woff2"),
    ),
    (
        "jetbrains-mono-latin-ext.woff2",
        include_bytes!("../assets/vendor/fonts/jetbrains-mono-latin-ext.woff2"),
    ),
    (
        "jetbrains-mono-cyrillic.woff2",
        include_bytes!("../assets/vendor/fonts/jetbrains-mono-cyrillic.woff2"),
    ),
    (
        "jetbrains-mono-cyrillic-ext.woff2",
        include_bytes!("../assets/vendor/fonts/jetbrains-mono-cyrillic-ext.woff2"),
    ),
    (
        "space-grotesk-latin.woff2",
        include_bytes!("../assets/vendor/fonts/space-grotesk-latin.woff2"),
    ),
    (
        "space-grotesk-latin-ext.woff2",
        include_bytes!("../assets/vendor/fonts/space-grotesk-latin-ext.woff2"),
    ),
];

/// Serve the page and the API on an already-bound listener.
///
/// The listener is the caller's because the two callers want different things
/// from it: the command binds the address it was asked for and says so, while
/// the desktop app binds port zero and asks afterwards which one it got.
///
/// # Errors
///
/// Returns the [`std::io::Error`] that stopped the server accepting.
pub async fn serve(listener: tokio::net::TcpListener, state: AppState) -> std::io::Result<()> {
    axum::serve(listener, router(state)).await
}

/// Every route, with the middleware they share.
///
/// Handed a state, this is the whole server: what serves it — a listener in a
/// terminal, or a thread inside a window — is somebody else's business.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/app.css", get(styles))
        .route("/bms.svg", get(icon))
        .route("/js/{file}", get(script))
        .route("/pico.css", get(pico))
        .route("/fonts.css", get(fonts))
        .route("/fonts/{file}", get(face))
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
        .route(
            "/api/import/preview",
            post(api::preview).layer(DefaultBodyLimit::max(UPLOAD_LIMIT)),
        )
        .route("/api/categories", get(api::categories))
        .route("/api/categories/rename", post(api::rename_category))
        .route("/api/categories/remove", post(api::remove_category))
        .route("/api/rules", get(api::rules).post(api::set_rule))
        .route("/api/rules/preview", post(api::preview_rule))
        .route("/api/rules/remove", post(api::remove_rule))
        .route("/api/settings", post(api::set_settings))
        .route("/api/budget", get(api::budget).post(api::set_budget))
        .route("/api/budget/copy", post(api::copy_budget))
        .route("/api/budget/exclude", post(api::set_budget_exclude))
        .route("/api/budget/income", post(api::set_budget_income))
        .route("/api/budget/profit", get(api::budget_profit))
        .route("/api/groups", get(api::groups).post(api::set_group))
        .route("/api/groups/rename", post(api::rename_group))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            TIMEOUT,
        ))
        .merge(
            Router::new()
                .route("/api/rates", post(api::load_rates))
                .layer(TimeoutLayer::with_status_code(
                    StatusCode::REQUEST_TIMEOUT,
                    RATES_TIMEOUT,
                )),
        )
        .layer((TraceLayer::new_for_http(), CompressionLayer::new()))
        .with_state(state)
}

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

async fn index() -> impl IntoResponse {
    asset("text/html; charset=utf-8", INDEX)
}

async fn styles() -> impl IntoResponse {
    asset("text/css; charset=utf-8", STYLES)
}

async fn icon() -> impl IntoResponse {
    asset("image/svg+xml", ICON)
}

async fn script(axum::extract::Path(file): axum::extract::Path<String>) -> Response {
    let Some((_, body)) = SCRIPTS.iter().find(|(name, _)| *name == file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    asset("text/javascript; charset=utf-8", body).into_response()
}

async fn pico() -> impl IntoResponse {
    asset("text/css; charset=utf-8", PICO)
}

async fn fonts() -> impl IntoResponse {
    asset("text/css; charset=utf-8", FONTS)
}

async fn face(axum::extract::Path(file): axum::extract::Path<String>) -> Response {
    let Some((_, bytes)) = FACES.iter().find(|(name, _)| *name == file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("font/woff2")),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-store, must-revalidate"),
            ),
        ],
        *bytes,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use bms_adapters::SqliteStore;
    use bms_domain::{Money, Source, Transaction};
    use http_body_util::BodyExt;
    use time::UtcOffset;
    use time::macros::datetime;
    use tower::ServiceExt;

    use super::*;

    fn served() -> Router {
        let store = SqliteStore::in_memory().expect("in-memory database opens");
        let currency = bms_domain::Currency::new("EUR").expect("EUR is a code");
        let transaction = Transaction::builder(
            Source::new("demo").expect("a labelled source"),
            datetime!(2026-03-05 10:15:00),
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

    fn get(uri: &str) -> Request<Body> {
        Request::builder()
            .uri(uri)
            .body(Body::empty())
            .expect("the request is well formed")
    }

    fn post(uri: &str, payload: &str) -> Request<Body> {
        sent("POST", uri, payload)
    }

    fn put(uri: &str, payload: &str) -> Request<Body> {
        sent("PUT", uri, payload)
    }

    fn delete(uri: &str) -> Request<Body> {
        Request::builder()
            .method("DELETE")
            .uri(uri)
            .body(Body::empty())
            .expect("the request is well formed")
    }

    fn sent(method: &str, uri: &str, payload: &str) -> Request<Body> {
        Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(payload.to_owned()))
            .expect("the request is well formed")
    }

    const BY_HAND: &str = r#"{"date":"03/10/2026","source":"Наличные","description":"Рынок",
        "category":"Продукты","kind":"expense","amount":"12,50","currency":"EUR"}"#;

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
        for period in [
            "from=05/03/2026&to=05/03/2026",
            "from=05.03.2026&to=05.03.2026",
            "from=2026-03-05&to=2026-03-05",
        ] {
            let (status, body) =
                call(router.clone(), get(&format!("/api/transactions?{period}"))).await;
            assert_eq!(status, StatusCode::OK, "{period}");
            assert!(body.contains("MARKETPAY"), "{period} found nothing: {body}");
        }

        let (_, july) = call(router.clone(), get("/api/transactions?from=07/19/2026")).await;
        assert!(july.contains("not a date"), "{july}");

        let (_, august) = call(router, get("/api/transactions?from=01/08/2026")).await;
        assert_eq!(august, "[]", "the row is in July, so August is after it");
    }

    #[tokio::test]
    async fn a_filter_holding_several_values_keeps_any_of_them() {
        let router = served();
        for body in [
            r#"{"date":"03/10/2026","source":"Наличные","description":"Рынок",
                "category":"Продукты","kind":"expense","amount":"12,50","currency":"EUR"}"#,
            r#"{"date":"04/04/2026","source":"sample","description":"Зарплата",
                "category":"Доход","kind":"income","amount":"1000","currency":"RUB"}"#,
        ] {
            call(router.clone(), post("/api/transactions/manual", body)).await;
        }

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

        let (_, one) = call(router.clone(), get("/api/transactions?currency=RUB")).await;
        assert!(one.contains("Зарплата") && !one.contains("Рынок"), "{one}");

        let (_, none) = call(
            router.clone(),
            get("/api/transactions?currency=RUB&category=%D0%9F%D1%80%D0%BE%D0%B4%D1%83%D0%BA%D1%82%D1%8B"),
        )
        .await;
        assert_eq!(none, "[]", "a Продукты row in roubles does not exist");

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

    const STATEMENT: &str = "\
Дата и время отображения по счёту,Дата и время совершения,Тип операции,Описание,\
Сумма в валюте операции,Сумма в валюте счёта,Остаток после операции,Город,МСС категория
12.03.2026 13:59:44,05.03.2026 10:15:00,Безналичная оплата,MARKETPAY*FRESH,\
- 600000.00 VND,- 20.00 EUR,280.00 EUR,SOME CITY,9399
";

    const WORKBOOK: &[u8] = include_bytes!("../tests/fixtures/workbook.xlsx");

    const CARD_MAPPING: &str = "{\"source\":\"demo\",\"columns\":{\
        \"occurred_at\":\"Дата и время совершения\",\
        \"booked_at\":\"Дата и время отображения по счету\",\
        \"amount\":\"Сумма в валюте счёта\",\
        \"original_amount\":\"Сумма в валюте операции\",\
        \"description\":\"Описание\"}}";

    fn multipart(uri: &str, mapping: Option<&str>, name: &str, statement: &[u8]) -> Request<Body> {
        const EDGE: &str = "bmsbmsbms";
        let mut body = Vec::new();
        if let Some(mapping) = mapping {
            body.extend_from_slice(
                format!(
                    "--{EDGE}\r\nContent-Disposition: form-data; name=\"mapping\"\r\n\r\n\
                     {mapping}\r\n"
                )
                .as_bytes(),
            );
        }
        body.extend_from_slice(
            format!(
                "--{EDGE}\r\nContent-Disposition: form-data; name=\"files\"; \
                 filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(statement);
        body.extend_from_slice(format!("\r\n--{EDGE}--\r\n").as_bytes());
        Request::builder()
            .method("POST")
            .uri(uri)
            .header(
                "content-type",
                format!("multipart/form-data; boundary={EDGE}"),
            )
            .body(Body::from(body))
            .expect("the request is well formed")
    }

    fn upload(mapping: &str, name: &str, statement: &str) -> Request<Body> {
        multipart("/api/import", Some(mapping), name, statement.as_bytes())
    }

    fn preview(name: &str, statement: &[u8]) -> Request<Body> {
        multipart("/api/import/preview", None, name, statement)
    }

    async fn with_sources(router: &Router) {
        let (status, body) = call(
            router.clone(),
            post("/api/settings", r#"{"sources":"sample\ndemo"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    #[tokio::test]
    async fn a_preview_offers_the_columns_a_file_actually_has() {
        let router = served();

        let (status, body) = call(
            router.clone(),
            preview("Statement.csv", STATEMENT.as_bytes()),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{body}");
        let view: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(view["files"][0]["delimiter"], ",");
        let columns = view["files"][0]["columns"]
            .as_array()
            .expect("the columns are a list");
        assert_eq!(columns.len(), 9, "{body}");
        let executed = columns
            .iter()
            .find(|column| column["name"] == "Дата и время совершения")
            .expect("the header is offered");
        assert_eq!(executed["sample"][0], "05.03.2026 10:15:00");

        let (_, spreadsheet) = call(router, preview("workbook.xlsx", WORKBOOK)).await;
        let view: serde_json::Value = serde_json::from_str(&spreadsheet).expect("valid JSON");
        let reason = view["files"][0]["error"].as_str().expect("a reason");
        assert!(reason.contains("spreadsheet"), "{reason}");
        assert_eq!(view["files"][0]["columns"].as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn an_uploaded_statement_is_imported_once() {
        let router = served();
        with_sources(&router).await;

        let (status, body) = call(
            router.clone(),
            upload(CARD_MAPPING, "Statement.csv", STATEMENT),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{body}");
        let report: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(report["inserted"], 1);
        assert_eq!(report["files"][0]["name"], "Statement.csv");
        assert_eq!(report["files"][0]["parsed"], 1);
        assert_eq!(report["unresolved"][0], "MARKETPAY*FRESH");

        let (_, again) = call(router, upload(CARD_MAPPING, "Statement.csv", STATEMENT)).await;
        let report: serde_json::Value = serde_json::from_str(&again).expect("valid JSON");
        assert_eq!(report["inserted"], 0);
        assert_eq!(report["duplicates"], 1);
    }

    #[tokio::test]
    async fn a_matched_source_column_names_its_rows_without_a_chosen_source() {
        let router = served();

        let universal = "occurred_at,source,amount,currency,description\n\
                        2026-03-12 13:59:44,cash,-600000.00,VND,market\n";
        let from_column = "{\"columns\":{\"occurred_at\":\"occurred_at\",\"source\":\"source\",\
                          \"amount\":\"amount\",\"currency\":\"currency\",\
                          \"description\":\"description\"}}";
        let (status, body) = call(
            router.clone(),
            upload(from_column, "universal.csv", universal),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let report: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(report["inserted"], 1, "{body}");

        // A chosen source still has to be one Settings offers, and the
        // source sent as a constant is a chosen one.
        let chosen = "{\"source\":\"cash\",\"columns\":{\"occurred_at\":\"occurred_at\",\
                      \"amount\":\"amount\"}}";
        let constant = "{\"constants\":{\"source\":\"cash\"},\"columns\":{\"occurred_at\":\
                        \"occurred_at\",\"amount\":\"amount\"}}";
        for mapping in [chosen, constant] {
            let (status, body) =
                call(router.clone(), upload(mapping, "universal.csv", universal)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
            assert!(body.contains("Settings"), "{body}");
        }

        // No source from anywhere is still refused.
        let none = "{\"columns\":{\"occurred_at\":\"occurred_at\",\"amount\":\"amount\"}}";
        let (status, body) = call(router, upload(none, "universal.csv", universal)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("source"), "{body}");
    }

    #[tokio::test]
    async fn an_import_without_a_mapping_a_file_or_a_configured_source_is_refused() {
        let router = served();
        with_sources(&router).await;

        let horse = "{\"source\":\"horsebank\",\"columns\":{\"amount\":\"Сумма в валюте счёта\",\
                     \"occurred_at\":\"Дата и время совершения\"}}";
        let (status, body) = call(router.clone(), upload(horse, "x.txt", STATEMENT)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("horsebank"), "{body}");

        let (status, body) = call(served(), upload(CARD_MAPPING, "x.txt", STATEMENT)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("Settings"), "{body}");

        let empty = Request::builder()
            .method("POST")
            .uri("/api/import")
            .header("content-type", "multipart/form-data; boundary=edge")
            .body(Body::from("--edge--\r\n"))
            .expect("the request is well formed");
        let (status, body) = call(served(), empty).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("no mapping"), "{body}");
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

        assert!(csv.starts_with('\u{feff}'));
        let rows: Vec<&str> = csv.lines().collect();
        assert!(rows[0].ends_with("mcc;in_analytics"), "{}", rows[0]);
        assert!(
            rows[1].contains("demo;;;MARKETPAY*FRESH;;;-20.00;EUR;"),
            "{}",
            rows[1]
        );

        let (_, filtered) = call(router, get("/api/transactions.csv?exclude=marketpay")).await;
        assert_eq!(filtered.lines().count(), 1, "the header and nothing else");
    }

    #[tokio::test]
    async fn the_page_knows_its_theme_before_it_draws_anything() {
        let (status, page) = call(served(), get("/")).await;
        assert_eq!(status, StatusCode::OK);

        let reads = page.find("bms-theme").expect("the page reads the theme");
        let body = page.find("<body").expect("the page has a body");
        let script = page.find("<script").expect("the page has a script");
        assert!(reads < body, "the theme is read after the drawing starts");
        assert!(script < reads, "and not by anything but a script");
        assert!(
            page[..reads].contains("<head>"),
            "the theme is read outside the head"
        );
        assert!(
            page[..body].contains("data-theme") && page[..body].contains("colorScheme"),
            "the theme must reach the document and the controls the browser draws"
        );
    }

    #[tokio::test]
    async fn the_page_asks_nothing_of_the_internet() {
        let router = served();
        let (status, page) = call(router.clone(), get("/")).await;
        assert_eq!(status, StatusCode::OK);

        assert!(!page.contains("//fonts.googleapis.com"), "{page}");
        assert!(!page.contains("//fonts.gstatic.com"), "{page}");
        assert!(!page.contains("//cdn.jsdelivr.net"), "{page}");
        for reference in [
            "/pico.css",
            "/fonts.css",
            "/app.css",
            "/js/main.js",
            "/bms.svg",
        ] {
            assert!(
                page.contains(reference),
                "the page must ask for {reference}"
            );
        }

        for (name, _) in SCRIPTS {
            let (status, module) = call(router.clone(), get(&format!("/js/{name}"))).await;
            assert_eq!(status, StatusCode::OK, "{name}: {module}");
        }

        let (status, _) = call(router.clone(), get("/js/not-here.js")).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, icon) = call(router.clone(), get("/bms.svg")).await;
        assert_eq!(status, StatusCode::OK, "{icon}");
        assert!(icon.contains("viewBox=\"0 0 256 256\""), "{icon}");

        let (status, pico) = call(router.clone(), get("/pico.css")).await;
        assert_eq!(status, StatusCode::OK);
        assert!(pico.contains("--pico-"), "that is not Pico");

        let (status, fonts) = call(router.clone(), get("/fonts.css")).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            !fonts.contains("https://"),
            "a face is still fetched: {fonts}"
        );

        for (name, bytes) in FACES {
            let response = router
                .clone()
                .oneshot(get(&format!("/fonts/{name}")))
                .await
                .expect("the router answers");
            assert_eq!(response.status(), StatusCode::OK, "{name}");
            assert!(
                fonts.contains(&format!("/fonts/{name}")),
                "{name} is carried and never asked for"
            );
            assert_eq!(&bytes[..4], b"wOF2", "{name} is not a woff2 file");
        }

        let (status, _) = call(router, get("/fonts/nothing-here.woff2")).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn an_export_is_a_download_however_many_values_a_filter_holds() {
        let two = "%D0%9A%D0%B0%D1%84%D0%B5%0A%D0%9F%D1%80%D0%BE%D0%B4%D1%83%D0%BA%D1%82%D1%8B";
        let response = served()
            .oneshot(get(&format!("/api/transactions.csv?category={two}")))
            .await
            .expect("the router answers");

        assert_eq!(response.status(), StatusCode::OK);
        let disposition = response
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        assert!(disposition.starts_with("attachment;"), "{disposition}");
        assert!(!disposition.contains('\n'), "{disposition}");
    }

    #[tokio::test]
    async fn a_condition_rule_categorises_what_it_covers() {
        let router = served();
        let (status, body) = call(
            router.clone(),
            post(
                "/api/rules",
                r#"{"description":"description like \"MARKETPAY.*\" and amount > 15",
                    "category":"Подписки","condition":true}"#,
            ),
        )
        .await;

        assert_eq!(status, StatusCode::OK, "{body}");
        let change: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(change["rule"]["matching"], "condition");
        assert_eq!(change["updated"], 1, "the one row is 20.00 EUR");

        let (_, rows) = call(router.clone(), get("/api/transactions")).await;
        assert!(rows.contains("Подписки"), "the stored row took the category");

        let (_, body) = call(
            router,
            post(
                "/api/rules",
                r#"{"description":"description like \"MARKETPAY.*\" and amount > 1000",
                    "category":"Крупное","condition":true}"#,
            ),
        )
        .await;
        let change: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(change["updated"], 0);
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

        let (_, released) = call(
            router.clone(),
            post(
                "/api/transactions/category",
                &format!(r#"{{"fingerprint":"{fingerprint}"}}"#),
            ),
        )
        .await;
        assert!(released.contains(r#""pinned":false"#), "{released}");
        assert!(released.contains(r#""category":"Подписки""#), "{released}");
        let (_, body) = call(router, get("/api/transactions")).await;
        let rows: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(rows[0]["category"], "Подписки");
        assert_eq!(rows[0]["pinned"], false);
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

        let (_, listed) = call(
            router.clone(),
            get("/api/transactions?source=%D0%BD%D0%B0%D0%BB%D0%B8%D1%87%D0%BD%D1%8B%D0%B5"),
        )
        .await;
        assert!(listed.contains("Рынок"), "{listed}");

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

        let (_, listed) = call(router.clone(), get("/api/transactions")).await;
        assert!(listed.contains("Рынок, зелень"), "{listed}");
        assert_eq!(listed.matches("Рынок").count(), 1, "{listed}");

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
        let (_, listed) = call(router, get("/api/transactions")).await;
        assert!(
            listed.contains("Рынок") && listed.contains("Кофе"),
            "{listed}"
        );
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
            get("/api/transactions?exclude_categories=%D0%BF%D0%BE%D0%B4%D0%BF%D0%B8%D1%81%D0%BA%D0%B8"),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "[]", "the exclusion is folded, as every label is");
    }

    #[tokio::test]
    async fn a_condition_that_does_not_read_is_a_bad_request() {
        let (status, body) = call(
            served(),
            post(
                "/api/rules",
                r#"{"description":"colour = red","category":"Подписки","condition":true}"#,
            ),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("colour"), "{body}");
        assert!(body.contains("description, amount"), "{body}");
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

    #[tokio::test]
    async fn a_report_carries_no_single_total_until_a_currency_is_chosen() {
        let router = served();

        let (status, body) = call(router.clone(), get("/api/summary")).await;
        assert_eq!(status, StatusCode::OK);
        let report: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(
            report["approximate"],
            serde_json::Value::Null,
            "a currency nobody chose is not guessed at"
        );

        let (status, meta) = call(
            router.clone(),
            post("/api/settings", r#"{"main_currency":"eur"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let meta: serde_json::Value = serde_json::from_str(&meta).expect("valid JSON");
        assert_eq!(meta["main_currency"], "EUR");
        assert!(
            meta["rate_site"]
                .as_str()
                .is_some_and(|site| !site.is_empty()),
            "{meta}"
        );

        let (_, body) = call(router.clone(), get("/api/summary")).await;
        let report: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(report["approximate"]["currency"], "EUR");
        assert_eq!(report["approximate"]["net"]["minor"], -2000);

        call(
            router.clone(),
            post("/api/settings", r#"{"main_currency":""}"#),
        )
        .await;
        let (_, body) = call(router, get("/api/summary")).await;
        let report: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(report["approximate"], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn rates_are_not_read_until_there_is_a_currency_to_read_them_against() {
        let router = served();

        let (status, body) = call(
            router,
            post(
                "/api/rates",
                r#"{"from":"01/09/2026","to":"30/09/2026","currencies":"EUR\nRUB"}"#,
            ),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("currency"), "{body}");
    }

    #[tokio::test]
    async fn a_reading_the_page_should_not_have_asked_for_is_the_pages_fault() {
        let router = served();
        call(
            router.clone(),
            post("/api/settings", r#"{"main_currency":"EUR"}"#),
        )
        .await;
        let asking = |body: &str| call(router.clone(), post("/api/rates", body));

        let (status, body) =
            asking(r#"{"from":"01/09/2026","to":"30/09/2026","currencies":"EUR"}"#).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(body.contains("at least"), "{body}");

        let (status, body) =
            asking(r#"{"from":"01/01/2015","to":"30/09/2026","currencies":"EUR\nRUB"}"#).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(body.contains("weeks"), "{body}");

        let (status, body) =
            asking(r#"{"from":"30/09/2026","to":"01/09/2026","currencies":"EUR\nRUB"}"#).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(body.contains("period"), "{body}");
    }

    #[tokio::test]
    async fn a_currency_that_is_not_one_is_refused_with_the_code_in_the_message() {
        let router = served();

        let (status, body) =
            call(router, post("/api/settings", r#"{"main_currency":"euro"}"#)).await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("euro"), "{body}");
    }
}
