import Link from "next/link";

import { HeroDemo } from "@/components/HeroDemo";
import { ScreenshotGallery } from "@/components/ScreenshotGallery";
import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "SimRack — Boot once. Run your stack.",
  socialTitle: "SimRack — Boot once. Run your stack.",
  description:
    "The macOS device layer for React Native, Expo, Flutter and Kotlin Multiplatform. Create, boot and control iOS Simulators and Android emulators, then hand off to your toolchain.",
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
    copy: "Boot one device or a whole rack. State updates while the simulator starts, so your run command can connect immediately.",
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
    copy: "Boot first, then run or open the Metro URL. One device layer covers both platforms.",
    command: 'simrack expo open "iPhone 17"',
  },
  {
    href: "/integrations/flutter",
    name: "Flutter",
    copy: "Resolve the simulator UDID or emulator serial and attach flutter run with hot reload intact.",
    command: 'simrack flutter run "Pixel 9a"',
  },
  {
    href: "/integrations/kotlin-multiplatform",
    name: "Kotlin Multiplatform",
    copy: "Boot from Gradle with simrackBootIos and simrackBootAndroid before the app install.",
    command: "./gradlew simrackBootIos",
  },
];

export default function HomePage() {
  return (
    <main id="main" className={styles.main}>
      <section className={`${styles.hero} ${styles.heroWide}`}>
        <div className={styles.heroCopy}>
          <p className={styles.eyebrow}>React Native · Expo · Flutter · Kotlin Multiplatform</p>
          <h1 className={styles.title}>Boot once. Run your stack.</h1>
          <p className={styles.lede}>
            SimRack is the macOS device layer for mobile developers. Create and boot iOS Simulators
            and Android emulators, then hand the right device id to the toolchain you already use.
          </p>
          <div className={styles.actions}>
            <Link className={styles.button} href="/download">
              Download for macOS
            </Link>
            <Link className={styles.secondary} href="/integrations">
              Integration guides
            </Link>
          </div>
          <p className={styles.meta}>Free · MIT · macOS 13+ · No telemetry</p>
        </div>
        <HeroDemo />
      </section>

      <section className={styles.section} aria-labelledby="integrations">
        <div className={styles.sectionHeader}>
          <h2 id="integrations">Your stack keeps its workflow</h2>
          <p>
            SimRack handles the device. React Native, Expo, Flutter and Kotlin Multiplatform keep
            running the app.
          </p>
        </div>
        <div className={styles.grid}>
          {integrations.map((integration) => (
            <article className={styles.card} key={integration.href}>
              <h3>{integration.name}</h3>
              <p>{integration.copy}</p>
              <code className={styles.cardCode}>{integration.command}</code>
              <Link className={styles.cardLink} href={integration.href}>
                Read the {integration.name} guide
              </Link>
            </article>
          ))}
        </div>
        <div className={styles.pageLinks}>
          <Link href="/integrations">Browse all integration guides</Link>
          <Link href="/docs/cli">Use the CLI in any script or CI job</Link>
        </div>
      </section>

      <section className={styles.section} aria-labelledby="lifecycle">
        <div className={styles.sectionHeader}>
          <h2 id="lifecycle">The device layer</h2>
          <p>Create, boot, control and retire devices, then get back to your run command.</p>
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
          <h2 id="controls">Control the device, not the toolchain</h2>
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
              <h2 id="sdk">Only download what you need</h2>
              <p>Sizes first. Licenses explicit. No surprise SDK installs.</p>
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

      <section className={styles.section} aria-labelledby="privacy">
        <div className={styles.panel}>
          <div>
            <h2 id="privacy">No telemetry in your dev loop</h2>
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
          <p className={styles.eyebrow}>Free and MIT licensed</p>
          <h2 id="download">Add SimRack to your stack.</h2>
          <p>
            macOS 13 or newer. Boot your first iOS Simulator or Android emulator in a minute, then
            keep your existing run command.
          </p>
          <div className={styles.actions}>
            <Link className={styles.button} href="/download">
              Download for macOS
            </Link>
            <Link className={styles.secondary} href="/integrations">
              Read the integration guides
            </Link>
          </div>
        </div>
      </section>
    </main>
  );
}
