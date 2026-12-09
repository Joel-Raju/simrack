import Link from "next/link";

import styles from "@/styles/content.module.css";

export default function NotFound() {
  return (
    <main id="main" className={styles.main}>
      <section className={styles.hero}>
        <p className={styles.eyebrow}>404</p>
        <h1 className={styles.title}>That page is not on the rack.</h1>
        <p className={styles.lede}>
          The link may be old, or the integration guide may not exist yet.
        </p>
        <div className={styles.actions}>
          <Link className={styles.button} href="/">
            Back to SimRack
          </Link>
          <Link className={styles.secondary} href="/docs">
            Open the docs
          </Link>
        </div>
      </section>
    </main>
  );
}
