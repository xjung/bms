import { $ } from "./dom.js";
import { t } from "./i18n.js";

const THEMES = ["system", "light", "dark"];
const MARKS = { system: "◐", light: "☀", dark: "☾" };

/* ---------- theme ---------- */

function applyTheme(theme) {
  const root = document.documentElement;
  if (theme === "system") {
    root.removeAttribute("data-theme");
  } else {
    root.setAttribute("data-theme", theme);
  }
  root.style.colorScheme = theme === "system" ? "" : theme;
  try {
    window.ipc?.postMessage(`theme:${theme}`);
  } catch {
  }
  const button = $("theme");
  $("theme-mark").textContent = MARKS[theme];
  const label = t(`theme.${theme}`, `Theme: ${theme}`);
  button.title = label;
  button.setAttribute("aria-label", label);
}

function initTheme() {
  let stored = "system";
  try {
    stored = localStorage.getItem("bms-theme") || "system";
  } catch {
  }
  applyTheme(THEMES.includes(stored) ? stored : "system");
  $("theme").addEventListener("click", () => {
    const current = document.documentElement.getAttribute("data-theme") || "system";
    const next = THEMES[(THEMES.indexOf(current) + 1) % THEMES.length];
    applyTheme(next);
    try {
      localStorage.setItem("bms-theme", next);
    } catch {
    }
  });
}

export { initTheme };
