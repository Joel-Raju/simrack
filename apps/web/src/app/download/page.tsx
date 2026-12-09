import Link from "next/link";

import { PlatformNote } from "@/components/PlatformNote";
import { pageMetadata } from "@/lib/metadata";
import { getLatestRelease } from "@/lib/release";
import { site } from "@/lib/site";
import styles from "@/styles/content.module.css";

export const revalidate = 3600;

export const metadata = pageMetadata({
  title: "Download",
  description:
    "Download SimRack, the macOS device layer for React Native, Expo, Flutter and Kotlin Multiplatform.",
  path: "/download",
});

function formatBytes(bytes: number): string {
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  const megabytes = bytes / (1024 * 1024);
  if (megabytes >= 1024) {
    return `${(megabytes / 1024).toFixed(1)} GB`;
  }
  return `${Math.round(megabytes)} MB`;
}

function formatDate(value: string | null): string | null {
  if (!value) {
    return null;
  }
  return new Date(value).toLocaleDateString("en-US", {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

export default async function DownloadPage() {
  const release = await getLatestRelease();
  const version = release.source === "github" ? release.tagName : "pre-alpha";
  const published = formatDate(release.publishedAt);
  const downloadUrl = release.dmg?.url ?? release.htmlUrl;
  const downloadLabel = release.dmg
    ? `Download ${release.tagName} (.dmg)`
    : "Open GitHub releases";

  const structuredData = {
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    name: "SimRack",
    applicationCategory: "DeveloperApplication",
    operatingSystem: "macOS 13+",
    description: site.description,
    url: new URL("/download", site.url).toString(),
    downloadUrl,
    softwareVersion: release.source === "github" ? release.tagName : undefined,
    offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
    license: `${site.github}/blob/main/LICENSE`,
    sameAs: [site.github],
  };

  return (
    <main id="main" className={styles.main}>
      <script
        type="application/ld+json"
        dangerouslySetInnerHTML={{
          __html: JSON.stringify(structuredData).replace(/</g, "\\u003c"),
        }}
      />
      <article className={styles.prose}>
        <p className={styles.meta}>macOS 13 or newer · {version}</p>
        <h1>Download SimRack</h1>
        <PlatformNote />
        <p>
          SimRack is the device layer for React Native, Expo, Flutter and Kotlin Multiplatform. It
          pairs a native macOS console with the <code>simrack</code> CLI. Both target macOS 13 or
          newer.
        </p>

        <div className={styles.panel}>
          <div>
            <h2>macOS build</h2>
            {release.dmg ? (
              <p>
                {release.name}
                {published ? ` · ${published}` : ""} · {formatBytes(release.dmg.size)}
              </p>
            ) : (
              <p>
                There is no signed release yet. The first <code>.dmg</code> will appear here and
                on GitHub Releases.
              </p>
            )}
          </div>
          <a className={styles.button} href={downloadUrl}>
            {downloadLabel}
          </a>
        </div>

        <h2>Checksums</h2>
        {release.checksums ? (
          <p>
            <a href={release.checksums.url}>SHA-256 checksums</a> are published with the release.
          </p>
        ) : release.dmg?.digest ? (
          <p>
            SHA-256: <code>{release.dmg.digest.replace(/^sha256:/i, "")}</code>
          </p>
        ) : (
          <p>Checksums will be published with the first signed build.</p>
        )}

        <h2>Homebrew</h2>
        <pre className={styles.code}>
          <code>{`brew tap joel-raju/simrack
brew install --cask simrack`}</code>
        </pre>
        <p>The tap is published with the first signed release. Until then, build from source.</p>

        <h2>Build from source</h2>
        <p>You need Xcode, the Android SDK, Rust and <code>just</code>.</p>
        <pre className={styles.code}>
          <code>{`git clone ${site.github}.git
cd simrack
just run`}</code>
        </pre>

        <h2>Build the CLI</h2>
        <pre className={styles.code}>
          <code>{`cargo build -p simrack-cli
target/debug/simrack --help`}</code>
        </pre>

        <h2>Release notes</h2>
        <p>
          Follow the <Link href="/changelog">changelog</Link> or the{" "}
          <a href={release.htmlUrl}>GitHub releases page</a>. Signed and notarized builds land
          with the first public release.
        </p>
      </article>
    </main>
  );
}
