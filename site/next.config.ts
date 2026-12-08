import type { NextConfig } from "next";

// GitHub Pages serves a project site under /<repo>; the workflow passes the
// path from actions/configure-pages. Empty for local development.
const basePath = (process.env.PAGES_BASE_PATH ?? "").replace(/\/+$/, "");

const nextConfig: NextConfig = {
  output: "export",
  trailingSlash: true,
  basePath: basePath || undefined,
  assetPrefix: basePath || undefined,
  images: { unoptimized: true },
  env: { PAGES_BASE_PATH: basePath },
  poweredByHeader: false,
  // `next dev` would otherwise write instruction files for coding tools into the project.
  agentRules: false,
  experimental: {
    // Nor upgrade reminders into an AGENTS.md here.
    agentUpgrade: false,
    // Each language has a root layout of its own (app/(en)/, app/(ko)/ko/), so the page for an
    // address that is not there is a whole document: app/global-not-found.tsx.
    globalNotFound: true,
  },
};

export default nextConfig;
