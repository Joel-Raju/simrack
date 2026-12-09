const explicitUrl = process.env.NEXT_PUBLIC_SITE_URL?.replace(/\/$/, "");
const vercelUrl = process.env.VERCEL_PROJECT_PRODUCTION_URL;

const siteUrl =
  explicitUrl ?? (vercelUrl ? `https://${vercelUrl}` : "http://localhost:3000");

export const site = {
  name: "SimRack",
  title: "SimRack — Every simulator, one rack",
  description:
    "A free, MIT-licensed macOS app for creating, booting and controlling iOS Simulators and Android emulators from one native console.",
  url: siteUrl,
  github: "https://github.com/Joel-Raju/simrack",
} as const;
