# bms

Budget management system: imports bank statement exports into a local SQLite
database, categorises them and reports on them. Every import is one universal
CSV format; scripts in `scripts/` convert a bank export in another shape.

## Usage

```sh
cargo build --release

./target/release/bms import statement.csv     # repeatable: stored rows are skipped
./target/release/bms list --from 2026-07-01 --to 2026-07-31 --kind expense
./target/release/bms summary --group-by category --analytics-only
./target/release/bms budget 2026-10          # this month by default

./target/release/bms categories rename "Supermarket" Groceries   # a bank label, or a category
./target/release/bms rules set "POS MARKET 000123" Groceries
./target/release/bms rules set --condition 'description like "TAXI\*.*" and amount > 100' Taxi
./target/release/bms backup                  # a copy before anything clever
```

The database defaults to `./bms.db`, created on first use; override with
`--db PATH` or `BMS_DB`. The same database in a browser —
`cargo run -p bms-web -- --db bms.db` — serves <http://127.0.0.1:8642>.

## How it works

Amounts are integer minor units with an ISO-4217 code, signed: negative is
expense, positive is income; summaries are exact per currency, gaining one
clearly-marked approximate total once rates are loaded. Each transaction is
keyed by a BLAKE3 fingerprint over what the bank states — source, account,
card, timestamp, both amounts, description — with everything a person may
relabel excluded, so re-importing an overlapping export is safe and
re-categorising never duplicates a row. A category is the owner's label,
not the bank's: a rule maps one description — or a condition, a sentence
about a transaction — to a category; a rename maps a bank's label to one;
rows no rule covers stay uncategorised until a rule is written.

## The web interface

`bms-web` serves one page over the same use cases the CLI calls, behind one
filter panel: the ledger with import, export and hand-added rows; reports by
category, group, month or bank; the monthly budget with a profit chart; and
the category, rule and group vocabulary. It binds loopback; the only
internet reach is the **Load rates** button.

## The universal CSV

One statement format, whose columns spell `occurred_at, booked_at, source,
account, card, description, operation_type, category, amount, currency,
original_amount, original_currency, city, mcc`. The CLI imports files that
already carry these headers; the web **Import** matches a statement's own
columns onto them, or fills a field with one constant. Amounts are signed,
in the account's currency; dates read `YYYY-MM-DD`, `DD.MM.YYYY` or
`DD/MM/YYYY`. `amount` and `occurred_at` must be matched to columns and
a source is required; rows not yet settled by the bank are skipped.

## Windows

```sh
sudo pacman -S clang lld llvm         # once
cargo install cargo-xwin
rustup target add x86_64-pc-windows-msvc
./scripts/build-windows.sh
```

One self-contained `bms-desktop.exe` — the same page and server in one
process; data lives in `%LOCALAPPDATA%\bms`.

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```
