import type { Metadata } from "next";

import { site } from "./site";

type PageMetadataInput = {
  title: string;
  description: string;
  path: string;
  socialTitle?: string;
};

/** Shared title, canonical URL and Open Graph tags for every page. */
export function pageMetadata({
  title,
  description,
  path,
  socialTitle: explicitSocialTitle,
}: PageMetadataInput): Metadata {
  const url = new URL(path, site.url).toString();
  const socialTitle = explicitSocialTitle ?? `${title} · ${site.name}`;
  const image = new URL("/icon-512.png", site.url).toString();

  return {
    title,
    description,
    alternates: { canonical: url },
    openGraph: {
      type: "website",
      siteName: site.name,
      url,
      title: socialTitle,
      description,
      images: [{ url: image, width: 512, height: 512, alt: "SimRack app icon" }],
    },
    twitter: {
      card: "summary",
      title: socialTitle,
      description,
      images: [image],
    },
  };
}
