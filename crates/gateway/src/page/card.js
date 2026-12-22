// The card above the reply field: what an agent asks permission for, or asks the user, and the
// answer to it. All text of the agent is in the part that scrolls; the title and the buttons
// have words of this page alone.

import { put } from "./visible.js";
import { words } from "./words.js";

const $ = (id) => document.getElementById(id);
/** A button that acts takes a tap once it stood in its place this long, a tap that began before
    not either: one meant for what was there before, as the second of a double tap, does nothing. */
const STANDS_MS = 700;

const make = (name, className, text) => {
  const e = document.createElement(name);
  if (className) e.className = className;
  if (text) e.textContent = text;
  return e;
};
const theirs = (name, className, text) => put(make(name, className), text);
const lines = (text) => text.split("\n").length;

export class Card {
  #ask = null;
  #key = "";
  #step = "main";
  /** The end of the request was in sight, so all of it was. */
  #read = false;
  /** And the end of its lasting choices. */
  #choicesSeen = false;
  #stands = false;
  /** Since when. */
  #stood = 0;
  /** When the finger of the tap on its way came down; 0 when it is of none, but of a key. */
  #pressed = 0;
  #timer = 0;
  #busy = false;
  #may = false;
  #answer;
  #resized;

  /** `answer` sends an answer to a request; `resized` is given each change that makes the card
      higher or lower. */
  constructor(answer, resized) {
    this.#answer = answer;
    this.#resized = resized;
    $("ask-body").addEventListener("scroll", () => this.#look(), { passive: true });
    new ResizeObserver(() => this.#look()).observe($("ask-body"));
    $("ask-fold").addEventListener("click", () => this.#fold(!$("ask").classList.contains("folded")));
    $("ask-deny").addEventListener("click", () => this.#go("deny"));
    $("ask-always").addEventListener("click", () => this.#go("always"));
    $("ask-back").addEventListener("click", () => this.#go("main"));
    $("ask-do").addEventListener("click", () => {
      if (!this.#pressed || this.#pressed >= this.#stood) void this.#send();
    });
    // Anywhere, as the finger may have come down on what the card then covered.
    document.addEventListener("pointerdown", () => (this.#pressed = performance.now()), true);
    for (const end of ["click", "pointercancel", "keydown"]) document.addEventListener(end, () => (this.#pressed = 0));
    // What is under the card, and the room there is, move it.
    const moved = new ResizeObserver(() => this.#stand());
    for (const id of ["session", "reply"]) moved.observe($(id));
    $("ask-body").addEventListener("input", () => this.#update());
    // A press on a button leaves the keyboard up, or the button would move away under it.
    for (const press of ["pointerdown", "mousedown"]) {
      $("ask").addEventListener(press, (e) => {
        if (e.target.closest("button") && document.activeElement?.matches("#ask textarea")) e.preventDefault();
      });
    }
  }

  /** The card takes the place of the reply field: something is written in it. */
  get writes() {
    return this.#ask !== null && !$("ask").classList.contains("folded") && this.#may && (this.#step === "deny" || this.#ask.questions.length > 0);
  }

  get shown() {
    return this.#ask;
  }

  /** Shows `ask` (none: no card), which is one of `count`; this device may answer it or not. */
  show(ask, count, may) {
    const key = ask ? `${ask.id} ${ask.digest} ${may}` : "";
    if (ask) $("ask-title").textContent = count > 1 ? words.asksOf(count) : words.asks;
    if (key === this.#key) return;
    this.#key = key;
    this.#resized(() => {
      this.#ask = ask;
      this.#may = may;
      this.#busy = false;
      this.#read = false;
      this.trouble(null);
      $("ask-why").value = "";
      $("ask").hidden = !ask;
      $("ask").classList.remove("folded");
      $("ask-fold").setAttribute("aria-expanded", "true");
      $("ask-body").replaceChildren();
      if (ask) this.#lay("main");
    });
  }

  trouble(text) {
    $("ask-trouble").hidden = !text;
    put($("ask-trouble"), text ?? "");
  }

  #fold(folded) {
    this.#resized(() => {
      $("ask").classList.toggle("folded", folded);
      $("ask-fold").setAttribute("aria-expanded", String(!folded));
      this.#stand();
    });
  }

  #go(step) {
    if (this.#busy) return;
    this.#resized(() => this.#lay(step));
    if (step === "deny") $("ask-why").focus();
  }

  #lay(step) {
    const ask = this.#ask;
    const was = this.#step;
    this.#step = step;
    const body = $("ask-body");
    if (step === "always") body.replaceChildren(...this.#lasting(ask));
    else if (!body.hasChildNodes() || was === "always") body.replaceChildren(...this.#request(ask));
    body.scrollTop = 0;
    const question = ask.questions.length > 0;
    $("ask-deny").hidden = !this.#may || step !== "main";
    $("ask-always").hidden = !this.#may || step !== "main" || ask.always.length === 0 || question || ask.covered;
    $("ask-back").hidden = !this.#may || step === "main";
    $("ask-why").hidden = step !== "deny";
    $("ask-do").hidden = !this.#may || (ask.covered && step !== "deny");
    $("ask-do").textContent = step === "deny" ? words.deny : step === "always" ? words.allowAlways : question ? words.sendAnswer : words.allow;
    $("ask-do").classList.toggle("refuses", step === "deny");
    $("ask-only").hidden = this.#may && !ask.covered;
    $("ask-only").textContent = this.#may ? words.askCovered : words.askReads;
    // The choices have an end of their own to be seen.
    if (step === "always") this.#choicesSeen = false;
    this.#stand();
    this.#look();
  }

  #request(ask) {
    const who = make("p", "ask-who");
    who.append(theirs("b", "", ask.agent), ` ${ask.questions.length ? words.asksYou : words.wantsTool} `);
    if (!ask.questions.length) who.append(theirs("b", "", ask.tool));
    const fields = ask.fields.map((f) => this.#field(f));
    if (ask.cwd) fields.unshift(this.#folder(ask.cwd));
    if (!ask.questions.length) return [who, ...fields];
    const all = make("details", "ask-all");
    all.append(make("summary", "", words.askAll), ...fields);
    return [who, ...ask.questions.map((q, i) => this.#question(q, i)), all];
  }

  #folder(path) {
    const e = make("p", "ask-in", `${words.inFolder} `);
    e.append(theirs("span", "", path));
    return e;
  }

  #field({ name, text, json }) {
    const e = make("div", "ask-field");
    if (/(^|\.)old_?string$/i.test(name)) e.classList.add("minus");
    if (/(^|\.)new_?string$/i.test(name)) e.classList.add("plus");
    const top = make("p", "ask-name");
    if (name) top.append(theirs("span", "", name));
    // How much there is, where it does not all show at once.
    if (text.length > 400 || lines(text) > 8) top.append(make("span", "ask-size", words.size(lines(text), text.length)));
    if (top.hasChildNodes()) e.append(top);
    e.append(text ? theirs("pre", json ? "json" : "", text) : make("p", "ask-empty", words.empty));
    return e;
  }

  #question(q, i) {
    const e = make("fieldset", "ask-question");
    const legend = make("legend");
    if (q.header) legend.append(theirs("span", "ask-header", q.header), " ");
    legend.append(theirs("span", "", q.question));
    e.append(legend);
    if (q.several) e.append(make("p", "ask-several", words.several));
    const option = (value, label, description) => {
      const line = make("label", "ask-option");
      const input = make("input");
      input.type = q.several ? "checkbox" : "radio";
      input.name = `q${i}`;
      input.value = value;
      input.disabled = !this.#may;
      const text = make("span");
      text.append(label);
      if (description) text.append(theirs("small", "", description));
      line.append(input, text);
      e.append(line);
      return input;
    };
    q.options.forEach((o, n) => option(String(n), theirs("span", "", o.label), o.description));
    if (q.other && this.#may) {
      const other = q.options.length ? option("other", make("span", "ask-own", words.other)) : null;
      const box = make("textarea");
      box.rows = 1;
      box.setAttribute("aria-label", words.other);
      box.placeholder = words.otherHint;
      box.addEventListener("input", () => {
        if (other) other.checked = box.value.trim() !== "" || (!q.several && other.checked);
      });
      e.append(box);
    }
    return e;
  }

  #lasting(ask) {
    const e = make("fieldset", "ask-question");
    e.append(make("legend", "", words.alwaysIs));
    ask.always.forEach((text, i) => {
      const line = make("label", "ask-option");
      const input = make("input");
      input.type = "radio";
      input.name = "always";
      input.value = String(i + 1);
      input.checked = ask.always.length === 1;
      line.append(input, theirs("code", "", text));
      e.append(line);
    });
    return [e];
  }

  /** The answer chosen in the card; none while there is not a whole one. */
  #chosen() {
    const ask = this.#ask;
    const body = $("ask-body");
    if (this.#step === "deny") return { deny: $("ask-why").value.trim() };
    if (this.#step === "always") {
      const one = body.querySelector("input:checked");
      return one && { always: Number(one.value) };
    }
    if (!ask.questions.length) return "allow";
    const answers = [...body.querySelectorAll(".ask-question")].map((e, i) => {
      const picked = [...e.querySelectorAll("input:checked")].filter((o) => o.value !== "other").map((o) => ask.questions[i].options[Number(o.value)].label);
      const box = e.querySelector("textarea");
      const own = box && (!ask.questions[i].options.length || e.querySelector("input[value=other]")?.checked);
      if (own && !box.value.trim()) return [];
      return own ? [...picked, box.value.trim()] : picked;
    });
    return answers.every((a) => a.length) ? { choose: answers } : null;
  }

  #stand() {
    clearTimeout(this.#timer);
    this.#stands = false;
    this.#timer = setTimeout(() => {
      this.#stands = true;
      this.#stood = performance.now();
      this.#update();
    }, STANDS_MS);
    this.#update();
  }

  /** Whether the end of what the card shows is, or was, in sight. */
  #look() {
    const body = $("ask-body");
    if (!this.#ask || !body.clientHeight) return;
    const end = body.scrollHeight - body.scrollTop - body.clientHeight < 4;
    $("ask-more").hidden = end;
    if (!end) return this.#update();
    if (this.#step === "always" && !this.#choicesSeen) {
      this.#choicesSeen = true;
      this.#stand();
    } else if (this.#step !== "always" && !this.#read) {
      this.#read = true;
      this.#stand();
    }
    this.#update();
  }

  #update() {
    if (!this.#ask) return;
    // To refuse it, it need not be read.
    const seen = this.#step === "deny" || (this.#read && (this.#step !== "always" || this.#choicesSeen));
    $("ask-do").disabled = this.#busy || !this.#stands || !seen || !this.#chosen();
    $("ask-always").disabled = this.#busy || !this.#read;
    $("ask-deny").disabled = $("ask-back").disabled = this.#busy;
    $("ask-more").textContent = this.#may && !seen ? words.askMoreFirst : words.askMore;
  }

  async #send() {
    const [ask, key, answer] = [this.#ask, this.#key, this.#chosen()];
    if (this.#busy || !ask || !answer) return;
    this.#busy = true;
    this.trouble(null);
    this.#update();
    const why = await this.#answer(ask, answer);
    if (this.#key !== key) return;
    this.#busy = false;
    if (why) this.trouble(why);
    this.#stand();
  }
}
