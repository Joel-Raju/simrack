import Link from "next/link";

import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "Docs",
  description:
    "Install SimRack, boot your first device, check your environment and find the CLI, shortcut and integration guides.",
  path: "/docs",
});

const guides = [
  {
    href: "/docs/getting-started",
    title: "Getting started",
    copy: "Build the app, boot a device and run the first CLI command.",
  },
  {
    href: "/docs/environment",
    title: "Environment and troubleshooting",
    copy: "What the environment check looks for, and how to fix the common misses.",
  },
  {
    href: "/docs/faq",
    title: "FAQ",
    copy: "iOS simulator limits, Accessibility rotation, telemetry and licensing.",
  },
  {
    href: "/docs/shortcuts",
    title: "Keyboard shortcuts",
    copy: "Every shortcut, generated from the app's shortcut map.",
  },
  {
    href: "/docs/cli",
    title: "CLI reference",
    copy: "The full command tree, generated from the clap definitions.",
  },
];

export default function DocsPage() {
  return (
    <main id="main" className={styles.main}>
      <section className={styles.hero}>
        <p className={styles.eyebrow}>Documentation</p>
        <h1 className={styles.title}>Boot first. Then run your app.</h1>
        <p className={styles.lede}>
          Start with the device layer, then jump to the integration for React Native, Expo,
          Flutter or Kotlin Multiplatform.
        </p>
      </section>

      <section className={styles.section} aria-labelledby="guides">
        <div className={styles.sectionHeader}>
          <h2 id="guides">Guides</h2>
          <p>Short, specific pages. No generated screenshots of menus.</p>
        </div>
        <div className={styles.grid}>
          {guides.map((guide) => (
            <article className={styles.card} key={guide.href}>
              <h3>{guide.title}</h3>
              <p>{guide.copy}</p>
              <Link className={styles.cardLink} href={guide.href}>
                Open {guide.title}
              </Link>
            </article>
          ))}
        </div>
      </section>

      <section className={styles.section} aria-labelledby="quickstart">
        <div className={styles.sectionHeader}>
          <h2 id="quickstart">Quick start</h2>
          <p>The same three steps apply to iOS and Android.</p>
        </div>
        <pre className={styles.code}>
          <code>{`just run
simrack list
simrack boot "iPhone 17 Pro" --wait`}</code>
        </pre>
      </section>

      <section className={styles.section} aria-labelledby="integrations">
        <div className={styles.sectionHeader}>
          <h2 id="integrations">Integration guides</h2>
          <p>Boot the right device before starting your app toolchain.</p>
        </div>
        <div className={styles.pageLinks}>
          <Link href="/integrations/react-native">React Native and Expo</Link>
          <Link href="/integrations/flutter">Flutter</Link>
          <Link href="/integrations/kotlin-multiplatform">Kotlin Multiplatform</Link>
        </div>
      </section>
    </main>
  );
}
