import Link from "next/link";

import { HeroDemo } from "@/components/HeroDemo";
import { ScreenshotGallery } from "@/components/ScreenshotGallery";
import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "SimRack — Every simulator, one rack",
  socialTitle: "SimRack — Every simulator, one rack",
  description:
    "SimRack is a native macOS app for creating, booting and controlling iOS Simulators and Android emulators from one console. Free and MIT licensed.",
  path: "/",
});

const lifecycle = [
  {
    step: "01",
    title: "Create",
    copy: "Pick a runtime or system image, set the name and size, then create the device. Android images show their download size before anything starts.",
  },
  {
    step: "02",
    title: "Boot",
    copy: "Boot one device or a whole rack. State updates while the simulator starts, so the console is ready when the device is.",
  },
  {
    step: "03",
    title: "Control",
    copy: "Change appearance, status bar, location and rotation, open a URL, push a notification or take a screenshot from one panel.",
  },
  {
    step: "04",
    title: "Retire",
    copy: "Shut down, wipe or delete a device with the consequence spelled out first. Destructive actions stay behind one confirmation.",
  },
];

const controls = [
  {
    title: "Appearance and status bar",
    copy: "Switch light and dark, set the iOS status bar time or clear it, and toggle airplane mode on Android.",
  },
  {
    title: "Location",
    copy: "Drop a coordinate or pick a saved spot. Clear it just as quickly when the test is done.",
  },
  {
    title: "Rotation",
    copy: "Rotate iOS Simulators through Accessibility, with an explicit opt-in and a clear explanation before permission is requested.",
  },
  {
    title: "Open URL, push, screenshot",
    copy: "Send a deep link, deliver an APNs payload or capture the current screen without leaving the console.",
  },
];

const integrations = [
  {
    href: "/integrations/react-native",
    name: "React Native and Expo",
    copy: "Boot first, then run or open the Metro URL. One command covers both platforms.",
  },
  {
    href: "/integrations/flutter",
    name: "Flutter",
    copy: "Resolve the right device id and attach flutter run with hot reload keys intact.",
  },
  {
    href: "/integrations/kotlin-multiplatform",
    name: "Kotlin Multiplatform",
    copy: "Boot from Gradle with simrackBootIos and simrackBootAndroid before the app install.",
  },
];

export default function HomePage() {
  return (
    <main id="main" className={styles.main}>
      <section className={`${styles.hero} ${styles.heroWide}`}>
        <div className={styles.heroCopy}>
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
        </div>
        <HeroDemo />
      </section>

      <section className={styles.section} aria-labelledby="lifecycle">
        <div className={styles.sectionHeader}>
          <h2 id="lifecycle">Lifecycle</h2>
          <p>One path from an empty rack to a clean shutdown.</p>
        </div>
        <div className={styles.steps}>
          {lifecycle.map((item) => (
            <article className={styles.step} key={item.step}>
              <span className={styles.stepNumber}>{item.step}</span>
              <h3>{item.title}</h3>
              <p>{item.copy}</p>
            </article>
          ))}
        </div>
      </section>

      <section className={styles.section} aria-labelledby="controls">
        <div className={styles.sectionHeader}>
          <h2 id="controls">Controls</h2>
          <p>Runtime actions stay close to the device they change.</p>
        </div>
        <div className={styles.grid}>
          {controls.map((control) => (
            <article className={styles.card} key={control.title}>
              <h3>{control.title}</h3>
              <p>{control.copy}</p>
            </article>
          ))}
        </div>
      </section>

      <ScreenshotGallery />

      <section className={styles.section} aria-labelledby="sdk">
        <div className={styles.split}>
          <div>
            <div className={styles.sectionHeader}>
              <h2 id="sdk">SDK downloads</h2>
              <p>See the size before you commit the disk.</p>
            </div>
            <p className={styles.muted}>
              SimRack reads the Android SDK catalog, shows which packages are installed and
              downloads only the system images or platforms you choose. Licenses are never
              accepted for you.
            </p>
          </div>
          <pre className={styles.code}>
            <code>{`simrack sdk list --json
simrack sdk install system-images;android-36;google_apis;arm64-v8a`}</code>
          </pre>
        </div>
      </section>

      <section className={styles.section} aria-labelledby="integrations">
        <div className={styles.sectionHeader}>
          <h2 id="integrations">Integrations</h2>
          <p>Boot the device, then hand off to the toolchain you already use.</p>
        </div>
        <div className={styles.grid}>
          {integrations.map((integration) => (
            <article className={styles.card} key={integration.href}>
              <h3>{integration.name}</h3>
              <p>{integration.copy}</p>
              <Link className={styles.cardLink} href={integration.href}>
                Open the {integration.name} guide
              </Link>
            </article>
          ))}
        </div>
      </section>

      <section className={styles.section} aria-labelledby="privacy">
        <div className={styles.panel}>
          <div>
            <h2 id="privacy">No telemetry</h2>
            <p>
              No analytics, no account and no tracking calls. The only network traffic is the SDK
              or runtime download you start yourself.
            </p>
          </div>
          <Link className={styles.secondary} href="/privacy">
            Read the privacy note
          </Link>
        </div>
      </section>

      <section className={styles.section} aria-labelledby="download">
        <div className={styles.cta}>
          <p className={styles.eyebrow}>Pre-alpha</p>
          <h2 id="download">Put the rack on your Mac.</h2>
          <p>
            Build the app and CLI from source today. Signed downloads and Homebrew arrive with the
            first release.
          </p>
          <div className={styles.actions}>
            <Link className={styles.button} href="/download">
              Build SimRack
            </Link>
            <Link className={styles.secondary} href="/changelog">
              See what is done
            </Link>
          </div>
        </div>
      </section>
    </main>
  );
}
