import Link from "next/link";
import DocsSidebar from "./DocsSidebar";
import SiteHeader, { type OtherLanguage } from "./SiteHeader";
import { TocAside, TocInline } from "./Toc";
import { githubUrl } from "@/lib/config";
import { counterpart, counterpartFile, neighbours, type DocEntry, type NavItem } from "@/lib/docs";
import { LANG_NAME_IN, STRINGS, otherLang, type Lang } from "@/lib/lang";
import { renderDoc } from "@/lib/markdown";

/**
 * Where the header's switch goes from a document: the same document in the other language, and
 * its headings by place (the two documents' headings correspond one to one, in the same order).
 */
async function otherLanguage(entry: DocEntry, headingIds: string[]): Promise<OtherLanguage | undefined> {
  const other = counterpart(entry);
  if (!other) return undefined;
  const theirs = (await renderDoc(other)).headingIds;
  if (theirs.length !== headingIds.length) {
    console.warn(`site: ${entry.file} has ${headingIds.length} headings and ${other.file} has ${theirs.length}; the language switch goes to the top of the page`);
    return { route: other.route };
  }
  return { route: other.route, anchors: Object.fromEntries(headingIds.map((id, i) => [id, theirs[i]])) };
}

function PagerLink({ item, lang, rel, dir }: { item: NavItem; lang: Lang; rel: "prev" | "next"; dir: string }) {
  return (
    <Link href={item.doc.route} className={`pager-${rel}`} rel={rel}>
      <span className="pager-dir">{dir}</span>
      <span className="pager-title" lang={item.labelLang === lang ? undefined : item.labelLang}>
        {item.label}
      </span>
    </Link>
  );
}

/** A document's page. Its frame (header, navigation, buttons) is in the document's language. */
export default async function DocPage({ entry }: { entry: DocEntry }) {
  const lang = entry.lang;
  const words = STRINGS[lang];
  const doc = await renderDoc(entry);
  const other = await otherLanguage(entry, doc.headingIds);
  const { prev, next } = neighbours(entry);
  // for a reader of the other language, in that language: there is no page to switch to
  const reader = otherLang(lang);
  const only = counterpartFile(entry) === null ? STRINGS[reader].onlyByRule : STRINGS[reader].onlyForNow;
  return (
    <>
      <SiteHeader lang={lang} other={other} />
      <div className="docs-layout">
        <DocsSidebar lang={lang} current={entry.route} />
        <main id="main" className="doc-main">
          <article className="doc">
            <p className="doc-path">
              <a href={githubUrl(entry.file)}>{entry.file}</a>
            </p>
            <h1 id={doc.titleId}>{doc.title}</h1>
            {!other && (
              <p className="doc-only" lang={reader}>
                {only(LANG_NAME_IN[reader][lang])}
              </p>
            )}
            <TocInline items={doc.toc} lang={lang} />
            <div className="prose" dangerouslySetInnerHTML={{ __html: doc.html }} />
            <nav className="pager" aria-label={words.pager}>
              {prev ? <PagerLink item={prev} lang={lang} rel="prev" dir={words.previous} /> : <span />}
              {next && <PagerLink item={next} lang={lang} rel="next" dir={words.next} />}
            </nav>
            <p className="doc-source">
              <a href={githubUrl(entry.file)}>{words.viewSource}</a>
            </p>
          </article>
        </main>
        <TocAside items={doc.toc} lang={lang} />
      </div>
    </>
  );
}
