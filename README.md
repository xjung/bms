# bms

Budget management system: imports bank statement exports into a local SQLite
database, categorises them and reports on them. Four banks are supported:
BankT (`.csv`), BankA-Bank (`.csv`, converted from its PDF by a script here),
BankS (`.xlsx`) and BankB (`.xlsx`, saved without its password).

## Usage

```sh
cargo build --release

# Load statements (repeatable: already-stored transactions are skipped)
./target/release/bms import --source sample data_examples/sample_statement.csv
./target/release/bms import --source demo  data_examples/card_initial.csv
./target/release/bms import --source bank-s data_examples/workbook.xlsx
./target/release/bms import --source bank-s data_examples/workbook2.xlsx
./target/release/bms import --source demo-bank data_examples/workbook_unencrypted.xlsx

# Inspect
./target/release/bms list --from 2026-07-01 --to 2026-07-31 --kind expense
./target/release/bms list --category "супермаркеты"            # case-insensitive
./target/release/bms summary --group-by category --analytics-only
./target/release/bms summary --group-by group                  # by what the budget plans
./target/release/bms summary --group-by month

# The budget the web page plans, from the terminal
./target/release/bms budget 2026-10                  # this month by default
./target/release/bms profit --months 12 --from 2026-01
./target/release/bms rates load --from 2026-01-01 --to 2026-10-31   # the page's button

# Categories: the approved vocabulary
./target/release/bms categories list
./target/release/bms categories rename Супермаркеты Продукты   # a label, or a category
./target/release/bms categories remove Продукты                # or one label of it

# Rules: what a particular merchant means
./target/release/bms rules set "MARKETPAY*FRESH" Путешествия
./target/release/bms rules set --condition 'description like "Uber\*.*"' Такси
./target/release/bms rules remove "MARKETPAY*FRESH"

# A copy before anything clever
./target/release/bms backup [--into ~/backups]
```

The database defaults to `./bms.db`, created on first use; override with
`--db PATH` or `BMS_DB`. Diagnostics go to stderr (`RUST_LOG=debug` for more);
an import where any file failed still imports the rest and exits `1`.

The same database in a browser — `cargo run -p bms-web -- --db bms.db` —
serves <http://127.0.0.1:8642>. Note the `--`: without it `cargo run` reads
`--db` as one of its own flags.

## Money and identity

Amounts are `i64` minor units plus an ISO-4217 code — never floating point.
Sign carries direction: negative is expense, positive is income. A row keeps
its account-currency amount and, when made in another currency, the original
amount and code. Timestamps are `YYYY-MM-DD HH:MM:SS` text, which sorts
chronologically. Currencies are never added in an exact figure: every summary
is per currency, with one clearly-marked approximate total when rates are
loaded (below).

Each transaction is keyed by a BLAKE3 fingerprint over source, account, card,
timestamp, both amounts and description, with a `UNIQUE` index behind it — so
re-importing an overlapping export is safe, and everything a person may
relabel (category, operation type, city, MCC) is excluded from the hash, so
re-categorising never duplicates a row. The trade-off: two genuinely distinct
transactions identical in those fields collapse into one.

Nine tables: `transactions`, `category_rules`, `categories`,
`category_aliases`, `exchange_rates`, `category_groups`, `budgets`,
`monthly_income`, `settings`. A new database is created in one step at
`PRAGMA user_version = 1`; a file claiming any other version is refused with
instructions rather than upgraded.

## Categories and rules

A category is the account owner's label, not the bank's. Two maps decide what
a transaction counts as, both keyed on the same folded label (lower case,
`ё`→`е`, whitespace collapsed) — a folding registered on the SQLite
connection too, so Rust and SQL agree, a re-spelled merchant still resolves,
and a category typed in the wrong case adopts the approved spelling:

| map | level | written by |
| --- | --- | --- |
| `category_rules` | one merchant (`MARKETPAY*FRESH` → Путешествия), or a condition | `rules set`, the page's rule editor |
| `categories` + `category_aliases` | one bank label (`Супермаркеты` → Продукты) | `categories rename`, `categories remove` |

A transaction's category is decided in this order: a rule naming its
description; then the strictest condition covering it; then the bank's label
resolved through the vocabulary. Nothing covers some descriptions, and the
import never stops to ask: those rows are stored uncategorised and the
descriptions reported, for a rule to be written. Typing a category *is*
approving it; only labels that came from a bank need review, and the import
reports them (`bms categories rename "<LABEL>" <CATEGORY>` settles one).

`rename` and `remove` read differently on an approved category than on a bank
label — `categories list` tells the two apart. On a category, `rename` takes
its labels, rules and transactions with it (merging into `TO` if that is
approved too); on a label, it points the label at a category. Nothing removes
a transaction: a forgotten category leaves its rows carrying the label they
came with, waiting for review again. `rules remove` forgets a rule and
re-decides its rows by the rules that remain.

### Conditions

A condition maps a *sentence about a transaction* rather than one
description — for the merchant that spells every ride differently:

```sh
bms rules set --condition 'description like "Uber\*.*" and amount > 200000' Такси
bms rules set --condition 'description like "Uber\*.*" and amount in (5000, 10000, 20000)' Чаевые
bms rules remove --condition 'description like "Uber\*.*" and amount > 200000'
```

A condition names a **field**, an **operator** and a **value**, and several
tests join with `and`/`or` (parentheses allowed; `and` binds tighter):

| part | what it can be |
| --- | --- |
| field | `description`, `amount`, `currency`, `bank`, `category`, `type`, `city`, `mcc`, `direction` |
| operator | `=`, `!=`, `<`, `<=`, `>`, `>=`, `like`, `in`, `not in` |
| value | a word, `"text in quotes"`, a number, or `(a, list, of them)` |

* `like` takes a regular expression, case-insensitive and matched against the
  **whole field**: `description like "Uber\*"` is exactly `Uber*`; say
  `".*Uber.*"` for "anywhere". Quote the condition in the shell.
* `amount` is a magnitude in the currency the operation was made in; which way
  the money went is `direction` (`income`/`expense`).
* A field the transaction has not got matches nothing: a row with no city
  satisfies neither `city = X` nor `city != X`.
* When two conditions both fit, the **strictest** decides: a named value beats
  a list, a list beats a shape (`like`), a shape beats a bound, a bound beats
  a negation; `and` adds up, `or` counts as its loosest branch. A rule naming
  one description in full outranks every condition. The order never depends on
  the order the rules were typed in.
* A condition that does not read is refused, naming the word it stopped at.
  A condition and a description spelled the same way are two rules;
  `--condition` says which one `rules remove` forgets.

## The web interface

`bms-web` (or the Windows app, which runs the same router in one process)
serves one page over the same use cases the CLI calls, so the two can never
disagree. It binds loopback by default, the page is compiled into the binary,
and the only internet reach is the **Load rates** button — a currency code
and a date, nothing else, ever.

```sh
cargo run -p bms-web -- --db bms.db --addr 127.0.0.1:8642
```

Five views behind one filter panel:

* **Transactions** — the ledger, newest first, with **Add a transaction**
  (cash, or a bank with no export) above it and **Import**/**Export** (a
  `;`-separated CSV of what the filters select) in the corner. **Backup DB**
  writes the same copy `bms backup` does.
* **Report** — the same rows by category, budget group, month or bank, one
  currency at a time with a share bar per group.
* **Budget** — one month at a time: what each group was meant to cost beside
  what it did, plus the profit chart.
* **Categories** — the vocabulary, the rules and the groups, a tab each.
* **About** — the questions the forms would otherwise answer in margins, in
  Russian and English.

**Filters**: category, group, currency and bank are picked from lists into
chips (several read as *any of these*); direction is a switch; the period is
one field with presets and a two-month calendar. Everything clicked takes
effect at once; the panel is remembered in the browser. **Leave out** holds
the noise exclusions (categories, or descriptions containing words).

**Editing a category** in the ledger opens a floating editor with two
meanings: *as a rule for the description* — the same `rules set`, moving every
matching transaction — or *only this row*, pinning the category to that one
transaction (a dotted tag, "changed by hand"). A pinned row answers to no
rule; a rename still moves it; the editor's *back to the rules* releases it,
and the rules decide it again on the spot, exactly where a fresh import would
put it.

**Correcting a row**: rows added by hand have **Edit**/**Delete** — a
correction is a new identity in the old row's place, refusing to merge with a
different stored row. Rows from a statement have no Edit: correcting one would
change its fingerprint and the next import would write the original back as a
second row.

### Rates and the approximate total

A history in three currencies has three exact totals and no single figure.
Choose a **main currency** in Settings, press **Load rates** (one reading a
week across the period plus its last day, only between the currencies your
rows use, from cdn.jsdelivr.net), and the report grows a dashed fourth box:
every figure in it carries `≈`, it names the day its stalest rate is from,
and any currency no rate covers is named rather than quietly dropped. Rates
are stored per day and read in either direction; reading a day again corrects
it. The same rates build the *All of it in* table that ranks groups across
currencies — the one question the exact per-currency tables cannot answer.

### Budget and profit

A plan is made on a **group** of categories, never a single category; groups
are assembled under **Categories → Groups**, a category belonging to one group
at a time. A group's cost is its spending less whatever came back, so a plan
may be negative for a group you expect to be paid through. **Copy last
month** fills gaps without overwriting. Plans keep the currency they were
typed in; changing the main currency converts nothing and marks comparisons
the way the approximate total is marked. Merging two groups adds their plans.

At the foot sits a profit chart, planned against actual: **expected income**
is typed beside the month's plan, and **income groups** — named in Settings —
are the groups money arrives through. Naming a group as income takes it out
of the budget altogether and its takings appear as *came in*; a group is on
one side of the subtraction or the other, never both. An unplanned month
leaves a gap in the planned line rather than predicting break-even.

## Adapter notes

Whole-file problems fail the file; a single unusable record is reported as a
skip and the rest still imports.

* **BankT** (`;`-separated CSV, comma decimals, UTF-8 or Windows-1251).
  Columns by name; only date, amount and currency are mandatory. Rows whose
  `Статус` is not `OK`/`Ок` are skipped (unsettled). `Ваша категория` beats
  the default one; `Учёт в аналитике: Нет` is kept out of spending reports
  (`--analytics-only`).
* **BankA-Bank** publishes a PDF; reconstruct the table first with
  `scripts/pdf_converter.py statement.pdf`, then `import --source demo`.
  Amount cells are a figure and currency code in one cell; the execution date
  is the transaction's date, the display date kept as `booked_at`. Rows
  printed `В обработке` are skipped until they settle — the bank restates the
  execution time on settlement, and that time is part of the identity, so
  importing pending rows would double them. There is no category column:
  these rows arrive uncategorised.
* **BankS** exports income and spending as two `.xlsx` workbooks, both
  `--source bank-s`, columns found by name. Amounts are unsigned; `Тип
  операции` (`Зачисления`/`Расходы`) says which way, and anything else is
  reported rather than imported with a guessed sign. Dates are Russian prose
  (`30 мар. 2026, 13:39`). BankS supplies its own `Категория`.
* **BankB** exports a printed statement (`.xlsx`); the password-protected file
  the bank sends is refused — save an unprotected copy and import that.
  Amounts are unsigned in two columns (`Phát sinh nợ` out, `Phát sinh có`
  in); the currency is printed once in the letterhead. The counterparty
  column (`Tên đối ứng`) is the description, since the narrative is unique
  per row; rows with no counterparty fall back to it and want a condition.

## Windows

One window, with the server inside it:

```sh
sudo pacman -S clang lld llvm         # once
cargo install cargo-xwin
rustup target add x86_64-pc-windows-msvc
./scripts/build-windows.sh
```

The result is one self-contained `bms-desktop.exe` (static CRT, statically
linked WebView2 loader, needs only the Edge WebView2 runtime that Windows
already carries). It asks nothing: database, backups and webview cache live in
`%LOCALAPPDATA%\bms`; no installer, no logon start, no console. The server
runs on a thread on a port the OS picked; closing the window ends it.

## Development

```sh
cargo test --workspace          # unit, sample-file and end-to-end
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo doc --workspace --no-deps
```

`data_examples/` holds the sample exports the parser tests run against;
`CLAUDE.md` is the short map of the codebase and its invariants.
