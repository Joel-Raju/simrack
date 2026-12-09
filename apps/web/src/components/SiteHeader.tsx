import Image from "next/image";
import Link from "next/link";

import { ThemeToggle } from "./ThemeToggle";
import styles from "./SiteHeader.module.css";

const links = [
  { href: "/download", label: "Download" },
  { href: "/docs", label: "Docs" },
  { href: "/integrations", label: "Integrations" },
  { href: "/changelog", label: "Changelog" },
  { href: "/privacy", label: "Privacy" },
];

export function SiteHeader() {
  return (
    <header className={styles.header}>
      <a className="skip-link" href="#main">
        Skip to content
      </a>
      <div className={styles.inner}>
        <Link className={styles.brand} href="/" aria-label="SimRack home">
          <Image src="/icon-512.png" alt="" width={32} height={32} sizes="32px" />
          <span>SimRack</span>
        </Link>
        <nav className={styles.nav} aria-label="Primary">
          {links.map((link) => (
            <Link className={styles.link} href={link.href} key={link.href}>
              {link.label}
            </Link>
          ))}
        </nav>
        <ThemeToggle />
      </div>
    </header>
  );
}
