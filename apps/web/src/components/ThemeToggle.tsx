"use client";

import styles from "./ThemeToggle.module.css";

type Theme = "light" | "dark";

function currentTheme(): Theme {
  const explicit = document.documentElement.dataset.theme;
  if (explicit === "light" || explicit === "dark") {
    return explicit;
  }
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export function ThemeToggle() {
  function toggle() {
    const next: Theme = currentTheme() === "dark" ? "light" : "dark";
    document.documentElement.dataset.theme = next;
    try {
      localStorage.setItem("simrack-theme", next);
    } catch {
      // A blocked storage API should not stop the theme switch.
    }
  }

  return (
    <button type="button" className={styles.toggle} onClick={toggle} aria-label="Switch color theme">
      <span className={styles.dot} aria-hidden="true" />
      <span>Theme</span>
    </button>
  );
}
