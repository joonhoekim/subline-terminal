import Link from "next/link";
import { requireRoute } from "@/lib/docs";

export default function NotFound() {
  return (
    <main id="main" className="narrow-page">
      <h1>Page not found</h1>
      <p>
        That page does not exist (or moved). Try the <Link href={requireRoute("docs/guide.md")}>guide</Link> or the{" "}
        <Link href="/">home page</Link>.
      </p>
    </main>
  );
}
