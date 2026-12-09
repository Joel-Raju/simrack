"use client";

import { useSyncExternalStore } from "react";

import styles from "./PlatformNote.module.css";

type Platform = "mac" | "windows" | "linux" | "other";

function readPlatform(): Platform {
  const agent = navigator.userAgent;
  if (/Macintosh|Mac OS X/i.test(agent)) return "mac";
  if (/Windows/i.test(agent)) return "windows";
  if (/Linux/i.test(agent) && !/Android/i.test(agent)) return "linux";
  return "other";
}

function subscribe() {
  return () => {};
}

function serverPlatform(): Platform {
  return "mac";
}

export function PlatformNote() {
  const platform = useSyncExternalStore(subscribe, readPlatform, serverPlatform);
  if (platform === "mac") {
    return null;
  }
  const label =
    platform === "windows" ? "Windows" : platform === "linux" ? "Linux" : "this platform";

  return (
    <p className={styles.note}>
      You are on {label}. SimRack v1 targets macOS; Windows and Linux come later.
    </p>
  );
}
