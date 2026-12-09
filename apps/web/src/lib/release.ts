import { site } from "./site";

export type ReleaseAsset = {
  name: string;
  url: string;
  size: number;
  digest?: string;
};

export type LatestRelease = {
  tagName: string;
  name: string;
  publishedAt: string | null;
  htmlUrl: string;
  dmg: ReleaseAsset | null;
  checksums: ReleaseAsset | null;
  source: "github" | "fallback";
};

type GitHubAsset = {
  name: string;
  browser_download_url: string;
  size: number;
  digest?: string | null;
};

type GitHubRelease = {
  tag_name?: string;
  name?: string | null;
  published_at?: string | null;
  html_url?: string;
  assets?: GitHubAsset[];
};

const fallback: LatestRelease = {
  tagName: "pre-alpha",
  name: "SimRack pre-alpha",
  publishedAt: null,
  htmlUrl: `${site.github}/releases`,
  dmg: null,
  checksums: null,
  source: "fallback",
};

/**
 * Read the latest published GitHub release at build or revalidation time. The
 * download page must still render when the repo has no release, the API is
 * rate-limited, or the build machine is offline.
 */
export async function getLatestRelease(): Promise<LatestRelease> {
  const headers: Record<string, string> = {
    Accept: "application/vnd.github+json",
    "X-GitHub-Api-Version": "2022-11-28",
  };
  if (process.env.GITHUB_TOKEN) {
    headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  }

  try {
    const response = await fetch(
      "https://api.github.com/repos/Joel-Raju/simrack/releases/latest",
      { headers, next: { revalidate: 3600 } },
    );
    if (!response.ok) {
      return fallback;
    }
    const release = (await response.json()) as GitHubRelease;
    const assets = (release.assets ?? []).map((asset) => ({
      name: asset.name,
      url: asset.browser_download_url,
      size: asset.size,
      digest: asset.digest ?? undefined,
    }));
    const dmgs = assets.filter((asset) => asset.name.endsWith(".dmg"));
    const dmg =
      dmgs.find((asset) => /universal|arm64|aarch64/i.test(asset.name)) ?? dmgs[0] ?? null;
    const checksums =
      assets.find((asset) => /sha256|checksums?/i.test(asset.name)) ?? null;

    return {
      tagName: release.tag_name ?? "latest",
      name: release.name ?? release.tag_name ?? "SimRack",
      publishedAt: release.published_at ?? null,
      htmlUrl: release.html_url ?? fallback.htmlUrl,
      dmg,
      checksums,
      source: "github",
    };
  } catch {
    return fallback;
  }
}
