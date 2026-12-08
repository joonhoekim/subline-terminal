import Link from "next/link";
import { REPO_URL, withBase } from "@/lib/config";
import { docFor } from "@/lib/docs";
import { STRINGS, type Lang } from "@/lib/lang";

export default function SiteFooter({ lang }: { lang: Lang }) {
  const words = STRINGS[lang];
  return (
    <footer className="site-footer">
      <p>
        GPL-3.0-or-later · <Link href={docFor("NOTICE.md", lang).route}>{words.notices}</Link> ·{" "}
        <a href={withBase("/third-party-licenses.txt")}>{words.thirdParty}</a> · <a href={REPO_URL}>GitHub</a>
      </p>
    </footer>
  );
}
