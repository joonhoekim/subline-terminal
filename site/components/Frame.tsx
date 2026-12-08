import SiteFooter from "./SiteFooter";
import { STRINGS, type Lang } from "@/lib/lang";
import "@/app/globals.css";

// Applies a saved light/dark choice before the first paint (no flash).
const themeScript = `try{var t=localStorage.getItem("theme");if(t==="light"||t==="dark")document.documentElement.dataset.theme=t}catch(e){}`;

/**
 * The document every page is in: the root layout of each language (app/(en)/, app/(ko)/ko/)
 * and the page for an address that is not there. A page puts its own SiteHeader first, since
 * the header's language switch goes to that page in the other language.
 */
export default function Frame({ lang, children }: { lang: Lang; children: React.ReactNode }) {
  return (
    <html lang={lang} data-scroll-behavior="smooth" suppressHydrationWarning>
      <head>
        <script dangerouslySetInnerHTML={{ __html: themeScript }} />
      </head>
      <body>
        <a href="#main" className="skip-link">
          {STRINGS[lang].skip}
        </a>
        {children}
        <SiteFooter lang={lang} />
      </body>
    </html>
  );
}
