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


Local CSR, key, `.cer` and `.p12` work belongs in `signing/`, which is
gitignored along with `*.p12`, `*.pem`, `*.key`, `*.cer` and
`*.certSigningRequest`. Never commit signing material or its base64 form.

## Desktop DMG workflow

`.github/workflows/desktop.yml` builds a universal app only for `v*` tags or
manual `workflow_dispatch` runs by the repository owner (see ADR 0007). It
uploads `SimRack-<version>.dmg` plus its SHA-256 file as an Actions artifact;
on a `v*` tag it also creates the GitHub Release and uploads both files, which
is what `/download` reads through the GitHub API.

The workflow signs with a Developer ID Application certificate and notarizes
with an App Store Connect API key when these repository secrets exist:

| Secret | Value |
|---|---|
| `APPLE_CERTIFICATE_P12_BASE64` | Base64 of a `.p12` containing the Developer ID Application certificate and private key |
| `APPLE_CERTIFICATE_PASSWORD` | Password for that `.p12` |
| `APPLE_API_KEY_P8_BASE64` | Base64 of the App Store Connect API key `AuthKey_<KEYID>.p8` |
| `APPLE_API_KEY_ID` | Key ID shown in App Store Connect |
| `APPLE_API_ISSUER` | Issuer ID shown in App Store Connect |

The legacy `APPLE_ID`, `APPLE_TEAM_ID` and `APPLE_APP_PASSWORD` secrets remain
supported as a fallback when the API key secrets are absent.

### Create the notarization API key

1. Open App Store Connect → **Users and Access → Integrations → App Store
   Connect API → Team Keys**.
2. Create a key named `SimRack Notarization` with Developer or Admin access.
3. Download the `.p8` immediately (Apple only offers it once) and save it as
   `signing/AuthKey_<KEYID>.p8`.
4. Copy the **Key ID** and **Issuer ID** from the same page.
5. Add the secrets:

   ```sh
   base64 -i signing/AuthKey_<KEYID>.p8 -o signing/AuthKey.p8.b64
   gh secret set APPLE_API_KEY_P8_BASE64 --repo Joel-Raju/simrack < signing/AuthKey.p8.b64
   gh secret set APPLE_API_KEY_ID --repo Joel-Raju/simrack --body "<KEYID>"
   gh secret set APPLE_API_ISSUER --repo Joel-Raju/simrack --body "<ISSUER_ID>"
   ```

For a local notarization check:

```sh
xcrun notarytool submit dist/SimRack-0.1.0.dmg \
  --key "signing/AuthKey_<KEYID>.p8" \
  --key-id "<KEYID>" \
  --issuer "<ISSUER_ID>" \
  --wait
xcrun stapler staple dist/SimRack-0.1.0.dmg
```

Without the certificate secrets, the DMG is still built and uploaded but is
unsigned. macOS Gatekeeper will block a downloaded unsigned app until the user
right-clicks it and chooses **Open**. Add the secrets before calling a release
"one-click installable".

The script signs the app with `apps/desktop/resources/SimRack.entitlements`
when a signing identity is present; the entitlement allows the Apple Events
used by rotation, the file picker and the terminal helper. After signing, check
it with:

```sh
codesign -d --entitlements :- dist/SimRack.app
```

The script bundles the MIT, Slint royalty-free, font OFL and Lucide ISC notices
under `SimRack.app/Contents/Resources/licenses/`. To test the packaging locally
without a release build for both architectures:

```sh
# Apple Silicon; use x86_64-apple-darwin on an Intel Mac
SIMRACK_ARCHS="aarch64-apple-darwin" scripts/release/macos.sh
open dist/SimRack.app
```


The Homebrew tap template and publishing steps live in
[`docs/homebrew.md`](homebrew.md).
