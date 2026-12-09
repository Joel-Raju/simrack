import Link from "next/link";

import { pageMetadata } from "@/lib/metadata";
import { integrations } from "@/lib/integrations";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "Integrations",
  description:
    "Boot the right iOS Simulator or Android emulator before React Native, Expo, Flutter or Kotlin Multiplatform runs.",
  path: "/integrations",
});

export default function IntegrationsPage() {
  return (
    <main id="main" className={styles.main}>
      <section className={styles.hero}>
        <p className={styles.eyebrow}>Integrations</p>
        <h1 className={styles.title}>One device layer. Every mobile stack.</h1>
        <p className={styles.lede}>
          SimRack does not replace React Native, Expo, Flutter or Kotlin Multiplatform. It boots
          the device, resolves the id and gets out of the way.
        </p>
      </section>

      <section className={styles.section} aria-label="Supported toolchains">
        <div className={styles.grid}>
          {integrations.map((integration) => (
            <article className={styles.card} key={integration.slug}>
              <p className={styles.meta}>{integration.tagline}</p>
              <h2>{integration.name}</h2>
              <p>{integration.description}</p>
              <Link
                className={styles.cardLink}
                href={`/integrations/${integration.slug}`}
              >
                Read the {integration.name} guide
              </Link>
            </article>
          ))}
        </div>
      </section>

      <section className={styles.section} aria-labelledby="cli">
        <div className={styles.split}>
          <div>
            <div className={styles.sectionHeader}>
              <h2 id="cli">Scriptable from any stack</h2>
              <p>No helper for your toolchain? Use the CLI directly.</p>
            </div>
            <p className={styles.muted}>
              <code>simrack boot --wait --json</code> returns once the device is ready and prints
              the id your script needs. Use it in a Makefile, a Gradle task or CI.
            </p>
          </div>
          <pre className={styles.code}>
            <code>{`simrack boot "Pixel 9a" --wait --json
simrack list --json`}</code>
          </pre>
        </div>
      </section>
    </main>
  );
}
