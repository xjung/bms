/* ---------- importing statements, and the export button beside it ---------- */
import { $, element } from "./dom.js";
import { t } from "./i18n.js";
import { api, say } from "./server.js";
import { filterQuery } from "./fields.js";

/* The universal fields, in matching-table order. `required` fields must be
   matched to a column; `constant` fields may be filled once for every row;
   the source's constant is the one picked from the list Settings holds. */
const FIELDS = [
  { name: "occurred_at", english: "date and time", required: true },
  { name: "booked_at", english: "booked at" },
  { name: "source", english: "source", required: true, fromList: true },
  { name: "account", english: "account", constant: true },
  { name: "card", english: "card", constant: true },
  { name: "description", english: "description", constant: true },
  { name: "operation_type", english: "operation type", constant: true },
  { name: "category", english: "category", constant: true },
  { name: "amount", english: "amount", required: true },
  { name: "currency", english: "currency", constant: true },
  { name: "original_amount", english: "original amount" },
  { name: "original_currency", english: "original currency", constant: true },
  { name: "city", english: "city", constant: true },
  { name: "mcc", english: "MCC", constant: true },
  { name: "status", english: "status" },
];

/* The sources the matching table offers, fed from Settings. */
let sources = [];

const MAPPING_KEY = "bms-import-mapping";

const fold = (text) => text.trim().toLowerCase().split(/\s+/).filter(Boolean).join(" ");

/* The choices of the source constant: Settings' list under "(not chosen)". */
function sourceChoices() {
  const options = [document.createElement("option")];
  options[0].value = "";
  options[0].textContent = t("import.notChosen", "(not chosen)");
  for (const source of sources) {
    const option = document.createElement("option");
    option.value = source;
    option.textContent = source;
    options.push(option);
  }
  return options;
}

/* What the source constant holds when nothing points elsewhere: the last
   matching that worked, or the one source there is, if that many. */
function chosenSource() {
  const saved = remembered()?.source;
  if (saved && sources.includes(saved)) {
    return saved;
  }
  return sources.length === 1 ? sources[0] : "";
}

/* Settings holds the list the whole run depends on, so a list that changed
   while the dialog is open — sources added in Settings, reached from the
   notice below — reaches the dialog without reopening it. */
export function offerImportSources(list) {
  sources = list;
  $("import-no-sources").hidden = Boolean(list.length);
  const chosen = $("match-source");
  if (chosen) {
    const held = chosen.value;
    chosen.replaceChildren(...sourceChoices());
    chosen.value = sources.includes(held) ? held : chosenSource();
  }
}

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

function previewErrors(files) {
  const box = $("import-preview-errors");
  const unreadable = files.filter((file) => file.error);
  box.replaceChildren();
  if (!unreadable.length) {
    box.hidden = true;
    return;
  }
  box.append(element("h3", null, t("import.unreadable", "files that cannot be matched")));
  const list = element("ul");
  unreadable.forEach((file) => list.append(element("li", null, `${file.name}: ${file.error}`)));
  box.append(list);
  box.hidden = false;
}

/* What went wrong while the dialog is open: the page toast sits behind the
   dialog's blurred backdrop, so the dialog has to say it itself. */
function warn(message) {
  const box = $("import-error");
  box.textContent = message;
  box.hidden = false;
  box.scrollIntoView({ block: "nearest" });
}

/* The last matching that worked, to preload when a file has the same columns. */
function remembered() {
  try {
    const saved = JSON.parse(localStorage.getItem(MAPPING_KEY) || "null");
    return saved && typeof saved === "object" ? saved : null;
  } catch {
    return null;
  }
}

function remember(plan) {
  try {
    localStorage.setItem(MAPPING_KEY, JSON.stringify(plan));
  } catch {
  }
}

/* The rows of the matching table: one per universal field. A column that
   spells the field's name is matched already, and the last matching is
   preloaded wherever the file still has that column. */
function matchRows(columns) {
  const saved = remembered();
  const savedColumns = saved?.columns || {};
  const savedConstants = saved?.constants || {};

  return FIELDS.map((field) => {
    const row = element("tr");
    const label = element(
      "td",
      null,
      `${t(`import.field.${field.name}`, field.english)} (${field.name})`,
    );
    if (field.required) {
      label.append(" *");
      label.title = t("import.required", "this field must be matched to a file column");
    }

    const valueCell = element("td");
    const select = document.createElement("select");
    select.id = `match-col-${field.name}`;
    const unmapped = document.createElement("option");
    unmapped.value = "";
    unmapped.textContent = t("import.notMapped", "(not mapped)");
    select.append(unmapped);
    for (const column of columns) {
      const option = document.createElement("option");
      option.value = column.name;
      option.textContent = column.name;
      select.append(option);
    }
    const rememberedColumn = columns.find((column) => column.name === savedColumns[field.name]);
    const spelled = columns.find((column) => fold(column.name) === fold(field.name));
    select.value = (rememberedColumn || spelled || {}).name || "";

    const sample = element("small", "sample");
    const showSample = () => {
      const chosen = columns.find((column) => column.name === select.value);
      sample.textContent = chosen?.sample[0] || "";
    };
    select.addEventListener("change", showSample);
    showSample();
    valueCell.append(select, sample);

    const constantCell = element("td");
    if (field.fromList) {
      /* The source is the one constant picked from the list Settings holds.
         A matched column names each row's source itself, so the list waits
         unused until the column is unmapped again. */
      const chosen = document.createElement("select");
      chosen.id = "match-source";
      chosen.append(...sourceChoices());
      chosen.value = chosenSource();
      chosen.disabled = Boolean(select.value);
      select.addEventListener("change", () => {
        chosen.disabled = Boolean(select.value);
      });
      constantCell.append(chosen);
    } else if (field.constant) {
      /* A mapped column supplies the field, so the constant is emptied and
         locked until the field is "(not mapped)" again. */
      const input = document.createElement("input");
      input.type = "text";
      input.id = `match-const-${field.name}`;
      input.placeholder = t("import.constantHint", "same in every row");
      input.value = select.value ? "" : savedConstants[field.name] || "";
      input.disabled = Boolean(select.value);
      select.addEventListener("change", () => {
        input.disabled = Boolean(select.value);
        if (input.disabled) {
          input.value = "";
        }
      });
      constantCell.append(input);
    }

    row.append(label, valueCell, constantCell);
    return row;
  });
}

function mapping() {
  const columns = {};
  const constants = {};
  for (const field of FIELDS) {
    const column = $(`match-col-${field.name}`).value;
    const constant = field.constant ? $(`match-const-${field.name}`).value.trim() : "";
    if (column) {
      columns[field.name] = column;
    } else if (constant) {
      constants[field.name] = constant;
    }
  }
  /* A matched source column names each row's source; the chosen source is
     the whole run's, so it is sent only when no column is matched. */
  return { source: columns.source ? "" : $("match-source").value.trim(), columns, constants };
}

function mappingIsReady(plan) {
  if (!plan.source && !plan.columns.source) {
    warn(
      sources.length
        ? t("said.noSource", "match the file's source column or choose a source from the list")
        : t("said.noSources", "no sources are configured; add them in Settings"),
    );
    return false;
  }
  for (const field of ["amount", "occurred_at"]) {
    if (!plan.columns[field]) {
      warn(t("said.noColumn", `the ${field} column must be matched to a file column`, { field }));
      return false;
    }
  }
  return true;
}

export function initImportExport(refresh, reload) {
  const dialog = $("import-dialog");
  let matching = false;

  $("download").addEventListener("click", () => {
    window.location.href = `/api/transactions.csv?${filterQuery()}`;
    say(t("said.exporting", "exporting the rows these filters select"));
  });

  /* One screen: the matching table waits for files, and choosing them reads
     the columns straight away. */
  const emptyRow = () => {
    const row = element("tr");
    const cell = element(
      "td",
      "empty",
      t("import.pick", "choose the statement files to see their columns"),
    );
    cell.colSpan = 3;
    row.append(cell);
    return row;
  };

  const reset = () => {
    matching = false;
    $("import-match").hidden = false;
    $("import-match-body").replaceChildren(emptyRow());
    $("import-error").hidden = true;
    $("import-report").hidden = true;
    $("import-preview-errors").hidden = true;
    $("import-run").textContent = t("tool.import", "Import");
  };

  /* Opening starts from a clean sheet: a file left over from the last visit
     would sit above an empty matching table. */
  $("open-import").addEventListener("click", () => {
    $("import-files").value = "";
    reset();
    dialog.showModal();
  });
  /* The notice's way out: Settings opens on top of this dialog, so the files
     already picked stay picked, and `offerImportSources` updates the table
     once they are saved. */
  $("import-open-settings").addEventListener("click", () => {
    $("open-settings").click();
  });
  $("import-close").addEventListener("click", () => dialog.close());
  $("import-files").addEventListener("change", () => {
    reset();
    const chosen = $("import-files").files;
    if (chosen.length) {
      preview(chosen);
    }
  });

  $("import-form").addEventListener("submit", (event) => {
    event.preventDefault();
    const chosen = $("import-files").files;
    if (!chosen.length) {
      return;
    }
    if (!matching) {
      preview(chosen);
      return;
    }
    run(chosen);
  });

  const preview = (chosen) => {
    const body = new FormData();
    for (const file of chosen) {
      body.append("files", file);
    }
    busy(t("import.reading", "Reading…"), async () => {
      const answer = await api("/api/import/preview", { method: "POST", body });
      previewErrors(answer.files);
      const columns = answer.files
        .filter((file) => !file.error)
        .flatMap((file) => file.columns);
      if (!columns.length) {
        warn(t("said.nothingToMatch", "nothing in these files can be matched"));
        return;
      }
      $("import-match-body").replaceChildren(...matchRows(columns));
      matching = true;
    });
  };

  const run = (chosen) => {
    $("import-error").hidden = true;
    const plan = mapping();
    if (!mappingIsReady(plan)) {
      return;
    }
    const body = new FormData();
    body.set("mapping", JSON.stringify(plan));
    for (const file of chosen) {
      body.append("files", file);
    }
    busy(t("import.importing", "Importing…"), async () => {
      const report = await api("/api/import", { method: "POST", body });
      remember(plan);
      importReport(report);
      say(
        t("said.imported", report.message, {
          n: report.inserted,
          n2: report.duplicates,
        }),
      );
      await Promise.all([refresh(), reload()]);
    });
  };

  /* Failures inside the dialog stay inside the dialog: `guard` would say
     them on the page, behind the dialog's backdrop. */
  const busy = (label, work) => {
    const run = $("import-run");
    run.disabled = true;
    run.textContent = label;
    (async () => {
      try {
        await work();
      } catch (error) {
        warn(error.message);
      } finally {
        run.disabled = false;
        run.textContent = t("tool.import", "Import");
      }
    })();
  };
}
