import type { MetadataRoute } from "next";

import { integrations } from "@/lib/integrations";
import { site } from "@/lib/site";

const routes = [
  "/",
  "/download",
  "/docs",
  "/docs/getting-started",
  "/docs/environment",
  "/docs/faq",
  "/docs/shortcuts",
  "/docs/cli",
  "/integrations",
  "/changelog",
  "/privacy",
];

export default function sitemap(): MetadataRoute.Sitemap {
  const lastModified = new Date();
  const pages = [...routes, ...integrations.map((integration) => `/integrations/${integration.slug}`)];

  return pages.map((route) => ({
    url: new URL(route, site.url).toString(),
    lastModified,
    changeFrequency: route === "/" ? "weekly" : "monthly",
    priority: route === "/" ? 1 : 0.7,
  }));
}
