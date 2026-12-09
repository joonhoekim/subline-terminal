// The registry of Markdown files the site renders, and their routes.
//
// A document is a pair of files: `X.md` in English and `X.ko.md` in Korean. The English one
// has the route below, the Korean one the same route under /ko/:
//
//   docs/<path>.md                     -> /<path>/               (every file, picked up automatically:
//                                                                 /install/, /guide/, /design/, /design/panes/)
//   docs/<path>.ko.md                  -> /ko/<path>/
//   README.md                          -> /readme/               (/ is the landing page, app/(en)/page.tsx)
//   README.ko.md                       -> /ko/                   (the Korean front page)
//   AGENTS.md, AGENTS.ko.md            -> /agents/, /ko/agents/
//   NOTICE.md                          -> /notice/               (ROOT_PAGES below)
//   <dir>/README.md outside docs/      -> /repo/<dir>/           (every one, picked up automatically)
//   <dir>/<NAME>.md outside docs/      -> /repo/<dir>/<name>/
//   skills/**                          -> no page: links to it go to its GitHub page
//
// A document that has one language only is rendered once, at the route of the language it is
// in, and both navigations list it with its language marked. ONE_LANGUAGE names those that are
// so by rule; any other document without one of its sides is an incomplete pair, which
// scripts/check-export.mjs reports.
//
// Which files exist is asked of git (tracked files and new files that are not ignored), so a
// local checkout never publishes what the repository does not hold.
//
// The design documents (docs/design/*.md) are grouped and ordered by the map in the design
// document of the navigation's language (the "Design documents" section of docs/design.md, the
// "설계 문서" section of docs/design.ko.md: a bold line names a group, the links under it are its
// documents), so that map is the one list; the link text there is the navigation label.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { REPO_ROOT } from "./config";
import { STRINGS, otherLang, type Lang } from "./lang";

export interface DocEntry {
  /** repository-relative POSIX path, e.g. "docs/design/panes.ko.md" */
  file: string;
  /** language of the document's text, and of the frame of its page */
  lang: Lang;
  /** the pair's name: the path of its English file, e.g. "docs/design/panes.md" */
  key: string;
  /** route segments */
  slug: string[];
  /** site route without base path, always with a trailing slash */
  route: string;
  title: string;
}

export interface NavItem {
  doc: DocEntry;
  label: string;
  /** language of the label: the navigation's, or the document's when the label is its title */
  labelLang: Lang;
}

export interface NavGroup {
  id: string;
  label: string;
  items: NavItem[];
}

const DESIGN_MAP = "docs/design.md";
const DESIGN_MAP_HEADING: Record<Lang, string> = { en: "Design documents", ko: "설계 문서" };
const DESIGN_DIR = "docs/design/";

/** Groups before the design map's groups, and after them. */
const HEAD_GROUPS = ["use", "design"] as const;
const TAIL_GROUPS = ["design-unmapped", "dev", "more", "repo"] as const;

/** Root-level documents and their routes. */
const ROOT_PAGES: Record<string, string> = {
  "README.md": "readme",
  "AGENTS.md": "agents",
  "NOTICE.md": "notice",
};

/** First segment of every Korean route. README.ko.md is that route itself. */
const KO_PREFIX = "ko";

/** The one file of site/ that is a document. */
const SITE_README = "site/README.md";

/** The example harness's document. */
const HARNESS_README = "examples/harness/README.md";

/** The document of the examples for working with Orca. */
const ORCA_README = "examples/orca/README.md";

/** The skills the program installs for agents: program text in Markdown, not documents. */
const SKILLS_DIR = "skills/";

/** Documents that are written in one language only, by rule (AGENTS.md, "Writing documents"). */
const ONE_LANGUAGE = new Set<string>(["NOTICE.md", SITE_README, HARNESS_README, ORCA_README]);

/** First route segments a file of docs/ cannot take: the site's own files and the routes of files outside docs/. */
const RESERVED = new Set<string>([...Object.values(ROOT_PAGES), KO_PREFIX, "repo", "_repo", "_next", "pages.txt"]);

/** Group of a document outside docs/design/, and its place in that group. By the pair's name. */
const FIXED: [string, string][] = [
  ["docs/install.md", "use"],
  ["docs/guide.md", "use"],
  ["docs/prompt-themes.md", "use"],
  [HARNESS_README, "use"],
  [ORCA_README, "use"],
  [DESIGN_MAP, "design"],
  ["docs/architecture.md", "dev"],
  ["docs/testing.md", "dev"],
  ["docs/releasing.md", "dev"],
  ["docs/open-questions.md", "dev"],
  ["docs/roadmap.md", "dev"],
  ["README.md", "repo"],
  ["AGENTS.md", "repo"],
  ["NOTICE.md", "repo"],
  [SITE_README, "repo"],
];

/** Navigation labels where the document's title says too little or too much. By the pair's name. */
const NAV_TITLES: Record<string, Record<Lang, string>> = {
  [DESIGN_MAP]: { en: "Principles and map", ko: "원칙과 지도" },
  "README.md": { en: "README", ko: "README" },
  "AGENTS.md": { en: "AGENTS.md", ko: "AGENTS.md" },
};

/** Directories never searched for Markdown when git cannot be asked. */
const WALK_SKIP = new Set(["node_modules", "site", "target", "out", "local", "external"]);

const KO_FILE = /\.ko\.md$/i;

function langOf(file: string): Lang {
  return KO_FILE.test(file) ? "ko" : "en";
}

/** The English file's path of the pair a file belongs to. */
function keyOf(file: string): string {
  return file.replace(KO_FILE, ".md");
}

/** The path of a pair's file in a language. */
function fileOf(key: string, lang: Lang): string {
  return lang === "ko" ? key.replace(/\.md$/i, ".ko.md") : key;
}

function listMarkdown(): string[] {
  try {
    const out = execFileSync("git", ["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", "*.md"], {
      cwd: REPO_ROOT,
      encoding: "utf8",
      maxBuffer: 16 * 1024 * 1024,
      stdio: ["ignore", "pipe", "ignore"],
    });
    const files = out.split("\0").filter((f) => f && fs.existsSync(path.join(REPO_ROOT, f)));
    if (files.length) return files;
  } catch {
    /* not a git checkout: walk the tree */
  }
  const found: string[] = [];
  const walk = (dir: string, depth: number) => {
    if (depth > 8) return;
    for (const e of fs.readdirSync(path.join(REPO_ROOT, dir), { withFileTypes: true })) {
      if (e.name.startsWith(".") || WALK_SKIP.has(e.name) || e.name.startsWith("result")) continue;
      const rel = dir ? `${dir}/${e.name}` : e.name;
      if (e.isDirectory()) walk(rel, depth + 1);
      else if (e.name.toLowerCase().endsWith(".md")) found.push(rel);
    }
  };
  walk("", 0);
  if (fs.existsSync(path.join(REPO_ROOT, SITE_README))) found.push(SITE_README);
  return found;
}

function readTitle(file: string, fallback: string): string {
  const text = fs.readFileSync(path.join(REPO_ROOT, file), "utf8");
  const m = /^#[ \t]+(.+?)[ \t#]*$/m.exec(text);
  return m ? m[1].replace(/[`*_]/g, "").trim() : fallback;
}

interface DesignMap {
  /** the map's file, for messages */
  file: string;
  groups: { id: string; label: string }[];
  /** pair name -> group id, label (the link text), rank */
  docs: Map<string, { group: string; label: string; rank: number }>;
}

/**
 * Read the groups and the order of the design documents from the map in the design document of
 * `lang`; while that document is in the other language only, from the map there. The map also
 * lists documents outside docs/design/ (its last group); those are placed by FIXED, and a group
 * left without documents is not shown.
 */
function readDesignMap(lang: Lang, files: Set<string>): DesignMap {
  const mapLang = files.has(fileOf(DESIGN_MAP, lang)) ? lang : otherLang(lang);
  const file = fileOf(DESIGN_MAP, mapLang);
  if (!files.has(file)) throw new Error(`site: no ${DESIGN_MAP} in ${REPO_ROOT}; site/lib/docs.ts reads the navigation from it`);
  const heading = DESIGN_MAP_HEADING[mapLang];
  const lines = fs.readFileSync(path.join(REPO_ROOT, file), "utf8").split("\n");
  const start = lines.findIndex((l) => l.trim() === `## ${heading}`);
  if (start < 0) {
    throw new Error(`site: ${file} has no "## ${heading}" section; site/lib/docs.ts reads the navigation from it`);
  }
  const groups: DesignMap["groups"] = [];
  const docs: DesignMap["docs"] = new Map();
  for (let i = start + 1; i < lines.length && !/^##?\s/.test(lines[i]); i++) {
    const line = lines[i].trim();
    const bold = /^\*\*(.+?)\*\*$/.exec(line);
    if (bold) {
      groups.push({ id: `design-${groups.length + 1}`, label: bold[1].trim() });
      continue;
    }
    const item = /^[-*]\s+\[([^\]]+)\]\(([^)#\s]+\.md)(?:#[^)]*)?\)/.exec(line);
    if (!item) continue;
    if (groups.length === 0) {
      throw new Error(`site: ${file} lists ${item[2]} before the first bold group name of its map`);
    }
    const key = keyOf(path.posix.normalize(path.posix.join(path.posix.dirname(file), item[2])));
    if (!docs.has(key)) docs.set(key, { group: groups[groups.length - 1].id, label: item[1].trim(), rank: docs.size });
  }
  if (groups.length === 0 || ![...docs.keys()].some((k) => k.startsWith(DESIGN_DIR))) {
    throw new Error(`site: the "${heading}" section of ${file} lists no groups or no design documents`);
  }
  return { file, groups, docs };
}

/** A long "Subject — what the page says about it" title is shortened to its subject. */
function shortTitle(title: string): string {
  if (title.length <= 40) return title;
  const head = /^(.{3,40}?)(?::\s| — | - )/.exec(title);
  return head ? head[1] : title;
}

/** The route segments of a pair's English file; null for a file that is not a document. */
function slugOf(key: string): string[] | null {
  if ((key.startsWith("site/") && key !== SITE_README) || key.startsWith(SKILLS_DIR) || key.startsWith(".")) return null;
  const dir = path.posix.dirname(key);
  const base = path.posix.basename(key, path.posix.extname(key));
  const tail = base.toLowerCase() === "readme" ? [] : [base.toLowerCase()];
  if (dir === ".") return ROOT_PAGES[key] ? [ROOT_PAGES[key]] : null;
  if (key.startsWith("docs/")) {
    const sub = dir === "docs" ? [] : dir.slice("docs/".length).split("/");
    const slug = [...sub, ...tail];
    // docs/README.md would be "/", which is the landing page
    if (slug.length === 0 || RESERVED.has(slug[0])) {
      throw new Error(`site: ${key} has no route of its own (/ and /${slug[0] ?? ""}/ are taken); rename it`);
    }
    return slug;
  }
  return ["repo", ...dir.split("/"), ...tail];
}

interface Registry {
  docs: DocEntry[];
  byFile: Map<string, DocEntry>;
  nav: Record<Lang, NavGroup[]>;
}

let cache: Registry | null = null;

/** The navigation of one language: every pair once, as its document in `lang` or else in the other language. */
function buildNav(lang: Lang, byFile: Map<string, DocEntry>): NavGroup[] {
  const map = readDesignMap(lang, new Set(byFile.keys()));
  const fixed = new Map(FIXED);
  const words = STRINGS[lang].groups;
  const groups: NavGroup[] = [
    ...HEAD_GROUPS.map((id) => ({ id, label: words[id], items: [] })),
    ...map.groups.map((g) => ({ ...g, items: [] })),
    ...TAIL_GROUPS.map((id) => ({ id, label: words[id], items: [] })),
  ];
  const keys = new Set([...byFile.values()].map((d) => d.key));
  const placed: { group: string; rank: number; item: NavItem }[] = [];
  for (const key of keys) {
    const doc = byFile.get(fileOf(key, lang)) ?? byFile.get(fileOf(key, otherLang(lang)))!;
    const mapped = key.startsWith(DESIGN_DIR) ? map.docs.get(key) : undefined;
    const named = NAV_TITLES[key]?.[lang] ?? mapped?.label;
    let group: string;
    let rank: number;
    if (fixed.has(key)) {
      group = fixed.get(key)!;
      rank = FIXED.findIndex(([k]) => k === key);
    } else if (mapped) {
      group = mapped.group;
      rank = mapped.rank;
    } else if (key.startsWith(DESIGN_DIR)) {
      console.warn(`site: ${key} is not in the map of ${map.file}; listed under "${words["design-unmapped"]}"`);
      group = "design-unmapped";
      rank = 0;
    } else {
      group = key.startsWith("docs/") ? "more" : "repo";
      rank = FIXED.length;
    }
    placed.push({ group, rank, item: { doc, label: named ?? shortTitle(doc.title), labelLang: named ? lang : doc.lang } });
  }
  for (const key of map.docs.keys()) {
    if (!keys.has(key)) console.warn(`site: ${map.file} maps ${key}, which is not in the repository in either language`);
  }
  placed.sort((a, b) => a.rank - b.rank || (a.item.doc.key < b.item.doc.key ? -1 : a.item.doc.key > b.item.doc.key ? 1 : 0));
  for (const p of placed) groups.find((g) => g.id === p.group)!.items.push(p.item);
  return groups.filter((g) => g.items.length > 0);
}

function load(): Registry {
  if (cache && process.env.NODE_ENV === "production") return cache;
  const docs: DocEntry[] = [];
  for (const file of listMarkdown()) {
    const key = keyOf(file);
    const english = slugOf(key);
    if (!english) continue;
    const lang = langOf(file);
    // README.ko.md is the Korean front page, /ko/; every other Korean route is /ko/ + the English one
    const slug = lang === "en" ? english : key === "README.md" ? [KO_PREFIX] : [KO_PREFIX, ...english];
    const name = path.posix.basename(key, ".md");
    const title = readTitle(file, name.toLowerCase() === "readme" ? path.posix.dirname(key) : name);
    docs.push({ file, lang, key, slug, route: `/${slug.join("/")}/`, title });
  }
  if (!docs.some((d) => d.key === "README.md")) {
    throw new Error(`site: no README.md in ${REPO_ROOT} (REPO_ROOT must be the repository checkout)`);
  }

  const routes = new Map<string, string>();
  for (const d of docs) {
    const other = routes.get(d.route);
    if (other) throw new Error(`site: ${other} and ${d.file} both map to ${d.route}`);
    routes.set(d.route, d.file);
  }

  const byFile = new Map(docs.map((d) => [d.file, d]));
  cache = { docs, byFile, nav: { en: buildNav("en", byFile), ko: buildNav("ko", byFile) } };
  return cache;
}

/** All rendered documents. Re-read on every call in development. */
export function getDocs(): DocEntry[] {
  return load().docs;
}

/** The navigation of a language: the groups that hold a document, in order. */
export function getNav(lang: Lang): NavGroup[] {
  return load().nav[lang];
}

export function findDocBySlug(slug: string[]): DocEntry | undefined {
  const route = `/${slug.join("/")}/`;
  return getDocs().find((d) => d.route === route);
}

export function findDocByFile(file: string): DocEntry | undefined {
  return load().byFile.get(file);
}

/** The same document in the other language, when it is there. */
export function counterpart(entry: DocEntry): DocEntry | undefined {
  return findDocByFile(fileOf(entry.key, otherLang(entry.lang)));
}

/** The file a document's other language belongs in; null for a document that has one language by rule. */
export function counterpartFile(entry: DocEntry): string | null {
  return ONE_LANGUAGE.has(entry.key) ? null : fileOf(entry.key, otherLang(entry.lang));
}

/** A file that is not a document, whose pair has a document in the other language: that document. */
export function otherSideOf(file: string): DocEntry | undefined {
  if (!/\.md$/i.test(file) || findDocByFile(file)) return undefined;
  return findDocByFile(fileOf(keyOf(file), otherLang(langOf(file))));
}

/**
 * The document of a pair for a reader of `lang`: the one in that language, or else the one in
 * the other language. The site's own pages link with this; the build stops when the pair is gone.
 */
export function docFor(key: string, lang: Lang): DocEntry {
  const d = findDocByFile(fileOf(key, lang)) ?? findDocByFile(fileOf(key, otherLang(lang)));
  if (!d) throw new Error(`site: ${key} is linked from the site's own pages but is not in the repository (moved or renamed?)`);
  return d;
}

/** The front page of a language: the landing page, and the Korean README. */
export function frontPage(lang: Lang): string {
  return lang === "ko" && findDocByFile("README.ko.md") ? `/${KO_PREFIX}/` : "/";
}

export function readDocSource(entry: DocEntry): string {
  return fs.readFileSync(path.join(REPO_ROOT, entry.file), "utf8");
}

/** The documents before and after this one in the navigation of its language. */
export function neighbours(entry: DocEntry): { prev?: NavItem; next?: NavItem } {
  const items = getNav(entry.lang).flatMap((g) => g.items);
  const i = items.findIndex((it) => it.doc.file === entry.file);
  return { prev: i > 0 ? items[i - 1] : undefined, next: i >= 0 && i < items.length - 1 ? items[i + 1] : undefined };
}
