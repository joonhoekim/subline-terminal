import Link from "next/link";
import { REPO_URL, withBase } from "@/lib/config";
import { requireRoute } from "@/lib/docs";

export default function SiteFooter() {
  return (
    <footer className="site-footer">
      <p>
        GPL-3.0-or-later · <Link href={requireRoute("NOTICE.md")}>License and notices</Link> ·{" "}
        <a href={withBase("/third-party-licenses.txt")}>Third-party licenses</a> · <a href={REPO_URL}>GitHub</a>
      </p>
    </footer>
  );
}
