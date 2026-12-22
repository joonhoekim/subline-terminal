// Text of others where it is judged by what it says: nothing in it is left unseen.

import { words } from "./words.js";

/* Characters that show nothing, turn the direction of the text, or look like a space and are
   none; marks piled up over their neighbours; and a gap that could push the rest out of sight. */
const HIDDEN = /[ \t\n]{40,}|(?![ \t\n])([\p{Cc}\p{Cf}\p{Cn}\p{Co}\p{Cs}\p{Z}\p{Default_Ignorable_Code_Point}\u2800])\1*|\p{M}{4,}/gu;
/** Past this many the marks are plain text, as a page takes long to lay out more elements. */
const MOST_MARKS = 2000;

function named(found, one) {
  if (!one && /^[ \t\n]/.test(found)) return words.blank(found.length, found.split("\n").length - 1);
  const all = Array.from(found);
  const code = (c) => `U+${c.codePointAt(0).toString(16).toUpperCase().padStart(4, "0")}`;
  return one ? code(one) + (all.length > 1 ? ` ×${all.length}` : "") : `${code(all[0])}… ×${all.length}`;
}

/** Puts `text` in `into`, with what would not be seen written out. */
export function put(into, text) {
  const parts = [];
  let marks = 0;
  let from = 0;
  for (const m of text.matchAll(HIDDEN)) {
    parts.push(text.slice(from, m.index), [named(m[0], m[1])]);
    from = m.index + m[0].length;
    marks += 1;
  }
  parts.push(text.slice(from));
  if (marks > MOST_MARKS) {
    into.replaceChildren(parts.map((p) => (typeof p === "string" ? p : `⟨${p[0]}⟩`)).join(""));
    return into;
  }
  into.replaceChildren(
    ...parts.filter(Boolean).map((p) => {
      if (typeof p === "string") return p;
      const e = document.createElement("span");
      e.className = "unseen-char";
      e.textContent = p[0];
      return e;
    }),
  );
  return into;
}
