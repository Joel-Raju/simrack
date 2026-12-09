import Link from "next/link";

import { site } from "@/lib/site";
import styles from "./SiteFooter.module.css";

export function SiteFooter() {
  return (
    <footer className={styles.footer}>
      <div className={styles.inner}>
        <p className={styles.copy}>
          SimRack is MIT licensed. No telemetry, no analytics, no account.
        </p>
        <nav className={styles.nav} aria-label="Footer">
          <Link href="/docs">Docs</Link>
          <Link href="/privacy">Privacy</Link>
          <a href={site.github}>GitHub</a>
        </nav>
      </div>
    </footer>
  );
}
