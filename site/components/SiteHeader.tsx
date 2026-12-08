import Link from "next/link";
import LanguageSwitch from "./LanguageSwitch";
import Logo from "./Logo";
import ThemeToggle from "./ThemeToggle";
import { REPO_URL, SITE_NAME, withBase } from "@/lib/config";
import { docFor, frontPage } from "@/lib/docs";
import { LANG_NAME, STRINGS, otherLang, type Lang } from "@/lib/lang";

/** Where the language switch of a page goes: the same page in the other language. */
export interface OtherLanguage {
  /** site route without base path */
  route: string;
  /** this page's heading ids -> the ids of the same headings there */
  anchors?: Record<string, string>;
}

/**
 * The header, in the language of the page. Without `other` (a page that is in one language
 * only) the switch goes to the front page of the other language.
 */
export default function SiteHeader({ lang, other }: { lang: Lang; other?: OtherLanguage }) {
  const words = STRINGS[lang];
  const to = otherLang(lang);
  return (
    <header className="site-header">
      <div className="site-header-inner">
        <Link href={frontPage(lang)} className="brand">
          <Logo />
          <span>{SITE_NAME}</span>
        </Link>
        <LanguageSwitch
          href={withBase(other?.route ?? frontPage(to))}
          lang={to}
          label={LANG_NAME[to]}
          title={STRINGS[to].switchTo}
          anchors={other?.anchors}
        />
        <ThemeToggle lang={lang} />
        <nav aria-label={words.mainNav} className="main-nav">
          <Link href={docFor("docs/install.md", lang).route}>{words.install}</Link>
          <Link href={docFor("docs/guide.md", lang).route}>{words.guide}</Link>
          <Link href={docFor("docs/design.md", lang).route}>{words.design}</Link>
          <a href={REPO_URL}>GitHub</a>
        </nav>
      </div>
    </header>
  );
}
