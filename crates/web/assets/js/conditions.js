import { $, element } from "./dom.js";
import { t } from "./i18n.js";
import { say } from "./server.js";

/* ---------- the condition builder ---------- */

/* The nine fields the sentence language knows, with the two that hold
   numbers; a field's kind decides which operators and values a row offers. */
const FIELDS = [
  { name: "description", kind: "text" },
  { name: "amount", kind: "number" },
  { name: "currency", kind: "text" },
  { name: "bank", kind: "text" },
  { name: "category", kind: "text" },
  { name: "type", kind: "text" },
  { name: "city", kind: "text" },
  { name: "mcc", kind: "number" },
  { name: "direction", kind: "text" },
];

/* One row per test; "contains" is the sentence's `.*`-wrapped like, so the
   stored sentence stays what the language says it is. */
const OPERATORS = {
  text: ["contains", "like", "is", "isNot", "in", "notIn"],
  number: ["eq", "ne", "gt", "ge", "lt", "le", "in", "notIn"],
};

const COMPARES = { eq: "=", ne: "!=", gt: ">", ge: ">=", lt: "<", le: "<=" };

const TEXT_LABELS = {
  contains: "contains",
  like: "matches a pattern",
  is: "is",
  isNot: "is not",
  in: "one of",
  notIn: "not one of",
};

/* Numbers keep the sentence's own wording — the symbols are universal, the
   list operators translate. */
const NUMBER_LABELS = { in: "in", notIn: "not in" };

function kindOf(field) {
  return FIELDS.find((entry) => entry.name === field)?.kind || "text";
}

function operatorLabel(kind, id) {
  if (kind === "number") {
    return COMPARES[id] || t(`rules.op.${id}`, NUMBER_LABELS[id]);
  }
  return t(`rules.op.${id}`, TEXT_LABELS[id]);
}

function operatorPlaceholder(kind, id) {
  if (id === "contains") {
    return t("rules.hint.contains", "a word this field has");
  }
  if (id === "like") {
    return t("rules.hint.like", "Uber\\*.*");
  }
  if (kind === "number") {
    return t("rules.hint.number", "250000");
  }
  if (id === "in" || id === "notIn") {
    return t("rules.hint.list", "one value per line");
  }
  return t("rules.hint.text", "the whole value");
}

/* ---------- writing a sentence ---------- */

function escapeRegex(literal) {
  return literal.replace(/[$()*+.?[\\\]^{}|]/g, "\\$&");
}

/* Only the quote is escaped: the reader keeps every other backslash for the
   regex it may belong to, so escaping one would corrupt the value. */
function quote(value) {
  return `"${value.replace(/"/g, '\\"')}"`;
}

function testOf(row) {
  const kind = kindOf(row.field);
  if (kind === "number") {
    if (row.op === "in" || row.op === "notIn") {
      return `${row.field} ${row.op === "in" ? "in" : "not in"} (${row.values.join(", ")})`;
    }
    return `${row.field} ${COMPARES[row.op]} ${row.value}`;
  }
  switch (row.op) {
    case "contains":
      return `${row.field} like ${quote(`.*${escapeRegex(row.value)}.*`)}`;
    case "like":
      return `${row.field} like ${quote(row.value)}`;
    case "is":
      return `${row.field} = ${quote(row.value)}`;
    case "isNot":
      return `${row.field} != ${quote(row.value)}`;
    default:
      return `${row.field} ${row.op === "in" ? "in" : "not in"} (${row.values.map(quote).join(", ")})`;
  }
}

/* ---------- reading a sentence back ---------- */

/* The reader mirrors the domain's own: quoted values where a backslash
   escapes only the quote, symbols from `= < > !`, words that stop at any of
   them. Anything the builder cannot show — `or`, brackets, a stray word —
   reads as null and the sentence is edited raw instead. */
function tokenise(sentence) {
  const tokens = [];
  let at = 0;
  while (at < sentence.length) {
    const character = sentence[at];
    if (/\s/.test(character)) {
      at += 1;
    } else if (character === '"' || character === "'") {
      const quoteMark = character;
      at += 1;
      let value = "";
      let closed = false;
      while (at < sentence.length) {
        const next = sentence[at];
        if (next === "\\" && at + 1 < sentence.length) {
          const escaped = sentence[at + 1];
          value += escaped === quoteMark ? escaped : next + escaped;
          at += 2;
        } else if (next === quoteMark) {
          at += 1;
          closed = true;
          break;
        } else {
          value += next;
          at += 1;
        }
      }
      if (!closed) {
        return null;
      }
      tokens.push({ kind: "text", value });
    } else if ("(),".includes(character)) {
      tokens.push({ kind: "symbol", symbol: character });
      at += 1;
    } else if ("=<>!".includes(character)) {
      const symbol = sentence[at + 1] === "=" ? character + sentence[at + 1] : character;
      tokens.push({ kind: "symbol", symbol });
      at += symbol.length;
    } else {
      let word = "";
      while (at < sentence.length && !/[\s(),=<>!'"]/.test(sentence[at])) {
        word += sentence[at];
        at += 1;
      }
      tokens.push({ kind: "word", word });
    }
  }
  return tokens;
}

/* A `.*`-wrapped pattern over a literal with no metacharacter of its own is
   what the builder writes for "contains"; anything else stays a pattern. */
const CONTAINED = /^\.\*((?:\\.|[^\\^$.*+?()[\]{}|])+)\.\*$/;

function rowOf(field, op, value, values) {
  const kind = kindOf(field);
  if (kind === "number") {
    if (op === "in" || op === "notIn") {
      return { field, op, value: "", values };
    }
    return COMPARES[op] ? { field, op, value, values: [] } : null;
  }
  if (op === "like") {
    const contained = CONTAINED.exec(value);
    if (contained) {
      return { field, op: "contains", value: contained[1].replace(/\\(.)/g, "$1"), values: [] };
    }
    return { field, op, value, values: [] };
  }
  if (op === "eq" || op === "ne") {
    return { field, op: op === "eq" ? "is" : "isNot", value, values: [] };
  }
  if (op === "in" || op === "notIn") {
    return { field, op, value, values };
  }
  return null;
}

function parse(sentence) {
  const tokens = tokenise(sentence);
  if (!tokens || tokens.length === 0) {
    return null;
  }
  let at = 0;
  const next = () => tokens[at++];
  const isWord = (word) => {
    const token = tokens[at];
    if (token && token.kind === "word" && token.word.toLowerCase() === word) {
      at += 1;
      return true;
    }
    return false;
  };
  const isSymbol = (symbol) => {
    const token = tokens[at];
    if (token && token.kind === "symbol" && token.symbol === symbol) {
      at += 1;
      return true;
    }
    return false;
  };
  const scalar = () => {
    const token = tokens[at];
    if (token && (token.kind === "word" || token.kind === "text")) {
      at += 1;
      return token.kind === "word" ? token.word : token.value;
    }
    return null;
  };
  const value = () => {
    if (isSymbol("(")) {
      const values = [];
      for (;;) {
        const read = scalar();
        if (read === null) {
          return null;
        }
        values.push(read);
        if (isSymbol(",")) {
          continue;
        }
        return isSymbol(")") ? values : null;
      }
    }
    return scalar();
  };

  const rows = [];
  for (;;) {
    const name = next();
    const field =
      name && name.kind === "word"
        ? FIELDS.find((entry) => entry.name === name.word.toLowerCase())
        : null;
    if (!field) {
      return null;
    }
    let op;
    if (isWord("not") && isWord("in")) {
      op = "notIn";
    } else if (isWord("in")) {
      op = "in";
    } else if (isWord("like")) {
      op = "like";
    } else {
      const symbol = next();
      if (!symbol || symbol.kind !== "symbol") {
        return null;
      }
      op = Object.keys(COMPARES).find((id) => COMPARES[id] === symbol.symbol);
      if (!op) {
        return null;
      }
    }
    const read = value();
    if (read === null) {
      return null;
    }
    const row = Array.isArray(read) ? rowOf(field.name, op, "", read) : rowOf(field.name, op, read, []);
    if (!row) {
      return null;
    }
    rows.push(row);
    if (isWord("and")) {
      continue;
    }
    break;
  }
  return at === tokens.length ? rows : null;
}

/* ---------- the builder itself ---------- */

let rows = [];
let rawMode = false;
let editing = null;

function freshRow() {
  return { field: "description", op: "contains", value: "", values: [] };
}

function isListOp(field, op) {
  return op === "in" || op === "notIn";
}

function complete(row) {
  return isListOp(row.field, row.op) ? row.values.length > 0 : row.value !== "";
}

function readValue(row, control) {
  if (isListOp(row.field, row.op)) {
    row.values = control.value
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean);
  } else {
    row.value = control.value.trim();
  }
  /* A filled row earns the next one: conditions are added by typing, not by
     a button. Only the new row is appended — re-rendering would take the
     input being typed in away with the caret. */
  if (row === rows[rows.length - 1] && complete(row)) {
    control.closest(".condition-row").append(removeButton(row));
    rows.push(freshRow());
    $("condition-rows").append(rowNode(rows[rows.length - 1]));
    showSentence();
    return;
  }
  showSentence();
}

function valueControl(row) {
  const kind = kindOf(row.field);
  if (isListOp(row.field, row.op)) {
    const area = document.createElement("textarea");
    area.rows = 2;
    area.spellcheck = false;
    area.placeholder = operatorPlaceholder(kind, row.op);
    area.value = row.values.join("\n");
    area.addEventListener("input", () => readValue(row, area));
    return area;
  }
  const input = document.createElement("input");
  input.type = "text";
  input.spellcheck = false;
  if (kind === "number") {
    input.inputMode = "decimal";
  }
  input.placeholder = operatorPlaceholder(kind, row.op);
  input.value = row.value;
  input.addEventListener("input", () => readValue(row, input));
  return input;
}

function removeButton(row) {
  const remove = element("button", "chip-x", "×");
  remove.type = "button";
  remove.title = t("rules.removeCondition", "remove this condition");
  remove.addEventListener("click", () => {
    rows.splice(rows.indexOf(row), 1);
    render();
  });
  return remove;
}

function rowNode(row) {
  const line = element("div", "condition-row");
  const kind = () => kindOf(row.field);

  const fieldSelect = document.createElement("select");
  for (const field of FIELDS) {
    const option = document.createElement("option");
    option.value = field.name;
    option.textContent = field.name;
    fieldSelect.append(option);
  }
  fieldSelect.value = row.field;
  fieldSelect.addEventListener("change", () => {
    row.field = fieldSelect.value;
    row.op = OPERATORS[kind()][0];
    row.value = "";
    row.values = [];
    render();
  });

  const opSelect = document.createElement("select");
  const fillOperators = () => {
    opSelect.replaceChildren();
    for (const op of OPERATORS[kind()]) {
      const option = document.createElement("option");
      option.value = op;
      option.textContent = operatorLabel(kind(), op);
      opSelect.append(option);
    }
    opSelect.value = row.op;
  };
  fillOperators();
  opSelect.addEventListener("change", () => {
    const wasList = isListOp(row.field, row.op);
    row.op = opSelect.value;
    if (wasList !== isListOp(row.field, row.op)) {
      row.value = "";
      row.values = [];
    }
    render();
  });

  line.append(fieldSelect, opSelect, valueControl(row));
  const trailing = rows.indexOf(row) === rows.length - 1 && !complete(row);
  if (!trailing) {
    line.append(removeButton(row));
  }
  return line;
}

function serialize() {
  return rows
    .filter(complete)
    .map(testOf)
    .join(" and ");
}

function showSentence() {
  const ready = !rawMode && rows.some(complete);
  $("condition-sentence").textContent = ready ? serialize() : "";
}

function render() {
  if (rows.length === 0 || complete(rows[rows.length - 1])) {
    rows.push(freshRow());
  }
  $("condition-rows").replaceChildren(...rows.map(rowNode));
  $("condition-rows").hidden = rawMode;
  $("condition-text").hidden = !rawMode;
  $("condition-raw").textContent = rawMode
    ? t("rules.buildRows", "build by conditions")
    : t("rules.editRaw", "edit as a sentence");
  showSentence();
}

function toggleRaw() {
  if (!rawMode) {
    rawMode = true;
    $("condition-text").value = serialize();
  } else {
    /* Blank text is no conditions, which the builder can always show; only
       words the builder cannot read keep the sentence raw. */
    const text = $("condition-text").value;
    const rowsAgain = text.trim() ? parse(text) : [];
    if (!rowsAgain) {
      say(t("rules.cannotParse", "this sentence cannot be shown as conditions; edit it as a sentence"), true);
      return;
    }
    rawMode = false;
    rows = rowsAgain;
  }
  render();
}

const conditions = {
  init() {
    $("condition-raw").addEventListener("click", toggleRaw);
    $("condition-text").spellcheck = false;
    render();
  },

  sentence() {
    return rawMode ? $("condition-text").value.trim() : serialize();
  },

  valid() {
    if (rawMode) {
      return this.sentence() !== "";
    }
    return (
      rows.some(complete) &&
      rows.every((row, at) => complete(row) || at === rows.length - 1)
    );
  },

  /* A rule is keyed by its exact sentence, so editing remembers the text it
     loaded: saving a changed one removes the old sentence first. */
  load(sentence) {
    editing = sentence;
    const rowsAgain = parse(sentence);
    if (rowsAgain) {
      rawMode = false;
      rows = rowsAgain;
      render();
    } else {
      rawMode = true;
      $("condition-text").value = sentence;
      say(t("rules.cannotParse", "this sentence cannot be shown as conditions; edit it as a sentence"), true);
    }
    render();
  },

  editing() {
    return editing;
  },

  reset() {
    rows = [];
    rawMode = false;
    editing = null;
    $("condition-text").value = "";
    render();
  },
};

/* The sentence a rule for one description is written as — what the ledger
   sends when a row's category is changed by hand. */
function literalSentence(description) {
  return `description = ${quote(description)}`;
}

export { conditions, literalSentence };
