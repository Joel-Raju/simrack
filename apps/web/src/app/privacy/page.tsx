import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "Privacy",
  description:
    "SimRack has no telemetry, no analytics and no account. Network access happens only when you start an SDK or runtime download.",
  path: "/privacy",
});

export default function PrivacyPage() {
  return (
    <main id="main" className={styles.main}>
      <article className={styles.prose}>
        <p className={styles.meta}>Privacy</p>
        <h1>No telemetry</h1>
        <p>
          SimRack does not collect usage data, crash reports, device names or any other information
          about you. There is no account and no analytics SDK.
        </p>

        <h2>Network access</h2>
        <p>
          The app makes a network request only when you ask it to download an Android SDK package,
          a system image or a runtime. Those requests go to the official vendor host you selected.
        </p>

        <h2>Local data</h2>
        <p>
          Settings, pinned devices and saved locations stay in the app&apos;s config directory on
          your Mac. Logs stay in <code>~/Library/Logs/SimRack</code> and are never uploaded.
        </p>

        <h2>This website</h2>
        <p>
          The marketing site is static and does not include analytics or third-party trackers.
        </p>
      </article>
    </main>
  );
}
