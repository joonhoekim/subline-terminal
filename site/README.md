# Project website

The website for this repository: a [Next.js](https://nextjs.org/) (App Router, TypeScript) site exported as static files
for GitHub Pages. Like the rest of the repository, the site code and the page text are GPL-3.0-or-later (see
[`LICENSE`](../LICENSE)).

**The Markdown in the repository is the only source.** Pages are rendered at build time; nothing is copied into `site/`.

A document is a pair of files, `X.md` in English and `X.ko.md` in Korean. English is the site's default: the English
file has the route below, and the Korean file has the same route under `/ko/`.

| Source | English | Korean |
|---|---|---|
| `docs/<path>.md` and `.ko.md`, every file, picked up automatically | `/<path>/`: `/install/`, `/guide/`, `/design/`, `/design/panes/` | `/ko/<path>/`: `/ko/install/`, `/ko/design/panes/` |
| `README.md`, `README.ko.md` | `/readme/` | `/ko/`, the Korean front page |
| `AGENTS.md`, `AGENTS.ko.md` | `/agents/` | `/ko/agents/` |
| `NOTICE.md`, English only | `/notice/` | |
| `<dir>/README.md` and `<dir>/<NAME>.md` outside `docs/`; of `site/`, this file only (English only); `examples/harness/README.md` is in English only; of `skills/`, none (a skill is text for an agent, and a link to it goes to its GitHub page) | `/repo/<dir>/`, `/repo/<dir>/<name>/` | `/ko/repo/<dir>/`, `/ko/repo/<dir>/<name>/` |

The landing page `/` is written in [`app/(en)/page.tsx`](<app/(en)/page.tsx>) in English: what the program is, the
screenshots of `docs/figures/` with the ideas they show, the platforms, a short version of the principles and of what
the program does not do from `docs/design.md`, and the documents to start with. Its text follows `README.md` and
`docs/design.md`; when those change, change the page too. The Korean front page `/ko/` is `README.ko.md`.

Which files exist is asked of git (tracked files and new files that are not ignored).

## Languages

- A page says its language: `lang="ko"` under `/ko/`, `lang="en"` elsewhere. Each language has a root layout of its
  own (`app/(en)/`, `app/(ko)/ko/`).
- The site's own frame (header, footer, navigation, buttons) is in the language of the page. Its words are in
  [`lib/lang.ts`](lib/lang.ts).
- The switch in the header goes to the same document in the other language. With a heading's anchor in the address it
  goes to the heading at the same place there: the headings of a pair correspond one to one, in the same order. On the
  landing page and on a document in one language only, it goes to the other language's front page.
- A document in one language only is rendered once, at the route of its language. Both navigations list it, marked
  with its language, and its page says so in the other language. `ONE_LANGUAGE` in [`lib/docs.ts`](lib/docs.ts) names
  the documents that are so by rule. Any other document without one of its sides still builds, with links to the
  missing side going to the side that is there, and `check` fails, naming it.

## Navigation and links

[`lib/docs.ts`](lib/docs.ts) holds the routes, the navigation groups and their order. Each language's navigation reads
the design documents (`docs/design/*.md`) from the map in the design document of that language: the
`## Design documents` section of `docs/design.md`, the `## 설계 문서` section of `docs/design.ko.md`. A bold line names
a group, the links under it are its documents, the link text is the label in the navigation. So a new design document
needs no change here: put it in both maps. One missing from the map is still rendered, under a group of its own, with
a warning in the build. The build stops when the map's section is gone or holds no design documents. The documents
outside `docs/design/` are placed by `FIXED` in that file; a new one in `docs/` not named there is listed under
"Other documents".

Relative links between rendered files become site routes: a link to `X.md` goes to the English route, a link to
`X.ko.md` to the route under `/ko/`, so the line under a document's title that links to its other language goes to
that page. Anchors are kept, with GitHub-style heading ids (the title's included) in either language. Links to any
other repository file go to its GitHub page. Images that Markdown references by relative path
are copied to `public/_repo/` by `scripts/copy-doc-assets.mjs` before each build. `scripts/third-party-licenses.mjs`
writes `public/third-party-licenses.txt` (the license files of the site's production dependencies, linked from the
footer) before each build. The mark in the header and the favicon are the app's icon
(`tools/io.github.joonhoekim.SublineTerminal.svg`), which `scripts/copy-doc-assets.mjs` copies to `app/icon.svg`.

## Develop

Node.js 20.9 or newer (the workflow uses the current LTS), and the pnpm that `packageManager` in `package.json` names.
Where Node.js comes with corepack (up to 24), `corepack enable` provides that pnpm; without it, `npx pnpm@VERSION` in
place of `pnpm` runs it.

```sh
cd site
pnpm install
pnpm run dev        # http://localhost:3000; edits to the Markdown show on reload
pnpm run typecheck
```

## Build and check

```sh
PAGES_BASE_PATH=/subline-terminal pnpm run build    # static site in site/out/
PAGES_BASE_PATH=/subline-terminal pnpm run check    # every document has a page; links, anchors, images resolve
```

`check` also verifies that links to repository files on GitHub name paths that exist, that every page says its
language, and that every document is there in both languages (those in one language by rule aside), its two pages
linked to each other and with the same number of headings. Other build-time variables:
`REPO_URL` (default `https://github.com/joonhoekim/subline-terminal`) and `REPO_BRANCH` (default `main`) for links to
files, `REPO_ROOT` (default: the parent of `site/`).

## Deploy

[`.github/workflows/pages.yml`](../.github/workflows/pages.yml) builds and checks `site/` on every push to `main` and on
pull requests that touch the documents or the site, and publishes `site/out` with the official Pages actions
(`configure-pages` supplies the base path) from `main` or by hand (Actions, "Website", Run workflow). It needs
Settings, Pages, Source: **GitHub Actions**; until Pages is enabled the workflow only builds and checks the site.
