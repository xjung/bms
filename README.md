# bms

Budget management system: imports bank statement exports into a local SQLite
database and reports on them. Four banks are supported today: BankT
(`.csv`), BankA-Bank (`.csv`, converted from the PDF by a script here),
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
./target/release/bms list --category "супермаркеты"          # case-insensitive
./target/release/bms list --category Продукты --category Кафе  # repeatable: any of them
./target/release/bms summary --group-by category --analytics-only
./target/release/bms summary --group-by group    # by what the budget plans
./target/release/bms summary --group-by month

# Categories: the approved vocabulary
./target/release/bms categories list          # approved, plus what needs review
./target/release/bms categories normalize     # work through the bank's labels
./target/release/bms categories rename Супермаркеты Продукты   # a label, or a category
./target/release/bms categories remove Продукты                # or one label of it

# Keep a copy before anything clever
./target/release/bms backup                  # bms_YYYYMMDD_HHMM.sqlite, beside the database
./target/release/bms backup --into ~/backups

# Rules: what a particular merchant means
./target/release/bms rules list
./target/release/bms rules set "MARKETPAY*FRESH" Путешествия
./target/release/bms rules set --condition 'description like "Uber\*.*"' Такси
./target/release/bms rules remove "MARKETPAY*FRESH"
```

```sh
# The same database, in a browser: http://127.0.0.1:8642
cargo run -p bms-web -- --db bms.db
```

Note the `--`: without it `cargo run` reads `--db` as one of its own flags.
Everything after the separator goes to the program.

The database defaults to `./bms.db` and is created on first use; override it
with `--db PATH` or the `BMS_DB` environment variable. Data goes to standard
output, diagnostics to standard error (`RUST_LOG=debug` for more). A run whose
statement files were all imported exits `0`; if any file failed, the rest are
still imported and the exit code is `1`.

## Architecture

Hexagonal, with the boundaries enforced by the compiler rather than by
convention: the domain crate cannot reach an adapter because it does not
depend on one.

```
            crates/cli  (driving adapter: clap, indicatif, tracing, stdin)
                 |  wires ports to implementations
                 v
crates/app   ports: StatementReader, StatementParser, TransactionRepository,
             CategoryRuleRepository, CategoryVocabularyRepository,
             CategoryPrompt, ProgressReporter
             use cases: ImportStatements, CategorizeTransactions,
                        ReviewCategories, ManageRules, QueryTransactions
                 |                                    ^
                 v                                    |  implements
crates/domain    Money, Currency, Transaction,   crates/adapters
                 Fingerprint, Source, Mcc,       SqliteStore,
                 Vocabulary, RuleMap, Category,  WalletCsvParser,
                 CategoryAlias, CategoryRule     CardTextParser,
                 (no dependencies beyond a       FileStatementReader
                 hash, an error derive and       + TerminalCategoryPrompt (cli)
                 a calendar)
```

| Crate | Contents |
| --- | --- |
| `crates/domain` | Pure model: fixed-point money, currencies, the `Transaction` entity, its content-addressed `Fingerprint`, and the two category maps with their label matching. |
| `crates/app` | Ports and use cases. Files are read and parsed in parallel with `rayon`, categorised, then written as one batch. |
| `crates/adapters` | SQLite store (transactions and the category map), the two statement parsers, the file-system reader. |
| `crates/cli` | The `bms` binary: argument parsing, wiring, table rendering, progress bars, and the terminal category prompt. |

## Data model

Amounts are `i64` minor units (hundredths) plus an ISO-4217 code — never
floating point, which cannot represent `0.10` exactly and drifts when summed.
Sign carries direction: negative is an expense, positive is income. A row
keeps both its account-currency amount and, when the operation was made in
another currency, the original amount, so nothing in the export is lost.

Currencies are never added together in an exact figure: every summary row and
total is per currency. A report can carry one approximate total beside them,
converted at rates you load by hand, and it is marked as the estimate it is —
see [One total, approximately](#one-total-approximately).

Timestamps are wall-clock, stored as `YYYY-MM-DD HH:MM:SS` text, which sorts
chronologically and lets SQLite range-filter and group by month directly.

A bank is any short label, not a fixed list: `sample`, `demo`, `bank-s` and `demo-bank`
are the four with a parser, and a row added by hand can come from `наличные` or
a bank this program cannot read, and still be filtered and grouped like the
rest.

Nine tables: `transactions`, `category_rules` (description or condition to
category), `categories` (the approved vocabulary), `category_aliases` (bank
label to approved category), `exchange_rates` (one day's rate per pair),
`category_groups` (which group a category is planned under),
`budgets` (what a month was meant to cost, per group), `monthly_income` (what
it was meant to bring in) and `settings` (the handful of choices you make
about the program rather than about your money).
The schema is migrated in place on open, each step in its
own transaction, with the applied count in `PRAGMA user_version`; an older
database upgrades without losing rows, and one written by a newer build is
refused rather than corrupted.

Nothing records whether a transaction is "normalised". That is a property of
its label, not of the row: a label is normalised when the vocabulary resolves
it, so the answer is a lookup that cannot go stale when a category is later
renamed.

### Deduplication

Re-importing an overlapping export is safe. Each transaction is keyed by a
BLAKE3 fingerprint over source, account, card, timestamp, both amounts and
description, with a `UNIQUE` index and `INSERT OR IGNORE` behind it. Everything
a later import or a person may relabel (category, operation type, city,
merchant category code) is deliberately excluded from the hash, so
re-categorising never duplicates a transaction, and adding a label to the model
never invalidates fingerprints already stored.

The trade-off: two genuinely distinct transactions that share account,
description, amount and second-precision timestamp collapse into one.

## Categories

A category is the account owner's label, not the bank's. Two maps decide what a
transaction counts as, both keyed on the same folded label (lower case, `ё`
folded to `е`, runs of whitespace collapsed):

| map | level | written by |
| --- | --- | --- |
| `category_rules` | one merchant: `MARKETPAY*FRESH` -> Путешествия, or a condition: `description like "Uber\*.*"` -> Такси | the import question, `rules set`, a split |
| `categories` + `category_aliases` | one label: `Супермаркеты` -> Продукты | `categories normalize`, `categories rename`, `categories remove` |

A transaction's category is decided in this order:

1. **a rule naming its description** — a decision about that merchant outranks
   anything the bank says about the row;
2. **a condition covering it**, the strictest such condition first;
3. **the label the statement supplied, resolved through the vocabulary** — so a
   label that has been renamed or merged arrives as the approved name;
4. **a question**, when nothing above covers it.

The same folding is registered on the SQLite connection, so Rust and SQL agree
on what counts as the same label. Two consequences: a merchant or label
re-spelled in a later export still resolves, and a category typed in the wrong
case adopts the spelling already approved (`кафе` lands in `Кафе`). A category
nobody has approved yet is stored exactly as typed.

Typing a category *is* approving it: answers at import, `rules set` and
`categories rename` all add to the vocabulary. Only labels that came from a
bank need reviewing.

### Reviewing the bank's labels

Bank labels are raw material: `Переводы` is a mechanism, not a purpose. They
are stored as they arrive and reported, never quietly rewritten:

```
imported 6 new transaction(s), 0 already stored
WARN 5 category label(s) from the bank need review: Переводы (2), Зарплата (1), ...
WARN   run: bms categories normalize
```

`bms categories normalize` walks them, most used first, one question per label
(with every spelling of it folded into that one question):

```
label: Переводы  (2 transaction(s))
   1  Зарплата
   2  Кафе
label [5 left] (Enter to keep, number, new name, "s" to split by description, "-" skip, "q" to stop):
```

* **Enter** or `k` keeps the label: it becomes an approved category, and its
  other spellings are rewritten to it.
* A **number** merges it into that category; **free text** renames it, creating
  the category if it is new. Either way the stored transactions are updated and
  the decision is remembered, so the next import applies it silently.
* `s` **splits** the label: each description under it is asked about
  separately, writing a rule per answer. This is the tool for a label that
  means several things.

```
uncategorised: Между своими счетами
  2 transaction(s), 40000.00 RUB, -40000.00 RUB
category [1 left] (number, new name, Enter or "-" to skip, "q" to stop):
```

Money in and money out are shown apart on purpose: a pair of offsetting
transfers nets to zero, which would say nothing about their size. Rows a split
leaves undecided keep the old label, so the next walk offers it again.

`bms categories rename <FROM> <TO>` records the same decision without walking
anything, and `bms categories list` shows what is approved, how much each
category is used, and what is still waiting. The page runs the same walk under
**Sort these out**, for the same decisions without a terminal.

### Undoing a decision

A decision made in haste is still a decision, so both of them can be taken
back. What `rename` and `remove` do depends on whether `FROM` is an approved
category or a label a bank supplied — `categories list` is what tells the two
apart, and both readings agree with what a person means by "call this that".

| command | on an approved category | on a bank label |
| --- | --- | --- |
| `categories rename <FROM> <TO>` | renames it, taking its labels, its rules and its transactions with it, and merging into `TO` if `TO` is approved too | points the label at `TO`, creating `TO` if it is new |
| `categories remove <NAME>` | forgets it and every label onto it | forgets what that one label resolves to |

Renaming a category takes `TO` literally rather than resolving it, which is
what undoes a merge: after `Долг` has been merged into `В долг`, the name
`Долг` resolves to `В долг`, and `bms categories rename "В долг" Долг` claims
it back. The old name keeps resolving to the new one afterwards, so a later
statement still using it lands in the right place, and rules that named the
old category are repointed rather than left writing a label nobody approved.

Nothing removes a transaction. A category that is forgotten leaves its rows
carrying the label they came with; that label simply stops resolving, so
`categories list` shows it as needing review and `categories normalize` offers
it again. Rules still assigning a forgotten category are reported, not
deleted — `bms rules remove <DESCRIPTION>` is what forgets one.

### Descriptions with no category at all

BankA-Bank exports carry no category column, so those transactions arrive
uncategorised and the import asks — once per description, not per row — with
the transaction, the bank's own operation type as a hint, and the approved
vocabulary to choose from:

```
uncategorised: MARKETPAY*FRESH
  2026-07-19 00:18:36  -20.00 EUR (-600000.00 VND)  SOME CITY  mcc 9399
  the bank calls it: Безналичная оплата
   1  Зарплата
   2  Кафе
category [1 left] (number, new name, Enter for "Безналичная оплата", "q" to stop):
```

A number picks from the list, anything else is a new category, Enter takes the
bank's wording, `-` skips this description and `q` stops the questions. The
answer becomes a rule, applied to the rest of the batch and to matching
transactions already stored — so answering once fixes the history too.

With no terminal on standard input (a pipe, `cron`, CI) or with `--no-prompt`,
nothing blocks: the transactions are stored uncategorised and every description
that needs an answer is reported with the command that fixes it.

```
WARN 3 description(s) have no category yet; map them with:
WARN   bms rules set "Капитализация по вкладу" <CATEGORY>
```

`bms rules remove` forgets a rule and leaves the transactions it categorised
alone; the next import asks about that description again.

### Rules that cover many merchants

A ride-hailing app spells every ride differently — `Uber* TRIP-4821`,
`Uber* TRIP-1096` — and answering the same question for each of them is
not a decision, it is typing. `--condition` maps a sentence about a transaction
instead, and the rule covers every transaction the sentence is true of:

```sh
bms rules set --condition 'description like "Uber\*.*" and amount > 200000' Такси
condition "description like "Uber\*.*" and amount > 200000" -> Такси (23 stored transaction(s) updated)

bms rules set --condition 'description like "Uber\*.*" and amount in (5000, 10000, 20000)' Чаевые
condition "description like "Uber\*.*" and amount in (5000, 10000, 20000)" -> Чаевые (31 stored transaction(s) updated)

bms rules remove --condition 'description like "Uber\*.*" and amount > 200000'
```

One app, two categories, told apart by the size of the payment: a fare is
hundreds of thousands of dong, a tip is a round five or ten or twenty thousand.

A condition names a **field**, an **operator** and a **value**, and several of
those can be joined with `and` and `or`:

| part | what it can be |
| --- | --- |
| field | `description`, `amount`, `currency`, `bank`, `category`, `type`, `city`, `mcc`, `direction` |
| operator | `=`, `!=`, `<`, `<=`, `>`, `>=`, `like`, `in`, `not in` |
| value | a word, `"text in quotes"`, a number, or `(a, list, of them)` |

```
bank = sample and mcc in (4121, 5814)
direction = income and amount >= 100000 and currency = RUB
category = "Переводы" and description not in (Иван, Мария)
city != "SOME CITY" or type like "перевод.*"
```

* `and` binds tighter than `or`, as in every other language that has both;
  parentheses override that. Keywords, field names and text values are matched
  **without regard to case**, and `ё` reads as `е`, as everywhere else in bms.
* `like` is the one operator whose value is a **regular expression**, matched
  case insensitively and **against the whole field** — like `=` and `in`
  beside it, which compare whole values too. `description like "Uber\*"` is
  the description `Uber*` and nothing else; to catch a word wherever it sits,
  say so: `description like "Uber\*.*"` or `description like ".*Hanoi.*"`.
  Quote the whole condition in the shell: `*`, `?`, `(` and `[` all mean
  something there too.
* `amount` is a **magnitude in the currency the operation was made in**: `5000`
  for a row the bank printed as `- 5000.00 VND`, whatever that came to in the
  account's euros. Which way the money went is `direction`, which is `income`
  or `expense`.
* **A field the transaction has not got matches nothing.** A row with no city
  satisfies neither `city = Москва` nor `city != Москва`; there is no city to
  compare, and inventing an answer would be worse than giving none.
* A condition applies to transactions already stored and to every import after
  it, the same way a description rule does.
* A condition and a description spelled the same way are two different rules;
  `--condition` is what says which of them `rules remove` should forget.
* `bms rules list` grows a `MATCHES` column once a condition exists.
* A condition that does not read is refused, naming the word it stopped at and
  what it wanted there, and nothing is stored.

### When two conditions both fit

A merchant usually needs more than one sentence. A ride-hailing app charges a
fare and a tip through the same name, and the three rules that sort that out
overlap on purpose:

```sh
bms rules set --condition 'description like "Uber\*.*" and amount > 200000'                 "Доставка еды"
bms rules set --condition 'description like "Uber\*.*" and amount in (5000, 10000, 20000)'  Чаевые
bms rules set --condition 'description like "Uber\*.*"'                                     Такси
```

Every Uber payment satisfies the third; some satisfy one of the first two as
well. The **strictest** sentence decides, so the bare name is the fallback
under the other two without being told to be:

```
CATEGORY       CURRENCY  INCOME  EXPENSE      NET  COUNT
Доставка еды   EUR         0.00   311.24  -311.24     23
Такси          EUR         0.00   101.89  -101.89     40
Чаевые         EUR         0.00    13.54   -13.54     31
```

Strictness is counted by how much each test narrows things down, which is the
order these stand in:

| test | narrows to |
| --- | --- |
| `amount = 5000` | one value |
| `amount in (5000, 10000)` | a few named values |
| `description like "Uber"` | a shape |
| `amount > 5000` | an open-ended range |
| `amount != 5000` | everything but a few values |

`and` adds its tests up, so a sentence with more of them is usually the
stricter. `or` counts as its **loosest** branch, because a transaction only has
to satisfy one of them — which is also what makes `and` beat `or` with no rule
saying so. Two consequences worth knowing:

* **Naming an amount beats bounding it.** For a 210000 dong fare covered by
  both, `amount in (50000, 210000)` wins over `amount > 200000`: the sentence
  that knows the figure is the one that meant it.
* **A rule naming one description in full outranks every condition**, however
  strict. It is a decision about that exact merchant.

The order never depends on the order you typed the rules in. Writing the
fallback last does not make it swallow the stricter rules' transactions, and
writing it first does not keep it out of their way — the rules are re-read
either way, so the history ends up the same as a fresh import of it would. The
count each `rules set` reports is what that one call changed, so two orders of
the same rules can report different numbers on the way to the same place.

### Trying a rule before saving it

**Test**, beside **Save rule** on the Rules tab, answers what saving would do
without doing any of it — no rule stored, no category approved, no transaction
touched. It tests whatever is in the form, so the thing tried is the thing that
would be saved, and it works for a plain description as well as a condition. A
sentence that does not read is refused there and then, naming the word it
stopped at.

It reports two numbers, and the gap between them is why it exists:

```
75 match · 5 would move
70 of them stay where they are: a stricter rule decided them, they are
already in this category, or they were changed by hand.
```

A rule can be true of seventy-five rows and move five. Those seventy still
appear in the table, greyed, saying *stays as it is* — so "my rule catches
nothing" and "my rule is right but something else got there first" cannot be
mistaken for one another. The number the preview promises is the number saving
reports, because the two are the same SQL with `SELECT` where the one has
`UPDATE`.

## The web interface

`bms-web` serves one page over the same use cases the command line calls, so
the two can never disagree about what a category means. It binds loopback by
default — the database is a whole financial history and the server asks nobody
who they are — and the page is compiled into the binary, so there is nothing to
install beside it. It reaches the internet in exactly one place, when you
press **Load rates** and agree to the question it asks; nothing else in bms
opens a connection, and no amount or description is ever sent anywhere.

```sh
cargo run -p bms-web -- --db bms.db --addr 127.0.0.1:8642
cargo run -p bms-web -- --help          # the flags, from the binary itself

# Or without the separator, since both flags read the environment too
BMS_DB=bms.db BMS_ADDR=127.0.0.1:8642 cargo run -p bms-web

# Or the built binary, which is what you want to keep running
cargo build --release && ./target/release/bms-web --db bms.db
```

`--db` defaults to `./bms.db` and is created if it is missing, so a mistyped
path serves an empty page rather than an error.

**Backup DB**, **Import** and **Export** sit in the corner; Backup DB runs the
same copy `bms backup` does and names the file after the minute it was taken.

**Add a transaction** sits over the ledger, where the rows are, and opens a
small form for what no statement carries — cash, or a bank with no export:
date, bank, direction, amount (always positive; the direction decides the
sign), currency, category and description. The row is fingerprinted like any
other, so adding it twice adds it once. Import asks which bank the file
came from and runs the same use case `bms import` does, reporting what it
stored, what it skipped and which descriptions nobody has decided about yet —
it cannot ask, so it reports. Export writes the rows the current filters
select to a `;`-separated CSV with a byte order mark, which is what a
spreadsheet in a comma-decimal locale opens without being argued with.

Five views, one filter panel:

* **Transactions** — the ledger, newest first, with **Add a transaction** over
  it.
* **Report** — the same rows grouped by category, by budget group, by month or
  by bank, one currency at a time: a heading and a total per currency, the
  largest expense first within each, and a bar for every group's share of what
  that currency bought. Currencies are never added together into an exact
  figure, and never compared; one approximate total may sit beside the exact
  ones, and one approximate table below them. See
  [One total, approximately](#one-total-approximately).
* **Budget** — one month at a time: what each *group* of categories was meant
  to cost, beside what it did. See [Planning a month](#planning-a-month).
* **Categories** — three sides of one subject, a tab each: the categories
  themselves, with what they cost, how many labels fold onto them and which
  labels are still waiting for a decision; the rules that decide them, since a
  rule is about a category rather than a subject of its own; and the groups
  they are planned in, since what belongs with what is a question about
  categories.
* **About** — the questions this page would otherwise have to answer in the
  margins.

Clicking a category in the ledger opens a small editor floating above the row —
above, rather than inside the cell, so no column changes width and the table
under it stays where the reader left it. A click anywhere else, or Escape,
closes it. It offers the two things that can be meant by editing a category:

* **for "«description»"** writes the rule for that description — the same
  decision the import question and `bms rules set` write. It moves every
  transaction sharing the description and every import after it.
* **only this row** pins the category to that one transaction. No rule touches
  it again; renaming the category still moves it, because that is the same
  category under a new name rather than a new decision. A pinned row wears a
  dot, and the editor offers to release it.

A category belongs to a merchant here, not to a row — pinning is the deliberate
exception, and it exists for the case no rule can get right: the same
counterparty, the same wording, money returned one week and paid for a service
the next.

### Sorting out the labels, on the page

**Sort these out**, over the waiting list on the Categories page, is
`bms categories normalize` without a terminal: the same questions, one label at
a time, most used first. An import that leaves labels behind offers the same
button at the end of its report, which is when a person still remembers what
the rows were.

Each label is shown with how many transactions carry it and its other
spellings, and four answers:

* **Keep "«label»"** approves it as a category of your own and rewrites its
  other spellings onto it.
* **Save**, with a category in the box, moves the label into it — into one you
  already have, or into a new name, which is then yours.
* **It means several things** asks about each description under the label in
  turn, writing a rule per answer, and shows what each adds up to. **Leave the
  rest** steps back out to the labels; whatever was left keeps the label, so
  the next walk offers it again.
* **Skip** leaves it for later.

Nothing new happens here: keeping and moving are the same `categories rename`
the command line records, and a split writes the same rules, so the two cannot
drift apart. Closing the dialog says what was decided.

### Correcting a row

A row you typed can hold a typo, and nothing else in the world records what it
should have said — so **Edit**, at the end of a hand-written row, reopens the
form it was written in, and offers **Delete** beside Save.

Rows from a statement have no Edit. A transaction's identity is hashed from
what it is, so correcting one would change its fingerprint, and the next import
of that statement would recognise nothing and write the original back as a
second row. The bank's record stays the bank's record; what can be changed
about it is its category, which is what the ledger's category editor is for.

Rows added by hand before this was kept are recognised by their bank: an import
refuses a bank it cannot read, so a row naming anything but `sample` or `demo`
can only have been typed. A hand-written row that named one of those two stays
uneditable, which is the right way round to be wrong.

Correcting a row replaces it: the row that comes back is a new transaction in
the old one's place, and a correction that would collide with a transaction
already stored is refused rather than merging the two. A category you had set
on the row by hand stays set on it — correcting an amount is not a change of
mind about what the money was for.

### One total, approximately

A history kept in three currencies has three exact totals and no single
figure, because adding them needs a rate and a rate is a fact about a day.
bms will tell you the single figure if you give it the rates, and will keep
saying that it is an estimate.

Choose a **main currency** in Settings — the one this approximate total and
the whole Budget page are counted in — then press **Load rates** and fill in
the form that opens. A fourth box appears in the report's totals:

```
┌─ EUR ──────────────┐ ┌─ RUB ──────────────┐ ┌─ Total in EUR ─────┐
│  361.19            │ │  -289 053.00       │ │  ≈ -2 684.76       │
│  in        1 469.09│ │  in           0.00 │ │  in      ≈ 1 469.09│
│  out       1 107.90│ │  out    289 053.00 │ │  out     ≈ 4 153.85│
│  rows           140│ │  rows           10 │ │                    │
└────────────────────┘ └────────────────────┘ └────────────────────┘
```

* The exact per-currency boxes do not change. The new one is dashed, every
  figure in it carries `≈`, and it is the only figure in bms that is not
  something a bank said.
* The report converts at the rates of its own period's last day. If no rates
  were loaded for that day, the nearest day that was is used **and its date
  appears in brackets** beside the heading — `Total in EUR (2026-09-30)` — so
  a stale figure says it is one. When the day is exact there is no bracket.
* A currency no stored rate covers is **named under the figure** rather than
  left out of it quietly: a total short of a currency is not the total.
* Rates are read against whichever currency you chose, but a stored rate
  answers in both directions, so switching the report from euros to roubles
  works on the rates you already have.

The same rates build one more thing: a table at the foot of every report,
**All of it in** your main currency, which is the report again with each
row's currencies added together.

```
┌ All of it in EUR ─────────────────────────────────────────────┐
│ GROUP                INCOME     EXPENSE        NET      COUNT │
│ Eating out       ≈      0.00  ≈ 3 276.79  ≈ -3 276.79      37 │
│ no group  no rate for VND
│                  ≈  1 100.00  ≈   935.36  ≈    164.64     115 │
└───────────────────────────────────────────────────────────────┘
```

That is the one thing the exact tables cannot do. A category bought in euros
and in dong is two rows there, in two tables, and nothing ranks them against
each other — which is exactly the question "where did the money go" asks. So
the figures are added, and then fenced off the way the total is: a dashed
border, a `≈` on every figure, and a row short of a currency saying which
beside its name rather than quietly being short. The exact tables above are
untouched.

### Reporting by group

`--group-by group`, or **by group** on the page, summarises against the same
memberships the Budget page plans with, so what a report says a group cost
and what the budget compares against are the same figure arrived at the same
way. A category in no group, and a row with no category at all, fall together
into one bucket rather than disappearing — the same figure the Budget page
shows as *outside the groups*.

#### Reading the rates in

**Load rates** opens a form rather than acting at once, because there are two
things to say first:

```
Load exchange rates
One reading a week over the period, and its last day, from
cdn.jsdelivr.net. A currency code and a date are all that leave
this computer.

PERIOD      [ 01/09/2026 — 30/09/2026 ]
CURRENCIES  [EUR ×] [RUB ×] [VND ×]
            at least two; only rates between these are kept

                                  [ Close ]  [ Load rates ]
```

* **The period** is the same control the filters use, and it opens on
  whatever period you are already looking at. Rates are read **once a week
  across it, plus its last day** — the last day because that is the one a
  report of that period will ask for. A month is five readings and a year is
  fifty-three, where a reading a day would be three hundred and sixty-five
  requests to somebody else's free service for a figure already marked
  approximate. Between two readings a report is at most a few days off its
  own date, and says so in brackets.
* **The currencies** are the ones your transactions are actually in, plus the
  one you total in, all ticked to begin with. Only rates between the ticked
  ones are stored — two or three rows a day rather than the three hundred the
  site publishes. At least two must stay ticked, since a rate relates one
  currency to another.
* Pressing **Load rates** on the form is the agreement: nothing has left the
  machine until then, and the form has named the site above the button. It is
  the one request bms makes to the internet, nothing runs on a timer, and no
  amount, description or category is ever sent.
* A day the site has published nothing for — a date still in the future, or a
  gap in the dataset — is counted and skipped, not treated as a failure. The
  form says how many.
* Reading a day again corrects it rather than storing a second opinion about
  the same morning, so overlapping periods are safe to read.
* A period needing more than 300 readings, roughly six years, is refused
  rather than started.

Rates come from [Fawaz Ahmed's currency-api](https://github.com/fawazahmed0/exchange-api)
as jsDelivr serves it: no key, about two hundred currencies, and a file per
day, which is what lets a past day be asked about at all.

### Planning a month

A plan is made on a **group**, never on a single category. Nobody budgets cafés
and restaurants and deliveries apart; they budget eating out. So the unit the
Budget page plans is a group of categories, put together under **Categories →
Groups**, where a category belongs to one group at a time and moving it to
another takes it out of the one it was in. The categories box there picks as
many as you like before you name the group, since a group is almost never one
category and adding them one at a time is the chore that makes grouping not
worth doing; it offers only the categories that are in no group yet, so what
is left to do is always what the box is showing. To move a category, take it
off its group with the `×` beside it and pick it again.

The page is one month at a time, stepped with the arrows beside its heading.
Type a group and a figure, and it joins the chart and the table underneath.
Nothing requires every group to be planned: one you leave out has no line to
stay under, and whatever belongs to no group at all is totalled on its own —
money going somewhere you never meant to plan for is worth seeing. **Copy last
month** fills the gaps from the month before and overwrites nothing, because
copying is for the chore of retyping, not for undoing a decision.

What a group cost is its spending **less whatever came back**. Ten thousand on
dinners and a thousand returned by a friend is nine thousand, not ten and not
eleven. A group that took in more than it spent therefore costs *less than
nothing* and its figure is negative — which means a plan may be negative too,
for a group you expect to be paid through, such as a flat somebody else pays
their half of. Its bar turns green when you are paid more than you planned on,
and red when you are paid less; the bars draw magnitudes and the figures beside
them carry the sign, since a bar cannot point backwards. Rows are ordered by
how far past their plan they went, as a fraction of the plan's size, so the
trouble is at the top whichever way the money was meant to run.

**Leave out** is for categories that are only noise to a plan — a transfer
between your own accounts, most often. It is a setting kept in the database
beside the main currency, not in the browser, so it is the same wherever the
page is opened.

A plan is kept in the currency you typed it in, and the main currency in
Settings is what everything is compared in. Changing that currency converts
nothing and loses nothing: last March still says what you decided last March,
and the page converts to compare, marking the result the way the report's
approximate total is marked. Comparing a plan against spending in another
currency needs rates loaded, and the page names the day it used.

Renaming a group onto one that already exists merges the two: the memberships
join, and what was planned for each month is **added**, because the spending is
being added too. Forgetting a category takes it out of its group, since a
membership names a category and there is no longer a category of that name.

### Profit, predicted and actual

At the foot of the Budget page is a chart of profit month by month: two lines
of circles, what you planned beside what happened.

```
 30k ┤                                          ○╌╌╌╌○╌╌╌╌○   planned
 20k ┤
 10k ┤
   0 ┼──●────●────●────●────●────●────●────●────●─────────●   actual
-10k ┤                                              ●
      11/25  12/25  01/26 …                   08/26 09/26 10/26
```

Two things feed it. **Expected income** is typed beside the month's plan —
one figure for the month, in the main currency. **Income groups** are named in
Settings: the groups money actually *arrives* through, a salary or a client or
a flatmate's half of the rent.

```
Planned profit = expected income − what every other group was planned to cost
Actual profit  = what the income groups brought in − what every other group cost
```

**Naming a group as income takes it out of the budget altogether**: it is no
longer a row in the month's table, a plan on it counts for nothing, the form
stops offering it, and what it brought in appears as **Came in** instead. A
group money arrives through is not a thing to budget a cost for, and the
alternative was excluding each of its categories by hand.

That split is doing real work beyond tidiness. A group's figure in bms is
already spending less income, so a salary group costs *less than nothing*;
counting it as income **and** as part of the spending would add it once and
subtract it again as a negative, inflating profit by half as much again. A
group is therefore on one side of the subtraction or the other, never both —
which is also why the chart says so plainly when no income groups have been
named, instead of drawing a loss every month and letting you believe it.

A month nobody planned leaves a **gap** in the planned line rather than a dot
at zero: not predicting and predicting break-even are different things. What
actually happened is drawn either way. The chart **starts** at the month shown
above it and reads forward — a budget is about what is coming, so a plan for
next March belongs beside the one for this one — over 1, 3, 6, 9, 12 or 24
months, that first one included. Stepping the month moves the whole run.
Totals for it sit above the chart.

### The filters

Category, group, currency and bank are lists you pick from: click the field,
the list drops down, click a value and it becomes a chip. Click again for the
next one — several values read as *any of these*, so "groceries or
restaurants, in euros or dong" is one question. `×` takes a chip off.
Direction is a switch, since any, expense and income are all of them.

**Group** asks about a membership rather than a word on the row, so one chip
stands for every category in the group — which is the point of having groups.
It narrows the ledger and the report alike, whichever way the report is
grouped. A row whose category is in no group is not in a group, so asking for
one leaves it out, the same way asking for a category leaves out the
uncategorised. On the command line it is `--group`, repeatable.

**Period** is one field rather than two dates. It opens on the periods people
actually ask for — this month, last month, the last 30 days, this year, all
time — beside a two-month calendar where the first click sets the start and the
second the end. The field reads `01/10/2026 — 31/10/2026` whatever the
browser's locale thinks; the API behind it accepts `dd/mm/yyyy`, `dd.mm.yyyy`
and `yyyy-mm-dd` alike, as the command line does.

**Leave out** holds the two exclusions: categories, picked the same way, and
descriptions containing any of a list of words — free text, because words are
not a list to choose from. That last one is what keeps a report about spending
from being a report about money moved:

```
между своими счетами
перевод
```

(The bank's own "not in my analytics" flag is still a filter on the command
line, `--analytics-only`; the exclusions cover it on the page.)

There is no Apply button: anything you click takes effect at once — a chip, a
period, a direction — and anything you type takes effect when you press Enter
or leave the box. The panel is remembered in your browser, so the page opens
where you left it; **Reset**, in the panel's top corner, both clears it and
forgets it.

Filters apply to both the ledger and the report, so a period narrowed in one is
narrowed in the other. The view lives in the address (`#report`), so reloading
and the back button land where you were.

Amounts are written for reading — `-1 234 567.89`, grouped in threes. The CSV
export is not: a column of figures for a spreadsheet is digits and nothing
else.

### About

A fourth tab answers the questions the forms used to answer in grey
paragraphs — what a category is, what a rule does, why a row from a statement
cannot be edited, how a condition is written, where a backup goes, whether
anything leaves the computer. Short questions, answers no longer than they
have to be, closed until you open one. What is left beside a control is a
single line saying how that control works.

The page is in Russian when the browser asks for Russian, and in English
otherwise. Only the page speaks both: what the server says about a malformed
request stays English, because it is a diagnostic about the request rather than
prose for a reader.

Light, dark and system themes; the toggle in the corner cycles them and
remembers the choice in the browser. The page is Pico CSS with a stylesheet of
its own and no framework: it fetches JSON, renders it, and computes nothing —
every figure on screen was worked out in Rust. Pico and the three families it
is set in are carried in the binary rather than fetched: a ledger has no
business telling a content delivery network when somebody opened it, and none
being unreadable on a machine that is offline. `crates/web/assets/vendor/`
holds them and whose they are.

## Windows

One window, with the server inside it.

```sh
sudo pacman -S clang lld llvm         # once
cargo install cargo-xwin              # fetches Microsoft's SDK on first use
rustup target add x86_64-pc-windows-msvc
./scripts/build-windows.sh
```

That leaves one self-contained file:
`target/x86_64-pc-windows-msvc/release/bms-desktop.exe`. Nothing travels beside
it — the MSVC build links the WebView2 loader statically where a GNU one would
import a DLL, and `crt-static` puts the C runtime in too, so there is no Visual
C++ redistributable to install either.

It asks nothing. The database, the backups beside it and the cache the webview
keeps live in `%LOCALAPPDATA%\bms`, which needs no administrator and no
decision; every run opens straight onto the ledger, at the size you left the
window — maximised, if that is how you left it, and in the theme you left it
in from the first frame rather than after a second of white. **Backup DB** on
the page answers with the path it wrote, which is worth keeping, because
Explorer hides `AppData` by default.

There is no console window, nothing is installed, and nothing starts when you
log in. The server runs on a thread inside the program, on a port the operating
system picked the first time and the program has asked for ever since — nobody
outside it ever needs to know which — and the window shows the page it serves.
The port is remembered because what the page remembers, the browser files under
the address it was served from: a fresh port every run would be a fresh page
every run, with no theme and no filters. Closing the window ends the program,
and the program *is* the server, so nothing is left listening.

It needs the Microsoft Edge WebView2 runtime, which is part of Windows 11 and
has been delivered to Windows 10 with Edge for years. If it is somehow missing,
the program says so rather than failing silently.

To use another database for one run, pass `--db <path>`. To be rid of the
program, delete the file; the database and its backups stay in
`%LOCALAPPDATA%\bms` until you delete those too, which nothing but you ever
does.

## Adapter notes and assumptions

Whole-file problems fail the file; a single unusable record is reported as a
skip and the rest of the file is still imported. `bms import` prints the skip
count per file and logs each skipped record with its reason.

### BankT (`.csv`)

* `;` separated, quoted, comma decimal marks, UTF-8 or Windows-1251.
* Columns are resolved by name, normalised for case, `ё`/`е` and wrapped
  whitespace; extra columns are ignored, so exports with `MCC`, `Описание`,
  `Сообщение`, `Округление`, `Бонусы` and `Учёт в аналитике` all load. Only
  `Дата операции`, `Сумма операции` and `Валюта операции` are mandatory.
* Rows whose `Статус` is not `OK`/`Ок` are skipped: an unsettled authorisation
  is not yet money movement.
* `Ваша категория` wins over `Категория по-умолчанию`. `Сообщение` is appended
  to `Описание` in parentheses.
* **Transfers take their category from the payment message.** When the
  resulting category is `Переводы`, matched ignoring case, a filled `Сообщение`
  becomes the category: a transfer says nothing about what the money was for,
  and that field is where the owner writes it. With no message the bank's own
  label stands, for `categories normalize` to settle. The message stays in the
  description as well, since the description is the fingerprint input and
  rewriting it would duplicate every such row on the next import.
* `Учёт в аналитике: Нет` (transfers between your own accounts, and similar)
  is stored as `include_in_analytics = 0`. The rows are kept — they are real
  movements — but `--analytics-only` leaves them out of spending reports.

### BankA-Bank (`.csv`)

BankA publishes a PDF, which is a drawing rather than a table: it holds words and
the coordinates they were painted at, and nothing that says "this is a column".
So the table is reconstructed before bms sees it:

```sh
scripts/pdf_converter.py statement.pdf          # writes statement.csv
./target/release/bms import --source demo statement.csv
```

Reading the extracted text directly was tried, and the page breaks cost eight
records out of a quarter's hundred and fifty: a page reprints the column
titles, prints the leading cells of its first rows *before* the right half of
those titles, and leaves some rows' amounts at its foot. Putting that back
together belongs in a script that can be re-run and corrected against the PDF,
not in the program that records the money.

What the parser is handed is an ordinary comma separated file with the
statement's own nine columns and its own Russian headers:

```
Дата и время отображения по счёту,Дата и время совершения,Тип операции,Описание,
Сумма в валюте операции,Сумма в валюте счёта,Остаток после операции,Город,МСС категория
```

Columns are found by name, through the same folding used for category labels —
which is what lets two of those headers spell `счёт` with `ё`. Only the
execution time and the amount in the account currency are mandatory; a file
missing either is refused whole, while a single unreadable row is reported and
the rest imported.

The export has no category column — `МСС категория` is two headings the
converter merged, and holds a merchant code — so these transactions arrive
uncategorised and get their category from the rules described above, or from
you. The bank's operation type (`Безналичная оплата`) is kept and offered as
the hint when you are asked, since it names the kind of operation rather than
what the money was for.

Assumptions worth knowing, each chosen so a failure is reported rather than
silently wrong:

* An amount cell is a figure and a currency code, as the statement writes them
  in one cell: `- 600000.00 VND`. The currency is whatever follows the last
  space; a currency symbol (`€`) in place of a code is not recognised.
* A record's date is `Дата и время совершения`; the display date is kept as
  `booked_at` when the two differ, and dropped when they do not, since the same
  fact twice is not two facts.
* Rows the bank prints as `В обработке` have not settled: they are reported
  and left out, and they arrive with the statement that books them. This is
  not caution for its own sake — the bank *restates the execution time* when
  it settles an operation. In the samples seven of ten pending rows came back
  under a different time (one Uber charge moved from `12:04:50` to `00:05:04`)
  while the shops kept theirs. That time is part of what identifies a
  transaction, so importing the pending row would store the same payment twice
  a few days apart. The cost is that the last few days of a statement are not
  visible until the next one; the alternative was a ledger that quietly
  doubles things.
* Descriptions are the map's key, so two merchants sharing a description share
  a category. `BANK P2P TRANSFER` covers every P2P transfer
  regardless of counterparty, which is the level of detail the export gives.
* A record with no description of its own is described by its operation type.
* `Остаток после операции` is read and ignored: it is account state rather than
  a property of a transaction, and a stored figure that disagreed with the rows
  would be a second truth.

### BankS (`.xlsx`)

BankS exports a spreadsheet, and exports income and spending as two workbooks.
Both are `--source bank-s`; they have the same ten columns, differing only in
whether the last is headed `карты зачисления` or `карты списания`, and columns
are found by name, so either is read.

```sh
./target/release/bms import --source bank-s workbook.xlsx workbook2.xlsx
```

Two things about the format are worth knowing:

* **The amounts are unsigned.** What makes a row money in or money out is
  `Тип операции`: `Зачисления` or `Расходы`. A row saying anything else is
  reported and left out rather than imported with a guessed sign — getting
  that wrong is not a rounding error, and the reason names the word the sheet
  actually used.
* **The dates are Russian prose** — `30 мар. 2026, 13:39`. Every abbreviation
  the language uses is read, including `мая`, which has no full stop because
  it is a genitive rather than an abbreviation.

`Сумма в рублях` is the amount, since the account is in roubles; where `Сумма`
is in another currency it is kept beside it, the way a BankA payment in dong is.
BankS supplies its own `Категория`, so these rows arrive labelled and the labels
go through the same review as any bank's.

`Состояние` is read and ignored. Both samples say `Активная` for every row, and
filtering on the one value seen so far would risk dropping every row of a
workbook that words it differently. If a declined operation ever shows up with
another word there, that is the column to teach this parser about.

### BankB (`.xlsx`)

BankB exports a printable statement rather than a table: a letterhead, the
account's details, a bilingual column header, the rows, then totals and two
lines for signatures. Nothing is assumed about where any of that sits — the
header row is searched for, in Vietnamese or English, and the rows after it
end at the first one that is not numbered.

```sh
./target/release/bms import --source demo-bank workbook_encrypted.xlsx
```

**The file the bank sends is password protected**, and bms will not open it:

```
ERROR workbook_encrypted.xlsx: malformed statement: the file is password
      protected; open it, save an unprotected copy, and import that
```

Open it in a spreadsheet, save a copy with the password cleared, and import
that — the same shape as the BankA statement, which is converted on the side by
a script before it ever reaches the program. A statement that is readable is
one less thing bms has to be trusted with.

Three things about the format are worth knowing:

* **The amounts are unsigned and live in two columns.** `Phát sinh nợ` is
  money out, `Phát sinh có` is money in, and whichever does not apply holds a
  zero. A row with a figure in both, or in neither, is reported and left out
  rather than imported with a guessed sign.
* **The currency is in the letterhead, not in the rows.** One statement is one
  account in one currency, printed once beside `Loại tiền tệ`. A statement
  that does not say is refused rather than assumed to be in dong.
* **The description is who was paid, not what the bank wrote.** `Diễn giải`
  carries a reference number or a timestamp on nearly every row, so no two are
  alike and no plain rule could ever match twice. `Tên đối ứng` — the
  counterparty — repeats, so one rule covers every payment to the same person.
  Rows with no counterparty (card payments, fees, interest) fall back to the
  narrative, and a condition is the way to catch those:

  ```sh
  bms rules set --condition 'description like ".*ANTHROPIC.*"' Подписки
  ```

`Ngày giao dịch` is when it happened, to the second; `Ngày hiệu lực` is the day
the bank posted it and is kept as the booking date. `Mã giao dịch` — `DD`,
`DW`, `DDM`, `IIPD` — is kept as the operation type, so a condition can name
it. The balance, the teller, the branch, the sequence and reference numbers
and the correspondent's account and bank are read past: none of them says
anything about what the money was for. BankB supplies no category of its own,
so these rows arrive for the import to ask about.

## Development

```sh
cargo test --workspace          # 388 tests: unit, sample-file and end-to-end
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo doc --workspace --no-deps
```

`data_examples/` holds the sample exports the parser tests run against, and
`CLAUDE.md` is the short map of the codebase: what lives where, which
invariants the code is built on, and what to know before changing the schema or
either parser.
