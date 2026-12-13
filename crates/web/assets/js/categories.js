import { $, element, emptyRow, fill, moneyCell } from "./dom.js";
import { t } from "./i18n.js";
import { api, guard, say, send } from "./server.js";
import { fields } from "./state.js";
import { chip, choiceField, offerOptions, pickerField } from "./fields.js";
import { conditions } from "./conditions.js";
import { refreshMeta } from "./main.js";

/* ---------- groups of categories ---------- */

function labelKey(label) {
  return label.toLowerCase().replace(/ё/g, "е").trim().replace(/\s+/g, " ");
}

let allCategories = [];
let groupedCategories = [];

function setAllCategories(categories) {
  allCategories = categories;
}

function offerUngrouped() {
  const taken = new Set(groupedCategories.map(labelKey));
  const free = allCategories.filter((category) => !taken.has(labelKey(category)));
  fields.groupCategories.offer(free);
  const box = $("pick-group-categories");
  const nothingLeft = allCategories.length > 0 && free.length === 0;
  box.disabled = nothingLeft;
  if (nothingLeft) {
    box.placeholder = t("groups.allTaken", "every category is in a group");
  }
}

async function loadGroups() {
  const groups = await api("/api/groups");
  $("groups-count").textContent = t("groups.count", `${groups.length} group(s)`, {
    n: groups.length,
  });
  offerOptions("known-groups", groups.map((entry) => entry.group));
  groupedCategories = groups.flatMap((entry) => entry.categories);
  offerUngrouped();
  fill($("groups-body"), groups, 3, t("groups.empty", "no groups yet"), (entry) => {
    const tr = element("tr");
    const members = element("td");
    const list = element("ul", "chips");
    for (const category of entry.categories) {
      list.append(
        chip(category, () =>
          guard(async () => {
            await send("/api/groups", { category });
            say(
              t("said.ungrouped", `${category} is out of ${entry.group}`, {
                name: category,
                group: entry.group,
              }),
            );
            await Promise.all([loadGroups(), refreshMeta()]);
          }),
        ),
      );
    }
    members.append(list);
    const actions = element("td", "right");
    const rename = element("button", "link", t("categories.rename", "rename"));
    rename.type = "button";
    rename.addEventListener("click", () => {
      const to = window.prompt(t("groups.renameTo", "Rename the group to:"), entry.group);
      if (!to || to.trim() === entry.group) {
        return;
      }
      guard(async () => {
        const done = await send("/api/groups/rename", { from: entry.group, to });
        say(
          t("said.renamedGroup", `renamed; ${done.budgets} budget(s) moved`, {
            n: done.moved,
            budgets: done.budgets,
          }),
        );
        await Promise.all([loadGroups(), refreshMeta()]);
      });
    });
    actions.append(rename);
    tr.append(element("td", null, entry.group), members, actions);
    return tr;
  });
}

function initGroups() {
  fields.groupCategories = pickerField("group-categories", "groups.pick", "Кафе, Рестораны…", () => {});
  choiceField("group-name", "known-groups");

  $("group-form").addEventListener("submit", (event) => {
    event.preventDefault();
    fields.groupCategories.take();
    const categories = fields.groupCategories.values.slice();
    const group = $("group-name").value.trim();
    if (!categories.length) {
      say(t("said.noCategories", "choose at least one category"), true);
      return;
    }
    guard(async () => {
      for (const category of categories) {
        await send("/api/groups", { category, group });
      }
      say(
        t("said.grouped", `${categories.length} category(ies) are in ${group}`, {
          n: categories.length,
          group,
        }),
      );
      $("group-form").reset();
      fields.groupCategories.clear();
      await Promise.all([loadGroups(), refreshMeta()]);
    });
  });
}

const PREVIEW_CATEGORY = "?";

/* ---------- rules ---------- */

async function previewRule() {
  const section = $("rule-preview");
  const condition = $("rule-condition").checked;
  if (condition && !conditions.valid()) {
    say(t("rules.incomplete", "finish or remove the unfinished condition"), true);
    return;
  }
  const description = condition
    ? conditions.sentence()
    : $("rule-description").value.trim();
  if (!description) {
    say(t("said.nothingToTest", "type a description or a condition first"), true);
    return;
  }
  let preview;
  try {
    preview = await send("/api/rules/preview", {
      description,
      category: $("rule-category").value.trim() || PREVIEW_CATEGORY,
      condition,
    });
  } catch (error) {
    section.hidden = false;
    $("preview-count").textContent = "";
    $("preview-body").replaceChildren();
    const note = $("preview-note");
    note.hidden = false;
    note.className = "note preview-bad";
    note.textContent = error.message;
    return;
  }
  section.hidden = false;
  $("preview-note").hidden = true;
  $("preview-count").textContent = t(
    "preview.count",
    `${preview.matched} match · ${preview.moving} would move`,
    { n: preview.matched, moving: preview.moving },
  );
  const note = $("preview-note");
  if (preview.meant_a_condition) {
    note.hidden = false;
    note.className = "note preview-hint";
    note.textContent = t(
      "preview.notTicked",
      "This reads as a condition, but it was tried as a plain description. " +
        'Tick "This is a condition" above and test again.',
    );
  } else if (preview.matched !== preview.moving) {
    note.hidden = false;
    note.className = "note";
    note.textContent = t(
      "preview.kept",
      `${preview.matched - preview.moving} of them stay where they are: ` +
        `a stricter rule decided them, they are already in this category, ` +
        `or they were changed by hand.`,
      { n: preview.matched - preview.moving },
    );
  }

  const body = $("preview-body");
  body.replaceChildren();
  if (!preview.rows.length) {
    emptyRow(
      body,
      5,
      preview.rule.matching === "condition"
        ? t("preview.emptyCondition", "no transaction matches this condition")
        : t("preview.emptyLiteral", "no transaction has exactly this description"),
    );
    return;
  }
  const would = preview.rule.category;
  body.replaceChildren(
    ...preview.rows.map((row) => previewRow(row, would)),
    ...(preview.truncated ? [moreRow(preview.matched - preview.rows.length)] : []),
  );
}

function previewRow(row, would) {
  const transaction = row.transaction;
  const tr = element("tr", row.would_move ? null : "is-kept");
  const now = element("td");
  now.append(
    transaction.category
      ? element("span", "tag", transaction.category)
      : element("span", "tag tag--none", t("unreviewed", "unreviewed")),
  );
  const next = element("td");
  next.append(
    row.would_move
      ? element("span", "tag tag--new", would)
      : element("span", "muted", t("preview.unchanged", "stays as it is")),
  );
  tr.append(
    element("td", "stamp", transaction.occurred_at.slice(0, 10)),
    element("td", "desc", transaction.description),
    moneyCell(transaction.amount),
    now,
    next,
  );
  return tr;
}

function moreRow(rest) {
  const tr = element("tr");
  const cell = element("td", "muted", t("preview.more", `and ${rest} more`, { n: rest }));
  cell.colSpan = 5;
  tr.append(cell);
  return tr;
}

function editRule(rule) {
  $("rule-condition").checked = true;
  conditions.toggle(true);
  conditions.load(rule.description);
  $("rule-category").value = rule.category;
  $("rule-form").scrollIntoView({ block: "nearest" });
}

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
        rule.matching === "condition" ? "tag tag--condition" : "tag",
        t(`matching.${rule.matching}`, rule.matching),
      ),
    );
    const actions = element("td", "right");
    if (rule.matching === "condition") {
      const edit = element("button", "link", t("edit", "Edit"));
      edit.type = "button";
      edit.addEventListener("click", () => editRule(rule));
      actions.append(edit, " ");
    }
    const forget = element("button", "link", t("forget", "forget"));
    forget.type = "button";
    forget.addEventListener("click", () =>
      guard(async () => {
        await send("/api/rules/remove", {
          description: rule.description,
          condition: rule.matching === "condition",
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

export { setAllCategories, offerUngrouped, loadGroups, initGroups, previewRule, loadRules, loadCategories };
