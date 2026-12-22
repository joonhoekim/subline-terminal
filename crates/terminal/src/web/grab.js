// Finds and describes one element for the viewer, which asks "aim", "pick" or "place" with a
// point of the viewport. Runs in a script world of its own: the page sees neither it nor what
// it keeps. A page can still shadow a property of a document or a form with a named element
// (<input name="attributes">), so the DOM is read through the prototypes' own accessors.
// The answer is JSON text. The viewer bounds and cleans every value again.
(function (op, x, y) {
  "use strict";
  const getter = (type, name) => {
    const get = Object.getOwnPropertyDescriptor(type.prototype, name).get;
    return (node) => get.call(node);
  };
  const method = (type, name) => {
    const call = type.prototype[name];
    return (node, ...args) => call.apply(node, args);
  };
  const parentOf = getter(Node, "parentNode");
  const rootOf = method(Node, "getRootNode");
  const kindOf = getter(Node, "nodeType");
  const documentOf = getter(Node, "ownerDocument");
  const connected = getter(Node, "isConnected");
  const nameOf = getter(Element, "localName");
  const attributesOf = getter(Element, "attributes");
  const attribute = method(Element, "getAttribute");
  const firstOf = getter(Element, "firstElementChild");
  const firstIn = getter(DocumentFragment, "firstElementChild");
  const nextOf = getter(Element, "nextElementSibling");
  const matches = method(Element, "matches");
  const walkerOf = method(Document, "createTreeWalker");
  const shadowOf = getter(Element, "shadowRoot");
  const hostOf = getter(ShadowRoot, "host");
  const boxOf = method(Element, "getBoundingClientRect");
  const windowOf = getter(Document, "defaultView");
  const titleOf = getter(Document, "title");
  const hitDocument = method(Document, "elementFromPoint");
  const hitShadow = method(ShadowRoot, "elementFromPoint");
  const allInDocument = method(Document, "querySelectorAll");
  const allInFragment = method(DocumentFragment, "querySelectorAll");
  const isShadow = (root) => kindOf(root) === 11;
  const isFrame = (el) => ["iframe", "frame"].includes(nameOf(el));
  // A symbol: a page's element with an id cannot stand in for it.
  const kept = (globalThis[Symbol.for("slt.grab")] ??= { el: null });

  const inside = (el) => {
    try {
      return getter(nameOf(el) === "iframe" ? HTMLIFrameElement : HTMLFrameElement, "contentDocument")(el);
    } catch {
      return null;
    }
  };
  const composedParent = (el) => {
    const parent = parentOf(el);
    if (!parent) return null;
    return kindOf(parent) === 1 ? parent : isShadow(parent) ? (hostOf(parent) ?? null) : null;
  };
  const styleOf = (el) => (windowOf(documentOf(el)) ?? window).getComputedStyle(el);

  // Where a frame's document lies in the top viewport: a point p of it is at p * by + at.
  // A frame scaled by a transform keeps its place, one turned by it is only near.
  const placeOf = (doc) => {
    if (doc === document) return { x: 0, y: 0, by: [1, 1], seen: [0, 0, innerWidth, innerHeight] };
    const frame = windowOf(doc)?.frameElement;
    if (!frame) return null;
    const outer = placeOf(documentOf(frame));
    if (!outer) return null;
    const box = boxOf(frame);
    const css = styleOf(frame);
    const px = (name) => parseFloat(css[name]) || 0;
    const wide = [box.width / (frame.offsetWidth || box.width || 1), box.height / (frame.offsetHeight || box.height || 1)];
    const left = box.left + (px("borderLeftWidth") + px("paddingLeft")) * wide[0];
    const top = box.top + (px("borderTopWidth") + px("paddingTop")) * wide[1];
    const right = box.right - (px("borderRightWidth") + px("paddingRight")) * wide[0];
    const bottom = box.bottom - (px("borderBottomWidth") + px("paddingBottom")) * wide[1];
    const at = (px, py) => [outer.x + px * outer.by[0], outer.y + py * outer.by[1]];
    const [x, y] = at(left, top);
    const [x1, y1] = at(right, bottom);
    const s = outer.seen;
    return {
      x,
      y,
      by: [outer.by[0] * wide[0], outer.by[1] * wide[1]],
      seen: [Math.max(s[0], x), Math.max(s[1], y), Math.min(s[2], x1), Math.min(s[3], y1)],
    };
  };
  const rectOf = (el) => {
    const place = placeOf(documentOf(el));
    if (!place) return null;
    const box = boxOf(el);
    const left = place.x + box.left * place.by[0];
    const top = place.y + box.top * place.by[1];
    const [w, h] = [box.width * place.by[0], box.height * place.by[1]];
    const s = place.seen;
    const [x0, y0] = [Math.max(left, s[0]), Math.max(top, s[1])];
    const [x1, y1] = [Math.min(left + w, s[2]), Math.min(top + h, s[3])];
    if (!(x1 > x0 && y1 > y0)) return null;
    return { box: [left, top, w, h], seen: [x0, y0, x1 - x0, y1 - y0], own: [box.width, box.height] };
  };

  // The element a click at the point would reach, through open shadow roots and the frames
  // whose document this one may read.
  const hit = () => {
    let root = document;
    let el = null;
    for (let depth = 0; depth < 64; depth++) {
      const place = placeOf(isShadow(root) ? documentOf(root) : root);
      if (!place) break;
      const [px, py] = [(x - place.x) / place.by[0], (y - place.y) / place.by[1]];
      const found = isShadow(root) ? hitShadow(root, px, py) : hitDocument(root, px, py);
      if (!found || found === el || rootOf(found) !== root) break;
      el = found;
      const next = shadowOf(el) ?? (isFrame(el) ? inside(el) : null);
      if (!next) break;
      root = next;
    }
    while (el && !rectOf(el)) el = composedParent(el);
    return el;
  };

  const stable = (name) => /^[a-zA-Z][\w-]{0,48}$/.test(name) && !/\d{4}|[0-9a-f]{7}|^(css|sc|jsx|svelte|radix|react|ember|headlessui)-|__[\w-]{5,}$|--$|^(hover|active|focus|open|selected)$/i.test(name);
  const classesOf = (el) => (attribute(el, "class") ?? "").split(/\s+/).filter(stable);
  const find = (root, selector) => {
    try {
      return isShadow(root) ? allInFragment(root, selector) : allInDocument(root, selector);
    } catch {
      return [];
    }
  };
  const quote = (value) => `"${value.replace(/["\\]/g, "\\$&")}"`;
  const nameable = (value) => value && value.length <= 80 && !/[\x00-\x1f\x7f]/.test(value);
  // What names an element by itself, the most lasting first.
  const names = (el) => {
    const tag = CSS.escape(nameOf(el));
    const out = [];
    const id = attribute(el, "id");
    if (id && stable(id)) out.push(`#${CSS.escape(id)}`);
    for (const name of ["data-testid", "data-test", "data-test-id", "data-cy", "data-qa"]) {
      const value = attribute(el, name);
      if (nameable(value)) out.push(`[${name}=${quote(value)}]`);
    }
    for (const name of ["name", "aria-label"]) {
      const value = attribute(el, name);
      if (nameable(value)) out.push(`${tag}[${name}=${quote(value)}]`);
    }
    return out;
  };
  const part = (el) => {
    const tag = CSS.escape(nameOf(el));
    const step = tag + classesOf(el).slice(0, 2).map((c) => `.${CSS.escape(c)}`).join("");
    const parent = parentOf(el);
    if (!parent || kindOf(parent) === 9) return step;
    const same = [];
    for (let n = isShadow(parent) ? firstIn(parent) : firstOf(parent), i = 0; n && i < 2000; n = nextOf(n), i++) if (nameOf(n) === nameOf(el)) same.push(n);
    return same.length > 1 && same.some((n) => n !== el && matches(n, step)) ? `${step}:nth-of-type(${same.indexOf(el) + 1})` : step;
  };
  const selectorIn = (el, root) => {
    const only = (selector) => {
      const found = find(root, selector);
      return found.length === 1 && found[0] === el;
    };
    let path = "";
    let counted = null;
    for (let at = el, depth = 0; at && kindOf(at) === 1 && depth < 24; at = parentOf(at), depth++) {
      const after = path && ` > ${path}`;
      for (const name of names(at)) if (only(name + after)) return name + after;
      path = part(at) + after;
      if (counted === null && only(path)) {
        // A place among siblings alone is lost with the next one added: it looks for a name above.
        if (!path.includes(":nth-of-type(")) return path;
        counted = path;
      }
    }
    return counted ?? path;
  };
  // One selector for each root on the way: a frame's or a host's, then the one inside it.
  const selectorsOf = (el) => {
    const out = [];
    for (let at = el; at && out.length < 16; ) {
      const root = rootOf(at);
      const shadow = isShadow(root);
      out.unshift({ in: shadow ? "shadow" : root === document ? "page" : "frame", selector: selectorIn(at, root) });
      at = shadow ? hostOf(root) : root === document ? null : (windowOf(root)?.frameElement ?? null);
    }
    return out;
  };

  const secret = /pass|secret|token|csrf|nonce|auth|credential|session|api-?key/i;
  const attributesIn = (el) => {
    const out = [];
    const type = (attribute(el, "type") ?? "").toLowerCase();
    const hides = ["password", "hidden"].includes(type) || /cc-|one-time|password/i.test(attribute(el, "autocomplete") ?? "") || secret.test(`${attribute(el, "name")} ${attribute(el, "id")}`);
    for (const { name, value } of Array.from(attributesOf(el)).slice(0, 60)) {
      if (/^on/i.test(name)) continue;
      const hidden = secret.test(name) || (["value", "content"].includes(name) && hides);
      out.push([name.slice(0, 80), hidden && value ? "…" : value.slice(0, 600)]);
    }
    return out;
  };
  const textIn = (el) => {
    let text = "";
    let steps = 0;
    const walk = walkerOf(documentOf(el), el, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, (n) =>
      kindOf(n) === 1 && ["script", "style", "noscript", "template", "textarea"].includes(nameOf(n)) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
    );
    if (nameOf(el) === "textarea") return "";
    while (text.length < 600 && steps++ < 4000 && walk.nextNode()) {
      if (kindOf(walk.currentNode) === 3) text += walk.currentNode.data.slice(0, 600);
      else text += " ";
    }
    return text;
  };

  const plain = new Set(["", "none", "normal", "auto", "static", "visible", "0px", "0s", "start", "rgba(0, 0, 0, 0)", "0px none rgb(0, 0, 0)"]);
  const styles = {
    any: ["display", "position", "z-index", "margin", "padding", "border", "border-radius", "box-shadow", "outline", "background-color", "background-image", "color", "opacity", "font-family", "font-size", "font-weight", "line-height", "letter-spacing", "text-align", "text-transform", "text-decoration-line", "white-space", "overflow", "transform", "cursor"],
    box: ["flex-direction", "flex-wrap", "justify-content", "align-items", "gap", "grid-template-columns", "grid-template-rows"],
    item: ["flex", "align-self", "grid-area"],
    placed: ["top", "right", "bottom", "left"],
  };
  const styleIn = (el) => {
    const css = styleOf(el);
    const parent = composedParent(el);
    const names = [...styles.any];
    if (/flex|grid/.test(css.display)) names.push(...styles.box);
    if (parent && /flex|grid/.test(styleOf(parent).display)) names.push(...styles.item);
    if (css.position !== "static") names.push(...styles.placed);
    const out = [];
    for (const name of names) {
      const value = css.getPropertyValue(name);
      const usual = plain.has(value) || (name === "opacity" && value === "1") || (name === "flex" && value === "0 1 auto") || (["border", "outline"].includes(name) && /^\S+ none/.test(value));
      if (!usual) out.push([name, value.slice(0, 400)]);
    }
    return out;
  };

  // Attributes that development builds and their inspectors write on elements.
  const sourceIn = (el) => {
    for (let at = el, steps = 0; at && steps < 6; at = composedParent(at), steps++) {
      const file = attribute(at, "data-astro-source-file");
      if (file) return { at: `${file}:${attribute(at, "data-astro-source-loc") ?? ""}`, steps };
      const path = attribute(at, "data-inspector-relative-path");
      if (path) return { at: [path, attribute(at, "data-inspector-line"), attribute(at, "data-inspector-column")].filter(Boolean).join(":"), steps };
      for (const name of ["data-insp-path", "data-v-inspector", "data-source-loc", "data-source"]) {
        const value = attribute(at, name);
        const found = value && /^([^\s:]+\.\w+(?::\d+){1,2})(?::[\w.-]*)?$/.exec(value);
        if (found) return { at: found[1], steps };
      }
    }
    return null;
  };

  const label = (el) => {
    const id = attribute(el, "id");
    return nameOf(el).slice(0, 60) + (id ? `#${id.slice(0, 60)}` : classesOf(el).slice(0, 2).map((c) => `.${c}`).join(""));
  };

  if (op === "aim" || (op === "pick" && !(kept.el && connected(kept.el) && rectOf(kept.el) && kept.x === x && kept.y === y))) {
    kept.el = hit();
    [kept.x, kept.y] = [x, y];
  }
  const el = op === "off" ? (kept.el = null) : kept.el;
  if (op === "element") return el;
  const rect = el && connected(el) ? rectOf(el) : null;
  if (!rect) return "null";
  if (op !== "pick") return JSON.stringify({ rect, label: label(el) });
  const doc = documentOf(el);
  return JSON.stringify({
    rect,
    label: label(el),
    url: location.href.slice(0, 4000),
    title: titleOf(document).slice(0, 400),
    frame: doc === document ? null : (windowOf(doc)?.location.href ?? "").slice(0, 4000),
    viewport: [innerWidth, innerHeight],
    scroll: [scrollX, scrollY],
    tag: nameOf(el),
    attributes: attributesIn(el),
    text: textIn(el),
    selectors: selectorsOf(el),
    style: styleIn(el),
    source: sourceIn(el),
  });
})
