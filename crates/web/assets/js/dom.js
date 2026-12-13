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

function money(minor) {
  const sign = minor < 0 ? "-" : "";
  const whole = String(Math.trunc(Math.abs(minor) / 100)).replace(
    /\B(?=(\d{3})+(?!\d))/g,
    " ",
  );
  const cents = String(Math.abs(minor) % 100).padStart(2, "0");
  return `${sign}${whole}.${cents}`;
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

/* A fixed-position list escapes the clipping of the window or dialog its
   input sits in, but nothing anchors it to that input any more — so it is
   pinned there by hand, under the input where it fits and above it where
   it does not, never taller than the room it has. */
function placeOptions(list, box) {
  const margin = 8;
  const gap = 6;
  const spot = box.getBoundingClientRect();
  const below = window.innerHeight - spot.bottom - margin;
  const above = spot.top - margin;
  const downward = below >= above;
  list.style.left = `${spot.left}px`;
  list.style.width = `${spot.width}px`;
  list.style.top = downward ? `${spot.bottom + gap}px` : "";
  list.style.bottom = downward ? "" : `${window.innerHeight - spot.top + gap}px`;
  list.style.maxHeight = `${Math.max(downward ? below : above, margin)}px`;
}

const dismissals = new WeakMap();

/* A floating box closes on a click outside itself, in every browser: the
   native popover's own light dismiss does it where it exists, and this
   listener does it everywhere, anchor excepted — the box that opened it
   decides for itself what its own click means. */
function showFloating(node, spot, onClose, anchor) {
  node.classList.add("is-open");
  const held = dismissals.get(node);
  if (held) {
    document.removeEventListener("pointerdown", held.dismiss, true);
    document.removeEventListener("keydown", held.dismiss, true);
  }
  const dismiss = (event) => {
    if (event.type === "keydown") {
      if (event.key === "Escape") {
        hideFloating(node);
      }
      return;
    }
    if (!node.contains(event.target) && !(anchor && anchor.contains(event.target))) {
      hideFloating(node);
    }
  };
  if (POPOVER && !node.matches(":popover-open")) {
    node.showPopover();
  }
  document.addEventListener("pointerdown", dismiss, true);
  document.addEventListener("keydown", dismiss, true);
  dismissals.set(node, { dismiss, onClose });
  place(node, spot);
}

function hideFloating(node) {
  node.classList.remove("is-open");
  const held = dismissals.get(node);
  if (POPOVER && node.matches(":popover-open")) {
    node.hidePopover();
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

export { $, element, money, moneyCell, emptyRow, fill, showFloating, hideFloating, placeOptions };
