import { $, element, hideFloating, showFloating } from "./dom.js";
import { LANGUAGE, t } from "./i18n.js";
import { applyFilters } from "./fields.js";

/* ---------- the period ---------- */

const period = {
  month: null,
  pending: null,
  field: null,
};

const PERIOD_FIELDS = {
  filters: {
    from: "from",
    to: "to",
    box: "period",
    changed: () => applyFilters(),
    host: () => document.body,
  },
  rates: {
    from: "rates-from",
    to: "rates-to",
    box: "rates-period",
    changed: () => {},
    host: () => $("rates-dialog"),
  },
};

function isoDay(date) {
  const pad = (number) => String(number).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

function fromIso(text) {
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text || "");
  return parts ? new Date(Number(parts[1]), Number(parts[2]) - 1, Number(parts[3])) : null;
}

function shownDay(text) {
  const [year, month, day] = text.split("-");
  return `${day}/${month}/${year}`;
}

function setPeriod(field, from, to) {
  $(field.from).value = from;
  $(field.to).value = to;
  const box = $(field.box);
  if (!from && !to) {
    box.textContent = t("period.all", "All time");
  } else if (from && to) {
    box.textContent = `${shownDay(from)} — ${shownDay(to)}`;
  } else {
    box.textContent = from
      ? t("period.since", `since ${shownDay(from)}`, { name: shownDay(from) })
      : t("period.until", `until ${shownDay(to)}`, { name: shownDay(to) });
  }
}

const PRESETS = [
  ["period.thisMonth", "This month", () => monthsAgo(0)],
  ["period.lastMonth", "Last month", () => monthsAgo(1)],
  ["period.last30", "Last 30 days", () => daysBack(29)],
  ["period.thisYear", "This year", () => thisYear()],
  ["period.all", "All time", () => ["", ""]],
];

function monthsAgo(count) {
  const now = new Date();
  const first = new Date(now.getFullYear(), now.getMonth() - count, 1);
  const last = new Date(now.getFullYear(), now.getMonth() - count + 1, 0);
  return [isoDay(first), isoDay(last)];
}

function daysBack(days) {
  const now = new Date();
  const first = new Date(now.getFullYear(), now.getMonth(), now.getDate() - days);
  return [isoDay(first), isoDay(now)];
}

function thisYear() {
  const now = new Date();
  return [isoDay(new Date(now.getFullYear(), 0, 1)), isoDay(now)];
}

function weekdayNames() {
  const format = new Intl.DateTimeFormat(LANGUAGE, { weekday: "short" });
  return Array.from({ length: 7 }, (unused, day) =>
    format.format(new Date(2026, 0, 5 + day)),
  );
}

function drawCalendar() {
  const from = fromIso($(period.field.from).value);
  const to = fromIso($(period.field.to).value);
  const start = period.pending || from;
  const end = period.pending ? null : to;

  const months = [0, 1].map(
    (ahead) => new Date(period.month.getFullYear(), period.month.getMonth() + ahead, 1),
  );
  $("period-months").textContent = months
    .map((month) =>
      new Intl.DateTimeFormat(LANGUAGE, { month: "long", year: "numeric" }).format(month),
    )
    .join(" · ");

  const today = isoDay(new Date());
  $("period-grids").replaceChildren(
    ...months.map((month) => {
      const grid = element("div", "period-grid");
      for (const name of weekdayNames()) {
        grid.append(element("span", "period-weekday", name));
      }
      const lead = (new Date(month.getFullYear(), month.getMonth(), 1).getDay() + 6) % 7;
      for (let blank = 0; blank < lead; blank += 1) {
        grid.append(element("span", "period-blank"));
      }
      const days = new Date(month.getFullYear(), month.getMonth() + 1, 0).getDate();
      for (let day = 1; day <= days; day += 1) {
        const date = new Date(month.getFullYear(), month.getMonth(), day);
        const iso = isoDay(date);
        const classes = ["period-day"];
        if (iso === today) classes.push("is-today");
        if (start && iso === isoDay(start)) classes.push("is-edge");
        if (end && iso === isoDay(end)) classes.push("is-edge");
        if (start && end && date > start && date < end) classes.push("is-inside");
        const cell = element("button", classes.join(" "), String(day));
        cell.type = "button";
        cell.addEventListener("click", () => chooseDay(date));
        grid.append(cell);
      }
      return grid;
    }),
  );
}

function chooseDay(date) {
  const field = period.field;
  if (!period.pending) {
    period.pending = date;
    setPeriod(field, isoDay(date), "");
    drawCalendar();
    return;
  }
  const [first, last] = [period.pending, date].sort((left, right) => left - right);
  period.pending = null;
  setPeriod(field, isoDay(first), isoDay(last));
  hideFloating($("period-pop"));
  field.changed();
}

function initPeriod() {
  for (const field of Object.values(PERIOD_FIELDS)) {
    setPeriod(field, "", "");
  }
  $("period-presets").replaceChildren(
    ...PRESETS.map(([key, english, range]) => {
      const button = element("button", "period-preset", t(key, english));
      button.type = "button";
      button.addEventListener("click", () => {
        const [from, to] = range();
        const field = period.field;
        period.pending = null;
        setPeriod(field, from, to);
        hideFloating($("period-pop"));
        field.changed();
      });
      return button;
    }),
  );

  const step = (months) => {
    period.month = new Date(
      period.month.getFullYear(),
      period.month.getMonth() + months,
      1,
    );
    drawCalendar();
  };
  $("period-back").addEventListener("click", () => step(-1));
  $("period-on").addEventListener("click", () => step(1));

  for (const field of Object.values(PERIOD_FIELDS)) {
    $(field.box).addEventListener("click", () => {
      const pop = $("period-pop");
      const open = pop.classList.contains("is-open");
      if (open) {
        hideFloating(pop);
      }
      if (open && period.field === field) {
        return;
      }
      period.field = field;
      pop.remove();
      field.host().append(pop);
      const from = fromIso($(field.from).value);
      period.pending = null;
      period.month = new Date(
        (from || new Date()).getFullYear(),
        (from || new Date()).getMonth(),
        1,
      );
      drawCalendar();
      showFloating(pop, $(field.box).getBoundingClientRect(), undefined, $(field.box));
    });
  }
}

export { period, PERIOD_FIELDS, isoDay, setPeriod, initPeriod };
