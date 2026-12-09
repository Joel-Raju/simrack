import Faq from "@content/faq.mdx";

import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

export const metadata = pageMetadata({
  title: "FAQ",
  description:
    "Answers about iOS simulator limits, Accessibility rotation, telemetry, supported toolchains and the MIT license.",
  path: "/docs/faq",
});

export default function FaqPage() {
  return (
    <main id="main" className={styles.main}>
      <article className={styles.prose}>
        <Faq />
      </article>
    </main>
  );
}
