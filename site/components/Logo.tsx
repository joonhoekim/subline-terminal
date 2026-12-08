import fs from "node:fs";
import path from "node:path";

// The site's mark: the app's icon. scripts/copy-doc-assets.mjs copies it from tools/ to app/icon.svg,
// which is also the favicon, before each build; it is read from there at build time.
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
