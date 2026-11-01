import { $, element, fill, offerOptions } from "./dom.js";
import { LANGUAGE, t } from "./i18n.js";
import { api, guard, say, send } from "./server.js";
import { fields, state } from "./state.js";
import { pickerField } from "./fields.js";
import { refreshMeta } from "./main.js";

/* ---------- the budget ---------- */

const budget = {
  month: null,
  span: 12,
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
  await loadProfit();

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

function money(minor) {
  const sign = minor < 0 ? "-" : "";
  const whole = String(Math.trunc(Math.abs(minor) / 100)).replace(
    /\B(?=(\d{3})+(?!\d))/g,
    " ",
  );
  const cents = String(Math.abs(minor) % 100).padStart(2, "0");
  return `${sign}${whole}.${cents}`;
}


/* ---------- the profit chart ---------- */

const CHART = { width: 760, height: 260, left: 84, right: 16, top: 16, bottom: 34 };

function svg(tag, attributes = {}) {
  const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [name, value] of Object.entries(attributes)) {
    node.setAttribute(name, String(value));
  }
  return node;
}

function axisFigure(minor) {
  const units = minor / 100;
  const size = Math.abs(units);
  if (size >= 1_000_000) {
    return `${Math.round(units / 100_000) / 10}M`;
  }
  if (size >= 1_000) {
    return `${Math.round(units / 100) / 10}k`;
  }
  return String(Math.round(units));
}

function ticks(low, high) {
  const span = high - low || 1;
  const rough = span / 6;
  const power = 10 ** Math.floor(Math.log10(Math.abs(rough) || 1));
  const step = [1, 2, 2.5, 5, 10].map((size) => size * power).find((size) => size >= rough)
    || power * 10;
  const marks = [];
  for (let at = Math.ceil(low / step) * step; at <= high + step / 1000; at += step) {
    marks.push(at);
  }
  return marks;
}

function drawProfit(report) {
  const chart = $("profit-chart");
  chart.replaceChildren();
  const points = report.points;
  if (!points.length) {
    return;
  }
  chart.setAttribute("viewBox", `0 0 ${CHART.width} ${CHART.height}`);

  const planned = points.filter((point) => point.planned);
  const values = [
    ...points.map((point) => point.actual_profit.minor),
    ...planned.map((point) => point.planned_profit.minor),
    0,
  ];
  const lowest = Math.min(...values);
  const highest = Math.max(...values);
  const marks = ticks(lowest, highest);
  const room = (Math.max(highest, ...marks) - Math.min(lowest, ...marks) || 1) * 0.1;
  const low = Math.min(lowest, ...marks) - room;
  const high = Math.max(highest, ...marks) + room;

  const plotWidth = CHART.width - CHART.left - CHART.right;
  const plotHeight = CHART.height - CHART.top - CHART.bottom;
  const x = (at) =>
    CHART.left + (points.length === 1 ? plotWidth / 2 : (at / (points.length - 1)) * plotWidth);
  const y = (minor) =>
    CHART.top + plotHeight - ((minor - low) / (high - low || 1)) * plotHeight;

  for (const mark of marks) {
    const at = y(mark);
    chart.append(
      svg("line", {
        class: mark === 0 ? "chart-zero" : "chart-rule",
        x1: CHART.left,
        x2: CHART.width - CHART.right,
        y1: at,
        y2: at,
      }),
      svg("text", { class: "chart-tick", x: CHART.left - 8, y: at + 4, "text-anchor": "end" }),
    );
    chart.lastChild.textContent = axisFigure(mark);
  }

  const every = Math.ceil(points.length / 12);
  points.forEach((point, at) => {
    if (at % every !== 0 && at !== points.length - 1) {
      return;
    }
    const label = svg("text", {
      class: "chart-month",
      x: x(at),
      y: CHART.height - 12,
      "text-anchor": "middle",
    });
    const [year, month] = point.month.split("-");
    label.textContent = `${month}/${year.slice(2)}`;
    chart.append(label);
  });

  chart.append(
    ...series(points, planned, x, y, "planned", (point) => point.planned_profit.minor),
    ...series(points, points, x, y, "actual", (point) => point.actual_profit.minor),
  );
}

function series(points, drawn, x, y, name, pick) {
  const nodes = [];
  let run = [];
  const flush = () => {
    if (run.length > 1) {
      nodes.push(
        svg("polyline", {
          class: `chart-line chart-line--${name}`,
          points: run.map(([at, value]) => `${x(at)},${y(value)}`).join(" "),
        }),
      );
    }
    run = [];
  };
  points.forEach((point, at) => {
    if (!drawn.includes(point)) {
      flush();
      return;
    }
    run.push([at, pick(point)]);
  });
  flush();
  for (const point of drawn) {
    const at = points.indexOf(point);
    const dot = svg("circle", {
      class: `chart-dot chart-dot--${name}`,
      cx: x(at),
      cy: y(pick(point)),
      r: 4,
    });
    const title = svg("title");
    title.textContent = `${point.month} · ${money(pick(point))}`;
    dot.append(title);
    nodes.push(dot);
  }
  return nodes;
}

async function loadProfit() {
  const params = new URLSearchParams({ month: budget.month, months: String(budget.span) });
  const report = await api(`/api/budget/profit?${params}`);
  $("profit-nothing").hidden = report.income_groups.length > 0;

  const card = (key, english, money, hint) => {
    const box = element("dl", "total");
    box.append(element("dt", null, t(key, english)));
    box.append(element("dd", money.minor < 0 ? "expense" : "income", money.text));
    if (hint) {
      const line = element("div", "line");
      line.append(element("span", null, hint[0]), element("span", null, hint[1]));
      box.append(line);
    }
    return box;
  };
  $("profit-totals").replaceChildren(
    card("profit.plannedTotal", "Planned profit", report.planned_profit, [
      t("profit.in", "in"),
      report.planned_income.text,
    ]),
    card("profit.actualTotal", "Actual profit", report.actual_profit, [
      t("profit.in", "in"),
      report.actual_income.text,
    ]),
    card("profit.difference", "Difference", {
      minor: report.actual_profit.minor - report.planned_profit.minor,
      text: money(report.actual_profit.minor - report.planned_profit.minor),
    }),
  );
  drawProfit(report);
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
  $("month-back").addEventListener("click", () => stepMonth(-1));
  $("month-on").addEventListener("click", () => stepMonth(1));

  for (const chip of document.querySelectorAll("[data-span]")) {
    chip.addEventListener("click", () => {
      budget.span = Number(chip.dataset.span);
      for (const other of document.querySelectorAll("[data-span]")) {
        other.setAttribute("aria-pressed", String(other === chip));
      }
      guard(loadProfit);
    });
  }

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
