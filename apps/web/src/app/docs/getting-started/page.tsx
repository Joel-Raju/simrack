import GettingStarted from "@content/getting-started.mdx";

import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "Getting started",
  description:
    "Build SimRack from source, boot your first iOS Simulator or Android emulator, and use the CLI.",
  path: "/docs/getting-started",
});

export default function GettingStartedPage() {
  return (
    <main id="main" className={styles.main}>
      <article className={styles.prose}>
        <GettingStarted />
      </article>
    </main>
  );
}
