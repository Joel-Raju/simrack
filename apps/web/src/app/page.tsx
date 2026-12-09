import Link from "next/link";

import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "SimRack — Every simulator, one rack",
  socialTitle: "SimRack — Every simulator, one rack",
  description:
    "SimRack is a native macOS app for creating, booting and controlling iOS Simulators and Android emulators from one console. Free and MIT licensed.",
  path: "/",
});

const platformCards = [
  {
    title: "iOS Simulator",
    copy: "List every installed simulator, boot one, take screenshots, open URLs and push notifications with simctl underneath.",
  },
  {
    title: "Android emulator",
    copy: "Start AVDs, change RAM and storage, install APKs, open deep links and send key events through adb.",
  },
  {
    title: "SDK downloads",
    copy: "Find Android system images and simulators, see sizes first, then download only what you choose. No silent installs.",
  },
];

const loopCards = [
  {
    title: "Lifecycle",
    copy: "Boot, shut down, restart and wipe from one place, with live state that refreshes while a device changes.",
  },
  {
    title: "Runtime controls",
    copy: "Appearance, status bar, location, rotation, open URL and screenshot. Unsupported controls stay hidden instead of pretending.",
  },
  {
    title: "Integrations",
    copy: "Boot before an Expo, React Native, Flutter or Kotlin Multiplatform run, from the app, the CLI or a Gradle task.",
  },
];

export default function HomePage() {
  return (
    <main id="main" className={styles.main}>
      <section className={styles.hero}>
        <p className={styles.eyebrow}>macOS · iOS Simulator · Android emulator</p>
        <h1 className={styles.title}>Every simulator, one rack.</h1>
        <p className={styles.lede}>
          SimRack is a native console for the simulators already on your Mac. Create them, boot
          them and drive them without memorising two toolchains.
        </p>
        <div className={styles.actions}>
          <Link className={styles.button} href="/download">
            Get SimRack
          </Link>
          <Link className={styles.secondary} href="/docs">
            Read the docs
          </Link>
        </div>
      </section>

      <section className={styles.section} aria-labelledby="platforms">
        <div className={styles.sectionHeader}>
          <h2 id="platforms">One rack, two platforms</h2>
          <p>The tools stay the same. SimRack gives them one consistent surface.</p>
        </div>
        <div className={styles.grid}>
          {platformCards.map((card) => (
            <article className={styles.card} key={card.title}>
              <h3>{card.title}</h3>
              <p>{card.copy}</p>
            </article>
          ))}
        </div>
      </section>

      <section className={styles.section} aria-labelledby="loop">
        <div className={styles.sectionHeader}>
          <h2 id="loop">Built for the loop</h2>
          <p>Fast to scan, quick to act, honest about what each platform can do.</p>
        </div>
        <div className={styles.grid}>
          {loopCards.map((card) => (
            <article className={styles.card} key={card.title}>
              <h3>{card.title}</h3>
              <p>{card.copy}</p>
            </article>
          ))}
        </div>
      </section>

      <section className={styles.section} aria-labelledby="privacy">
        <div className={styles.sectionHeader}>
          <h2 id="privacy">No telemetry</h2>
          <p>
            SimRack makes no analytics or tracking calls. The only network traffic is the SDK or
            runtime download you start yourself.
          </p>
        </div>
        <div className={styles.actions}>
          <Link className={styles.secondary} href="/privacy">
            Read the privacy note
          </Link>
          <Link className={styles.secondary} href="/integrations">
            See integrations
          </Link>
        </div>
      </section>
    </main>
  );
}
