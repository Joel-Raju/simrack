import CliReference from "@content/cli.mdx";

import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "CLI reference",
  description:
    "The full simrack command tree, generated from the same clap definitions the binary uses.",
  path: "/docs/cli",
});

export default function CliPage() {
  return (
    <main id="main" className={styles.main}>
      <article className={styles.prose}>
        <CliReference />
      </article>
    </main>
  );
}
