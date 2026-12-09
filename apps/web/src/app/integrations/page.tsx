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
        <h1 className={styles.title}>Boot first, then run.</h1>
        <p className={styles.lede}>
          SimRack does not replace your app toolchain. It makes sure the device is ready, then gets
          out of the way.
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
    </main>
  );
}
