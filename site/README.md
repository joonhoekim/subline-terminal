# Project website

The website for this repository: a [Next.js](https://nextjs.org/) (App Router, TypeScript) site exported as static files
for GitHub Pages. Like the rest of the repository, the site code and the page text are GPL-3.0-or-later (see
[`LICENSE`](../LICENSE)).

**The Markdown in the repository is the only source.** Pages are rendered at build time; nothing is copied into `site/`:

| Source | Route |
|---|---|
| `docs/<path>.md`, every file, picked up automatically | `/<path>/`: `/install/`, `/guide/`, `/design/`, `/design/panes/` |
| `README.md` (English) | `/readme/` |
| `README.ko.md` | `/ko/` |
| `AGENTS.md`, `NOTICE.md` | `/agents/`, `/notice/` |
| `<dir>/README.md` and `<dir>/<NAME>.md` outside `docs/` | `/repo/<dir>/`, `/repo/<dir>/<name>/` |

The landing page `/` is written in [`app/page.tsx`](app/page.tsx) in English: what the program is, the screenshots of
`docs/figures/` with the ideas they show, the platforms, a short English version of the principles and of what the
program does not do from `docs/design.md`, and the documents to start with. Its text follows `README.md` and
`docs/design.md`; when those change, change the page too.

Which files exist is asked of git (tracked files and new files that are not ignored). Most documents are in Korean;
their pages say so (`lang="ko"`), and the site's own frame (header, footer, buttons) is English. The documents written
in English are listed in `ENGLISH` of [`lib/docs.ts`](lib/docs.ts).

[`lib/docs.ts`](lib/docs.ts) holds the routes, the navigation groups and their order. The design documents
(`docs/design/*.md`) are grouped and ordered by the map in `docs/design.md` (its `## 설계 문서` section: a bold line
names a group, the links under it are its documents, the link text is the label in the navigation), so a new design
document needs no change here: put it in that map. One missing from the map is still rendered, under a group of its
own, with a warning in the build. The build stops when the map's section is gone or holds no design documents. The
documents outside `docs/design/` are placed by `FIXED` in that file; a new one in `docs/` not named there is listed
under "그 밖의 문서".

Relative links between rendered files become site routes (anchors kept, GitHub-style heading ids, the title's
included); links to any other repository file go to its GitHub page. Images that Markdown references by relative path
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

`check` also verifies that links to repository files on GitHub name paths that exist. Other build-time variables:
`REPO_URL` (default `https://github.com/joonhoekim/subline-terminal`) and `REPO_BRANCH` (default `main`) for links to
files, `REPO_ROOT` (default: the parent of `site/`).

## Deploy

[`.github/workflows/pages.yml`](../.github/workflows/pages.yml) builds and checks `site/` on every push to `main` and on
pull requests that touch the documents or the site, and publishes `site/out` with the official Pages actions
(`configure-pages` supplies the base path) from `main` or by hand (Actions, "Website", Run workflow). It needs
Settings, Pages, Source: **GitHub Actions**; until Pages is enabled the workflow only builds and checks the site.
