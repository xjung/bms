/*
 * bms — the page.
 *
 * Vanilla, no build step, no framework. Nothing here decides anything about
 * money: every figure and every category on screen came from the server, which
 * runs the same use cases as the command line. This file fetches, renders and
 * asks; it never computes a total.
 */

const THEMES = ["system", "light", "dark"];
const MARKS = { system: "◐", light: "☀", dark: "☾" };

/*
 * Russian, for a browser that asks for it. English is what the markup already
 * says, so only the other language needs a table: a key with no entry here
 * keeps whatever the page was written in, which is the right failure.
 *
 * The server answers in English — a malformed date, a pattern that will not
 * compile — because those are diagnostics about a request, not prose for a
 * reader. Everything the page says for itself is here.
 */
const RU = {
  title: "bms — бюджет",
  "nav.ledger": "Операции",
  "nav.report": "Отчёт",
  "nav.rules": "Правила",
  "nav.categories": "Категории",
  "tool.import": "Импорт",
  "tool.export": "Экспорт",
  any: "любая",
  expense: "расход",
  income: "доход",
  apply: "Применить",
  reset: "Сбросить",
  close: "Закрыть",
  forget: "Забыть",
  "filter.from": "С",
  "filter.to": "По",
  "filter.category": "Категория",
  "filter.currency": "Валюта",
  "filter.bank": "Банк",
  "filter.direction": "Направление",
  "filter.leaveOut": "Не учитывать",
  "filter.excludeCategories": "Категории",
  "filter.excludeCategoriesHint": "выберите свою категорию, Enter добавит её",
  "filter.excludeDescriptions": "Описания, содержащие",
  "filter.excludeDescriptionsHint": "любые слова, Enter добавит одно",
  "filter.bankTransfers": "Переводы, которые банк не учитывает",
  "filter.bankTransfersHint":
    "строки вне его собственной аналитики: например, переводы между своими счетами",
  "ledger.note":
    "Нажмите на категорию, чтобы решить, что это. Правило охватывает все операции с таким же " +
    "описанием и все будущие импорты; закрепление — только эту строку, и правила её больше не трогают.",
  "column.date": "Дата",
  "column.category": "Категория",
  "column.description": "Описание",
  "column.bank": "Банк",
  "column.amount": "Сумма",
  "column.original": "В валюте операции",
  "column.currency": "Валюта",
  "column.income": "Доход",
  "column.expense": "Расход",
  "column.net": "Итого",
  "column.count": "Операций",
  "column.share": "Доля расходов",
  "column.matches": "Совпадение",
  "dimension.category": "Категория",
  "dimension.month": "Месяц",
  "dimension.source": "Банк",
  remove: "убрать",
  "said.notACategory": "«{name}» — такой категории нет",
  "matching.literal": "описание",
  "matching.pattern": "шаблон",
  "column.transactions": "Операций",
  "column.labels": "Меток",
  "column.label": "Метка",
  "column.alsoSpelled": "Другие написания",
  "report.byCategory": "по категориям",
  "report.byMonth": "по месяцам",
  "report.byBank": "по банкам",
  "report.in": "приход",
  "report.out": "расход",
  "report.rows": "строк",
  "rules.note":
    "Правило решает, что значит один продавец, и важнее метки, которую поставил банк. Шаблон " +
    "охватывает сразу многих: это регулярное выражение, без учёта регистра, в любом месте описания — " +
    "Uber\\* поймает каждую поездку.",
  "rules.description": "Описание или шаблон",
  "rules.pattern": "Шаблон",
  "rules.save": "Сохранить правило",
  "categories.note":
    "Переименование категории переносит её метки, правила и операции, а если такая категория уже " +
    "есть — объединяет их. Переименование банковской метки лишь направляет её в категорию. Ни одна " +
    "операция здесь не удаляется.",
  "categories.from": "Категория или метка",
  "categories.to": "Становится",
  "categories.rename": "Переименовать",
  "categories.waiting": "Ждут решения",
  "categories.waitingNote":
    "Метки от банков, о которых ещё ничего не решено. Направьте метку в категорию выше или " +
    "выполните bms categories normalize.",
  "import.title": "Импорт выписки",
  "import.note":
    "То же, что делает bms import, и так же повторяемо: выписка, перекрывающая уже загруженную, " +
    "добавит только новое. Спросить здесь не у кого, поэтому описания без правила попадут без " +
    "категории и будут перечислены ниже.",
  "import.bank": "Банк",
  "import.files": "Файлы выписок",
  "theme.system": "Тема: системная",
  "theme.light": "Тема: светлая",
  "theme.dark": "Тема: тёмная",
  rows: "строк(и): {n}",
  "rules.count": "правил(о): {n}",
  "categories.count": "утверждено: {n}, ждут решения: {n2}",
  "empty.rows": "под эти фильтры ничего не попало",
  "empty.rules": "правил пока нет",
  "empty.categories": "пока ничего не утверждено",
  "empty.unreviewed": "все метки решены",
  unreviewed: "без категории",
  "pinned.title": "категория закреплена за этой строкой",
  "editor.forMerchant": "для «{name}»",
  "editor.thisRow": "только эта строка",
  "editor.release": "снять закрепление",
  "editor.cancel": "отмена",
  "editor.open": "решить категорию для «{name}»",
  "said.rule": "«{name}» → {category}, обновлено операций: {n}",
  "said.pinned": "эта строка теперь {category}; правила её не тронут",
  "said.released": "закрепление снято, решают правила",
  "said.forgot": "правило «{name}» забыто",
  "said.exporting": "выгружаю строки, попавшие под фильтры",
  "said.imported": "загружено новых операций: {n}, уже были: {n2}",
  "said.renamed": "«{from}» → {to}, обновлено операций: {n}",
  "said.merged": "«{from}» объединено с {to}, обновлено операций: {n}",
  "said.label": "«{from}» считается как {to}, обновлено операций: {n}",
  "said.removedCategory":
    "{name} удалена: меток без решения — {n}, затронуто операций — {n2}",
  "said.removedAlias": "метка «{from}» больше не считается как {to}",
  "said.unknown": "ничего не найдено по имени «{name}»",
  "report.result": "итог",
  "report.files": "файлы",
  "report.skipped": "пропущенные записи",
  "report.unresolved": "описания без категории",
  "report.unreviewed": "метки банка, ждущие решения",
  "report.parsed": "{name}: прочитано {n}, пропущено {n2}",
};

/* The language the page speaks: Russian when the browser asks for it. */
const LANGUAGE = (navigator.language || "en").toLowerCase().startsWith("ru") ? "ru" : "en";

/*
 * One string, with `{n}`, `{n2}`, `{name}`, `{category}`, `{from}` and `{to}`
 * filled in. The English text is the fallback the caller passes, so the page
 * reads properly whether or not a key was ever added to the table.
 */
function t(key, fallback, values = {}) {
  const template = (LANGUAGE === "ru" && RU[key]) || fallback;
  return template.replace(/{(\w+)}/g, (whole, name) =>
    name in values ? String(values[name]) : whole,
  );
}

/* Put the page into Russian, where the markup said a string was translatable. */
function translate() {
  if (LANGUAGE !== "ru") {
    return;
  }
  document.documentElement.lang = "ru";
  for (const node of document.querySelectorAll("[data-i18n]")) {
    const text = RU[node.dataset.i18n];
    if (text) {
      node.textContent = text;
    }
  }
}

const state = {
  view: "transactions",
  groupBy: "category",
  /* Every category name the database knows, for the fields that offer them. */
  known: [],
};

const $ = (id) => document.getElementById(id);

/* ---------- theme ---------- */

function applyTheme(theme) {
  const root = document.documentElement;
  if (theme === "system") {
    root.removeAttribute("data-theme");
  } else {
    root.setAttribute("data-theme", theme);
  }
  const button = $("theme");
  $("theme-mark").textContent = MARKS[theme];
  const label = t(`theme.${theme}`, `Theme: ${theme}`);
  button.title = label;
  button.setAttribute("aria-label", label);
}

function initTheme() {
  let stored = "system";
  try {
    stored = localStorage.getItem("bms-theme") || "system";
  } catch {
    // Private windows and blocked site data: the default is still a theme.
  }
  applyTheme(THEMES.includes(stored) ? stored : "system");
  $("theme").addEventListener("click", () => {
    const current = document.documentElement.getAttribute("data-theme") || "system";
    const next = THEMES[(THEMES.indexOf(current) + 1) % THEMES.length];
    applyTheme(next);
    try {
      localStorage.setItem("bms-theme", next);
    } catch {
      // A theme that cannot be remembered is still worth applying.
    }
  });
}

/* ---------- talking to the server ---------- */

let statusTimer = null;

function say(message, bad = false) {
  const box = $("status");
  box.textContent = message;
  box.classList.toggle("bad", bad);
  box.classList.add("shown");
  clearTimeout(statusTimer);
  statusTimer = setTimeout(() => box.classList.remove("shown"), bad ? 8000 : 4000);
}

async function api(path, options = {}) {
  // Only a string body is JSON; a FormData one must keep the multipart
  // content type the browser writes, boundary and all.
  const json = typeof options.body === "string";
  const response = await fetch(path, {
    headers: json ? { "content-type": "application/json" } : {},
    ...options,
  });
  const body = await response.json().catch(() => null);
  if (!response.ok) {
    throw new Error((body && body.error) || `${response.status} ${response.statusText}`);
  }
  return body;
}

async function send(path, payload) {
  return api(path, { method: "POST", body: JSON.stringify(payload) });
}

/* ---------- filters ---------- */

function filterQuery() {
  // Anything still sitting in an exclusion box counts: a value typed and not
  // turned into a chip would otherwise be dropped without a word.
  excluded.categories.take();
  excluded.descriptions.take();

  const params = new URLSearchParams();
  // A checkbox would arrive as "on", which is not something a boolean parses,
  // so it is set by hand below.
  for (const [name, value] of new FormData($("filters")).entries()) {
    const text = String(value).trim();
    if (!text || name === "analytics_only") {
      continue;
    }
    params.set(name, text);
  }
  // The chips are the page's own state, not form controls; the server reads
  // both lists as lines.
  if (excluded.categories.values.length) {
    params.set("exclude_categories", excluded.categories.values.join("\n"));
  }
  if (excluded.descriptions.values.length) {
    params.set("exclude", excluded.descriptions.values.join("\n"));
  }
  if ($("analytics").checked) {
    params.set("analytics_only", "true");
  }
  return params;
}

/* ---------- what a report leaves out ---------- */

/*
 * Two fields of the same shape: type a value, Enter turns it into a chip, `×`
 * takes it off. A list of chips rather than a multiple select or a textarea —
 * picking several things out of a long list with ctrl held down is a trick,
 * and a box of lines hides how many lines are in it.
 *
 * Categories only accept a name the database knows, so an exclusion always
 * excludes something; descriptions accept any words, because that is what
 * "contains" means.
 */

function chipField(boxId, listId, check) {
  const field = { values: [] };

  field.render = () => {
    $(listId).replaceChildren(
      ...field.values.map((value) => {
        const chip = element("li", "chip-tag");
        chip.append(element("span", null, value));
        const remove = element("button", "chip-x", "×");
        remove.type = "button";
        remove.setAttribute("aria-label", `${t("remove", "remove")} ${value}`);
        remove.addEventListener("click", () => {
          field.values = field.values.filter((kept) => kept !== value);
          field.render();
        });
        chip.append(remove);
        return chip;
      }),
    );
  };

  field.clear = () => {
    field.values = [];
    $(boxId).value = "";
    field.render();
  };

  /* Take what the box holds, if anything, and keep it as a chip. */
  field.take = () => {
    const box = $(boxId);
    const typed = box.value.trim();
    if (!typed) {
      return;
    }
    const value = check ? check(typed) : typed;
    if (!value) {
      return;
    }
    if (!field.values.includes(value)) {
      field.values.push(value);
      field.render();
    }
    box.value = "";
  };

  const box = $(boxId);
  box.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      // Enter belongs to the chip, not to the form around it.
      event.preventDefault();
      field.take();
    }
  });
  // Picking from the list is a `change`, and so is leaving the box with
  // something in it: nothing typed is quietly dropped.
  box.addEventListener("change", field.take);
  return field;
}

/* The name of a category the database knows, or nothing and a word about it. */
function knownCategory(typed) {
  const known = state.known.find((name) => name.toLowerCase() === typed.toLowerCase());
  if (!known) {
    say(t("said.notACategory", `${typed} is not one of your categories`, { name: typed }), true);
  }
  return known;
}

const excluded = {
  categories: null,
  descriptions: null,
};

function initExclusions() {
  excluded.categories = chipField("exclude-category", "excluded-categories", knownCategory);
  excluded.descriptions = chipField("exclude-description", "excluded-descriptions", null);
}

/* ---------- rendering helpers ---------- */

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
}

function moneyCell(money, colour = true) {
  const cell = element("td", "num");
  const sign = money.minor < 0 ? "expense" : "income";
  const amount = element("span", colour ? sign : null, money.text);
  cell.append(amount, element("span", "code", money.currency));
  return cell;
}

/* ---------- the category of a row ---------- */

/*
 * A category is normally the decision this program keeps about a *merchant*:
 * saving one here writes the rule for the description, which is what the
 * import question and `bms rules set` write too.
 *
 * Pinning is the exception, and the reason it exists is the transfer that
 * breaks the rule: the same friend, the same empty description, money returned
 * one week and paid for a service the next. A pinned row keeps the category it
 * was given and no rule touches it again — though renaming that category still
 * moves it, because that is the same category under a new name.
 *
 * The editor is one floating form shared by every row. Editing inside the cell
 * would widen the column and shift the whole table under the reader's hands.
 */

const POPOVER = typeof HTMLElement.prototype.showPopover === "function";

/* The row being edited, and what to close the editor with. */
const editing = { row: null, dismiss: null };

function categoryCell(row) {
  const cell = element("td");
  cell.append(categoryButton(row));
  return cell;
}

function categoryButton(row) {
  const classes = ["tag"];
  if (!row.category) classes.push("tag--none");
  if (row.pinned) classes.push("tag--pinned");
  const button = element(
    "button",
    classes.join(" "),
    row.category || t("unreviewed", "unreviewed"),
  );
  button.type = "button";
  button.title = row.pinned
    ? t("pinned.title", "this row keeps this category by hand")
    : t("editor.open", `decide the category for "${row.description}"`, {
        name: row.description,
      });
  button.addEventListener("click", () => openEditor(row, button));
  return button;
}

function openEditor(row, anchor) {
  const form = $("category-editor");
  editing.row = row;

  $("editor-description").textContent = row.description;
  $("editor-merchant").textContent = t("editor.forMerchant", `for "${row.description}"`, {
    name: row.description,
  });
  $("editor-only").textContent = t("editor.thisRow", "only this row");
  $("editor-cancel").textContent = t("editor.cancel", "cancel");
  const release = $("editor-release");
  release.hidden = !row.pinned;
  release.textContent = t("editor.release", "release");

  const input = $("editor-input");
  input.value = row.category || "";

  // Shown first, then placed: a form that is still `display: none` measures
  // zero, and the last rows of a long table are exactly where that matters.
  // Both happen before the browser paints, so nothing is seen to move.
  showEditor(form);
  place(form, anchor.getBoundingClientRect());

  input.focus();
  input.select();
}

/// Put the editor under the tag that was clicked, or above it when the window
/// ends first, and never off any edge.
function place(form, spot) {
  const margin = 8;
  const gap = 6;
  const size = form.getBoundingClientRect();

  const below = spot.bottom + gap;
  const above = spot.top - size.height - gap;
  const fitsBelow = below + size.height <= window.innerHeight - margin;
  const top = fitsBelow || above < margin ? below : above;

  form.style.top = `${Math.max(
    margin,
    Math.min(top, window.innerHeight - size.height - margin),
  )}px`;
  form.style.left = `${Math.max(
    margin,
    Math.min(spot.left, window.innerWidth - size.width - margin),
  )}px`;
}

/* Put the editor on screen, light dismiss and all. */
function showEditor(form) {
  form.classList.add("is-open");
  if (POPOVER) {
    if (!form.matches(":popover-open")) {
      form.showPopover();
    }
    return;
  }
  // Without the popover API the same behaviour is worth having by hand: a
  // click anywhere else, or Escape, closes the editor.
  const dismiss = (event) => {
    const outside = event.type === "keydown" ? event.key === "Escape" : !form.contains(event.target);
    if (outside) {
      closeEditor();
    }
  };
  document.addEventListener("pointerdown", dismiss, true);
  document.addEventListener("keydown", dismiss, true);
  editing.dismiss = dismiss;
}

function closeEditor() {
  const form = $("category-editor");
  form.classList.remove("is-open");
  if (POPOVER) {
    if (form.matches(":popover-open")) {
      form.hidePopover();
    }
  } else if (editing.dismiss) {
    document.removeEventListener("pointerdown", editing.dismiss, true);
    document.removeEventListener("keydown", editing.dismiss, true);
    editing.dismiss = null;
  }
  editing.row = null;
}

/* Save what the editor holds: as the rule for the merchant, or for this row. */
function saveCategory(pin) {
  const row = editing.row;
  const category = $("editor-input").value.trim();
  if (!row || !category || (category === row.category && !pin)) {
    closeEditor();
    return;
  }
  closeEditor();
  guard(async () => {
    if (pin) {
      const pinned = await send("/api/transactions/category", {
        fingerprint: row.fingerprint,
        category,
      });
      say(
        t("said.pinned", `this row is ${pinned.category}; no rule will move it`, {
          category: pinned.category,
        }),
      );
    } else {
      const change = await send("/api/rules", {
        description: row.description,
        category,
      });
      say(
        t(
          "said.rule",
          `"${change.rule.description}" → ${change.rule.category}` +
            ` (${change.updated} stored transaction(s) updated)`,
          {
            name: change.rule.description,
            category: change.rule.category,
            n: change.updated,
          },
        ),
      );
    }
    await Promise.all([loadTransactions(), refreshMeta()]);
  });
}

function initEditor() {
  const form = $("category-editor");
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    saveCategory(false);
  });
  $("editor-only").addEventListener("click", () => saveCategory(true));
  $("editor-cancel").addEventListener("click", closeEditor);
  $("editor-release").addEventListener("click", () => {
    const row = editing.row;
    closeEditor();
    guard(async () => {
      await send("/api/transactions/category", { fingerprint: row.fingerprint });
      say(t("said.released", "released; the rules decide this row again"));
      await loadTransactions();
    });
  });
  // The browser closes an `auto` popover by itself; the class has to follow.
  form.addEventListener("toggle", (event) => {
    if (event.newState === "closed") {
      form.classList.remove("is-open");
      editing.row = null;
    }
  });
}

function emptyRow(table, columns, message) {
  const row = element("tr");
  const cell = element("td", "empty", message);
  cell.colSpan = columns;
  row.append(cell);
  table.append(row);
}

function fill(body, rows, columns, message, render) {
  body.replaceChildren();
  if (!rows.length) {
    emptyRow(body, columns, message);
    return;
  }
  const fragment = document.createDocumentFragment();
  rows.forEach((row) => fragment.append(render(row)));
  body.append(fragment);
}

/* ---------- transactions ---------- */

async function loadTransactions() {
  const rows = await api(`/api/transactions?${filterQuery()}`);
  $("transactions-count").textContent = t("rows", `${rows.length} row(s)`, {
    n: rows.length,
  });
  fill($("transactions-body"), rows, 6, t("empty.rows", "nothing matched these filters"), (row) => {
    const tr = element("tr");
    const when = element("td", "stamp", row.occurred_at.slice(0, 16));
    if (row.booked_at) {
      when.title = `booked ${row.booked_at}`;
    }
    const description = element("td", "desc", row.description);
    if (row.operation_type) {
      description.title = row.operation_type;
    }
    tr.append(
      when,
      categoryCell(row),
      description,
      element("td", "stamp", row.source),
      moneyCell(row.amount),
    );
    tr.append(
      row.original ? moneyCell(row.original, false) : element("td", "num", "—"),
    );
    return tr;
  });
}

/* ---------- report ---------- */

function totalCard(total) {
  const card = element("dl", "total");
  card.append(element("dt", null, total.currency));
  const net = element("dd", total.net.minor < 0 ? "expense" : "income", total.net.text);
  card.append(net);
  const income = element("div", "line");
  income.append(
    element("span", null, t("report.in", "in")),
    element("span", null, total.income.text),
  );
  const expense = element("div", "line");
  expense.append(
    element("span", null, t("report.out", "out")),
    element("span", null, total.expense.text),
  );
  const count = element("div", "line");
  count.append(
    element("span", null, t("report.rows", "rows")),
    element("span", null, String(total.count)),
  );
  card.append(income, expense, count);
  return card;
}

async function loadReport() {
  const params = filterQuery();
  params.set("group_by", state.groupBy);
  const report = await api(`/api/summary?${params}`);
  $("report-dimension").textContent = t(`dimension.${report.group_by}`, report.group_by);
  $("report-totals").replaceChildren(...report.totals.map(totalCard));

  // The widest bar is the largest expense in the report; a share of nothing
  // is no bar at all.
  const widest = report.rows.reduce((most, row) => Math.max(most, row.expense.minor), 0);
  fill($("report-body"), report.rows, 7, t("empty.rows", "nothing matched these filters"), (row) => {
    const tr = element("tr");
    tr.append(
      element("td", null, row.group),
      element("td", "stamp", row.currency),
      moneyCell(row.income, false),
      moneyCell(row.expense, false),
      moneyCell(row.net),
      element("td", "num", String(row.count)),
    );
    const share = element("td", "share");
    if (widest > 0 && row.expense.minor > 0) {
      const bar = element("span", "bar");
      bar.style.width = `${Math.max(2, (row.expense.minor / widest) * 100)}%`;
      bar.title = `${row.expense.text} ${row.currency}`;
      share.append(bar);
    }
    tr.append(share);
    return tr;
  });
}

/* ---------- rules ---------- */

async function loadRules() {
  const rules = await api("/api/rules");
  $("rules-count").textContent = t("rules.count", `${rules.length} rule(s)`, {
    n: rules.length,
  });
  fill($("rules-body"), rules, 4, t("empty.rules", "no rules yet"), (rule) => {
    const tr = element("tr");
    const matching = element("td");
    matching.append(
      element(
        "span",
        rule.matching === "pattern" ? "tag tag--pattern" : "tag",
        t(`matching.${rule.matching}`, rule.matching),
      ),
    );
    const actions = element("td", "right");
    const forget = element("button", "link", t("forget", "forget"));
    forget.type = "button";
    forget.addEventListener("click", () =>
      guard(async () => {
        await send("/api/rules/remove", {
          description: rule.description,
          regex: rule.matching === "pattern",
        });
        say(t("said.forgot", `forgot "${rule.description}"`, { name: rule.description }));
        await loadRules();
      }),
    );
    actions.append(forget);
    tr.append(
      element("td", "mono", rule.description),
      element("td", null, rule.category),
      matching,
      actions,
    );
    return tr;
  });
}

/* ---------- categories ---------- */

async function loadCategories() {
  const report = await api("/api/categories");
  $("categories-count").textContent = t(
    "categories.count",
    `${report.categories.length} approved, ${report.unreviewed.length} waiting`,
    { n: report.categories.length, n2: report.unreviewed.length },
  );

  fill($("categories-body"), report.categories, 4, t("empty.categories", "nothing approved yet"), (entry) => {
    const tr = element("tr");
    const actions = element("td", "right");
    const forget = element("button", "link", t("forget", "forget"));
    forget.type = "button";
    forget.addEventListener("click", () =>
      guard(async () => {
        const answer = await send("/api/categories/remove", { name: entry.name });
        say(removalSaid(answer));
        await Promise.all([loadCategories(), refreshMeta()]);
      }),
    );
    actions.append(forget);
    tr.append(
      element("td", null, entry.name),
      element("td", "num", String(entry.transactions)),
      element("td", "num", String(entry.labels)),
      actions,
    );
    return tr;
  });

  fill($("unreviewed-body"), report.unreviewed, 3, t("empty.unreviewed", "every label is decided"), (group) => {
    const tr = element("tr");
    const label = element("td");
    const button = element("button", "link", group.label);
    button.type = "button";
    button.title = "put this label in the rename box";
    button.addEventListener("click", () => {
      $("rename-from").value = group.label;
      $("rename-to").focus();
    });
    label.append(button);
    tr.append(
      label,
      element("td", "stamp", group.spellings.slice(1).join(", ") || "—"),
      element("td", "num", String(group.transactions)),
    );
    return tr;
  });
}

/* ---------- importing and exporting ---------- */

function importReport(report) {
  const box = $("import-report");
  box.replaceChildren();
  const section = (title, lines) => {
    if (!lines.length) return;
    box.append(element("h3", null, title));
    const list = element("ul");
    lines.forEach((line) => list.append(element("li", null, line)));
    box.append(list);
  };

  box.append(
    element("h3", null, t("report.result", "result")),
    element(
      "p",
      null,
      t("said.imported", report.message, {
        n: report.inserted,
        n2: report.duplicates,
      }),
    ),
  );
  section(
    t("report.files", "files"),
    report.files.map((file) =>
      file.error
        ? `${file.name}: ${file.error}`
        : t(
            "report.parsed",
            `${file.name}: ${file.parsed} parsed, ${file.skipped.length} skipped`,
            { name: file.name, n: file.parsed, n2: file.skipped.length },
          ),
    ),
  );
  section(t("report.skipped", "records skipped"), report.files.flatMap((file) => file.skipped));
  section(t("report.unresolved", "descriptions with no category yet"), report.unresolved);
  section(t("report.unreviewed", "bank labels waiting for review"), report.unreviewed);
  box.hidden = false;
}

function initImportExport() {
  $("download").addEventListener("click", () => {
    // The server answers with an attachment, so the page stays put.
    window.location.href = `/api/transactions.csv?${filterQuery()}`;
    say(t("said.exporting", "exporting the rows these filters select"));
  });

  const dialog = $("import-dialog");
  $("open-import").addEventListener("click", () => {
    $("import-report").hidden = true;
    dialog.showModal();
  });
  $("import-close").addEventListener("click", () => dialog.close());

  $("import-form").addEventListener("submit", (event) => {
    event.preventDefault();
    const chosen = $("import-files").files;
    if (!chosen.length) {
      return;
    }
    const body = new FormData();
    body.set("source", $("import-source").value);
    for (const file of chosen) {
      body.append("files", file);
    }

    const run = $("import-run");
    run.disabled = true;
    run.textContent = "Importing…";
    guard(async () => {
      try {
        const report = await api("/api/import", { method: "POST", body });
        importReport(report);
        say(
          t("said.imported", report.message, {
            n: report.inserted,
            n2: report.duplicates,
          }),
        );
        await Promise.all([refreshMeta(), LOADERS[state.view]()]);
      } finally {
        run.disabled = false;
        run.textContent = "Import";
      }
    });
  });
}

/* ---------- sentences the page writes for itself ---------- */

/*
 * The server answers with the parts as well as its own English sentence, so
 * these are written here rather than shown as they arrived.
 */

function renamingSaid(answer) {
  const values = {
    from: answer.from,
    to: answer.to,
    n: answer.updated,
    labels: answer.labels,
    rules: answer.rules,
  };
  if (answer.kind === "label") {
    return t("said.label", `${answer.message} — ${answer.updated} row(s) updated`, values);
  }
  const key = answer.merged ? "said.merged" : "said.renamed";
  return t(key, `${answer.message} — ${answer.updated} row(s) updated`, values);
}

function removalSaid(answer) {
  const values = {
    name: answer.name,
    from: answer.name,
    to: answer.target,
    n: answer.labels,
    n2: answer.transactions,
  };
  const key =
    answer.kind === "category"
      ? "said.removedCategory"
      : answer.kind === "alias"
        ? "said.removedAlias"
        : "said.unknown";
  return t(key, answer.message, values);
}

/* ---------- views ---------- */

const LOADERS = {
  transactions: loadTransactions,
  report: loadReport,
  rules: loadRules,
  categories: loadCategories,
};

async function guard(work) {
  try {
    await work();
  } catch (error) {
    say(error.message, true);
  }
}

async function show(view) {
  state.view = view;
  // The view lives in the fragment, so reloading, bookmarking and the back
  // button all land where the reader was.
  if (location.hash.slice(1) !== view) {
    history.replaceState(null, "", `#${view}`);
  }
  for (const tab of document.querySelectorAll(".tab")) {
    const current = tab.dataset.view === view;
    tab.classList.toggle("is-current", current);
    if (current) {
      tab.setAttribute("aria-current", "page");
    } else {
      tab.removeAttribute("aria-current");
    }
  }
  for (const section of document.querySelectorAll(".view")) {
    section.hidden = section.id !== `view-${view}`;
  }
  // Rules and categories are not filtered by period or currency; showing the
  // panel there would promise something the page does not do.
  $("filters").hidden = view !== "transactions" && view !== "report";
  await guard(LOADERS[view]);
}

async function refreshMeta() {
  const meta = await api("/api/meta");
  const options = (select, values) => {
    const chosen = select.value;
    // Rebuilt here rather than translated in place: the markup's own "any" is
    // replaced along with the rest of the list.
    select.replaceChildren(new Option(t("any", "any"), ""));
    values.forEach((value) => select.append(new Option(value, value)));
    select.value = values.includes(chosen) ? chosen : "";
  };
  options($("category"), meta.categories);
  options($("currency"), meta.currencies);
  options($("source"), meta.sources);
  state.known = meta.categories;
  $("known-categories").replaceChildren(
    ...meta.categories.map((name) => new Option(name, name)),
  );
}

function initForms() {
  $("filters").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(LOADERS[state.view]);
  });

  $("clear-filters").addEventListener("click", () => {
    $("filters").reset();
    excluded.categories.clear();
    excluded.descriptions.clear();
    guard(LOADERS[state.view]);
  });

  for (const tab of document.querySelectorAll(".tab")) {
    tab.addEventListener("click", () => {
      history.pushState(null, "", `#${tab.dataset.view}`);
      show(tab.dataset.view);
    });
  }

  window.addEventListener("popstate", () => show(opened()));

  for (const chip of document.querySelectorAll(".chip")) {
    chip.addEventListener("click", () => {
      state.groupBy = chip.dataset.group;
      for (const other of document.querySelectorAll(".chip")) {
        other.setAttribute("aria-pressed", String(other === chip));
      }
      guard(loadReport);
    });
  }

  $("rule-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      const change = await send("/api/rules", {
        description: $("rule-description").value,
        category: $("rule-category").value,
        regex: $("rule-regex").checked,
      });
      say(
        t(
          "said.rule",
          `"${change.rule.description}" → ${change.rule.category}` +
            ` (${change.updated} stored transaction(s) updated)`,
          {
            name: change.rule.description,
            category: change.rule.category,
            n: change.updated,
          },
        ),
      );
      $("rule-description").value = "";
      $("rule-category").value = "";
      await Promise.all([loadRules(), refreshMeta()]);
    });
  });

  $("rename-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      const answer = await send("/api/categories/rename", {
        from: $("rename-from").value,
        to: $("rename-to").value,
      });
      say(renamingSaid(answer));
      $("rename-from").value = "";
      $("rename-to").value = "";
      await Promise.all([loadCategories(), refreshMeta()]);
    });
  });
}

// The view the address bar asks for, or the ledger itself.
function opened() {
  const view = location.hash.slice(1);
  return Object.hasOwn(LOADERS, view) ? view : "transactions";
}

translate();
initTheme();
initExclusions();
initForms();
initEditor();
initImportExport();
guard(refreshMeta);
show(opened());
