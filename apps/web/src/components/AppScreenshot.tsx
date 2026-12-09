import Image from "next/image";

import styles from "./AppScreenshot.module.css";

type AppScreenshotProps = {
  name: "main" | "wizard" | "settings" | "env";
  alt: string;
  width: number;
  height: number;
  sizes: string;
};

/**
 * Show the real light or dark screenshot to match the site theme. Both files
 * are rendered so a theme switch is instant; CSS hides the inactive one.
 */
export function AppScreenshot({ name, alt, width, height, sizes }: AppScreenshotProps) {
  return (
    <span className={styles.frame}>
      <Image
        className={styles.light}
        src={`/screens/${name}-light.webp`}
        alt={alt}
        width={width}
        height={height}
        sizes={sizes}
      />
      <Image
        className={styles.dark}
        src={`/screens/${name}-dark.webp`}
        alt={alt}
        width={width}
        height={height}
        sizes={sizes}
      />
    </span>
  );
}
