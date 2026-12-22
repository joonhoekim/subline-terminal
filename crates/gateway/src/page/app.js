// The page: letting the browser in, the sessions, one session and what is typed into it.

import { Card } from "./card.js";
import { NotTaken, saidOf, sendFile } from "./files.js";
import { Screen } from "./screen.js";
import { put } from "./visible.js";
import { language, words } from "./words.js";
import { Work } from "./work.js";

const $ = (id) => document.getElementById(id);
const KEY = "subline-key";
const FIRST_ROWS = 150;
const MOST_ROWS = 3000;
/** The server says a word at least each 15 s: past this the connection is lost. */
const QUIET_MS = 40_000;

const app = $("app");
const screen = new Screen($("screen"));
const sessions = new Map();
const opened = new Set();
const drafts = new Map();
let order = [];
let open = null;
let rows = FIRST_ROWS;
let mayType = false;
let mayAnswer = false;
let mayStart = false;
let fileLimit = 0;
/** The session begun from here, until the list has it. */
let begun = null;
/** The requests of the open session by number, as last told, and those answered from here. */
const asks = new Map();
const answered = new Map();
let behind = 0; // this clock's lead on the computer's
let stream = null;
let retry = 0;
let retryIn = 500;
let connected = false;

const make = (name, className, text) => {
  const e = document.createElement(name);
  if (className) e.className = className;
  if (text) e.textContent = text;
  return e;
};

/* What a browser may refuse to keep (a private window) lasts while the page does. */
const kept = new Map();
const recall = (name) => {
  try {
    return localStorage.getItem(name) ?? kept.get(name) ?? null;
  } catch {
    return kept.get(name) ?? null;
  }
};
const keep = (name, value) => {
  value === null ? kept.delete(name) : kept.set(name, value);
  try {
    value === null ? localStorage.removeItem(name) : localStorage.setItem(name, value);
  } catch {}
};

const ask = (path, body) =>
  fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Subline-Key": recall(KEY) ?? "" },
    body: JSON.stringify(body),
    cache: "no-store",
  });

/* Letting the browser in */

function start(title, text) {
  disconnect();
  app.dataset.view = "start";
  $("start-title").textContent = words[`${title}Title`];
  $("start-text").textContent = words[`${title}Text`];
  $("start-command").textContent = { full: "subline-terminal serve devices", none: "subline-terminal serve" }[title] ?? "subline-terminal serve pair";
  $("start-command").hidden = false;
}

async function pair(token) {
  // Out of the address before anything else is done with it.
  history.replaceState(null, "", "/");
  app.dataset.view = "start";
  $("start-title").textContent = words.pairing;
  $("start-text").textContent = "";
  $("start-command").hidden = true;
  let response;
  try {
    response = await ask("/api/pair", { token });
  } catch {
    return start("none");
  }
  if (response.ok) {
    keep(KEY, (await response.json()).key);
    return route();
  }
  // A link opened a second time, on a browser already let in.
  if (response.status === 403 && recall(KEY)) return route();
  start({ 429: "wait", 409: "full" }[response.status] ?? "old");
}

/* The connection */

function disconnect() {
  clearTimeout(retry);
  stream?.abort();
  stream = null;
}

function connect() {
  disconnect();
  if (document.hidden || !recall(KEY)) return;
  const mine = (stream = new AbortController());
  follow(mine).then((again) => {
    if (stream !== mine) return;
    stream = null;
    if (!again) return;
    connected = false;
    $("link").hidden = false;
    retry = setTimeout(connect, retryIn);
    retryIn = Math.min(retryIn * 2, 10_000);
  });
}

/** Reads what the server sends until it ends; whether to connect again. */
async function follow(mine) {
  let quiet;
  const heard = () => {
    clearTimeout(quiet);
    quiet = setTimeout(() => mine.abort(), QUIET_MS);
  };
  try {
    heard();
    const query = open === null ? "" : `?session=${open}&rows=${rows}`;
    const response = await fetch(`/api/stream${query}`, { headers: { "X-Subline-Key": recall(KEY) }, signal: mine.signal, cache: "no-store" });
    if (response.status === 401) return out();
    if (!response.ok) return true;
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let rest = "";
    for (;;) {
      const { done, value } = await reader.read();
      if (done || stream !== mine) return true;
      heard();
      const lines = (rest + decoder.decode(value, { stream: true })).split("\n");
      rest = lines.pop();
      for (const line of lines) {
        if (take(JSON.parse(line)) === "out") return out();
      }
    }
  } catch {
    return true;
  } finally {
    clearTimeout(quiet);
  }
}

/** This device is no longer let in. */
function out() {
  keep(KEY, null);
  sessions.clear();
  order = [];
  drafts.clear();
  pressed = false;
  box.value = "";
  noAsks();
  upload?.abort();
  work.clear();
  list();
  screen.clear();
  start("pair");
  return false;
}

function take(message) {
  switch (message.type) {
    case "hello":
      retryIn = 500;
      $("link").hidden = true;
      behind = Date.now() - message.now_ms;
      mayType = message.input;
      mayAnswer = message.answer;
      paint(message.colors);
      mayStart = message.start;
      fileLimit = message.file_limit;
      $("new-work").hidden = !mayStart;
      $("may").textContent = words.may(mayType, mayAnswer, mayStart);
      about();
      break;
    case "sessions":
      for (const s of message.changed) sessions.set(s.id, s);
      order = message.order;
      for (const id of sessions.keys()) {
        if (order.includes(id)) continue;
        sessions.delete(id);
        // A daemon started anew gives the number to another session.
        drafts.delete(id);
      }
      // Only now does the page say which session is typed into.
      connected = true;
      list();
      about();
      break;
    case "screen":
      screen.change(message);
      wrapping();
      newest();
      break;
    case "asks":
      for (const ask of message.new) {
        asks.set(ask.id, ask);
        // Held on through a hot restart it is not over after all.
        if ([told, lost].includes(ask.id)) {
          lost = told = null;
          note(null);
        }
      }
      for (const { id, how } of message.over) {
        asks.delete(id);
        if (card.shown?.id === id || lost === id) over(id, how);
      }
      about();
      break;
    case "out":
      return "out";
  }
}

/* Colours */

const dark = matchMedia("(prefers-color-scheme: dark)");
let colours = null;

function paint(told) {
  colours = told ?? colours;
  const now = colours?.[dark.matches ? "dark" : "light"];
  if (!now) return;
  const root = document.documentElement.style;
  root.setProperty("--bg", now.background);
  root.setProperty("--fg", now.foreground);
  root.setProperty("--selection", now.selection);
  now.palette.forEach((c, i) => root.setProperty(`--c${i}`, c));
  // Controls the browser draws suit the theme, whichever mode it is used in.
  const light = [1, 3, 5].map((i) => parseInt(now.background.slice(i, i + 2), 16)).reduce((a, b) => a + b) > 382;
  root.colorScheme = light ? "light" : "dark";
  document.querySelector("meta[name=theme-color]").content = now.background;
}
dark.addEventListener("change", () => paint());

/* The sessions */

const MARKS = { waiting: "?", done: "✓", error: "✕", working: "▸", monitoring: "▸" };

/** What a session does, as the sidebar shows it: a guess only when it is of a wait. */
function doing(s) {
  if (s.state === "ended") return null;
  if (s.permissions?.length) return "waiting";
  if (s.display_inferred && !["waiting", "monitoring"].includes(s.display_state)) return null;
  return MARKS[s.display_state] ? s.display_state : null;
}

const title = (s) => (/^\d+$/.test(s.name) && s.title ? s.title : s.name);

function detail(s) {
  const state = doing(s);
  const percent = s.progress && s.progress.state !== "indeterminate" ? `${s.progress.percent}% ` : "";
  const folder = (s.dir ?? s.cwd ?? "").replace(/^\/(?:home|Users)\/[^/]+/, "~");
  return percent + ((state && s.status?.note) || (state && words[state]) || (title(s) !== s.title && s.title) || folder);
}

function mark(state) {
  const e = make("span", `mark ${state}`, MARKS[state]);
  e.setAttribute("role", "img");
  e.setAttribute("aria-label", words[state]);
  return e;
}

function since(ms) {
  const minutes = Math.floor((Date.now() - behind - ms) / 60_000);
  if (!ms) return "";
  if (minutes < 1) return words.now;
  if (minutes < 60) return words.min(minutes);
  return minutes < 48 * 60 ? words.hours(Math.floor(minutes / 60)) : words.days(Math.floor(minutes / 1440));
}

/** The rows of the list: the running sessions, those under a folded one left out until it is
    opened here, which the computer's list does not follow. */
function listed() {
  const running = order.map((id) => sessions.get(id)).filter((s) => s && s.state !== "ended");
  const shown = [];
  let folded = null;
  for (const s of running) {
    if (folded && s.depth > folded.s.depth) {
      folded.under.push(s);
      continue;
    }
    const row = { s, under: [] };
    folded = s.folded && !opened.has(s.id) ? row : null;
    shown.push(row);
  }
  return shown;
}

/* An item replaced under a finger would not be tapped: the list changes once it is up. */
let pressed = false;
let late = false;
$("sessions").addEventListener("pointerdown", () => (pressed = true));
for (const up of ["pointerup", "pointercancel"]) {
  addEventListener(up, () => {
    // After the click, which comes behind this.
    setTimeout(() => {
      pressed = false;
      if (late) list();
    });
  });
}

function list() {
  late = pressed;
  if (pressed) return;
  const at = $("sessions");
  const focused = document.activeElement?.closest?.("#sessions li")?.dataset.id;
  const items = listed().map(({ s, under }) => {
    const li = make("li");
    li.dataset.id = s.id;
    if (s.depth) li.dataset.depth = s.depth;
    li.style.setProperty("--depth", Math.min(s.depth, 5));
    // One that waits under a folded one shows on the row there is.
    const waits = [s, ...under].find((one) => doing(one) === "waiting");
    li.classList.toggle("waiting", Boolean(waits));
    li.classList.toggle("here", s.id === open);
    const a = make("a");
    a.href = `#s${s.id}`;
    const top = make("div", "top");
    top.append(put(make("span", "name"), title(s)));
    if (s.bell || s.unseen) {
      const badge = make("span", s.bell ? "rang" : "new", s.bell ? "!" : "•");
      badge.setAttribute("role", "img");
      badge.setAttribute("aria-label", s.bell ? words.rang : words.unseen);
      top.append(badge);
    }
    top.append(make("span", "time", since(s.active_ms)));
    const line = make("div", "detail");
    const state = waits ? "waiting" : doing(s);
    if (state) line.append(mark(state));
    // Of all that waits, this can be answered from a card.
    const asking = [s, ...under].reduce((n, one) => n + (one.permissions?.length ?? 0), 0);
    if (asking) line.append(make("span", "asks", words.asksHere(asking)), " ");
    line.append(...(waits && waits !== s ? [put(make("span"), title(waits)), `: ${detail(waits)}`] : [detail(s)]));
    a.append(top, line, ...(s.tail ?? []).slice(-2).map((t) => make("div", "tail", t)));
    li.append(a);
    if (s.folded) {
      const fold = make("button", "fold", opened.has(s.id) ? "−" : `+${under.length}`);
      fold.type = "button";
      fold.setAttribute("aria-label", opened.has(s.id) ? words.hide : words.show(under.length));
      fold.addEventListener("click", () => {
        opened.has(s.id) ? opened.delete(s.id) : opened.add(s.id);
        list();
      });
      li.append(fold);
    }
    return li;
  });
  at.replaceChildren(...items);
  if (focused) at.querySelector(`li[data-id="${focused}"] a`)?.focus({ preventScroll: true });
  $("none").hidden = items.length > 0;
  const waiting = [...sessions.values()].filter((s) => doing(s) === "waiting").length;
  document.title = waiting ? `(${waiting}) ${words.sessions}` : words.sessions;
}

/* One session */

function about() {
  if (open === null) return;
  const s = sessions.get(open);
  const at = $("doing");
  at.replaceChildren();
  if (s) put($("name"), title(s));
  if (s && begun === open) begun = null;
  const state = s && doing(s);
  if (state) at.append(mark(state));
  at.append(!s ? (begun === open ? words.workStarting : words.gone) : s.state === "ended" ? words.ended(s.exit_code) : detail(s));
  asked(s);
  screen.keep(() => {
    $("reply").hidden = !mayType || !s || s.state === "ended" || card.writes;
    $("reads").hidden = mayType || mayAnswer;
  });
}

/* What an agent asks */

/** The request last in the card, once it went without a word of how. */
let lost = null;

const card = new Card(answerTo, (change) => {
  screen.keep(() => void change());
  // The reply field gives its place to what is written in the card.
  if (open !== null) $("reply").hidden = !mayType || !live(sessions.get(open)) || card.writes;
});
const live = (s) => Boolean(s) && s.state !== "ended";

/** Shows the oldest request that session `s` still has; the list of sessions says which. */
function asked(s) {
  const has = live(s) ? (s.permissions ?? []) : [];
  for (const id of answered.keys()) if (!has.includes(id)) answered.delete(id);
  const now = has.filter((id) => asks.has(id) && answered.get(id) !== asks.get(id).digest).sort((a, b) => a - b);
  const was = card.shown;
  // The one in the card stays until it is over.
  const id = now.includes(was?.id) ? was.id : now[0];
  if (was && !now.includes(was.id) && answered.get(was.id) !== was.digest && !has.includes(was.id)) {
    if (answering?.id === was.id) answering.over ??= words.askGone;
    else if (told !== was.id) {
      lost = was.id;
      note(unsure === was.id ? words.askEither : words.askGone);
    }
  }
  card.show(id === undefined ? null : asks.get(id), now.length, mayAnswer);
}

/** The request whose end is told. */
let told = null;
/** The request an answer of this page is on its way to, and how it ended meanwhile. */
let answering = null;
/** The request an answer went to and no word came back: it may have ended by that. */
let unsure = null;

function over(id, how) {
  const ended = unsure === id ? words.askEither : (words.askOver[how] ?? words.askGone);
  if (answering?.id === id) return void (answering.over = ended);
  lost = null;
  told = id;
  note(ended);
}

function note(text) {
  screen.keep(() => {
    $("ask-over").hidden = !text;
    $("ask-over-text").textContent = text ?? "";
  });
}
$("ask-over-close").addEventListener("click", () => note(null));

function noAsks() {
  asks.clear();
  answered.clear();
  lost = told = unsure = null;
  card.show(null, 0, false);
  note(null);
}

/** Sends `answer` to `request`; why it was not taken, when it was not. */
async function answerTo(request, answer) {
  const session = open;
  if (!connected) return words.askNotSent;
  const mine = (answering = { id: request.id, over: null });
  let response;
  let why = {};
  try {
    response = await ask("/api/answer", { id: request.id, digest: request.digest, answer });
    if (!response.ok) why = await response.json().catch(() => ({}));
  } catch {
    response = null;
  }
  answering = null;
  if (response?.status === 401) return void out();
  if (open !== session) return;
  const gone = why.refused === "gone";
  const unknown = !response || why.refused === "server";
  if (unknown) unsure = request.id;
  if (response?.ok || gone || mine.over) {
    answered.set(request.id, request.digest);
    told = lost = null;
    // How it ended comes with the stream, before this or after.
    if (gone && !mine.over) lost = request.id;
    else told = request.id;
    note(response?.ok ? words.askDone[typeof answer === "string" ? answer : Object.keys(answer)[0]] : unknown ? words.askEither : (mine.over ?? words.askGone));
    return void about();
  }
  if (unknown) return words.askUnsure;
  if (why.refused === "changed") {
    // The request as it is now comes with a new connection.
    connected = false;
    connect();
  }
  const wrong = { changed: words.askChanged, covered: words.askCovered, answer: words.askMay, text: words.askControl }[why.refused];
  return wrong ?? (why.said ? `${words.askRefused} ${why.said}` : words.askRefused);
}

const wraps = () => recall("subline-wrap") !== "no";

function wrapping() {
  const now = wraps() && !screen.fullScreen;
  const at = $("screen");
  if (at.classList.contains("wrap") !== now) screen.keep(() => at.classList.toggle("wrap", now) && 0);
  $("wrap").checked = now;
  $("wrap").disabled = screen.fullScreen;
}

function size(by) {
  const now = Math.min(22, Math.max(9, (Number(recall("subline-text")) || 13) + by));
  if (by) keep("subline-text", String(now));
  screen.keep(() => document.documentElement.style.setProperty("--text", `${now}px`));
  screen.fit();
  $("size").textContent = `${now}`;
}

function newest() {
  $("newest").hidden = screen.follows;
}

$("screen").addEventListener(
  "scroll",
  () => {
    newest();
    if ($("screen").scrollTop > 400 || screen.first === 0 || rows >= MOST_ROWS || !connected || screen.follows) return;
    rows = Math.min(rows * 3, MOST_ROWS);
    connected = false;
    connect();
  },
  { passive: true },
);
$("newest").addEventListener("click", () => {
  screen.toEnd();
  newest();
});

/* Typing */

let turn = Promise.resolve();

/** The session open has a file's path in its input that this page put there: what is written next
 * goes with it. When the session was last used at the desk then, as the server tells whether text
 * was typed there since; null when there is no path. */
let attached = null;

/** Sends one thing typed, after those before it; whether it went in. `again` types it over text
 * that is there. */
function type(what, again) {
  const session = open;
  trouble(null);
  const send = async () => {
    // A thing that waited for one before it is not for another session, nor for a later time.
    if (!connected || open !== session) return trouble(words.notSent);
    let response;
    try {
      response = await ask("/api/input", { session, ...what });
    } catch {
      return trouble(words.unsure);
    }
    if (response.ok) {
      const { used } = await response.json().catch(() => ({}));
      const over = what.enter || what.key === "enter" || what.key === "ctrl-c";
      if (open === session) attached = what.paste ? (used ?? null) : over ? null : attached;
      return true;
    }
    if (response.status === 401) return out();
    const why = await response.json().catch(() => ({}));
    if (response.status === 500) return trouble(words.unsure);
    if (why.refused === "draft") return trouble(words.draft, again);
    const wrong = { text: words.oneLine, control: words.control }[why.refused];
    trouble(wrong ?? (why.said ? `${words.refused} ${why.said}` : words.refused));
  };
  turn = turn.then(send, send);
  return turn;
}

function trouble(text, anyway) {
  $("trouble").hidden = !text;
  $("trouble-text").textContent = text ?? "";
  $("anyway").hidden = !anyway;
  $("anyway").onclick = anyway ?? null;
  return false;
}

const box = $("words");
let composing = false;
let sending = false;
box.addEventListener("compositionstart", () => (composing = true));
box.addEventListener("compositionend", () => (composing = false));

const withEnter = () => $("with-enter").getAttribute("aria-pressed") === "true";

function grow() {
  box.style.height = "auto";
  box.style.height = `${box.scrollHeight + 2}px`;
  $("send").textContent = box.value ? words.send : words.enter;
}
box.addEventListener("input", grow);

async function submit(anyway) {
  if (sending) return;
  // The syllable being composed is put in by the input method first: cleared under it, it
  // would come back as the start of the next text.
  if (composing) {
    box.blur();
    await new Promise((done) => setTimeout(done, 60));
    box.focus();
  }
  const text = box.value;
  if (!text) return void type({ key: "enter" });
  const session = open;
  // Now, not when it went in: by then the reader may have scrolled up from the answer.
  screen.toEnd();
  sending = true;
  $("reply").setAttribute("aria-busy", "true");
  const went = await type({ text, enter: withEnter(), anyway: anyway === true, after: attached }, () => submit(true));
  sending = false;
  $("reply").removeAttribute("aria-busy");
  if (!went) return;
  if (open !== session) return void (drafts.get(session) === text && drafts.delete(session));
  // What was written meanwhile stays.
  box.value = box.value.startsWith(text) ? box.value.slice(text.length) : box.value;
  grow();
}

$("reply").addEventListener("submit", (e) => {
  e.preventDefault();
  submit();
});
box.addEventListener("keydown", (e) => {
  // With a real keyboard Enter sends; on glass it is a new line, and Send is beside it.
  if (e.key !== "Enter" || e.shiftKey || e.isComposing || e.keyCode === 229 || matchMedia("(pointer: coarse)").matches) return;
  e.preventDefault();
  submit();
});
$("with-enter").addEventListener("click", () => $("with-enter").setAttribute("aria-pressed", String(!withEnter())));

const arrow = (path) => () => {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const line = document.createElementNS("http://www.w3.org/2000/svg", "path");
  line.setAttribute("d", path);
  svg.append(line);
  return svg;
};
const KEYS = [
  ["esc", "Esc"],
  ["tab", "Tab"],
  ["shift-tab", "⇧Tab", "Shift+Tab"],
  ["up", arrow("M12 19V5m-6 6 6-6 6 6"), "↑"],
  ["down", arrow("M12 5v14m-6-6 6 6 6-6"), "↓"],
  ["left", arrow("M19 12H5m6-6-6 6 6 6"), "←"],
  ["right", arrow("M5 12h14m-6-6 6 6-6 6"), "→"],
  ["ctrl-c", "^C", "Ctrl+C"],
];
for (const [key, face, name] of KEYS) {
  const button = make("button", key === "ctrl-c" ? "stops" : "");
  button.type = "button";
  button.append(typeof face === "function" ? face() : face);
  if (name) button.setAttribute("aria-label", name);
  button.addEventListener("click", () => type({ key }));
  $("keys").append(button);
}
// A press on these leaves the keyboard of the phone up.
$("reply").addEventListener("pointerdown", (e) => {
  if (e.target !== box && document.activeElement === box) e.preventDefault();
});
$("reply").addEventListener("mousedown", (e) => {
  if (e.target !== box && document.activeElement === box) e.preventDefault();
});

/* Files */

/** What stops the files on their way. */
let upload = null;
let sentFor = 0;

function onItsWay(text, stops) {
  clearTimeout(sentFor);
  screen.keep(() => {
    $("sending").hidden = !text;
    $("sending-text").textContent = text ?? "";
    $("sending-stop").hidden = !stops;
  });
  if (text && !stops) sentFor = setTimeout(() => onItsWay(null), 8000);
}

/** Once the page is connected: choosing a file hides it, and it comes back while it connects. */
async function whenConnected() {
  for (let i = 0; i < 100 && !connected; i++) await new Promise((done) => setTimeout(done, 100));
}

/** Sends `files` and has their paths typed into the session they were chosen in. */
async function attach(files) {
  if (!files.length || upload) return;
  const session = open;
  const mine = (upload = new AbortController());
  $("attach").disabled = true;
  trouble(null);
  try {
    const told = [];
    for (const [i, file] of files.entries()) {
      if (open === session) onItsWay(words.fileSending(file.name, i + 1, files.length), true);
      told.push(await sendFile(file, { key: recall(KEY) ?? "", limit: fileLimit, signal: mine.signal }));
    }
    await whenConnected();
    if (mine.signal.aborted) throw new NotTaken(words.fileStopped);
    if (open !== session) return;
    onItsWay(null);
    // As one paste, which agents read as files; the space keeps what is written next apart.
    const put = async (anyway) => {
      const text = told.map((t) => t.word).join(" ");
      if (!(await type({ text, paste: true, anyway, after: attached }, () => put(true)))) return;
      if (await type({ text: " " })) onItsWay(saidOf(files, told));
    };
    await put(false);
  } catch (e) {
    if (e.status === 401) return void out();
    if (open !== session) return;
    onItsWay(null);
    trouble(e instanceof NotTaken ? e.message : words.unsure);
  } finally {
    upload = null;
    $("attach").disabled = false;
  }
}
$("attach").addEventListener("click", () => $("files").click());
$("sending-stop").addEventListener("click", () => upload?.abort());
$("files").addEventListener("change", () => {
  const chosen = [...$("files").files];
  // The same file can be chosen again.
  $("files").value = "";
  attach(chosen);
});

/* New work */

const work = new Work(ask, (session, notes) => {
  begun = session;
  // One that went elsewhere meanwhile is not called back.
  if (app.dataset.view !== "work") return;
  history.replaceState(history.state, "", `#s${session}`);
  route();
  if (notes?.length) note(notes.join(" · "));
});
const toList = () => (history.state?.fromList ? history.back() : location.replace("#"));
$("work-back").addEventListener("click", toList);
$("new-work").addEventListener("click", () => {
  if (location.hash === "#new") return;
  open === null ? history.pushState({ fromList: true }, "", "#new") : history.replaceState(history.state, "", "#new");
  route();
});

/* The text's size and wrapping */

const options = (shown) => {
  $("text-options").hidden = !shown;
  $("text").setAttribute("aria-expanded", String(shown));
};
$("text").addEventListener("click", () => options($("text-options").hidden));
document.addEventListener("pointerdown", (e) => {
  if (!e.target.closest("#text-options, #text")) options(false);
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") options(false);
});
$("smaller").addEventListener("click", () => size(-1));
$("larger").addEventListener("click", () => size(1));
$("wrap").addEventListener("change", (e) => {
  keep("subline-wrap", e.target.checked ? null : "no");
  wrapping();
});

/* Where the page is */

function route() {
  const token = /^#pair=([\w-]+)$/.exec(location.hash)?.[1];
  if (token) return void pair(token);
  if (!recall(KEY)) return start("pair");
  const at = /^#s(\d+)$/.exec(location.hash);
  const next = at ? Number(at[1]) : null;
  if (open !== null) box.value ? drafts.set(open, box.value) : drafts.delete(open);
  if (next !== open) {
    open = next;
    attached = null;
    rows = FIRST_ROWS;
    screen.clear();
    noAsks();
    trouble(null);
    // Its words are of the session that was open.
    upload?.abort();
    onItsWay(null);
    options(false);
    box.value = drafts.get(open) ?? "";
    $("name").textContent = "";
    $("doing").textContent = "";
    newest();
  }
  const working = location.hash === "#new";
  if (working && app.dataset.view !== "work") work.show();
  app.dataset.view = working ? "work" : open === null ? "list" : "session";
  screen.fit();
  grow();
  list();
  about();
  connect();
}

// Back in the history when the list is there, so that Back does not come here again.
$("back").addEventListener("click", toList);
$("sessions").addEventListener("click", (e) => {
  const a = e.target.closest("a");
  if (!a || e.ctrlKey || e.metaKey || e.shiftKey) return;
  e.preventDefault();
  open === null ? history.pushState({ fromList: true }, "", a.hash) : history.replaceState(history.state, "", a.hash);
  route();
});
$("leave").addEventListener("click", async () => {
  const response = await ask("/api/leave", {}).catch(() => null);
  if (response?.ok || response?.status === 401) out();
  else $("link").hidden = false;
});

addEventListener("popstate", route);
document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    connected = false;
    disconnect();
  } else if (app.dataset.view !== "start") {
    retryIn = 500;
    connect();
  }
});
addEventListener("online", () => app.dataset.view !== "start" && !stream && connect());
setInterval(() => !document.hidden && app.dataset.view !== "start" && list(), 30_000);

/* iOS lays its keyboard over the page: the page is as high as what is left. */
const visible = globalThis.visualViewport;
visible?.addEventListener("resize", () => {
  if (visible.scale > 1.01) return;
  screen.keep(() => document.documentElement.style.setProperty("--height", `${visible.height}px`));
  scrollTo(0, 0);
});

document.documentElement.lang = language;
for (const [id, word] of [
  ["list-title", "sessions"],
  ["none", "none"],
  ["leave", "leave"],
  ["wrap-words", "wrap"],
  ["newest", "newest"],
  ["reads", "reads"],
  ["ask-deny", "denyStep"],
  ["ask-always", "always"],
  ["ask-back", "cancel"],
  ["unchosen-text", "choose"],
  ["anyway", "anyway"],
  ["link", "connecting"],
  ["sending-stop", "stop"],
  ["new-work", "work"],
  ["work-title", "work"],
  ["work-where", "workWhere"],
  ["work-what", "workWhat"],
  ["work-branch-is", "workBranch"],
  ["work-branch-hint", "workBranchHint"],
  ["work-start", "workStart"],
]) {
  $(id).textContent = words[word];
}
for (const [id, word] of [
  ["back", "back"],
  ["text", "text"],
  ["smaller", "smaller"],
  ["larger", "larger"],
  ["with-enter", "withEnter"],
  ["attach", "attach"],
  ["work-back", "back"],
  ["keys", "keys"],
  ["words", "write"],
  ["ask-fold", "askFold"],
  ["ask-why", "why"],
  ["ask-over-close", "close"],
]) {
  $(id).setAttribute("aria-label", words[word]);
}
box.placeholder = words.write;
$("ask-why").placeholder = words.why;
size(0);
route();
