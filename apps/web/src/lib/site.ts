const explicitUrl = process.env.NEXT_PUBLIC_SITE_URL?.replace(/\/$/, "");
const vercelUrl = process.env.VERCEL_PROJECT_PRODUCTION_URL;

const siteUrl =
  explicitUrl ?? (vercelUrl ? `https://${vercelUrl}` : "http://localhost:3000");

export const site = {
  name: "SimRack",
  title: "SimRack — Boot once. Run your stack.",
  description:
    "The macOS device layer for React Native, Expo, Flutter and Kotlin Multiplatform. Create, boot and control iOS Simulators and Android emulators, then hand off to your toolchain.",
  url: siteUrl,
  github: "https://github.com/Joel-Raju/simrack",
} as const;
