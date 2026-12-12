/* ---------- bms — the page ---------- */
import { $, element, hideFloating } from "./dom.js";
import { t, translate } from "./i18n.js";
import { initTheme } from "./theme.js";
import { api, guard, say, send } from "./server.js";
import { fields, picked, state } from "./state.js";
import { PERIOD_FIELDS, isoDay, period, setPeriod } from "./period.js";
import {
  applyFilters,
  choiceField,
  filterQuery,
  forgetFilters,
  initFilters,
  loadFilters,
  offerOptions,
  pickerField,
} from "./fields.js";
import { initEditor, initEntry, loadTransactions } from "./ledger.js";
import { loadReport } from "./report.js";
import { initBudget, loadBudget } from "./budget.js";
import { initGroups, loadCategories, loadGroups, loadRules, offerUngrouped, previewRule, setAllCategories } from "./categories.js";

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
  choiceField("import-source", "import-source").offer([
    { value: "sample", label: "BankT — .csv" },
    { value: "demo", label: "BankA-Bank — .csv" },
    { value: "bank-s", label: "Банкбанк — .xlsx" },
    { value: "demo-bank", label: "BankB — .xlsx" },
  ]);

  $("download").addEventListener("click", () => {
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

function initRates() {
  const dialog = $("rates-dialog");
  fields.ratesCurrencies = pickerField("rates-currency", "rates.pick", "pick at least two", () => {});

  $("load-rates").addEventListener("click", () => {
    if (!state.mainCurrency) {
      say(t("said.noCurrency", "choose a main currency in Settings"));
      return;
    }
    $("rates-note").textContent = t(
      "rates.note",
      `One reading a week over the period, and its last day, from ${state.rateSite}.` +
        ` A currency code and a date are all that leave this computer.`,
      { site: state.rateSite },
    );
    const today = isoDay(new Date());
    const to = $("to").value || today;
    setPeriod(PERIOD_FIELDS.rates, $("from").value || to, to);
    $("rates-report").hidden = true;
    dialog.showModal();
  });

  $("rates-close").addEventListener("click", () => dialog.close());
  dialog.addEventListener("close", () => {
    const pop = $("period-pop");
    hideFloating(pop);
    pop.remove();
    document.body.append(pop);
    period.field = PERIOD_FIELDS.filters;
  });
  $("rates-form").addEventListener("submit", (event) => {
    event.preventDefault();
    const field = fields.ratesCurrencies;
    field.take();
    if (field.values.length < 2) {
      say(t("said.twoCurrencies", "name at least two currencies"));
      return;
    }
    const body = {
      from: $("rates-from").value || undefined,
      to: $("rates-to").value || undefined,
      currencies: field.values.join("\n"),
    };
    const button = $("rates-run");
    button.setAttribute("aria-busy", "true");
    button.disabled = true;
    guard(async () => {
      try {
        const load = await send("/api/rates", body);
        const report = $("rates-report");
        report.replaceChildren(
          element(
            "p",
            null,
            t("said.rates", `${load.stored} rates over ${load.days} day(s), to ${load.base}`, {
              stored: String(load.stored),
              days: String(load.days),
              base: load.base,
            }),
          ),
        );
        if (load.skipped) {
          report.append(
            element(
              "p",
              "muted",
              t("rates.skipped", `${load.skipped} day(s) the site had nothing for`, {
                skipped: String(load.skipped),
              }),
            ),
          );
        }
        report.hidden = false;
        if (state.view === "report") {
          await loadReport();
        }
      } finally {
        button.removeAttribute("aria-busy");
        button.disabled = false;
      }
    });
  });

  initSettings();
}

function initSettings() {
  const dialog = $("settings-dialog");
  fields.incomeGroups = pickerField("income-groups", "none", "none", () => {});
  choiceField("settings-currency", "known-currencies");
  $("open-settings").addEventListener("click", () => dialog.showModal());
  $("settings-close").addEventListener("click", () => dialog.close());
  $("settings-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      fields.incomeGroups.take();
      await send("/api/settings", {
        main_currency: $("settings-currency").value.trim() || null,
        income_groups: fields.incomeGroups.values.join("\n"),
      });
      dialog.close();
      await refreshMeta();
      say(
        state.mainCurrency
          ? t("said.totalIn", `the main currency is ${state.mainCurrency}`, {
              currency: state.mainCurrency,
            })
          : t("said.totalInNone", "no main currency is chosen"),
      );
      if (state.view === "report") {
        await loadReport();
      }
      if (state.view === "budget") {
        await loadBudget();
      }
    });
  });
}

/* ---------- views ---------- */

/* ---------- panels inside a view ---------- */

const PANELS = {
  categories: ["vocabulary", "rules", "groups"],
  report: ["summary", "profit"],
};

function showPanel(view, panel) {
  for (const tab of document.querySelectorAll(`#view-${view} [data-panel]`)) {
    tab.setAttribute("aria-pressed", String(tab.dataset.panel === panel));
  }
  for (const name of PANELS[view]) {
    $(`panel-${name}`).hidden = name !== panel;
  }
}

const LOADERS = {
  transactions: loadTransactions,
  report: loadReport,
  budget: loadBudget,
  about: async () => {},
  categories: async () => {
    await Promise.all([loadCategories(), loadRules(), loadGroups()]);
  },
};

async function show(view) {
  state.view = view;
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
  $("filters").hidden = view !== "transactions" && view !== "report";
  await guard(LOADERS[view]);
}

async function refreshMeta() {
  const meta = await api("/api/meta");
  picked.category.offer(meta.categories);
  picked["exclude-category"].offer(meta.categories);
  picked.currency.offer(meta.currencies);
  picked.source.offer(meta.sources);
  offerOptions("known-categories", meta.categories);
  offerOptions("known-sources", meta.sources);
  offerOptions("known-currencies", meta.currencies);
  fields.budgetExcluded.offer(meta.categories);
  setAllCategories(meta.categories);
  offerUngrouped();
  picked.group.offer(meta.groups);
  offerOptions("known-groups", meta.groups);
  fields.incomeGroups.offer(meta.groups);
  fields.incomeGroups.set(meta.income_groups);
  state.mainCurrency = meta.main_currency;
  state.rateSite = meta.rate_site;
  $("settings-currency").value = meta.main_currency || "";
  const relevant = meta.currencies.slice();
  if (meta.main_currency && !relevant.includes(meta.main_currency)) {
    relevant.push(meta.main_currency);
  }
  fields.ratesCurrencies.offer(relevant);
  fields.ratesCurrencies.set(relevant);
}

function initForms() {
  choiceField("rename-from", "known-categories");
  choiceField("rule-category", "known-categories");

  $("filters").addEventListener("submit", (event) => {
    event.preventDefault();
    applyFilters();
  });

  $("clear-filters").addEventListener("click", () => {
    $("filters").reset();
    setPeriod(PERIOD_FIELDS.filters, "", "");
    for (const field of Object.values(picked)) {
      field.clear();
    }
    fields.excludedDescriptions.clear();
    forgetFilters();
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
    tab.addEventListener("click", () =>
      showPanel(tab.closest(".view").id.replace("view-", ""), tab.dataset.panel),
    );
  }

  $("rule-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      const change = await send("/api/rules", {
        description: $("rule-description").value,
        category: $("rule-category").value,
        condition: $("rule-condition").checked,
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

  $("rule-test").addEventListener("click", () => guard(previewRule));
  $("preview-close").addEventListener("click", () => {
    $("rule-preview").hidden = true;
  });
  $("rule-form").addEventListener("submit", () => {
    $("rule-preview").hidden = true;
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

/* ---------- sentences the page writes for itself ---------- */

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

function opened() {
  const view = location.hash.slice(1);
  if (view === "rules") {
    showPanel("categories", "rules");
    return "categories";
  }
  if (view === "profit") {
    showPanel("report", "profit");
    return "report";
  }
  return Object.hasOwn(LOADERS, view) ? view : "transactions";
}

translate();
initTheme();
initFilters();
loadFilters();
initForms();
initEntry();
initEditor();
initImportExport();
initRates();
initGroups();
initBudget();
guard(refreshMeta).then(() => show(opened()));

export { LOADERS, refreshMeta };
