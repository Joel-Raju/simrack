import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "Changelog",
  description: "Release notes for SimRack. The first public build is still being prepared.",
  path: "/changelog",
});

export default function ChangelogPage() {
  return (
    <main id="main" className={styles.main}>
      <article className={styles.prose}>
        <p className={styles.meta}>Changelog</p>
        <h1>Release notes</h1>
        <p>
          SimRack is pre-alpha. This page will list each release once the first signed build is
          published.
        </p>

        <h2>Unreleased</h2>
        <ul>
          <li>Desktop console for iOS Simulators and Android emulators.</li>
          <li>CLI for lifecycle, runtime controls and scripted workflows.</li>
          <li>Integrations for React Native, Expo, Flutter and Kotlin Multiplatform.</li>
          <li>Settings, environment checks and a menu-bar device menu.</li>
        </ul>

        <div className={styles.note}>
          <p>No dates yet. Release notes will be written from the merged task log.</p>
        </div>
      </article>
    </main>
  );
}
