// The metadata the root layout of each language exports.
import type { Metadata, Viewport } from "next";
import { SITE_NAME, SITE_TAGLINE } from "./config";
import { STRINGS, type Lang } from "./lang";

export function siteMetadata(lang: Lang): Metadata {
  return {
    title: { default: `${SITE_NAME}: ${SITE_TAGLINE}`, template: `%s · ${SITE_NAME}` },
    description: STRINGS[lang].description,
    robots: { index: true, follow: true },
  };
}

export const siteViewport: Viewport = {
  width: "device-width",
  initialScale: 1,
  themeColor: [
    { media: "(prefers-color-scheme: light)", color: "#f7f7fb" },
    { media: "(prefers-color-scheme: dark)", color: "#181825" },
  ],
};
