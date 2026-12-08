// pages.txt: one line per rendered document,
// "<route>\t<repository file>\t<language>\t<the file of its other language>". The last field is
// empty for a document that is in one language by rule. Read by scripts/check-export.mjs to see
// that every document became a page and which pairs lack a side.
import { counterpartFile, getDocs } from "@/lib/docs";

export const dynamic = "force-static";

export function GET() {
  const body = getDocs()
    .map((d) => `${d.route}\t${d.file}\t${d.lang}\t${counterpartFile(d) ?? ""}\n`)
    .join("");
  return new Response(body, { headers: { "content-type": "text/plain; charset=utf-8" } });
}
