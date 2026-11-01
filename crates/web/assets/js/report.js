import { $, element, emptyRow, moneyCell } from "./dom.js";
import { groupName, t } from "./i18n.js";
import { api } from "./server.js";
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

export { loadReport };
