import { $, element, placeOptions } from "./dom.js";
import { t } from "./i18n.js";
import { guard, say } from "./server.js";
import { fields, picked, state } from "./state.js";
import { PERIOD_FIELDS, initPeriod, setPeriod } from "./period.js";
import { LOADERS } from "./main.js";

/* ---------- filters ---------- */

const FILTERS_KEY = "bms-filters";

function filterQuery() {
  for (const field of Object.values(picked)) {
    field.take();
  }
  fields.excludedDescriptions.take();

  const params = new URLSearchParams();
  for (const [name, value] of new FormData($("filters")).entries()) {
    const text = String(value).trim();
    if (text) {
      params.set(name, text);
    }
  }
  const lines = (values) => values.join("\n");
  if (picked.category.values.length) {
    params.set("category", lines(picked.category.values));
  }
  if (picked.group.values.length) {
    params.set("group", lines(picked.group.values));
  }
  if (picked.currency.values.length) {
    params.set("currency", lines(picked.currency.values));
  }
  if (picked.source.values.length) {
    params.set("source", lines(picked.source.values));
  }
  if (picked["exclude-category"].values.length) {
    params.set("exclude_categories", lines(picked["exclude-category"].values));
  }
  if (fields.excludedDescriptions.values.length) {
    params.set("exclude", lines(fields.excludedDescriptions.values));
  }
  return params;
}

function applyFilters() {
  saveFilters();
  guard(LOADERS[state.view]);
}

/* ---------- the panel, remembered ---------- */

function filterState() {
  return {
    from: $("from").value,
    to: $("to").value,
    kind: document.querySelector('#filters input[name="kind"]:checked').value,
    picked: Object.fromEntries(
      Object.entries(picked).map(([name, field]) => [name, field.values]),
    ),
    descriptions: fields.excludedDescriptions.values,
  };
}

function saveFilters() {
  try {
    localStorage.setItem(FILTERS_KEY, JSON.stringify(filterState()));
  } catch {
  }
}

function loadFilters() {
  let saved = null;
  try {
    saved = JSON.parse(localStorage.getItem(FILTERS_KEY) || "null");
  } catch {
    saved = null;
  }
  if (!saved || typeof saved !== "object") {
    return;
  }
  const list = (values) => (Array.isArray(values) ? values.filter((v) => typeof v === "string") : []);
  setPeriod(PERIOD_FIELDS.filters, saved.from || "", saved.to || "");
  for (const [name, field] of Object.entries(picked)) {
    field.set(list(saved.picked && saved.picked[name]));
  }
  fields.excludedDescriptions.set(list(saved.descriptions));
  const kind = document.querySelector(`#filters input[name="kind"][value="${saved.kind || ""}"]`);
  if (kind) {
    kind.checked = true;
  }
}

function forgetFilters() {
  try {
    localStorage.removeItem(FILTERS_KEY);
  } catch {
  }
}

/* ---------- chips ---------- */

function chip(value, remove) {
  const tag = element("li", "chip-tag");
  tag.append(element("span", null, value));
  const off = element("button", "chip-x", "×");
  off.type = "button";
  off.setAttribute("aria-label", `${t("remove", "remove")} ${value}`);
  off.addEventListener("click", remove);
  tag.append(off);
  return tag;
}

function chipField(boxId, listId) {
  const field = { values: [] };

  field.render = () => {
    $(listId).replaceChildren(
      ...field.values.map((value) =>
        chip(value, () => {
          field.values = field.values.filter((kept) => kept !== value);
          field.render();
          applyFilters();
        }),
      ),
    );
  };

  field.set = (values) => {
    field.values = values;
    field.render();
  };

  field.clear = () => {
    field.values = [];
    $(boxId).value = "";
    field.render();
  };

  field.take = () => {
    const typed = $(boxId).value.trim();
    if (!typed) {
      return false;
    }
    if (!field.values.includes(typed)) {
      field.values.push(typed);
      field.render();
    }
    $(boxId).value = "";
    return true;
  };

  const box = $(boxId);
  box.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      if (field.take()) {
        applyFilters();
      }
    }
  });
  box.addEventListener("change", () => {
    if (field.take()) {
      applyFilters();
    }
  });
  return field;
}

/* ---------- a field that picks from a list ---------- */

function pickerField(
  name,
  emptyKey = "any",
  emptyEnglish = "any",
  changed = () => applyFilters(),
  free = false,
) {
  const box = $(`pick-${name}`);
  const list = $(`options-${name}`);
  const field = { values: [], options: [], active: -1 };

  const left = () => {
    const typed = box.value.trim().toLowerCase();
    const taken = field.values.map((value) => value.toLowerCase());
    return field.options.filter(
      (option) =>
        !taken.includes(option.toLowerCase()) && option.toLowerCase().includes(typed),
    );
  };

  const close = () => {
    list.hidden = true;
    box.setAttribute("aria-expanded", "false");
    field.active = -1;
  };

  const show = () => {
    const options = left();
    if (!options.length) {
      close();
      return;
    }
    list.replaceChildren(
      ...options.map((option, at) => {
        const item = element("li", at === field.active ? "is-active" : null, option);
        item.setAttribute("role", "option");
        item.setAttribute("aria-selected", String(at === field.active));
        item.addEventListener("pointerdown", (event) => {
          event.preventDefault();
          event.stopPropagation();
          add(option);
        });
        return item;
      }),
    );
    list.hidden = false;
    placeOptions(list, box);
    box.setAttribute("aria-expanded", "true");
  };

  const add = (value) => {
    if (!field.values.includes(value)) {
      field.values.push(value);
      field.render();
      changed();
    }
    box.value = "";
    field.active = -1;
    show();
  };

  field.render = () => {
    $(`chips-${name}`).replaceChildren(
      ...field.values.map((value) =>
        chip(value, () => {
          field.values = field.values.filter((kept) => kept !== value);
          field.render();
          changed();
        }),
      ),
    );
    box.placeholder = field.values.length ? "" : t(emptyKey, emptyEnglish);
  };

  field.offer = (options) => {
    field.options = options;
    if (!list.hidden) {
      show();
    }
  };

  field.set = (values) => {
    field.values = values;
    field.render();
  };

  field.clear = () => {
    field.values = [];
    box.value = "";
    close();
    field.render();
  };

  field.take = () => {
    const typed = box.value.trim();
    if (!typed) {
      return false;
    }
    const match = left().find((option) => option.toLowerCase() === typed.toLowerCase()) || left()[0];
    box.value = "";
    close();
    if (!match && free) {
      add(typed);
      return true;
    }
    if (!match) {
      say(t("said.notOnTheList", `"${typed}" is not on the list`, { name: typed }), true);
      return false;
    }
    if (!field.values.includes(match)) {
      field.values.push(match);
      field.render();
      return true;
    }
    return false;
  };

  box.addEventListener("focus", show);
  box.addEventListener("pointerdown", () => {
    if (list.hidden) {
      setTimeout(show, 0);
    } else {
      close();
    }
  });
  box.addEventListener("input", () => {
    field.active = -1;
    show();
  });
  box.addEventListener("keydown", (event) => {
    const options = left();
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      field.active = (field.active + step + options.length + 1) % (options.length + 1) - 1;
      show();
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      const chosen = options[field.active] || options[0];
      if (chosen) {
        add(chosen);
      } else if (free) {
        const typed = box.value.trim();
        if (typed) {
          add(typed);
        }
      }
      return;
    }
    if (event.key === "Escape") {
      close();
      return;
    }
    if (event.key === "Backspace" && !box.value && field.values.length) {
      field.values.pop();
      field.render();
      show();
      changed();
    }
  });
  document.addEventListener("pointerdown", (event) => {
    if (!list.hidden && !list.contains(event.target) && event.target !== box) {
      close();
    }
  });
  const follow = () => {
    if (!list.hidden) {
      placeOptions(list, box);
    }
  };
  window.addEventListener("scroll", follow, true);
  window.addEventListener("resize", follow);

  field.render();
  return field;
}

/* ---------- a field that takes one value from a list ---------- */

const choices = {};

const valueOf = (option) => (typeof option === "string" ? option : option.value);
const labelOf = (option) => (typeof option === "string" ? option : option.label);

function choiceField(id, list) {
  const box = $(id);
  const drop = $(`options-${id}`);
  const field = { options: [], shown: [], active: -1 };

  const left = (everything) => {
    if (everything) {
      return field.options;
    }
    const typed = box.value.trim().toLowerCase();
    return field.options.filter((option) =>
      `${labelOf(option)} ${valueOf(option)}`.toLowerCase().includes(typed),
    );
  };

  const close = () => {
    drop.hidden = true;
    box.setAttribute("aria-expanded", "false");
    field.shown = [];
    field.active = -1;
  };

  const paint = () => {
    drop.replaceChildren(
      ...field.shown.map((option, at) => {
        const item = element("li", at === field.active ? "is-active" : null, labelOf(option));
        item.setAttribute("role", "option");
        item.setAttribute("aria-selected", String(at === field.active));
        item.addEventListener("pointerdown", (event) => {
          event.preventDefault();
          event.stopPropagation();
          box.value = valueOf(option);
          close();
        });
        return item;
      }),
    );
  };

  const show = (everything = false) => {
    field.shown = left(everything);
    if (!field.shown.length) {
      close();
      return;
    }
    paint();
    drop.hidden = false;
    placeOptions(drop, box);
    box.setAttribute("aria-expanded", "true");
  };

  field.offer = (options) => {
    field.options = options;
    if (!drop.hidden) {
      show();
    }
  };

  field.close = close;

  box.addEventListener("focus", () => show(true));
  box.addEventListener("pointerdown", () => {
    if (drop.hidden) {
      setTimeout(() => show(true), 0);
    } else {
      close();
    }
  });
  box.addEventListener("input", () => {
    field.active = -1;
    show();
  });
  box.addEventListener("keydown", (event) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (drop.hidden) {
        show(true);
      }
      if (!field.shown.length) {
        return;
      }
      const step = event.key === "ArrowDown" ? 1 : -1;
      field.active = (field.active + step + field.shown.length) % field.shown.length;
      paint();
      return;
    }
    if (event.key === "Enter") {
      if (drop.hidden || field.active < 0) {
        close();
        return;
      }
      event.preventDefault();
      box.value = valueOf(field.shown[field.active]);
      close();
      return;
    }
    if (event.key === "Escape") {
      close();
    }
  });
  document.addEventListener("pointerdown", (event) => {
    if (!drop.hidden && !drop.contains(event.target) && event.target !== box) {
      close();
    }
  });
  const follow = () => {
    if (!drop.hidden) {
      placeOptions(drop, box);
    }
  };
  window.addEventListener("scroll", follow, true);
  window.addEventListener("resize", follow);

  (choices[list] ??= []).push(field);
  return field;
}

function offerOptions(id, values) {
  for (const field of choices[id] || []) {
    field.offer(values);
  }
}

function initFilters() {
  for (const name of ["category", "group", "currency", "source"]) {
    picked[name] = pickerField(name);
  }
  picked["exclude-category"] = pickerField("exclude-category", "none", "nothing");
  fields.excludedDescriptions = chipField("exclude-description", "excluded-descriptions");
  initPeriod();
  for (const choice of document.querySelectorAll('#filters input[name="kind"]')) {
    choice.addEventListener("change", applyFilters);
  }
}

export {
  filterQuery,
  applyFilters,
  forgetFilters,
  loadFilters,
  chip,
  pickerField,
  choiceField,
  offerOptions,
  initFilters,
};
