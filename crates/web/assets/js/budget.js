import { $, element, fill, money } from "./dom.js";
import { LANGUAGE, t } from "./i18n.js";
import { api, guard, say, send } from "./server.js";
import { fields, state } from "./state.js";
import { choiceField, offerOptions, pickerField } from "./fields.js";
import { refreshMeta } from "./main.js";

/* ---------- the budget ---------- */

const budget = {
  month: null,
};

function thisMonth() {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`;
}

function monthName(month) {
  const [year, number] = month.split("-");
  const when = new Date(Number(year), Number(number) - 1, 1);
  return new Intl.DateTimeFormat(LANGUAGE, { month: "long", year: "numeric" }).format(when);
}

function stepMonth(count) {
  const [year, number] = budget.month.split("-").map(Number);
  const when = new Date(year, number - 1 + count, 1);
  budget.month = `${when.getFullYear()}-${String(when.getMonth() + 1).padStart(2, "0")}`;
  guard(loadBudget);
}

function budgetBar(line) {
  const row = element("div", "budget-row");
  const name = element("div", "budget-name", line.group);
  const track = element("div", line.over ? "budget-track is-over" : "budget-track");
  const planned = line.planned_converted ? line.planned_converted.minor : 0;
  const full = Math.max(Math.abs(planned), Math.abs(line.spent.minor));
  const spent = element("div", line.spent.minor < 0 ? "budget-spent is-income" : "budget-spent");
  spent.style.width = full > 0 ? `${(Math.abs(line.spent.minor) / full) * 100}%` : "0";
  track.append(spent);
  if (line.planned_converted && full > 0) {
    const mark = element("div", "budget-mark");
    mark.style.left = `${(Math.abs(planned) / full) * 100}%`;
    mark.title = t("budget.amount", "Planned");
    track.append(mark);
  }
  const figures = element("div", "budget-figures");
  figures.append(
    element("span", line.over ? "expense" : null, line.spent.text),
    element(
      "span",
      "muted",
      line.planned_converted ? ` / ${line.planned_converted.text}` : ` / —`,
    ),
  );
  row.append(name, track, figures);
  return row;
}

async function loadBudget() {
  $("month-name").textContent = monthName(budget.month);
  if (!state.mainCurrency) {
    $("budget-nothing").hidden = false;
    $("budget-figures").hidden = true;
    return;
  }
  $("budget-nothing").hidden = true;
  $("budget-figures").hidden = false;
  $("budget-currency").textContent = state.mainCurrency;
  $("income-currency").textContent = state.mainCurrency;

  const month = await api(`/api/budget?month=${budget.month}`);
  $("budget-income").value = month.income ? month.income.text : "";
  const card = (key, english, text, lines = []) => {
    const box = element("dl", "total");
    box.append(element("dt", null, t(key, english)), element("dd", null, text));
    for (const [label, value] of lines) {
      const line = element("div", "line");
      line.append(element("span", null, label), element("span", null, value));
      box.append(line);
    }
    return box;
  };

  const left = month.planned.minor - month.spent.minor;
  const totals = [
    card("budget.amount", "Planned", month.planned.text),
    card("budget.spent", "Spent", month.spent.text, [
      left < 0
        ? [t("budget.overBy", "over by"), money(-left)]
        : [t("budget.leftOf", "left"), money(left)],
    ]),
  ];
  if (month.converted) {
    const note = element("dl", "total total--approximate");
    note.append(
      element("dt", null, `≈ ${month.currency}`),
      element("dd", null, month.on || "—"),
      element(
        "p",
        "total-note",
        month.exact
          ? t("budget.ratesExact", "rates of the month's last day")
          : t("budget.ratesNear", "the nearest rates loaded"),
      ),
    );
    totals.push(note);
  }
  if (month.received.minor !== 0) {
    totals.push(
      card("budget.received", "Came in", month.received.text, [
        [t("budget.receivedHint", "through the income groups"), ""],
      ]),
    );
  }
  if (month.ungrouped.minor !== 0) {
    totals.push(
      card("budget.ungrouped", "Outside the groups", month.ungrouped.text, [
        [t("budget.ungroupedHint", "not in any group"), ""],
      ]),
    );
  }
  $("budget-totals").replaceChildren(...totals);
  offerOptions("known-groups", month.groups);
  fields.budgetExcluded.set(month.excluded);

  $("budget-chart").replaceChildren(...month.lines.map(budgetBar));

  fill($("budget-body"), month.lines, 5, t("budget.empty", "nothing planned yet"), (line) => {
    const tr = element("tr");
    const planned = element("td", "num", line.planned ? line.planned.text : "—");
    if (line.planned) {
      planned.append(element("span", "code", ` ${line.planned.currency}`));
    }
    const spent = element("td", "num", line.spent.text);
    const over = line.planned_converted
      ? line.planned_converted.minor - line.spent.minor
      : null;
    const rest = element("td", over !== null && over < 0 ? "num expense" : "num");
    rest.textContent = over === null ? "—" : money(over, month.currency);
    const actions = element("td", "right");
    if (line.planned) {
      const forget = element("button", "link", t("forget", "forget"));
      forget.type = "button";
      forget.addEventListener("click", () =>
        guard(async () => {
          await send("/api/budget", { month: budget.month, group: line.group });
          say(
            t("said.unplanned", `forgot the plan for ${line.group}`, {
              name: line.group,
            }),
          );
          await loadBudget();
        }),
      );
      actions.append(forget);
    }
    const name = element("td", null, line.group);
    if (line.missing.length) {
      name.append(
        element(
          "small",
          "total-note",
          t("report.missing", `no rate for ${line.missing.join(", ")}`, {
            currencies: line.missing.join(", "),
          }),
        ),
      );
    }
    tr.append(name, planned, spent, rest, actions);
    return tr;
  });
}

function initBudget() {
  budget.month = thisMonth();
  fields.budgetExcluded = pickerField("budget-exclude", "none", "nothing", () =>
    guard(async () => {
      await send("/api/budget/exclude", {
        month: budget.month,
        categories: fields.budgetExcluded.values.join("\n"),
      });
      await loadBudget();
    }),
  );
  choiceField("budget-group", "known-groups");
  $("month-back").addEventListener("click", () => stepMonth(-1));
  $("month-on").addEventListener("click", () => stepMonth(1));

  $("income-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      const amount = $("budget-income").value.trim();
      await send("/api/budget/income", { month: budget.month, amount });
      say(
        amount
          ? t("said.expected", `expecting ${amount}`, { amount })
          : t("said.expectedNone", "no income expected this month"),
      );
      await loadBudget();
    });
  });

  $("budget-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      const group = $("budget-group").value.trim();
      await send("/api/budget", {
        month: budget.month,
        group,
        amount: $("budget-amount").value.trim(),
      });
      say(t("said.planned", `planned ${group}`, { name: group }));
      $("budget-form").reset();
      await Promise.all([refreshMeta(), loadBudget()]);
    });
  });

  $("budget-copy").addEventListener("click", () =>
    guard(async () => {
      await send("/api/budget/copy", { month: budget.month });
      say(t("said.copied", "copied last month's plan"));
      await loadBudget();
    }),
  );
}

export { loadBudget, initBudget };
