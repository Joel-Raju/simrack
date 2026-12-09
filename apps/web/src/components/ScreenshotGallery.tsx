import { AppScreenshot } from "./AppScreenshot";
import styles from "./ScreenshotGallery.module.css";

export function ScreenshotGallery() {
  return (
    <section className={styles.section} aria-labelledby="screens">
      <div className={styles.header}>
        <h2 id="screens">The real console</h2>
        <p>Actual screenshots from the macOS app. The gallery follows your light or dark theme.</p>
      </div>
      <figure className={styles.wide}>
        <AppScreenshot
          name="main"
          alt="SimRack main window with two Android emulators, lifecycle keys, resources and appearance controls."
          width={2000}
          height={1378}
          sizes="(max-width: 1120px) 100vw, 1120px"
        />
        <figcaption>Main console · Android resources and appearance</figcaption>
      </figure>
      <div className={styles.row}>
        <figure className={styles.shot}>
          <AppScreenshot
            name="wizard"
            alt="SimRack new device wizard on the review step with the device name, runtime and size."
            width={1200}
            height={827}
            sizes="(max-width: 840px) 100vw, 360px"
          />
          <figcaption>New device · review</figcaption>
        </figure>
        <figure className={styles.shot}>
          <AppScreenshot
            name="settings"
            alt="SimRack settings showing general preferences and launch options."
            width={1200}
            height={827}
            sizes="(max-width: 840px) 100vw, 360px"
          />
          <figcaption>Settings · General</figcaption>
        </figure>
        <figure className={styles.shot}>
          <AppScreenshot
            name="env"
            alt="SimRack environment check listing Xcode, Android SDK and JDK status."
            width={1200}
            height={827}
            sizes="(max-width: 840px) 100vw, 360px"
          />
          <figcaption>Environment check</figcaption>
        </figure>
      </div>
    </section>
  );
}
