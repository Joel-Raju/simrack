import Link from "next/link";

import { pageMetadata } from "@/lib/metadata";
import { site } from "@/lib/site";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "Download",
  description:
    "SimRack is pre-alpha. Build the macOS app from source today; the first signed build will appear on GitHub Releases.",
  path: "/download",
});

export default function DownloadPage() {
  return (
    <main id="main" className={styles.main}>
      <article className={styles.prose}>
        <p className={styles.meta}>macOS 13 or newer</p>
        <h1>Download SimRack</h1>
        <p>
          SimRack is still pre-alpha. There is no signed build yet, and the first release will be
          a macOS app plus the <code>simrack</code> CLI.
        </p>

        <div className={styles.note}>
          <p>
            <strong>Building from source is the current path.</strong> You need Xcode, the Android
            SDK, Rust and <code>just</code>.
          </p>
        </div>

        <h2>Build the app</h2>
        <pre className={styles.code}>
          <code>{`git clone ${site.github}.git
cd simrack
just run`}</code>
        </pre>

        <h2>Build the CLI</h2>
        <pre className={styles.code}>
          <code>{`cargo build -p simrack-cli
target/debug/simrack --help`}</code>
        </pre>

        <h2>Release builds</h2>
        <p>
          Signed and notarized downloads, Homebrew instructions and checksums will land with the
          first release. Until then, follow the{" "}
          <Link href="/changelog">changelog</Link> or the{" "}
          <a href={`${site.github}/releases`}>GitHub releases page</a>.
        </p>
      </article>
    </main>
  );
}
