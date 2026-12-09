import Link from "next/link";

import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "Docs",
  description:
    "Install SimRack, boot your first device, check your environment and find the CLI and integration guides.",
  path: "/docs",
});

export default function DocsPage() {
  return (
    <main id="main" className={styles.main}>
      <article className={styles.prose}>
        <p className={styles.meta}>Documentation</p>
        <h1>Start here</h1>
        <p>
          SimRack wraps the simulator tools you already have. These pages cover the shortest path
          from a clean Mac to a running device.
        </p>

        <h2>Getting started</h2>
        <ol>
          <li>Install Xcode with at least one iOS runtime, or the Android SDK with an emulator.</li>
          <li>Build and open the app with <code>just run</code>, or use the packaged build when it ships.</li>
          <li>Pick a device in the sidebar, then boot it from the console.</li>
        </ol>

        <h2>Environment check</h2>
        <p>
          Settings → Environment checks the tools SimRack uses: Xcode, <code>simctl</code>, the
          Android SDK, <code>adb</code>, the emulator and the JDK. Missing tools are reported with
          a fix hint instead of a failed action later.
        </p>

        <h2>CLI</h2>
        <pre className={styles.code}>
          <code>{`simrack list
simrack boot "iPhone 17 Pro" --wait
simrack screenshot "iPhone 17 Pro"`}</code>
        </pre>
        <p>
          Every command that reports data supports <code>--json</code>. The full CLI reference is
          generated from the command definitions in a later docs pass.
        </p>

        <h2>Integrations</h2>
        <p>Boot the right device before starting your app toolchain.</p>
        <ul>
          <li>
            <Link href="/integrations/react-native">React Native and Expo</Link>
          </li>
          <li>
            <Link href="/integrations/flutter">Flutter</Link>
          </li>
          <li>
            <Link href="/integrations/kotlin-multiplatform">Kotlin Multiplatform</Link>
          </li>
        </ul>

        <h2>FAQ</h2>
        <h3>Why can I not change simulator RAM?</h3>
        <p>
          iOS Simulators do not expose RAM or storage resizing. SimRack hides those controls rather
          than faking them.
        </p>
        <h3>Why is iOS rotation opt-in?</h3>
        <p>
          Rotation uses macOS Accessibility access. SimRack asks once and explains the trade-off
          before enabling it.
        </p>
        <h3>Does SimRack send usage data?</h3>
        <p>
          No. It makes no telemetry or analytics calls. Read the <Link href="/privacy">privacy note</Link>.
        </p>
      </article>
    </main>
  );
}
