import Shortcuts from "@content/shortcuts.mdx";

import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "Keyboard shortcuts",
  description:
    "Every SimRack keyboard shortcut, generated from the app's shortcut map.",
  path: "/docs/shortcuts",
});

export default function ShortcutsPage() {
  return (
    <main id="main" className={styles.main}>
      <article className={styles.prose}>
        <Shortcuts />
      </article>
    </main>
  );
}
