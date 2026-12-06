# M8 — Website and docs (apps/web)
Outcome: a fast marketing site that looks like the product, plus docs. Can run any time after M2. Use `packages/design-tokens` output (`tokens.css`).

### M8-01 Next.js app and shell (P0)
**Details:** Next.js App Router, TypeScript `strict`, CSS Modules + `tokens.css` (no UI framework required), fonts self-hosted (`next/font/local`), light/dark via the token CSS (`prefers-color-scheme` + `data-theme`), pages: `/`, `/download`, `/docs`, `/integrations/[ecosystem]`, `/changelog` (placeholder), `/privacy` (states: no telemetry). Layout with header/footer, skip link, semantic landmarks. Metadata/OG per page.
**Gate (AUTO):** `pnpm turbo run lint typecheck build` ok · `pnpm -F web start` serves `/` (check with `curl -sf localhost:3000/ | head`) · Lighthouse CI (`@lhci/cli`) mobile: performance ≥ 90, accessibility ≥ 95, SEO ≥ 95.
**Commit:** `feat(web): next.js app shell`

### M8-02 Landing page and tactile hero demo (P0)
**Details:** hero "Every simulator, one rack." with a working demo built from the product's own controls in CSS/SVG/React (no heavy libs): a Key that really presses (80/120 ms), a Switch, a Slider, a mini device card with an LED that turns green on "Boot". Honors `prefers-reduced-motion`. Sections: lifecycle, controls, SDK downloads, integrations (RN/Expo, Flutter, KMP), "No telemetry", download call-to-action. Copy: plain, specific, no exclamation marks.
**Gate (AUTO + HUMAN):** build ok · `npx @axe-core/cli http://localhost:3000` reports no serious violations · Lighthouse thresholds as M8-01 · keyboard operable demo. **[HUMAN]** visual approval in both themes.
**Commit:** `feat(web): landing page with interactive hero`

### M8-03 Docs (P0)
**Details:** MDX docs under `/docs`: Getting started (install, first device), Environment check and troubleshooting, FAQ (why no iOS RAM controls, why Accessibility is optional), Keyboard shortcuts (generated from the shortcut map), CLI reference generated from clap (`cargo xtask docs` using `clap-markdown` or similar → `apps/web/content/cli.mdx`), integration guides copied from `docs/integrations/*.md`. CI check: regenerate docs and `git diff --exit-code`.
**Gate (AUTO):** `cargo xtask docs && git diff --exit-code` · link check (`lychee apps/web/content --offline`) clean · `pnpm turbo run build`.
**Commit:** `feat(web): docs and generated cli reference`

### M8-04 Download page and SEO (P0)
**Details:** fetch the latest GitHub release at build time (ISR revalidate 1 h; fall back to a static link), OS detection (macOS shown first, others "coming later"), Homebrew command, checksums when present. `sitemap.xml`, `robots.txt`, canonical URLs, JSON-LD `SoftwareApplication`. Privacy-friendly analytics only if the human chooses (default none). No Slint badge on the page; attribution lives in the app's About dialog (ADR 0001).
**Gate (AUTO + HUMAN):** build ok · Lighthouse thresholds · **[HUMAN]** connect hosting (Vercel/Cloudflare) and the domain; agent documents steps in `docs/release.md`.
**Commit:** `feat(web): download page and seo`
