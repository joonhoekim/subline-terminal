// The page for an address that is not there (404.html of the export), in English: it is
// outside both languages' layouts, so it is a whole document.
import type { Metadata } from "next";
import Link from "next/link";
import Frame from "@/components/Frame";
import SiteHeader from "@/components/SiteHeader";
import { SITE_NAME } from "@/lib/config";
import { docFor } from "@/lib/docs";
import { siteViewport } from "@/lib/meta";

export const metadata: Metadata = { title: `Page not found · ${SITE_NAME}` };
export const viewport = siteViewport;

export default function NotFound() {
  return (
    <Frame lang="en">
      <SiteHeader lang="en" />
      <main id="main" className="narrow-page">
        <h1>Page not found</h1>
        <p>
          That page does not exist (or moved). Try the <Link href={docFor("docs/guide.md", "en").route}>guide</Link> or
          the <Link href="/">home page</Link>.
        </p>
      </main>
    </Frame>
  );
}
