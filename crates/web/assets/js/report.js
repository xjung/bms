import { $, element, emptyRow, money, moneyCell } from "./dom.js";
import { groupName, t } from "./i18n.js";
import { api, guard } from "./server.js";
import { state } from "./state.js";
import { filterQuery } from "./fields.js";

const REPORT_COLUMNS = 6;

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

function approximateCard(approximate, site) {
  const card = element("dl", "total total--approximate");
  const heading = element(
    "dt",
    null,
    t("report.totalIn", `Total in ${approximate.currency}`, { currency: approximate.currency }),
  );
  if (!approximate.exact) {
    heading.append(element("small", null, ` (${approximate.on})`));
  }
  card.append(heading);
  card.append(
    element(
      "dd",
      approximate.net.minor < 0 ? "expense" : "income",
      `≈ ${approximate.net.text}`,
    ),
  );
  const line = (label, value) => {
    const row = element("div", "line");
    row.append(element("span", null, label), element("span", null, value));
    return row;
  };
  card.append(
    line(t("report.in", "in"), `≈ ${approximate.income.text}`),
    line(t("report.out", "out"), `≈ ${approximate.expense.text}`),
  );
  if (approximate.missing.length) {
    card.append(
      element(
        "p",
        "total-note",
        t("report.missing", `no rate for ${approximate.missing.join(", ")}`, {
          currencies: approximate.missing.join(", "),
        }),
      ),
    );
  }
  card.title = t("report.approximateHint", `converted at rates from ${site || "the rates you loaded"}`, {
    site: site || "",
  });
  return card;
}

async function loadReport() {
  $("profit-empty").hidden = !!state.mainCurrency;
  $("profit-body").hidden = !state.mainCurrency;
  if (state.mainCurrency) {
    guard(loadProfit);
  }
  const params = filterQuery();
  params.set("group_by", state.groupBy);
  const report = await api(`/api/summary?${params}`);
  $("report-dimension").textContent = t(`dimension.${report.group_by}`, report.group_by);
  const cards = report.totals.map(totalCard);
  if (report.approximate) {
    cards.push(approximateCard(report.approximate, state.rateSite));
  }
  $("report-totals").replaceChildren(...cards);

  const body = $("report-body");
  body.replaceChildren();
  if (!report.rows.length) {
    emptyRow(body, REPORT_COLUMNS, t("empty.rows", "nothing matched these filters"));
    $("report-converted").hidden = true;
    return;
  }

  const widest = {};
  for (const row of report.rows) {
    widest[row.currency] = Math.max(widest[row.currency] || 0, row.expense.minor);
  }

  const fragment = document.createDocumentFragment();
  let currency = null;
  for (const row of report.rows) {
    if (row.currency !== currency) {
      currency = row.currency;
      fragment.append(currencyHead(currency));
    }
    fragment.append(reportRow(row, widest[currency]));
  }
  body.append(fragment);
  showConverted(report);
}

function showConverted(report) {
  const section = $("report-converted");
  if (!report.converted.length) {
    section.hidden = true;
    return;
  }
  section.hidden = false;
  $("converted-currency").textContent = report.approximate
    ? report.approximate.currency
    : state.mainCurrency || "";
  $("converted-dimension").textContent = t(
    `dimension.${report.group_by}`,
    report.group_by,
  );
  $("converted-on").textContent =
    report.approximate && !report.approximate.exact ? ` (${report.approximate.on})` : "";

  const widest = report.converted.reduce(
    (most, row) => Math.max(most, row.expense.minor),
    0,
  );
  const body = $("converted-body");
  body.replaceChildren(...report.converted.map((row) => convertedRow(row, widest)));
}

function convertedRow(row, widest) {
  const tr = element("tr");
  const name = element("td");
  name.append(document.createTextNode(groupName(row.group)));
  if (row.missing.length) {
    name.append(
      element(
        "small",
        "missing",
        ` ${t("report.missing", `no rate for ${row.missing.join(", ")}`, {
          currencies: row.missing.join(", "),
        })}`,
      ),
    );
  }
  const approx = (money, colour = true) => {
    const cell = element("td", colour && money.minor < 0 ? "num expense" : "num");
    cell.textContent = `≈ ${money.text}`;
    return cell;
  };
  tr.append(
    name,
    approx(row.income, false),
    approx(row.expense, false),
    approx(row.net),
    element("td", "num", String(row.count)),
  );
  const share = element("td", "share");
  if (widest > 0 && row.expense.minor > 0) {
    const bar = element("span", "bar");
    bar.style.width = `${Math.max(2, (row.expense.minor / widest) * 100)}%`;
    bar.title = `≈ ${row.expense.text}`;
    share.append(bar);
  }
  tr.append(share);
  return tr;
}

function currencyHead(currency) {
  const tr = element("tr", "group-head");
  const cell = element("th", null, currency);
  cell.colSpan = REPORT_COLUMNS;
  cell.scope = "colgroup";
  tr.append(cell);
  return tr;
}

function reportRow(row, widest) {
  const tr = element("tr");
  tr.append(
    element("td", null, groupName(row.group)),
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
}

/* ---------- the profit chart ---------- */

const CHART = { width: 760, height: 260, left: 84, right: 16, top: 16, bottom: 34 };
const MOST_MONTHS = 60;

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

function monthNumber(month) {
  const [year, number] = month.split("-").map(Number);
  return year * 12 + number - 1;
}

function monthAt(number) {
  return `${Math.floor(number / 12)}-${String((number % 12) + 1).padStart(2, "0")}`;
}

function profitRange() {
  const now = new Date();
  const current = now.getFullYear() * 12 + now.getMonth();
  const from = $("from").value.slice(0, 7);
  const to = $("to").value.slice(0, 7);
  let last = to ? monthNumber(to) : current;
  let first = from ? monthNumber(from) : last - (MOST_MONTHS - 1);
  last = Math.max(last, first);
  if (last - first >= MOST_MONTHS) {
    first = last - (MOST_MONTHS - 1);
  }
  return { month: monthAt(first), months: last - first + 1 };
}

async function loadProfit() {
  const { month, months } = profitRange();
  const params = new URLSearchParams({ month, months: String(months) });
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

export { loadReport };
