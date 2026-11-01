const $ = (id) => document.getElementById(id);

/* ---------- rendering helpers ---------- */

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
}

function moneyCell(money, colour = true) {
  const cell = element("td", "num");
  const sign = money.minor < 0 ? "expense" : "income";
  const amount = element("span", colour ? sign : null, money.text);
  cell.append(amount, element("span", "code", money.currency));
  return cell;
}

const POPOVER = typeof HTMLElement.prototype.showPopover === "function";

function place(form, spot) {
  const margin = 8;
  const gap = 6;
  const size = form.getBoundingClientRect();

  const below = spot.bottom + gap;
  const above = spot.top - size.height - gap;
  const fitsBelow = below + size.height <= window.innerHeight - margin;
  const top = fitsBelow || above < margin ? below : above;

  form.style.top = `${Math.max(
    margin,
    Math.min(top, window.innerHeight - size.height - margin),
  )}px`;
  form.style.left = `${Math.max(
    margin,
    Math.min(spot.left, window.innerWidth - size.width - margin),
  )}px`;
}

const dismissals = new WeakMap();

function showFloating(node, spot, onClose) {
  node.classList.add("is-open");
  if (POPOVER) {
    if (!node.matches(":popover-open")) {
      node.showPopover();
    }
  } else {
    const dismiss = (event) => {
      const outside =
        event.type === "keydown" ? event.key === "Escape" : !node.contains(event.target);
      if (outside) {
        hideFloating(node);
      }
    };
    document.addEventListener("pointerdown", dismiss, true);
    document.addEventListener("keydown", dismiss, true);
    dismissals.set(node, { dismiss, onClose });
  }
  place(node, spot);
}

function hideFloating(node) {
  node.classList.remove("is-open");
  const held = dismissals.get(node);
  if (POPOVER) {
    if (node.matches(":popover-open")) {
      node.hidePopover();
    }
    return;
  }
  if (held) {
    document.removeEventListener("pointerdown", held.dismiss, true);
    document.removeEventListener("keydown", held.dismiss, true);
    dismissals.delete(node);
    if (held.onClose) {
      held.onClose();
    }
  }
}

function emptyRow(table, columns, message) {
  const row = element("tr");
  const cell = element("td", "empty", message);
  cell.colSpan = columns;
  row.append(cell);
  table.append(row);
}

function fill(body, rows, columns, message, render) {
  body.replaceChildren();
  if (!rows.length) {
    emptyRow(body, columns, message);
    return;
  }
  const fragment = document.createDocumentFragment();
  rows.forEach((row) => fragment.append(render(row)));
  body.append(fragment);
}

function offerOptions(id, values) {
  $(id).replaceChildren(...values.map((value) => new Option(value, value)));
}

export { $, element, moneyCell, emptyRow, fill, offerOptions, showFloating, hideFloating };
