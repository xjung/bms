import { $, element, fill, hideFloating, moneyCell, showFloating } from "./dom.js";
import { t } from "./i18n.js";
import { api, guard, say, send } from "./server.js";
import { state } from "./state.js";
import { choiceField, filterQuery } from "./fields.js";
import { literalSentence } from "./conditions.js";
import { LOADERS, refreshMeta } from "./main.js";

/* ---------- the category of a row ---------- */

const editing = { row: null };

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

  showFloating(form, anchor.getBoundingClientRect(), () => {
    editing.row = null;
  });

  /* The popover hands focus to its first control — the form takes it back,
     so the field waits to be touched before its list opens. */
  form.focus();
}

function closeEditor() {
  hideFloating($("category-editor"));
  editing.row = null;
}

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
        description: literalSentence(row.description),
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
  choiceField("editor-input", "known-categories");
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
      const released = await send("/api/transactions/category", {
        fingerprint: row.fingerprint,
      });
      say(
        released.category
          ? t("said.byRules", `this row is ${released.category} again, by the rules`, {
              category: released.category,
            })
          : t("said.released", "the rules decide this row again"),
      );
      await loadTransactions();
    });
  });
  form.addEventListener("toggle", (event) => {
    if (event.newState === "closed") {
      form.classList.remove("is-open");
      editing.row = null;
    }
  });
}

/* ---------- transactions ---------- */

async function loadTransactions() {
  const rows = await api(`/api/transactions?${filterQuery()}`);
  $("transactions-count").textContent = t("rows", `${rows.length} row(s)`, {
    n: rows.length,
  });
  fill($("transactions-body"), rows, 7, t("empty.rows", "nothing matched these filters"), (row) => {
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
      editCell(row),
    );
    return tr;
  });
}

/* ---------- adding, correcting and removing a row by hand ---------- */

const entry = {
  editing: null,
  adding: {},
};

function editCell(row) {
  const cell = element("td", "right");
  if (!row.manual) {
    return cell;
  }
  const edit = element("button", "link", t("edit", "edit"));
  edit.type = "button";
  edit.title = t("entry.editTitle", "correct or remove this row");
  edit.addEventListener("click", () => openEntry(row));
  cell.append(edit);
  return cell;
}

function openEntry(row) {
  entry.editing = row;
  $("entry-title").textContent = row
    ? t("entry.changeTitle", "Correct a transaction")
    : entry.adding.title;
  $("entry-note").hidden = !row;
  $("entry-note").textContent = row
    ? t(
        "entry.changeNote",
        "This row is yours, so all of it can be corrected — or removed. The amount is always" +
          " positive; whether it came in or went out is the choice beside it. A row from a" +
          " statement cannot be changed this way: it is what the bank recorded, and importing" +
          " that statement again would bring the old row back.",
      )
    : "";
  $("entry-save").textContent = row ? t("entry.saveChange", "Save") : entry.adding.save;
  $("entry-delete").hidden = !row;

  if (row) {
    $("entry-date").value = row.occurred_at.slice(0, 10);
    $("entry-source").value = row.source;
    $("entry-description").value = row.description;
    $("entry-category").value = row.category || "";
    $("entry-amount").value = row.amount.text.replace("-", "");
    $("entry-currency").value = row.amount.currency;
    for (const choice of document.querySelectorAll('#entry-form input[name="entry-kind"]')) {
      choice.checked = choice.value === row.kind;
    }
  } else if (!$("entry-date").value) {
    $("entry-date").value = new Date().toISOString().slice(0, 10);
  }
  $("entry-dialog").showModal();
}

function typedEntry() {
  return {
    date: $("entry-date").value,
    source: $("entry-source").value,
    description: $("entry-description").value,
    category: $("entry-category").value,
    kind: document.querySelector('#entry-form input[name="entry-kind"]:checked').value,
    amount: $("entry-amount").value,
    currency: $("entry-currency").value,
  };
}

const named = (row) => ({
  name: row.description,
  amount: `${row.amount.text} ${row.amount.currency}`,
});

function initEntry() {
  choiceField("entry-source", "known-sources");
  choiceField("entry-currency", "known-currencies");
  choiceField("entry-category", "known-categories");

  $("backup").addEventListener("click", () =>
    guard(async () => {
      const written = await send("/api/backup", {});
      say(t("said.backed", `saved ${written.name}`, { name: written.name }));
    }),
  );

  const dialog = $("entry-dialog");
  entry.adding = {
    title: $("entry-title").textContent,
    save: $("entry-save").textContent,
  };
  $("open-entry").addEventListener("click", () => openEntry(null));
  $("entry-close").addEventListener("click", () => dialog.close());
  dialog.addEventListener("close", () => {
    if (entry.editing) {
      $("entry-description").value = "";
      $("entry-amount").value = "";
      entry.editing = null;
    }
  });

  $("entry-delete").addEventListener("click", () => {
    const row = entry.editing;
    const words = named(row);
    if (
      !window.confirm(
        t("entry.confirm", `Remove "${words.name}" (${words.amount})? This cannot be undone.`, words),
      )
    ) {
      return;
    }
    guard(async () => {
      const gone = await api(`/api/transactions/${row.fingerprint}`, { method: "DELETE" });
      dialog.close();
      say(t("said.removedRow", `removed ${words.name} (${words.amount})`, named(gone)));
      await Promise.all([refreshMeta(), LOADERS[state.view]()]);
    });
  });

  $("entry-form").addEventListener("submit", (event) => {
    event.preventDefault();
    const row = entry.editing;
    guard(async () => {
      if (row) {
        const changed = await api(`/api/transactions/${row.fingerprint}`, {
          method: "PUT",
          body: JSON.stringify(typedEntry()),
        });
        dialog.close();
        say(
          t(
            "said.changed",
            `changed ${changed.description}: ${changed.amount.text} ${changed.amount.currency}`,
            named(changed),
          ),
        );
      } else {
        const added = await send("/api/transactions/manual", typedEntry());
        say(
          t(
            "said.added",
            `added ${added.description}: ${added.amount.text} ${added.amount.currency}`,
            named(added),
          ),
        );
        $("entry-description").value = "";
        $("entry-amount").value = "";
        $("entry-amount").focus();
      }
      await Promise.all([refreshMeta(), LOADERS[state.view]()]);
    });
  });
}

export { loadTransactions, initEditor, initEntry };
