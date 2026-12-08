import { STRINGS, type Lang } from "@/lib/lang";
import type { TocItem } from "@/lib/markdown";

function List({ items }: { items: TocItem[] }) {
  return (
    <ul>
      {items.map((t) => (
        <li key={t.id} className={t.depth === 3 ? "toc-sub" : undefined}>
          <a href={`#${t.id}`}>{t.text}</a>
        </li>
      ))}
    </ul>
  );
}

export function TocAside({ items, lang }: { items: TocItem[]; lang: Lang }) {
  if (items.length < 2) return null;
  const words = STRINGS[lang];
  return (
    <aside className="toc-aside">
      <nav aria-label={words.onThisPage} className="toc">
        <h2 className="toc-title">{words.onThisPage}</h2>
        <List items={items} />
      </nav>
    </aside>
  );
}

export function TocInline({ items, lang }: { items: TocItem[]; lang: Lang }) {
  if (items.length < 2) return null;
  const words = STRINGS[lang];
  return (
    <details className="toc-inline">
      <summary>{words.onThisPage}</summary>
      <nav aria-label={words.onThisPageInline} className="toc">
        <List items={items.filter((t) => t.depth === 2)} />
      </nav>
    </details>
  );
}
