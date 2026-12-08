import Link from "next/link";
import CurrentIntoView from "./CurrentIntoView";
import { getNav } from "@/lib/docs";
import { LANG_NAME, STRINGS, type Lang } from "@/lib/lang";

function NavList({ lang, current }: { lang: Lang; current: string }) {
  return (
    <>
      {getNav(lang).map((g) => (
        <div className="nav-group" key={g.id}>
          <h2 className="nav-group-title">{g.label}</h2>
          <ul>
            {g.items.map(({ doc, label, labelLang }) => (
              <li key={doc.route}>
                <Link
                  href={doc.route}
                  aria-current={doc.route === current ? "page" : undefined}
                  title={label === doc.title ? undefined : doc.title}
                  hrefLang={doc.lang === lang ? undefined : doc.lang}
                >
                  <span lang={labelLang === lang ? undefined : labelLang}>{label}</span>
                  {doc.lang !== lang && (
                    <span className="nav-lang" lang={doc.lang}>
                      {LANG_NAME[doc.lang]}
                    </span>
                  )}
                </Link>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </>
  );
}

/** The list of documents in the navigation of `lang`. A document that is in the other language only is marked with it. */
export default function DocsSidebar({ lang, current }: { lang: Lang; current: string }) {
  const words = STRINGS[lang];
  return (
    <aside className="docs-sidebar">
      {/* wide screens: always open; narrow screens: a disclosure */}
      <nav aria-label={words.documents} className="docs-nav docs-nav-wide">
        <NavList lang={lang} current={current} />
      </nav>
      <details className="docs-nav-narrow">
        <summary>{words.allDocuments}</summary>
        <nav aria-label={words.documentsMenu} className="docs-nav">
          <NavList lang={lang} current={current} />
        </nav>
      </details>
      <CurrentIntoView />
    </aside>
  );
}
