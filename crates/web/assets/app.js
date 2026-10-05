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
  "tool.import": "Загрузить выписку",
  "tool.export": "Выгрузить в CSV",
  "tool.add": "Добавить операцию",
  "tool.backup": "Копия базы",
  any: "все",
  expense: "расход",
  income: "доход",
  apply: "Показать",
  reset: "Сбросить",
  close: "Закрыть",
  forget: "Удалить",
  "filter.from": "С даты",
  "filter.to": "По дату",
  "filter.category": "Категория",
  "filter.currency": "Валюта",
  "filter.bank": "Банк",
  "filter.direction": "Приход или расход",
  "filter.leaveOut": "Не показывать",
  "filter.excludeCategories": "Категории",
  "filter.excludeCategoriesHint": "выберите свою категорию, Enter добавит",
  "filter.excludeDescriptions": "Описания со словами",
  "filter.excludeDescriptionsHint": "любое слово, Enter добавит",
  "ledger.note":
    "Нажмите на категорию, чтобы изменить её. Можно сохранить правилом — тогда категория " +
    "изменится у всех операций с таким же описанием, и у новых при следующей загрузке. " +
    "А можно изменить только эту строку: правила её больше не тронут.",
  "column.date": "Дата",
  "column.category": "Категория",
  "column.description": "Описание",
  "column.bank": "Банк",
  "column.amount": "Сумма",
  "column.original": "В валюте операции",
  "column.currency": "Валюта",
  "column.income": "Приход",
  "column.expense": "Расход",
  "column.net": "Разница",
  "column.count": "Операций",
  "column.share": "Доля расходов",
  "column.matches": "Как ищется",
  "column.transactions": "Операций",
  "column.labels": "Названий",
  "column.label": "Название от банка",
  "column.alsoSpelled": "Другие написания",
  "dimension.category": "Категория",
  "dimension.month": "Месяц",
  "dimension.source": "Банк",
  "matching.literal": "по описанию",
  "matching.pattern": "по шаблону",
  remove: "убрать",
  "said.notACategory": "категории «{name}» нет",
  "report.byCategory": "по категориям",
  "report.byMonth": "по месяцам",
  "report.byBank": "по банкам",
  "report.in": "приход",
  "report.out": "расход",
  "report.rows": "операций",
  "rules.note":
    "Правило говорит, что значит одно описание: все операции с ним попадают в выбранную " +
    "категорию — и уже загруженные, и будущие. Правило сильнее категории, которую поставил банк. " +
    "Шаблон делает то же сразу для многих: он ищет совпадение внутри описания, не различая " +
    "заглавные и строчные буквы. Например, Uber\\* поймает все поездки.",
  "rules.description": "Описание или шаблон",
  "rules.pattern": "Это шаблон",
  "rules.save": "Сохранить правило",
  "categories.note":
    "Категория — ваше слово, а не банка. Переименуйте её, и вместе с ней переедут все её " +
    "операции, правила и названия от банков; если такая категория уже есть, две сольются в одну. " +
    "Названия от банков можно направлять в свои категории здесь же. Операции при этом не " +
    "удаляются и не теряются.",
  "categories.from": "Категория или название от банка",
  "categories.to": "Новое название",
  "categories.rename": "Переименовать",
  "categories.waiting": "Ждут решения",
  "categories.waitingNote":
    "Названия, которые поставили банки, и о них ещё ничего не решено. Нажмите на название, " +
    "чтобы перенести его в свою категорию выше.",
  "import.title": "Загрузка выписки",
  "import.note":
    "То же, что делает команда bms import. Загружать можно сколько угодно раз: операции, " +
    "которые уже есть, не задвоятся. Спросить здесь не у кого, поэтому описания без правила " +
    "попадут без категории — они перечислены ниже, и категорию им можно поставить в списке " +
    "операций.",
  "import.bank": "Банк",
  "import.files": "Файлы выписок",
  "entry.title": "Новая операция",
  "entry.note":
    "Для того, чего нет ни в одной выписке: наличные или банк, выписку которого программа не " +
    "читает. Сумма всегда положительная — приход это или расход, выбирается рядом.",
  "entry.date": "Дата",
  "entry.bank": "Банк",
  "entry.direction": "Приход или расход",
  "entry.amount": "Сумма",
  "entry.currency": "Валюта",
  "entry.save": "Добавить",
  "theme.system": "Тема: как в системе",
  "theme.light": "Тема: светлая",
  "theme.dark": "Тема: тёмная",
  rows: "операций: {n}",
  "rules.count": "правил: {n}",
  "categories.count": "своих категорий: {n}, ждут решения: {n2}",
  "empty.rows": "под эти условия ничего не попало",
  "empty.rules": "правил пока нет",
  "empty.categories": "своих категорий пока нет",
  "empty.unreviewed": "все названия разобраны",
  unreviewed: "без категории",
  "byHand.title": "категория изменена вручную — правила её не трогают",
  "editor.forMerchant": "определено правилом для «{name}»",
  "editor.thisRow": "только эту строку",
  "editor.release": "вернуть по правилу",
  "editor.cancel": "отмена",
  "editor.open": "изменить категорию у «{name}»",
  "said.rule": "правило «{name}» → {category}; изменено операций: {n}",
  "said.byHand": "строка изменена вручную: теперь {category}; правила её не тронут",
  "said.released": "правила снова решают за эту строку",
  "said.forgot": "правило «{name}» удалено",
  "said.exporting": "выгружаю то, что показано",
  "said.imported": "загружено новых операций: {n}, уже были: {n2}",
  "said.backed": "копия базы сохранена: {name}",
  "said.added": "добавлено: {name} ({amount})",
  "said.renamed": "«{from}» теперь {to}; изменено операций: {n}",
  "said.merged": "«{from}» объединено с «{to}»; изменено операций: {n}",
  "said.label": "«{from}» теперь считается категорией «{to}»; изменено операций: {n}",
  "said.removedCategory":
    "категория «{name}» удалена: названий без решения — {n}, затронуто операций — {n2}",
  "said.removedAlias": "«{from}» больше не считается категорией «{to}»",
  "said.unknown": "ничего не нашлось по названию «{name}»",
  "report.result": "итог",
  "report.files": "файлы",
  "report.skipped": "пропущенные записи",
  "report.unresolved": "описания без категории",
  "report.unreviewed": "названия от банков, ждущие решения",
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
  /* Which half of the categories view is showing. */
  panel: "vocabulary",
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
  for (const [name, value] of new FormData($("filters")).entries()) {
    const text = String(value).trim();
    if (text) {
      params.set(name, text);
    }
  }
  // The chips are the page's own state, not form controls; the server reads
  // both lists as lines.
  if (excluded.categories.values.length) {
    params.set("exclude_categories", excluded.categories.values.join("\n"));
  }
  if (excluded.descriptions.values.length) {
    params.set("exclude", excluded.descriptions.values.join("\n"));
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
  if (row.pinned) classes.push("tag--by-hand");
  const button = element(
    "button",
    classes.join(" "),
    row.category || t("unreviewed", "unreviewed"),
  );
  button.type = "button";
  button.title = row.pinned
    ? t("byHand.title", "changed by hand — no rule will change it back")
    : t("editor.open", `change the category of "${row.description}"`, {
        name: row.description,
      });
  button.addEventListener("click", () => openEditor(row, button));
  return button;
}

function openEditor(row, anchor) {
  const form = $("category-editor");
  editing.row = row;

  $("editor-description").textContent = row.description;
  $("editor-merchant").textContent = t(
    "editor.forMerchant",
    `as a rule for "${row.description}"`,
    { name: row.description },
  );
  $("editor-only").textContent = t("editor.thisRow", "for this row only");
  $("editor-cancel").textContent = t("editor.cancel", "cancel");
  const release = $("editor-release");
  release.hidden = !row.pinned;
  release.textContent = t("editor.release", "back to the rules");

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
        t(
          "said.byHand",
          `this row is ${pinned.category}, changed by hand; no rule will change it back`,
          { category: pinned.category },
        ),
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
      say(t("said.released", "the rules decide this row again"));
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

/* ---------- adding a row by hand, and keeping a copy ---------- */

function initEntry() {
  $("backup").addEventListener("click", () =>
    guard(async () => {
      const written = await send("/api/backup", {});
      say(t("said.backed", `saved ${written.name}`, { name: written.name }));
    }),
  );

  const dialog = $("entry-dialog");
  $("open-entry").addEventListener("click", () => {
    if (!$("entry-date").value) {
      // Today is the likeliest answer, and the only one worth filling in.
      $("entry-date").value = new Date().toISOString().slice(0, 10);
    }
    dialog.showModal();
  });
  $("entry-close").addEventListener("click", () => dialog.close());

  $("entry-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      const row = await send("/api/transactions/manual", {
        date: $("entry-date").value,
        source: $("entry-source").value,
        description: $("entry-description").value,
        category: $("entry-category").value,
        kind: document.querySelector('input[name="entry-kind"]:checked').value,
        amount: $("entry-amount").value,
        currency: $("entry-currency").value,
      });
      say(
        t("said.added", `added ${row.description}: ${row.amount.text} ${row.amount.currency}`, {
          name: row.description,
          amount: `${row.amount.text} ${row.amount.currency}`,
        }),
      );
      // The bank and the currency are usually the same for a run of these, so
      // only what changes row to row is cleared.
      $("entry-description").value = "";
      $("entry-amount").value = "";
      $("entry-amount").focus();
      await Promise.all([refreshMeta(), LOADERS[state.view]()]);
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

/* ---------- the two halves of the categories view ---------- */

/*
 * Categories and rules are one subject — a rule is a sentence about a category
 * — but two long tables one after the other read as a wall. They share a view
 * and take turns in it.
 */
function showPanel(panel) {
  state.panel = panel;
  for (const tab of document.querySelectorAll("[data-panel]")) {
    tab.setAttribute("aria-pressed", String(tab.dataset.panel === panel));
  }
  for (const name of ["vocabulary", "rules"]) {
    $(`panel-${name}`).hidden = name !== panel;
  }
}

const LOADERS = {
  transactions: loadTransactions,
  report: loadReport,
  // Rules decide what a category means, so they are part of that view rather
  // than a section of their own.
  categories: async () => {
    await Promise.all([loadCategories(), loadRules()]);
  },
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
  const offer = (id, values) =>
    $(id).replaceChildren(...values.map((value) => new Option(value, value)));
  offer("known-categories", meta.categories);
  offer("known-sources", meta.sources);
  offer("known-currencies", meta.currencies);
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

  for (const chip of document.querySelectorAll("[data-group]")) {
    chip.addEventListener("click", () => {
      state.groupBy = chip.dataset.group;
      for (const other of document.querySelectorAll("[data-group]")) {
        other.setAttribute("aria-pressed", String(other === chip));
      }
      guard(loadReport);
    });
  }

  for (const tab of document.querySelectorAll("[data-panel]")) {
    tab.addEventListener("click", () => showPanel(tab.dataset.panel));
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
  if (view === "rules") {
    // Where the rules used to live, before they joined the categories.
    showPanel("rules");
    return "categories";
  }
  return Object.hasOwn(LOADERS, view) ? view : "transactions";
}

translate();
initTheme();
initExclusions();
initForms();
initEntry();
initEditor();
initImportExport();
guard(refreshMeta);
show(opened());
