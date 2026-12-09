import Environment from "@content/environment.mdx";

import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "Environment and troubleshooting",
  description:
    "What SimRack checks for Xcode, simctl, the Android SDK, adb, the emulator, the JDK and Accessibility, with fixes.",
  path: "/docs/environment",
});

export default function EnvironmentPage() {
  return (
    <main id="main" className={styles.main}>
      <article className={styles.prose}>
        <Environment />
      </article>
    </main>
  );
}
