export type Integration = {
  slug: string;
  name: string;
  tagline: string;
  description: string;
  steps: readonly string[];
  command: string;
  doc: string;
};

export const integrations: readonly Integration[] = [
  {
    slug: "react-native",
    name: "React Native and Expo",
    tagline: "Boot, then run or open.",
    description:
      "Boot a simulator or emulator with SimRack, then hand the device id to Expo or React Native. When Metro is already running, open Expo Go without rebuilding.",
    steps: [
      "Boot the target device with simrack boot --wait.",
      "Run npx expo run:ios --device <udid> or npx expo run:android --device <serial>.",
      "For a running Metro server, simrack expo open <device> opens the exp:// URL.",
    ],
    command: `simrack boot "iPhone 17 Pro" --wait
simrack expo open "iPhone 17 Pro"`,
    doc: "docs/integrations/expo-rn.md",
  },
  {
    slug: "flutter",
    name: "Flutter",
    tagline: "Resolve the device, attach the terminal.",
    description:
      "Flutter already lists booted devices. SimRack resolves the right simulator UDID or emulator serial and starts flutter run with the terminal attached for hot reload.",
    steps: [
      "Boot the device with SimRack.",
      "Run simrack flutter run <device> from the project root.",
      "Use r for hot reload, R for hot restart and q to quit.",
    ],
    command: `simrack boot "iPhone 17 Pro" --wait
simrack flutter run "iPhone 17 Pro"`,
    doc: "docs/integrations/flutter.md",
  },
  {
    slug: "kotlin-multiplatform",
    name: "Kotlin Multiplatform",
    tagline: "Boot from Gradle.",
    description:
      "The dev.simrack Gradle plugin adds simrackBootIos and simrackBootAndroid tasks, so a KMP run configuration can boot its device before Xcode or Gradle installs the app.",
    steps: [
      "Include the plugin as a composite build in settings.gradle.kts.",
      "Set simrack.iosDevice or simrack.androidDevice.",
      "Run ./gradlew simrackBootIos or ./gradlew simrackBootAndroid.",
    ],
    command: `./gradlew simrackBootIos
./gradlew simrackBootAndroid`,
    doc: "docs/integrations/kmp.md",
  },
];

export function findIntegration(slug: string): Integration | undefined {
  return integrations.find((integration) => integration.slug === slug);
}
