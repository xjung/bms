# bms

Budget management system: imports bank statement exports into a local SQLite
database, categorises them and reports on them. Every import is one universal
CSV format.

## Quick start

Download `bms-web` from the
[releases](https://github.com/xjung/bms/releases) and run:

```sh
bms-web
```

Open <http://127.0.0.1:8642> in the browser.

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

## How it works

Amounts are integer minor units with an ISO-4217 code, signed: negative is
expense, positive is income; summaries are exact per currency, gaining one
clearly-marked approximate total once rates are loaded. Each transaction is
keyed by a BLAKE3 fingerprint over what the bank states — source, account,
card, timestamp, both amounts, description — with everything a person may
relabel excluded, so re-importing an overlapping export is safe and
re-categorising never duplicates a row.

A category is the owner's label, not the bank's.
A rule is a condition sentence about a transaction — one
merchant included as `description = "POS MARKET 000123"` — mapped to a
category; a rename maps a bank's label to one; rows no rule covers stay
uncategorised until a rule is written.

## CLI usage

```sh
bms import statement.csv     # repeatable: stored rows are skipped
bms list --from 2026-07-01 --to 2026-07-31 --kind expense
bms summary --group-by category
bms budget 2026-10           # this month by default

bms categories rename "Supermarket" Groceries   # a bank label, or a category
bms rules set 'description = "POS MARKET 000123"' Groceries
bms rules set 'description like "TAXI\*.*" and amount > 100' Taxi
bms backup                   # a copy before anything clever
```

Both `bms` and `bms-web` keep the database in the system's data directory —
`~/.local/share/bms/bms.sqlite` on Linux, `%LOCALAPPDATA%\bms\bms.sqlite` on
Windows — created on first use; override with `--db PATH` or `BMS_DB`.

## For AI assistants

`bms mcp` serves this documentation over the Model Context Protocol, so an
LLM can read the universal CSV format, the CLI and the web API straight from
the binary instead of guessing from prose — and check a converting script
with the importer's own parser. It is documentation and validation only: no
database, no network, no writes.

Register it with any MCP client:

```json
{ "mcpServers": { "bms": { "command": "bms", "args": ["mcp"] } } }
```

Or call a tool from a terminal:

```sh
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' | bms mcp
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"universal_csv_spec","arguments":{}}}' | bms mcp
```