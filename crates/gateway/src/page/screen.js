// A session's screen as rows of the page. What a program wrote is put in as text only.

const segments = globalThis.Intl?.Segmenter ? new Intl.Segmenter(undefined, { granularity: "grapheme" }) : null;
const characters = (text) => (segments ? Array.from(segments.segment(text), (s) => s.segment) : Array.from(text));

const colour = (c) => (c === undefined ? null : typeof c === "number" ? `var(--c${c})` : /^#[0-9a-f]{6}$/.test(c) ? c : null);
const emoji = /\p{Extended_Pictographic}|\p{Regional_Indicator}/u;
// Marks a phone's monospace font often lacks: another font's are kept to their cells.
const symbol = /[\u2000-\u2bff\ue000-\uf8ff]/;

function node(name, text) {
  const e = document.createElement(name);
  if (text) e.textContent = text;
  return e;
}

/** `n` cells of the terminal that hold `text`, however wide its glyphs are. */
function cells(n, text) {
  const e = node("span", text);
  e.className = n > 2 ? "cells" : "cells one";
  e.style.width = `${n}ch`;
  return e;
}

/** `text` put in `into`, each character as wide as the terminal has it. */
function put(into, text, wide) {
  if (wide ? !emoji.test(text) : !symbol.test(text)) {
    if (!wide) return into.append(text);
    const e = node("span", text);
    e.className = "wide";
    return into.append(e);
  }
  let plain = "";
  const all = characters(text);
  for (let i = 0; i < all.length; ) {
    let n = 1;
    while (all[i + n] === all[i]) n += 1;
    if (wide ? emoji.test(all[i]) : symbol.test(all[i])) {
      if (plain) put(into, plain, wide);
      plain = "";
      // A rule is one piece, cut at the page's side and not wrapped.
      if (!wide && n > 3) into.append(cells(n, all[i].repeat(n)));
      else for (let k = 0; k < n; k += 1) into.append(cells(wide ? 2 : 1, all[i]));
    } else plain += all[i].repeat(n);
    i += n;
  }
  if (plain) put(into, plain, wide);
}

function styled(run) {
  const link = typeof run.link === "string" && /^https?:\/\//i.test(run.link);
  const e = node(link ? "a" : "span");
  if (link) {
    e.href = run.link;
    e.target = "_blank";
    e.rel = "noopener noreferrer";
  }
  // As the terminal has it: bold text is the bright one of the first eight colours.
  let fg = colour(run.bold && typeof run.fg === "number" && run.fg < 8 ? run.fg + 8 : run.fg);
  let bg = colour(run.bg);
  if (run.inverse) [fg, bg] = [bg ?? "var(--bg)", fg ?? "var(--fg)"];
  if (run.dim) fg = `color-mix(in srgb, ${fg ?? "var(--fg)"} 50%, ${bg ?? "var(--bg)"})`;
  if (fg) e.style.color = fg;
  if (bg) e.style.backgroundColor = bg;
  if (run.bold) e.style.fontWeight = "700";
  if (run.italic) e.style.fontStyle = "italic";
  const lines = [run.underline && "underline", run.strike && "line-through"].filter(Boolean);
  if (lines.length) e.style.textDecoration = lines.join(" ");
  if (run.underline_color !== undefined) e.style.textDecorationColor = colour(run.underline_color) ?? "";
  if (run.picture) e.className = "picture";
  return e;
}

/** A row of the terminal; the cursor is on cell `cursor` of it, when it is on this row. */
function drawn(row, cursor) {
  const e = node("span");
  e.className = row.wrapped ? "row goes-on" : "row";
  let at = 0;
  for (const run of row.runs) {
    const width = run.wide ? 2 : 1;
    const all = cursor === null ? null : characters(run.text);
    const into = styled(run);
    if (all && cursor >= at && cursor < at + all.length * width) {
      const i = Math.floor((cursor - at) / width);
      put(into, all.slice(0, i).join(""), run.wide);
      const on = node("span");
      on.className = "cursor";
      put(on, all[i], run.wide);
      into.append(on);
      put(into, all.slice(i + 1).join(""), run.wide);
    } else put(into, run.text, run.wide);
    e.append(into);
    if (all) at += all.length * width;
  }
  if (cursor !== null && cursor >= at) {
    e.append(" ".repeat(cursor - at));
    const on = node("span", " ");
    on.className = "cursor";
    e.append(on);
  }
  return e;
}

export class Screen {
  #at;
  #rows = [];
  #cursor = null;
  /** Where the scroll was when last looked at. */
  #top = 0;
  /** The number, in all the session has, of the first row here. */
  first = 0;
  fullScreen = false;
  /** The newest row is kept in sight. */
  follows = true;

  constructor(at) {
    this.#at = at;
    at.addEventListener("scroll", () => this.#moved(), { passive: true });
  }

  /** Makes a wide character two cells of the font the browser has: how wide its own are
      differs with each. */
  fit() {
    const [narrow, wide] = ["0", "한"].map((c) => {
      const e = node("span", c.repeat(20));
      e.style.cssText = "position:absolute;visibility:hidden;white-space:pre";
      this.#at.append(e);
      const width = e.getBoundingClientRect().width / 20;
      e.remove();
      return width;
    });
    if (wide) this.#at.style.setProperty("--gap", `${(2 * narrow - wide) / parseFloat(getComputedStyle(this.#at).fontSize)}em`);
  }

  #moved() {
    this.follows = this.#fromEnd() < 24;
    this.#top = this.#at.scrollTop;
  }

  #fromEnd() {
    return this.#at.scrollHeight - this.#at.scrollTop - this.#at.clientHeight;
  }

  clear() {
    this.#at.replaceChildren();
    [this.#rows, this.#cursor, this.#top, this.first, this.follows, this.fullScreen] = [[], null, 0, 0, true, false];
  }

  /** The first row in sight and how far above the edge it begins: where the reader is. */
  #place() {
    const top = this.#at.getBoundingClientRect().top;
    const rows = this.#at.children;
    let [low, high] = [0, rows.length - 1];
    while (low < high) {
      const middle = (low + high) >> 1;
      if (rows[middle].getBoundingClientRect().bottom > top) high = middle;
      else low = middle + 1;
    }
    return rows[low] && { row: low, from: rows[low].getBoundingClientRect().top - top };
  }

  /** `change`, which moves or resizes rows, made with the reader kept where they are; it says
      how far the rows' numbers here moved. */
  keep(change) {
    // The event of a scroll comes a frame after it.
    if (this.#at.scrollTop < this.#top - 1) this.#moved();
    const place = this.follows ? null : this.#place();
    const moved = change() ?? 0;
    if (!place) return this.toEnd();
    const row = this.#at.children[Math.max(0, place.row + moved)];
    if (row) this.#at.scrollTop += row.getBoundingClientRect().top - this.#at.getBoundingClientRect().top - place.from;
  }

  toEnd() {
    this.#at.scrollTop = this.#at.scrollHeight;
    this.#top = this.#at.scrollTop;
    this.follows = true;
  }

  /** What the server says changed. */
  change(m) {
    const was = this.first;
    this.keep(() => {
      const at = this.#at;
      if (m.whole) this.#rows = [];
      if (m.whole) at.replaceChildren();
      this.#rows.splice(0, m.gone);
      for (let i = 0; i < m.gone; i += 1) at.firstChild?.remove();
      while (this.#rows.length > m.count) {
        this.#rows.pop();
        at.lastChild.remove();
      }
      const before = this.#cursor && !m.whole ? this.#cursor.row - m.gone : -1;
      this.#cursor = m.cursor;
      const fresh = new Map(m.rows);
      for (const row of [before, m.cursor?.row]) {
        if (row >= 0 && row < this.#rows.length && !fresh.has(row)) fresh.set(row, this.#rows[row]);
      }
      const added = document.createDocumentFragment();
      for (const [i, row] of [...fresh].sort((a, b) => a[0] - b[0])) {
        const e = drawn(row, m.cursor?.row === i ? m.cursor.col : null);
        if (i < this.#rows.length) at.children[i].replaceWith(e);
        else added.append(e);
        this.#rows[i] = row;
      }
      at.append(added);
      this.first = m.first;
      this.fullScreen = m.full_screen;
      return m.whole ? was - m.first : -m.gone;
    });
  }
}
