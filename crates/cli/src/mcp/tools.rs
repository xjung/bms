//! The tools an assistant session is offered: the universal CSV format and
//! the two apps' own reference, plus the importer's parser as a read-only
//! checker of files.
//!
//! Nothing here reads a database or reaches a network — live data belongs to
//! `bms` and `bms-web`, and the `web_reference` tool says how to ask them for
//! it. The tool descriptions and the reference texts are the assistant's
//! documentation: they are written for it, not for a person at a terminal.

use std::path::Path;

use bms_adapters::{FileStatementReader, UniversalCsvParser, preview};
use bms_app::{Field, ImportPlan, StatementParser, StatementReader};
use bms_domain::Source;
use serde_json::{Value, json};

/// What one tool call produced.
#[derive(Debug)]
pub(crate) enum Outcome {
    /// Text for the assistant to read.
    Text(String),
    /// The tool ran and failed; the text says why.
    Failed(String),
}

/// The tools of one session.
pub(crate) struct Tools;

impl Tools {
    /// A session's tools.
    pub(crate) fn new() -> Self {
        Self
    }

    /// Every tool on offer, as `tools/list` tells them.
    pub(crate) fn list(&self) -> Vec<Value> {
        vec![
            spec_tool(),
            preview_tool(),
            validate_tool(),
            cli_reference_tool(),
            web_reference_tool(),
        ]
    }

    /// Call one tool by name.
    ///
    /// # Errors
    ///
    /// Returns the complaint when no tool of that name exists; a tool that ran
    /// and failed is an [`Outcome::Failed`], not an error.
    pub(crate) fn call(&self, name: &str, arguments: &Value) -> Result<Outcome, String> {
        match name {
            "universal_csv_spec" => Ok(spec()),
            "preview_statement" => Ok(preview_statement(arguments)),
            "validate_universal_csv" => Ok(validate(arguments)),
            "cli_reference" => Ok(Outcome::Text(cli_reference())),
            "web_reference" => Ok(Outcome::Text(web_reference())),
            other => Err(format!("`{other}` is not one of this server's tools")),
        }
    }
}

fn spec_tool() -> Value {
    json!({
        "name": "universal_csv_spec",
        "description": "The universal CSV import format, complete: the columns, the reading \
                        rules, the value formats, and how to write a script that converts a \
                        bank export into it. Read this before writing a converter.",
        "inputSchema": { "type": "object", "properties": {} }
    })
}

fn preview_tool() -> Value {
    json!({
        "name": "preview_statement",
        "description": "Look at a statement file the way the app's matching table would: its \
                        delimiter, its header columns, and a few sample values of each. For \
                        judging a bank export before writing a converter. Text CSV only — a \
                        spreadsheet or a PDF is refused with instructions.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Path of the statement file." }
            },
            "required": ["path"]
        }
    })
}

fn validate_tool() -> Value {
    json!({
        "name": "validate_universal_csv",
        "description": "Run the importer's own parser over a universal CSV file, storing \
                        nothing and touching no database. Reports the parsed row count and \
                        every skipped row with the parser's reason, plus `clean` for a quick \
                        glance. Iterate a converting script until this reports zero skipped.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Path of the universal CSV file." },
                "source": {
                    "type": "string",
                    "description": "Record every row under this label instead of the file's \
                                    own `source` column."
                }
            },
            "required": ["path"]
        }
    })
}

fn cli_reference_tool() -> Value {
    json!({
        "name": "cli_reference",
        "description": "Every `bms` subcommand with its flags, the shared filters, and \
                        examples — the command line app as a reference. Run the commands \
                        from a terminal; this server runs nothing.",
        "inputSchema": { "type": "object", "properties": {} }
    })
}

fn web_reference_tool() -> Value {
    json!({
        "name": "web_reference",
        "description": "How `bms-web` starts, every HTTP route it serves, the filter \
                        vocabulary, and curl examples for reading live metadata and data \
                        from the running app. Use these routes directly from a terminal — \
                        this server itself reads no database.",
        "inputSchema": { "type": "object", "properties": {} }
    })
}

/// The format's reference, written for an assistant about to convert a bank
/// export into it.
fn spec() -> Outcome {
    Outcome::Text(spec_markdown())
}

fn preview_statement(arguments: &Value) -> Outcome {
    let path = match text_arg(arguments, "path") {
        Ok(path) => path,
        Err(complaint) => return Outcome::Failed(complaint),
    };
    let bytes = match read_statement(&path) {
        Ok(bytes) => bytes,
        Err(complaint) => return Outcome::Failed(complaint),
    };
    if let Some(reason) = why_unreadable(&file_name(&path), &bytes) {
        return Outcome::Failed(reason);
    }
    match preview(&bytes) {
        Ok(file) => Outcome::Text(
            json!({
                "delimiter": (file.delimiter as char).to_string(),
                "columns": file.columns.iter().map(|column| json!({
                    "name": column.name,
                    "sample": column.sample,
                })).collect::<Vec<_>>(),
            })
            .to_string(),
        ),
        Err(error) => Outcome::Failed(error.to_string()),
    }
}

fn validate(arguments: &Value) -> Outcome {
    let path = match text_arg(arguments, "path") {
        Ok(path) => path,
        Err(complaint) => return Outcome::Failed(complaint),
    };
    let mut plan = ImportPlan::identity();
    if let Some(source) = optional_arg(arguments, "source") {
        match Source::new(&source) {
            Ok(source) => plan = plan.with_source(source),
            Err(error) => return Outcome::Failed(error.to_string()),
        }
    }
    if let Err(complaint) = plan.validate() {
        return Outcome::Failed(complaint);
    }
    let bytes = match read_statement(&path) {
        Ok(bytes) => bytes,
        Err(complaint) => return Outcome::Failed(complaint),
    };
    match UniversalCsvParser::new().parse(&plan, &bytes) {
        Ok(statement) => Outcome::Text(
            json!({
                "parsed": statement.transactions.len(),
                "skipped": statement.skipped.iter().map(|record| json!({
                    "reason": record.reason,
                    "row": record.raw,
                })).collect::<Vec<_>>(),
                "clean": statement.skipped.is_empty(),
            })
            .to_string(),
        ),
        Err(error) => Outcome::Failed(error.to_string()),
    }
}

/// Why bytes that are not a text statement cannot be looked at: the same
/// judgement the app's matching table makes, with the script-shaped way out.
fn why_unreadable(name: &str, bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(b"PK") || bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return Some(format!(
            "`{name}` is a spreadsheet, not text; convert it to the universal CSV first — \
             see the `universal_csv_spec` tool"
        ));
    }
    if bytes.starts_with(b"%PDF") {
        return Some(format!(
            "`{name}` is a PDF; export or convert it to a CSV first — see the \
             `universal_csv_spec` tool"
        ));
    }
    None
}

fn text_arg(arguments: &Value, name: &str) -> Result<String, String> {
    optional_arg(arguments, name)
        .ok_or_else(|| format!("the `{name}` argument is missing; give it as text"))
}

fn optional_arg(arguments: &Value, name: &str) -> Option<String> {
    arguments
        .get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn read_statement(path: &str) -> Result<Vec<u8>, String> {
    FileStatementReader::new()
        .read(Path::new(path))
        .map_err(|error| error.to_string())
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(
        || path.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The reference itself. The header row is built from the parser's own field
/// list, so it cannot drift; the prose around it is pinned by a test that
/// walks the same list.
fn spec_markdown() -> String {
    let header = Field::ALL
        .iter()
        .map(|field| field.as_str())
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "# The universal CSV format

One text format every bank's statement is converted into before it is
imported. A file whose header row spells these columns imports as-is;
anything else goes through the app's matching table instead.

The header row, ready to emit from a script — order does not matter, and
matching ignores case and spacing:

    {header}

## The columns

| column | must be | holds |
|---|---|---|
| `occurred_at` | a column | when the operation happened |
| `booked_at` | | when it was booked, when the bank says so separately |
| `source` | a column, or a run-wide choice | the label this statement came under |
| `account` | | account name |
| `card` | | masked card number |
| `description` | | merchant or counterparty text; absent becomes `-` |
| `operation_type` | | the bank's own name for the kind of operation |
| `category` | | category label as the statement spells it |
| `amount` | a column | signed amount in the account's currency |
| `currency` | | ISO code of `amount`'s currency |
| `original_amount` | | signed amount in the operation's own currency |
| `original_currency` | | ISO code of `original_amount`'s currency |
| `city` | | where the operation happened |
| `mcc` | | merchant category code; one that does not parse is dropped |
| `status` | | settlement status; rows that are not settled are skipped |

`amount` and `occurred_at` can never be filled by a constant — they are facts
about single rows.

## Reading rules

- Encoding: a UTF-8 BOM is stripped, UTF-8 is tried, then Windows-1251.
- The delimiter is sniffed from the first line: `;`, `,` or tab, whichever
  separates most outside quotes (`,` when nothing does).
- Every value is trimmed; column order is irrelevant; rows may vary in width.
- A `booked_at` of `В обработке` or `pending` skips the row — the bank has
  not settled it yet.
- `status` folded to `ok` means settled; any other value skips the row.

## Values

- Dates: `YYYY-MM-DD`, `DD.MM.YYYY` or `DD/MM/YYYY`, optionally followed by
  `HH:MM` or `HH:MM:SS`; midnight is assumed when no time is given.
- Amounts: signed, up to two decimals, one `,` or `.` as the separator —
  `-1234.56`, `-1 234,56` and `−1 234.56` all read. Group separators may be
  spaces (plain, narrow or thin) or an apostrophe; a three-digit fraction is
  read back as a group.
- Currency, in order: the `currency` column, a run-wide constant, or a code
  riding in the amount cell (`- 15.53 EUR`). A row with none is skipped.
- `original_amount` takes `amount`'s sign when the two disagree, and is
  dropped when its currency is the account's own.

## Writing a converting script

1. Inspect the export — `preview_statement` shows any text CSV's delimiter,
   columns and samples, whatever the bank named them.
2. Emit UTF-8 (a BOM is fine), the header row above, and one row per
   operation: a signed `amount`, an `occurred_at` in
   `YYYY-MM-DD HH:MM:SS`, text quoted when it contains the delimiter.
3. Give every row a `source`: any short label, folded like every label in
   this program — lowercase, `ё` becomes `е`, spacing collapsed. The file's
   own column is trusted as-is; a run-wide chosen source must be one of
   Settings' `sources` lines, which the app's `/api/meta` route lists.
4. Iterate until `validate_universal_csv` reports zero skipped rows; then
   import with the app — `bms import FILE`, or the web app's Import dialog.

Importing is idempotent: the same rows arrive again as duplicates, never
twice. The export at `/api/transactions.csv` is a different interchange
format — do not aim a script at it as though it were this one.
"
    )
}

/// The command line app, as a reference.
fn cli_reference() -> String {
    "\
# The bms command line

`bms [--db PATH] COMMAND` — the database defaults to the system's data
directory (`~/.local/share/bms/bms.sqlite` on Linux,
`%LOCALAPPDATA%\\bms\\bms.sqlite` on Windows); `BMS_DB` names it too.

| command | does |
|---|---|
| `import [-s/--source SOURCE] FILE...` | load universal CSV files; without `-s`, each row's own `source` column decides; idempotent |
| `list [--limit N] [filters]` | stored transactions, newest first |
| `summary [--group-by CATEGORY\\|GROUP\\|MONTH\\|SOURCE] [filters]` | aggregates |
| `categories list` | the approved vocabulary and what needs reviewing |
| `categories rename FROM TO` | rename a category, or map a bank label onto one |
| `categories remove NAME` | forget a category, or one label |
| `rules list` | every rule, as its sentence |
| `rules set SENTENCE CATEGORY` | map a condition sentence to a category; re-decides stored history |
| `rules remove SENTENCE` | forget a rule, leaving transactions as they are |
| `backup [--into DIR]` | copy the database beside itself |
| `budget [MONTH]` | a month's plan against what it cost (`YYYY-MM`; current by default) |
| `profit [--from MONTH] [--months N]` | planned beside actual, month by month (at most 60) |
| `rates load --from DATE --to DATE` | download exchange rates for the store's currencies |

Filters, shared by `list` and `summary`: `--from` and `--to`
(`YYYY-MM-DD`, `DD.MM.YYYY` or `DD/MM/YYYY`), repeatable `--source`,
`--category`, `--group`, `--currency`, `--kind income/expense`,
`--exclude-category`, and `--analytics-only`.

A rule sentence is a condition about one transaction; one merchant included
as `description = \"POS MARKET 000123\"`, a wider net as
`description like \"TAXI\\*.*\" and amount > 100`.

    bms import --source 'demo bank' statement.csv
    bms list --from 2026-07-01 --to 2026-07-31 --kind expense
    bms summary --group-by category
    bms backup
"
    .to_owned()
}

/// The web app, as a reference — including how to read live data from it,
/// which is the assistant's job, not this server's.
fn web_reference() -> String {
    "\
# The bms-web app

`bms-web [--db PATH] [--addr ADDR]` serves one page and a JSON API on the
loopback only — `http://127.0.0.1:8642` by default (`BMS_ADDR` names another
address, `BMS_DB` the database). No authentication: it is trusted local. The
desktop app runs the same router in a window on a port of its own.

## Reading the app from a terminal

    curl -s http://127.0.0.1:8642/api/meta | jq
    curl -s 'http://127.0.0.1:8642/api/transactions?from=2026-12-01&kind=expense&limit=10' | jq
    curl -s 'http://127.0.0.1:8642/api/summary?group_by=category&from=2026-12-01' | jq

## Routes

JSON in and out unless noted; errors are `{\"error\": \"...\"}`.

| method + path | purpose |
|---|---|
| GET `/api/meta` | sources, import sources, categories, groups, currencies, main currency |
| GET `/api/transactions` | the ledger; filters and `limit`, a page of 500 |
| GET `/api/transactions.csv` | the same rows as a semicolon+BOM CSV export — a different format from the universal CSV |
| GET `/api/summary` | aggregates; `group_by=category\\|group\\|month\\|source` |
| GET `/api/categories` | the vocabulary, and labels waiting for review |
| GET `/api/rules` | every rule, as its sentence |
| GET `/api/groups` | budget groups and their categories |
| GET `/api/budget` | a month's plan against what it cost (`?month=YYYY-MM`) |
| GET `/api/budget/profit` | planned beside actual over months |
| GET `/api/rates` | stored rates for a period |
| POST `/api/import/preview` | multipart `files`; columns and samples, stores nothing |
| POST `/api/import` | multipart `mapping` (JSON) + `files`; inserts, idempotent |
| POST `/api/settings` | `main_currency`, `income_groups`, `sources` (newline-separated lists) |
| POST `/api/rules`, `/api/rules/remove` | set or forget a rule; setting re-decides history |
| POST `/api/rules/preview` | the same SQL the update runs, dry |
| POST `/api/categories/rename`, `/api/categories/remove` | the vocabulary |
| POST `/api/transactions/category` | pin a category, or release it |
| POST `/api/transactions/manual` | add a row written by hand |
| PUT, DELETE `/api/transactions/{fingerprint}` | edit or remove a hand-written row |
| POST `/api/groups`, `/api/groups/rename` | assign a category, rename a group |
| POST `/api/budget`, `/api/budget/copy`, `/api/budget/exclude`, `/api/budget/income` | the plan |
| POST `/api/rates` | download rates — the app's only internet reach |
| POST `/api/backup` | copy the database |

## Filters

`from`, `to` (all three date spellings), `source`, `category`, `group`,
`currency`, `kind=income/expense`, `analytics_only`, `exclude_categories`,
`limit`. Several values of one filter are newline-separated inside the one
parameter: `category=Groceries%0ATaxi`.

## Notes

Uploads are capped at 32 MB; a request has 15 s (loading rates, 15 min). A
web import with a chosen `source` requires it to be one of Settings'
`sources` lines; a file's own `source` column is trusted as-is.
"
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("bms-mcp-{name}-{}.tmp", std::process::id()));
        std::fs::write(&path, bytes).expect("the temporary directory is writable");
        path
    }

    fn universal_header() -> String {
        Field::ALL
            .iter()
            .map(|field| field.as_str())
            .collect::<Vec<_>>()
            .join(",")
    }

    #[test]
    fn the_spec_names_every_column_the_parser_knows() {
        let spec = spec_markdown();
        for field in Field::ALL {
            assert!(
                spec.contains(&format!("`{}`", field.as_str())),
                "the spec must name `{}`",
                field.as_str()
            );
        }
        assert!(
            spec.contains(&universal_header()),
            "the ready-to-emit header row is spelled out"
        );
    }

    #[test]
    fn the_cli_reference_names_every_command() {
        let reference = cli_reference();
        for command in [
            "import",
            "list",
            "summary",
            "categories rename",
            "rules set",
            "backup",
            "budget",
            "profit",
            "rates load",
        ] {
            assert!(
                reference.contains(command),
                "the reference names `{command}`"
            );
        }
        assert!(reference.contains("--analytics-only"), "{reference}");
        assert!(reference.contains("BMS_DB"), "{reference}");
    }

    #[test]
    fn the_web_reference_names_the_reading_routes_and_their_filters() {
        let reference = web_reference();
        for route in [
            "/api/meta",
            "/api/transactions",
            "/api/summary",
            "/api/import",
            "/api/settings",
        ] {
            assert!(reference.contains(route), "the reference names `{route}`");
        }
        assert!(reference.contains("8642"), "{reference}");
        assert!(reference.contains("newline-separated"), "{reference}");
    }

    #[test]
    fn the_offered_tools_are_exactly_the_reference_desk() {
        let offered = Tools::new().list();
        let names: Vec<&str> = offered
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert_eq!(
            names,
            [
                "universal_csv_spec",
                "preview_statement",
                "validate_universal_csv",
                "cli_reference",
                "web_reference"
            ]
        );
    }

    #[test]
    fn no_tool_of_this_server_touches_a_database_or_a_network() {
        // The tools that could have — navigation and import — are gone by
        // design; their names belong to nobody now.
        assert!(Tools::new().call("app_get", &json!({})).is_err());
        assert!(Tools::new().call("import_statements", &json!({})).is_err());
    }

    #[test]
    fn a_missing_path_is_said_in_plain_words() {
        match Tools::new().call("preview_statement", &json!({})) {
            Ok(Outcome::Failed(text)) => assert!(text.contains("`path`"), "{text}"),
            other => panic!("a call without its path fails: {other:?}"),
        }
    }

    #[test]
    fn a_preview_shows_columns_and_samples() {
        let path = fixture(
            "preview",
            b"Date and time;Amount\n01.09.2026 12:30;-500,50 RUB\n",
        );
        let outcome = Tools::new().call(
            "preview_statement",
            &json!({ "path": path.display().to_string() }),
        );
        std::fs::remove_file(&path).expect("the fixture was just created");

        let Ok(Outcome::Text(text)) = outcome else {
            panic!("a readable file previews")
        };
        let value: Value = serde_json::from_str(&text).expect("the preview is JSON");
        assert_eq!(value["delimiter"], ";");
        assert_eq!(value["columns"][0]["name"], "Date and time");
        assert_eq!(value["columns"][1]["sample"][0], "-500,50 RUB");
    }

    #[test]
    fn windows_1251_text_previews_readably() {
        // "Дата;Сумма" and a row, as Windows-1251 bytes.
        let path = fixture(
            "cp1251",
            &[
                0xc4, 0xe0, 0xf2, 0xe0, b';', 0xd1, 0xf3, 0xec, 0xec, 0xe0, b'\n', b'0', b'1',
                b'.', b'0', b'9', b'.', b'2', b'0', b'2', b'6', b';', b'-', b'1', b'0', b'0', b',',
                b'0', b'0',
            ],
        );
        let outcome = Tools::new().call(
            "preview_statement",
            &json!({ "path": path.display().to_string() }),
        );
        std::fs::remove_file(&path).expect("the fixture was just created");

        let Ok(Outcome::Text(text)) = outcome else {
            panic!("a readable file previews")
        };
        let value: Value = serde_json::from_str(&text).expect("the preview is JSON");
        assert_eq!(value["columns"][0]["name"], "Дата");
        assert_eq!(value["columns"][1]["name"], "Сумма");
    }

    #[test]
    fn a_pdf_is_refused_with_the_instruction_to_convert_it() {
        let path = fixture("statement", b"%PDF-1.7 whatever follows");
        let outcome = Tools::new().call(
            "preview_statement",
            &json!({ "path": path.display().to_string() }),
        );
        std::fs::remove_file(&path).expect("the fixture was just created");

        match outcome {
            Ok(Outcome::Failed(text)) => {
                assert!(text.contains("PDF"), "{text}");
                assert!(text.contains("universal_csv_spec"), "{text}");
            }
            Ok(Outcome::Text(text)) => panic!("a PDF is not a statement: {text}"),
            Err(complaint) => panic!("preview_statement is a known tool: {complaint}"),
        }
    }

    #[test]
    fn a_clean_file_validates_with_nothing_skipped() {
        let rows = "occurred_at,source,amount,currency,description\n\
                    2026-09-01 12:30:00,demo bank,-500.50,RUB,Coffee Shop\n";
        let path = fixture("clean", rows.as_bytes());
        let outcome = Tools::new().call(
            "validate_universal_csv",
            &json!({ "path": path.display().to_string() }),
        );
        std::fs::remove_file(&path).expect("the fixture was just created");

        let Ok(Outcome::Text(text)) = outcome else {
            panic!("a universal file validates")
        };
        let value: Value = serde_json::from_str(&text).expect("the report is JSON");
        assert_eq!(value["parsed"], 1);
        assert_eq!(value["skipped"].as_array().map(Vec::len), Some(0));
        assert_eq!(value["clean"], true);
    }

    #[test]
    fn a_row_without_a_currency_is_skipped_with_its_reason() {
        let rows = "occurred_at,source,amount,description\n\
                    2026-09-01 12:30:00,demo bank,-500.50 RUB,Coffee Shop\n\
                    2026-09-02 13:00:00,demo bank,-100.00,Lunch\n";
        let path = fixture("nocurrency", rows.as_bytes());
        let outcome = Tools::new().call(
            "validate_universal_csv",
            &json!({ "path": path.display().to_string() }),
        );
        std::fs::remove_file(&path).expect("the fixture was just created");

        let Ok(Outcome::Text(text)) = outcome else {
            panic!("a file with one bad row still validates as a whole")
        };
        let value: Value = serde_json::from_str(&text).expect("the report is JSON");
        assert_eq!(value["parsed"], 1);
        let skipped = value["skipped"][0].clone();
        assert!(
            skipped["reason"]
                .as_str()
                .unwrap_or_default()
                .contains("currency"),
            "{skipped}"
        );
        assert_eq!(value["clean"], false);
    }

    #[test]
    fn a_chosen_source_stands_in_for_a_file_that_has_none() {
        let rows = "occurred_at,amount,currency,description\n\
                    2026-09-01 12:30:00,-500.50,RUB,Coffee Shop\n";
        let path = fixture("nosource", rows.as_bytes());
        let validate = |source: Option<&str>| {
            let mut arguments = json!({ "path": path.display().to_string() });
            if let Some(source) = source {
                arguments["source"] = json!(source);
            }
            Tools::new().call("validate_universal_csv", &arguments)
        };

        let Ok(Outcome::Text(bare)) = validate(None) else {
            panic!("the file still parses row by row")
        };
        let bare: Value = serde_json::from_str(&bare).expect("the report is JSON");
        assert_eq!(bare["parsed"], 0, "every row arrives unnamed");
        assert_eq!(bare["skipped"].as_array().map(Vec::len), Some(1));

        let Ok(Outcome::Text(chosen)) = validate(Some("demo bank")) else {
            panic!("a chosen source names the rows")
        };
        let chosen: Value = serde_json::from_str(&chosen).expect("the report is JSON");
        assert_eq!(chosen["parsed"], 1);
        assert_eq!(chosen["clean"], true);

        std::fs::remove_file(&path).expect("the fixture was just created");
    }

    #[test]
    fn a_file_without_the_amount_column_is_a_whole_file_failure() {
        let path = fixture(
            "noamount",
            b"occurred_at,description\n2026-09-01,Coffee Shop\n",
        );
        let outcome = Tools::new().call(
            "validate_universal_csv",
            &json!({ "path": path.display().to_string() }),
        );
        std::fs::remove_file(&path).expect("the fixture was just created");

        match outcome {
            Ok(Outcome::Failed(text)) => assert!(text.contains("`amount`"), "{text}"),
            Ok(Outcome::Text(text)) => panic!("a file without amounts cannot import: {text}"),
            Err(complaint) => panic!("validate_universal_csv is a known tool: {complaint}"),
        }
    }
}
