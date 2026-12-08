// Build-time configuration. Everything here is read while pages are rendered
// (server components / static export), never in the browser.
import path from "node:path";

/** The repository checkout the site is built from (site/ lives inside it). */
export const REPO_ROOT = process.env.REPO_ROOT
  ? path.resolve(process.env.REPO_ROOT)
  : path.resolve(process.cwd(), "..");

/** "/subline-terminal" on GitHub Pages, "" locally (see next.config.ts). */
export const BASE_PATH = (process.env.PAGES_BASE_PATH ?? "").replace(/\/+$/, "");

export const REPO_URL = (process.env.REPO_URL ?? "https://github.com/joonhoekim/subline-terminal").replace(
  /\/+$/,
  "",
);
export const REPO_BRANCH = process.env.REPO_BRANCH ?? "main";

export const SITE_NAME = "subline-terminal";
export const SITE_TAGLINE = "a terminal whose sessions outlive its windows";
export const SITE_DESCRIPTION =
  "subline-terminal is a terminal emulator for Linux (Wayland), macOS and Windows, written in Rust. A daemon owns " +
  "the sessions and a window only shows them, so a shell keeps running when its window is closed or the desktop " +
  "session restarts.";

/** Prefix a site-absolute path ("/guide/") with the base path, for raw HTML and <img>. */
export function withBase(p: string): string {
  return BASE_PATH + p;
}

/** GitHub URL of a repository path (file → blob, directory → tree). */
export function githubUrl(repoPath: string, isDir = false): string {
  const clean = repoPath.replace(/^\/+/, "").replace(/\/+$/, "");
  if (!clean) return REPO_URL;
  return `${REPO_URL}/${isDir ? "tree" : "blob"}/${REPO_BRANCH}/${clean.split("/").map(encodeURIComponent).join("/")}`;
}
