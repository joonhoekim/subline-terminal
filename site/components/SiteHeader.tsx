import Link from "next/link";
import Logo from "./Logo";
import ThemeToggle from "./ThemeToggle";
import { REPO_URL, SITE_NAME } from "@/lib/config";
import { requireRoute } from "@/lib/docs";

export default function SiteHeader() {
  return (
    <header className="site-header">
      <div className="site-header-inner">
        <Link href="/" className="brand">
          <Logo />
          <span>{SITE_NAME}</span>
        </Link>
        <ThemeToggle />
        <nav aria-label="Main" className="main-nav">
          <Link href={requireRoute("docs/install.md")}>Install</Link>
          <Link href={requireRoute("docs/guide.md")}>Guide</Link>
          <Link href={requireRoute("docs/design.md")}>Design</Link>
          <a href={REPO_URL}>GitHub</a>
        </nav>
      </div>
    </header>
  );
}
