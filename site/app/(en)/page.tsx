// The landing page, in English. Its text follows README.md and docs/design.md: when those
// change, change this page too.
import Link from "next/link";
import SiteHeader from "@/components/SiteHeader";
import { REPO_URL, SITE_NAME, SITE_TAGLINE, withBase } from "@/lib/config";
import { frontPage } from "@/lib/docs";
import { LANG_NAME } from "@/lib/lang";
import { docLink } from "@/lib/markdown";

/** A screenshot from docs/figures/ (copied by scripts/copy-doc-assets.mjs), linked to the full image. */
function Shot({ name, alt, eager = false }: { name: string; alt: string; eager?: boolean }) {
  const src = withBase(`/_repo/docs/figures/${name}.png`);
  return (
    <a className="shot" href={src}>
      <img src={src} alt={alt} width={1800} height={1120} loading={eager ? "eager" : "lazy"} decoding="async" />
    </a>
  );
}

/** The English document of a pair (the Korean one while there is no English one), at a heading. */
const doc = (key: string, heading?: string | RegExp) => docLink(key, "en", heading);
const design = (name: string) => doc(`docs/design/${name}.md`);

export default function Home() {
  const install = doc("docs/install.md");
  const guide = doc("docs/guide.md");
  const designMap = doc("docs/design.md");

  const principles: { name: string; text: string; href: string }[] = [
    {
      name: "Sessions live apart from windows.",
      text: "Closing a window detaches from its session; ending the session is a separate act. A reboot ends them.",
      href: design("sessions"),
    },
    {
      name: "Interpreted state is handed over, not bytes.",
      text: "The daemon interprets what the PTY writes and the terminal gets only the cells that show. So attaching again costs nothing, and the daemon knows a session's screen, title and status while no window is open.",
      href: design("protocol"),
    },
    {
      name: "Placing windows is the window manager's work.",
      text: "Panes inside a window are for those who use it without a tiling window manager; where there is one, they are the same feature with the same keys.",
      href: design("panes"),
    },
    {
      name: "The terminal's cells come first.",
      text: "Anything always shown is expensive, even one line. A panel kept open resizes the session; a panel looked at for a moment covers it and leaves its size alone.",
      href: design("window"),
    },
    {
      name: "A program's keys go to the program.",
      text: "There is no prefix key. The terminal's actions are on Ctrl+Shift (on macOS also on Cmd, where there is a convention), and no default key uses Alt.",
      href: design("keys"),
    },
    {
      name: "No particular program is depended on.",
      text: "A session's status is told with commands and escape sequences that any program can use. What is specific to an agent is only a converter from its hooks to those commands.",
      href: design("status"),
    },
    {
      name: "One core that does not depend on a window.",
      text: "One core takes input, changes state and says what the window must do; each platform's window draws it and passes input on.",
      href: doc("docs/design.md", "the-window-on-each-platform"),
    },
    {
      name: "Linux is the main platform.",
      text: "Linux's behaviour is not changed to support macOS and Windows. The other platforms keep the same shape, without what would be expensive there.",
      href: design("macos"),
    },
    {
      name: "subline is not depended on.",
      text: "There is no code that needs subline, the same author's Wayland desktop, to be running.",
      href: designMap,
    },
  ];

  const documents: { href: string; name: string; text: string }[] = [
    { href: install, name: "Install", text: "NixOS, Linux, macOS and Windows" },
    { href: guide, name: "Guide", text: "the commands, the keys, the settings" },
    { href: doc("docs/prompt-themes.md"), name: "Prompt themes", text: "the format of a theme for the built-in prompt" },
    { href: designMap, name: "Design", text: "the principles and a map of the design documents" },
    { href: doc("docs/architecture.md"), name: "Architecture", text: "the crates, the daemon's and the window's models, where to start reading" },
    { href: doc("docs/testing.md"), name: "Testing", text: "what to check a change with" },
    { href: doc("docs/roadmap.md"), name: "Roadmap", text: "what is not done yet" },
    { href: doc("docs/open-questions.md"), name: "Open questions", text: "what is not decided yet" },
  ];

  return (
    <>
      <SiteHeader lang="en" />
      <main id="main" className="landing">
        <section className="hero">
          <h1>{SITE_NAME}</h1>
          <p className="tagline">{SITE_TAGLINE}</p>
          <p className="lead">
            A terminal emulator for Linux (Wayland), macOS and Windows, written in Rust. A daemon owns the sessions and a
            window only shows them, so a shell keeps running when its window is closed or the desktop session restarts.
          </p>
          <p className="actions">
            <Link href={install} className="button button-primary">
              Install
            </Link>
            <Link href={guide} className="button">
              Guide
            </Link>
            <a href={REPO_URL} className="button">
              GitHub
            </a>
            <a href={withBase(frontPage("ko"))} className="button" lang="ko" hrefLang="ko">
              {LANG_NAME.ko}
            </a>
          </p>
          <Shot
            name="sessions"
            eager
            alt="A window with the list of sessions at the left: one shown, one building at 58%, one waiting for an answer, one done, one that ended. At the right, the shown session's shell after a test run that failed."
          />
        </section>

        <section className="band" aria-labelledby="ideas-title">
          <h2 id="ideas-title">What it is like</h2>

          <article className="idea">
            <div className="idea-text">
              <h3>Sessions outlive the window</h3>
              <p>
                The daemon keeps each session&apos;s shell, screen and scrollback. Closing a window only detaches, and a
                window opened again shows the screen as it was. Installing a new version hands the sessions to the new
                daemon (a hot restart, on Linux and macOS), and on Linux they go on after logging out. A reboot ends
                them.
              </p>
              <p className="more">
                <Link href={design("sessions")}>Sessions and the daemon</Link>
              </p>
            </div>
            <pre className="term" aria-label="Commands">
              <code>
                <span className="p">$</span> subline-terminal new api{"\n"}
                <span className="c"># a window on a new session; close it, the shell goes on</span>
                {"\n"}
                <span className="p">$</span> subline-terminal ls{"\n"}
                <span className="c"># the sessions: name, status, title</span>
                {"\n"}
                <span className="p">$</span> subline-terminal attach api{"\n"}
                <span className="c"># a window on the session, its screen as it was</span>
              </code>
            </pre>
          </article>

          <article className="idea">
            <div className="idea-text">
              <h3>A list of sessions, and panes</h3>
              <p>
                The sidebar lists the sessions, each with its last lines and what it is doing: busy, waiting for you,
                done, failed. One key goes to the next session that waits. A window splits into panes, a session in each,
                and there is no prefix key: the terminal&apos;s keys are on Ctrl+Shift, and the rest go to the program.
              </p>
              <p className="more">
                <Link href={design("sidebar")}>Sidebar</Link> · <Link href={design("panes")}>Panes</Link> ·{" "}
                <Link href={design("keys")}>Keys</Link>
              </p>
            </div>
            <Shot
              name="panes"
              alt="A window split into three panes: an editor at the left, a build and a shell stacked at the right, each with a header that names its session."
            />
          </article>

          <article className="idea">
            <div className="idea-text">
              <h3>Commands for scripts and agents</h3>
              <p>
                Sessions are started, written to, read and waited for from the command line: <code>new</code>,{" "}
                <code>send</code>, <code>exec</code>, <code>capture</code>, <code>wait</code>. Any program says what it
                is doing with <code>subline-terminal status</code> or an escape sequence, and the sidebar shows it. A
                hook does that for Claude Code, and <code>subline-terminal claude</code> puts the teammates of its agent
                teams in panes. <code>subline-terminal skill install DIR</code> gives any agent a skill that teaches it
                these commands.
              </p>
              <p className="more">
                <Link href={design("status")}>Session status</Link> · <Link href={design("beside")}>Starting beside</Link>{" "}
                · <Link href={design("tmux")}>tmux compatibility</Link> ·{" "}
                <Link href={design("agents")}>What an agent is given</Link>
              </p>
            </div>
            <Shot
              name="commands"
              alt="Two panes. In the left one a shell starts a worker session beside it, sends it a line, waits for it to be done and reads what it wrote, all with subline-terminal commands; the right pane is the worker, marked done."
            />
          </article>

          <article className="idea">
            <div className="idea-text">
              <h3>A harness in panes</h3>
              <p>
                A program starts others in the panes beside it, and what it types into them and reads of them moves
                along the borders between the panes. <code>examples/harness/</code> is an orchestrator to run and to
                start from, with a script in the place of an agent.
              </p>
              <p className="more">
                <Link href={doc("examples/harness/README.md")}>The example harness</Link> ·{" "}
                <Link href={design("flow")}>Messages between sessions</Link>
              </p>
            </div>
            <Shot
              name="harness"
              alt="A window with the list of sessions at the left and four panes: an orchestrator, which lists the members it started and the work it gave each, and the three members one above another at its right, two done and one at work. A blue mark is on its way along the border to the last member, and a green one on its way back."
            />
          </article>

          <article className="idea idea-plain">
            <div className="idea-text">
              <h3>A terminal of its own</h3>
              <p>
                It is not a terminal inside a terminal. Scrolling is by the pixel with inertia, a pinch zooms the view
                while the columns and rows stay, text is selected by touch, and the input method (Hangul) is handled by
                the terminal itself on each platform.
              </p>
              <p className="more">
                <Link href={design("drawing")}>Drawing</Link> · <Link href={design("input")}>Input</Link> ·{" "}
                <Link href={doc("docs/guide.md", /^Compared with tmux and zellij/)}>Compared with tmux and zellij</Link>
              </p>
            </div>
          </article>
        </section>

        <section className="band" aria-labelledby="why-title">
          <h2 id="why-title">Why it exists</h2>
          <p className="wide-text">
            Of tmux, three commands were needed: <code>new -s</code>, <code>ls</code> and <code>attach -t</code>, because
            a session must not die with its window. The main use is keeping long-running programs, agents such as Claude
            Code, alive whatever happens to the window or the desktop session. subline-terminal is those three as a GUI
            terminal. It began as a proposal in the repository of{" "}
            <a href="https://github.com/joonhoekim/subline">subline</a>, the same author&apos;s Wayland desktop, and is
            made with the same feel, but it does not depend on subline: it runs on any Wayland desktop, on macOS and on
            Windows.
          </p>
        </section>

        <section className="band" aria-labelledby="platforms-title">
          <h2 id="platforms-title">Platforms</h2>
          <div className="platforms">
            <article>
              <h3>Linux</h3>
              <p>
                Wayland only; there is no X11 window. The main platform. A new version takes over the running sessions,
                and they go on after logging out.
              </p>
              <p className="more">
                <Link href={doc("docs/install.md", "linux")}>Install on Linux</Link> · <Link href={doc("docs/install.md", "nixos")}>NixOS</Link>
              </p>
            </article>
            <article>
              <h3>macOS</h3>
              <p>
                13 or newer. One process opens many windows. A new version takes over the running sessions; logging out
                ends them.
              </p>
              <p className="more">
                <Link href={doc("docs/install.md", "macos")}>Install on macOS</Link> · <Link href={design("macos")}>Design</Link>
              </p>
            </article>
            <article>
              <h3>Windows</h3>
              <p>
                10 1809 or newer. No hot restart, no <code>attach --here</code> and no <code>subline-terminal claude</code>
                ; logging off ends the sessions.
              </p>
              <p className="more">
                <Link href={doc("docs/install.md", "windows")}>Install on Windows</Link> · <Link href={design("windows")}>Design</Link>
              </p>
            </article>
          </div>
          <p className="wide-text">It is built from source and installed with one script on every platform but NixOS:</p>
          <pre className="term">
            <code>
              <span className="p">$</span> git clone {REPO_URL}.git{"\n"}
              <span className="p">$</span> cd subline-terminal{"\n"}
              <span className="p">$</span> tools/install.sh
            </code>
          </pre>
        </section>

        <section className="band" aria-labelledby="principles-title">
          <h2 id="principles-title">Principles</h2>
          <p className="wide-text">
            What decides when decisions conflict. The full text is in <Link href={designMap}>Design</Link>.
          </p>
          <ol className="principles">
            {principles.map((p) => (
              <li key={p.name}>
                <Link href={p.href}>{p.name}</Link> {p.text}
              </li>
            ))}
          </ol>
        </section>

        <section className="band" aria-labelledby="not-title">
          <h2 id="not-title">What it does not do</h2>
          <ul className="plain-list">
            <li>Tabs inside the terminal. Sessions are switched in the sidebar.</li>
            <li>Shell integration for zsh and fish.</li>
            <li>Bringing sessions back after a reboot.</li>
            <li>
              Attaching from another machine. The daemon takes only the same user&apos;s local socket; ssh into that
              machine instead.
            </li>
            <li>Grouping by git worktree, and ports and pull requests in the sidebar.</li>
          </ul>
        </section>

        <section className="band" aria-labelledby="docs-title">
          <h2 id="docs-title">Status and documents</h2>
          <p className="wide-text">
            A personal, experimental project. The settings format, the commands and the protocol between the daemon and
            the terminal change without notice. The documents are in English and in Korean.
          </p>
          <ul className="doc-list">
            {documents.map((d) => (
              <li key={d.href}>
                <Link href={d.href}>{d.name}</Link>
                <span>{d.text}</span>
              </li>
            ))}
          </ul>
        </section>
      </main>
    </>
  );
}
