# Hosting the site on Vercel

The marketing site lives in `apps/web` and is a static-first Next.js app. This
is the setup for the Vercel project and the production domain.

## Create the project

1. In Vercel, choose **Add New → Project** and import
   `Joel-Raju/simrack`.
2. Set **Root Directory** to `apps/web`.
3. Keep **Framework Preset** on **Next.js**.
4. Set **Install Command** to `pnpm install --frozen-lockfile`.
5. Set **Build Command** to `pnpm build`.
6. Select Node.js 24.x (22.x also satisfies Next 16).
7. Add these environment variables:

   | Name | Value | Required |
   |---|---|---|
   | `NEXT_PUBLIC_SITE_URL` | `https://<your-domain>` | Yes for production |
   | `GITHUB_TOKEN` | A read-only token for public repos | Optional |

   `GITHUB_TOKEN` only raises the GitHub API rate limit when the download page
   reads the latest release. The site falls back to GitHub’s releases page when
   the API is unavailable or no release exists.

Leave **Vercel Analytics** and **Speed Insights** off. The site has no
telemetry or analytics.

## Connect the domain

1. Open the project’s **Settings → Domains**.
2. Add the production domain and the `www` redirect if wanted.
3. Create the DNS records Vercel shows at your registrar.
4. Wait for the certificate and domain check to pass.
5. Set `NEXT_PUBLIC_SITE_URL` to the final `https://` origin.
6. Redeploy so canonical URLs, Open Graph URLs, `sitemap.xml` and `robots.txt`
   use the production origin.

Without `NEXT_PUBLIC_SITE_URL`, the build uses Vercel’s
`VERCEL_PROJECT_PRODUCTION_URL` when it exists and otherwise
`http://localhost:3000`.

## What the build does

- `/download` reads `https://api.github.com/repos/Joel-Raju/simrack/releases/latest`
  with a one-hour revalidation. It selects the universal or arm64 `.dmg`, links
  the checksum asset when present, and falls back to the releases page.
- `/sitemap.xml` and `/robots.txt` are generated from the route list and the
  production origin.
- `/download` emits `SoftwareApplication` JSON-LD.
- Canonical URLs and Open Graph tags come from each page’s metadata.

## Verify after deploy

```sh
curl -sf https://<your-domain>/ | head
curl -sf https://<your-domain>/download | grep -o 'SoftwareApplication'
curl -sf https://<your-domain>/sitemap.xml | head
curl -sf https://<your-domain>/robots.txt
```

Then run Lighthouse against the live home and download pages:

```sh
CHROME_PATH="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \
  pnpm -F @simrack/web lighthouse
```

The release publishing and Homebrew cask steps are in M9-04.
