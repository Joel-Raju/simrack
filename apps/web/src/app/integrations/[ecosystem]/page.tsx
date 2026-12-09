import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import type { ComponentType } from "react";

import FlutterGuide from "@content/integrations/flutter.mdx";
import KotlinGuide from "@content/integrations/kotlin-multiplatform.mdx";
import ReactNativeGuide from "@content/integrations/react-native.mdx";
import { findIntegration, integrations } from "@/lib/integrations";
import { pageMetadata } from "@/lib/metadata";
import styles from "@/styles/content.module.css";

type PageProps = {
  params: Promise<{ ecosystem: string }>;
};

const guides: Record<string, ComponentType> = {
  "react-native": ReactNativeGuide,
  flutter: FlutterGuide,
  "kotlin-multiplatform": KotlinGuide,
};

export const dynamicParams = false;

export function generateStaticParams() {
  return integrations.map((integration) => ({ ecosystem: integration.slug }));
}

export async function generateMetadata({ params }: PageProps): Promise<Metadata> {
  const { ecosystem } = await params;
  const integration = findIntegration(ecosystem);
  if (!integration) {
    return {};
  }
  return pageMetadata({
    title: integration.name,
    description: integration.description,
    path: `/integrations/${integration.slug}`,
  });
}

export default async function IntegrationPage({ params }: PageProps) {
  const { ecosystem } = await params;
  const integration = findIntegration(ecosystem);
  if (!integration) {
    notFound();
  }

  const Guide = guides[integration.slug];

  return (
    <main id="main" className={styles.main}>
      <article className={styles.prose}>
        <p className={styles.meta}>Integration · {integration.tagline}</p>
        <h1>{integration.name}</h1>
        <p>{integration.description}</p>

        <h2>Boot and run</h2>
        <ol>
          {integration.steps.map((step) => (
            <li key={step}>{step}</li>
          ))}
        </ol>
        <pre className={styles.code}>
          <code>{integration.command}</code>
        </pre>

        <div className={styles.note}>
          <p>
            This guide is generated from <code>{integration.doc}</code>. It covers device ids,
            failure messages and platform limits.
          </p>
        </div>

        {Guide ? (
          <>
            <h2>Full guide</h2>
            <Guide />
          </>
        ) : null}

        <div className={styles.pageLinks}>
          <Link href="/docs">Back to the docs</Link>
          <Link href="/download">Build SimRack</Link>
        </div>
      </article>
    </main>
  );
}
