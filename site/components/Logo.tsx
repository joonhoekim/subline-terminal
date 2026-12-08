import fs from "node:fs";
import path from "node:path";

// The site's mark: a window with the list of sessions at its left (three sessions, each with its
// status) and a prompt at its right. Read at build time from app/icon.svg, which is also the favicon.
const MARK = fs
  .readFileSync(path.join(process.cwd(), "app/icon.svg"), "utf8")
  .replace(/<svg [^>]*>/, (tag) =>
    tag.replace(/\s(?:width|height)="\d+"/g, "").replace("<svg ", '<svg aria-hidden="true" focusable="false" '),
  );

export default function Logo({ size = 24 }: { size?: number }) {
  return (
    <span className="logo" style={{ width: size, height: size }} dangerouslySetInnerHTML={{ __html: MARK }} />
  );
}
