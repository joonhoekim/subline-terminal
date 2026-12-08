import Link from "next/link";
import CurrentIntoView from "./CurrentIntoView";
import { getDocs, getGroups } from "@/lib/docs";

function NavList({ current }: { current: string }) {
  const docs = getDocs();
  return (
    <>
      {getGroups().map((g) => (
        <div className="nav-group" key={g.id}>
          <h2 className="nav-group-title" lang="ko">
            {g.label}
          </h2>
          <ul>
            {docs
              .filter((d) => d.group === g.id)
              .map((d) => (
                <li key={d.route}>
                  <Link
                    href={d.route}
                    aria-current={d.route === current ? "page" : undefined}
                    title={d.navTitle === d.title ? undefined : d.title}
                    lang={d.lang}
                  >
                    {d.navTitle}
                  </Link>
                </li>
              ))}
          </ul>
        </div>
      ))}
    </>
  );
}

export default function DocsSidebar({ current }: { current: string }) {
  return (
    <aside className="docs-sidebar">
      {/* wide screens: always open; narrow screens: a disclosure */}
      <nav aria-label="Documents" className="docs-nav docs-nav-wide">
        <NavList current={current} />
      </nav>
      <details className="docs-nav-narrow">
        <summary>All documents</summary>
        <nav aria-label="Documents (menu)" className="docs-nav">
          <NavList current={current} />
        </nav>
      </details>
      <CurrentIntoView />
    </aside>
  );
}
