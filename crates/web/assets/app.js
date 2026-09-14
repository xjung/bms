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

const state = {
  view: "transactions",
  groupBy: "category",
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
  button.title = `Theme: ${theme}`;
  button.setAttribute("aria-label", `Theme: ${theme}`);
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
  const params = new URLSearchParams();
  // A textarea keeps its newlines through FormData, which is the shape the
  // server splits the exclusions on; a checkbox would arrive as "on", which
  // is not something a boolean parses, so it is set by hand.
  for (const [name, value] of new FormData($("filters")).entries()) {
    const text = String(value).trim();
    if (text && name !== "analytics_only") {
      params.set(name, text);
    }
  }
  if ($("analytics").checked) {
    params.set("analytics_only", "true");
  }
  return params;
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
 * A category is not a property of the row, it is the decision this program
 * keeps about the merchant: writing one here writes the rule for the
 * description, which is what the import question and `bms rules set` write
 * too. So the cell is a button, and saving it moves every transaction that
 * shares the description.
 */

function categoryCell(row) {
  const cell = element("td");
  cell.append(categoryButton(row, cell));
  return cell;
}

function categoryButton(row, cell) {
  const button = element(
    "button",
    row.category ? "tag" : "tag tag--none",
    row.category || "unreviewed",
  );
  button.type = "button";
  button.title = `set the rule for "${row.description}"`;
  button.setAttribute(
    "aria-label",
    `Category ${row.category || "unset"} for ${row.description}; edit`,
  );
  button.addEventListener("click", () => editCategory(row, cell));
  return button;
}

function editCategory(row, cell) {
  const editor = element("form", "editor");
  const input = document.createElement("input");
  input.type = "text";
  input.value = row.category || "";
  input.setAttribute("list", "known-categories");
  input.setAttribute("aria-label", `Category for ${row.description}`);
  input.autocomplete = "off";

  const save = element("button", "link", "save");
  save.type = "submit";
  const cancel = element("button", "link", "cancel");
  cancel.type = "button";
  cancel.addEventListener("click", () => cell.replaceChildren(categoryButton(row, cell)));

  editor.append(input, save, cancel);
  editor.addEventListener("submit", (event) => {
    event.preventDefault();
    const category = input.value.trim();
    if (!category || category === row.category) {
      cell.replaceChildren(categoryButton(row, cell));
      return;
    }
    guard(async () => {
      const change = await send("/api/rules", {
        description: row.description,
        category,
      });
      say(
        `"${change.rule.description}" → ${change.rule.category}` +
          ` (${change.updated} stored transaction(s) updated)`,
      );
      await Promise.all([loadTransactions(), refreshMeta()]);
    });
  });
  input.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      cell.replaceChildren(categoryButton(row, cell));
    }
  });

  cell.replaceChildren(editor);
  input.focus();
  input.select();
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
  $("transactions-count").textContent = `${rows.length} row(s)`;
  fill($("transactions-body"), rows, 6, "nothing matched these filters", (row) => {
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
  income.append(element("span", null, "in"), element("span", null, total.income.text));
  const expense = element("div", "line");
  expense.append(element("span", null, "out"), element("span", null, total.expense.text));
  const count = element("div", "line");
  count.append(
    element("span", null, "rows"),
    element("span", null, String(total.count)),
  );
  card.append(income, expense, count);
  return card;
}

async function loadReport() {
  const params = filterQuery();
  params.set("group_by", state.groupBy);
  const report = await api(`/api/summary?${params}`);
  $("report-dimension").textContent = report.group_by;
  $("report-totals").replaceChildren(...report.totals.map(totalCard));

  // The widest bar is the largest expense in the report; a share of nothing
  // is no bar at all.
  const widest = report.rows.reduce((most, row) => Math.max(most, row.expense.minor), 0);
  fill($("report-body"), report.rows, 7, "nothing matched these filters", (row) => {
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
  $("rules-count").textContent = `${rules.length} rule(s)`;
  fill($("rules-body"), rules, 4, "no rules yet", (rule) => {
    const tr = element("tr");
    const matching = element("td");
    matching.append(
      element(
        "span",
        rule.matching === "pattern" ? "tag tag--pattern" : "tag",
        rule.matching,
      ),
    );
    const actions = element("td", "right");
    const forget = element("button", "link", "forget");
    forget.type = "button";
    forget.addEventListener("click", () =>
      guard(async () => {
        await send("/api/rules/remove", {
          description: rule.description,
          regex: rule.matching === "pattern",
        });
        say(`forgot "${rule.description}"`);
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
  $("categories-count").textContent =
    `${report.categories.length} approved, ${report.unreviewed.length} waiting`;

  fill($("categories-body"), report.categories, 4, "nothing approved yet", (entry) => {
    const tr = element("tr");
    const actions = element("td", "right");
    const forget = element("button", "link", "forget");
    forget.type = "button";
    forget.addEventListener("click", () =>
      guard(async () => {
        const answer = await send("/api/categories/remove", { name: entry.name });
        say(answer.message);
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

  fill($("unreviewed-body"), report.unreviewed, 3, "every label is decided", (group) => {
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

  box.append(element("h3", null, "result"), element("p", null, report.message));
  section(
    "files",
    report.files.map((file) =>
      file.error
        ? `${file.name}: ${file.error}`
        : `${file.name}: ${file.parsed} parsed, ${file.skipped.length} skipped`,
    ),
  );
  section("records skipped", report.files.flatMap((file) => file.skipped));
  section("descriptions with no category yet", report.unresolved);
  section("bank labels waiting for review", report.unreviewed);
  box.hidden = false;
}

function initImportExport() {
  $("download").addEventListener("click", () => {
    // The server answers with an attachment, so the page stays put.
    window.location.href = `/api/transactions.csv?${filterQuery()}`;
    say("exporting the rows these filters select");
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
        say(report.message);
        await Promise.all([refreshMeta(), LOADERS[state.view]()]);
      } finally {
        run.disabled = false;
        run.textContent = "Import";
      }
    });
  });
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
    select.replaceChildren(new Option("any", ""));
    values.forEach((value) => select.append(new Option(value, value)));
    select.value = values.includes(chosen) ? chosen : "";
  };
  options($("category"), meta.categories);
  options($("currency"), meta.currencies);
  options($("source"), meta.sources);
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
        `${change.rule.matching} "${change.rule.description}" → ${change.rule.category}` +
          ` (${change.updated} stored transaction(s) updated)`,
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
      say(`${answer.message} — ${answer.updated} stored transaction(s) updated`);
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

initTheme();
initForms();
initImportExport();
guard(refreshMeta);
show(opened());
