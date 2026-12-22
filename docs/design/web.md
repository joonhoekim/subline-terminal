# The page in a phone's browser

[← Design](../design.md) · [한국어](web.ko.md)

`subline-terminal serve` serves a page on which a phone's browser sees the sessions and answers an agent that waits. This says what the page does, how it reaches the daemon, how access is limited, and the threat model. How to use it is in the [Guide](../guide.md#seeing-the-sessions-from-a-phone-serve).

## The program

- A program of its own serves the page: `subline-terminal-gateway` (the crate `crates/gateway`). `subline-terminal serve` finds it beside itself or on `PATH` and runs it. Until then no port is open, and the daemon never starts it.
- The daemon and the terminal do not depend on it. Without it only `serve` says so and ends. The crates for the network (hyper, tokio) are in this program alone.
- One runs for each socket (daemon). A second says that a page is served already, and ends.
- It ends with Ctrl+C, with SIGTERM and when its terminal closes. The commands it started end with it.

## How it reaches the sessions

It does not speak the daemon's protocol: it runs `subline-terminal`'s commands as child processes. The protocol changes with every version, while the JSON the commands print keeps a promise between versions ([The JSON programs outside read](protocol.md#the-json-programs-outside-read)). So the page goes on through a hot restart of the daemon into a new version.

| What | The command |
| --- | --- |
| The list and the states, the order and the grouping | `ls --watch` (`row`, `depth`, `folded`) |
| The screen and the scrollback | `capture '#ID' --json -n ROWS --watch` |
| Text and Enter | `send '#ID' --file - --enter --no-wait` |
| Keys | `send '#ID' --key KEY` |
| The path of a file from the device | `send '#ID' --file - --paste --no-wait` |
| The largest file | `config get remote.upload_limit` |
| What agents ask permission for | `permissions --watch` |
| The answer to it | `permissions --json`, then `answer ID …` |
| Colours | `config colors` |
| Where work can start, and the start | `slc phone projects --json`, `slc phone start ID --json` (of subline-code) |

- The bytes of `attach --here` are not used. An attached client sets the session's size and counts as having seen it. The window on the desk must not become narrow while a phone looks.
- `capture --json` reads without attaching. It changes neither the session's size, nor its `owner`, nor its mark of new output (`unseen`). So a session read on the page still has new output in the sidebar.
- The command that reads the list runs only while at least one device looks at the page, and the devices share one. So it is with the one that reads the requests, while a page has a session open. A command that reads a screen runs for each page that has a session open, and ends when that page is closed or hidden. The colours are read when a page connects.
- `capture --watch` reads every 0.1 seconds while the screen changes, and every 0.3 seconds once it has been quiet for 3 seconds. With many rows to read the interval grows with them.
- What the page sends is the user's input. The child processes have no `SUBLINE_TERMINAL_ID`. When text typed at the desk was not sent yet, the page asks before typing over it.

## The page

- Hand-written HTML, CSS and JavaScript are inside the program. There is no framework and no build step, and nothing comes from another server.
- The list has the sidebar's order and grouping. A folded group can be opened on the page alone, and the sidebar stays as it is. Only a session that waits for input stands out, by its background. Ended sessions are not in the list.
- Opening a session gets its last 150 rows, and scrolling up gets more, up to 3000. Long rows wrap at the screen's width. That can be turned off, and a full-screen program's rows do not wrap. While earlier rows are read, new output does not move them. The list does not change while a finger is on it, as the item pressed would be gone and the tap lost.
- The colours are the colour theme from the settings of the machine the daemon runs on. The phone's light or dark mode chooses the theme of that mode.
- The keys are Esc, Tab, Shift+Tab, the arrows and Ctrl+C. With no text written, the send button types Enter. A button beside it says whether Enter follows the text.
- Text that is composed, as Korean is, is sent once the composition has ended. Enter is a new line on a touch screen, and sends on a device with a keyboard.
- The server sends what changed. It keeps one response open and streams JSON, one object to a line, and of a screen only the rows that changed. When nothing arrives for 40 seconds the page takes the connection for lost and connects again. A hidden page closes its connection, and connects when it is seen again.

It uses the stream of a `fetch`, not a WebSocket or `EventSource`, because the request can then have a header. That header carries the page key below.

### The card of a request

When an agent's request is [held](permissions.md) in a session, a card with it stands between the session's screen and the input. The list marks the sessions that ask.

- **All of it is shown before it can be allowed.** The tool, every part of its input, the "always" choices and the questions are in the part of the card that scrolls, and nothing of them is cut. "Allow" works once the end was in sight. Denying needs no reading.
- **The folder the tool is to run in** is under the tool's name, as `rm -rf build` says little without it. The home folder is `~`, and of a path longer than 120 characters the end is shown after a `…`.
- **What cannot be seen is written out**, as `U+202E`: control characters, those that turn the direction of the text, those that show nothing, and spaces that are not the common one. A gap of 40 blank characters or more is written as its length, as it could push a command's end out of sight. So it is in the names of sessions too. An input of more than 300 parts is shown as its JSON.
- The text of the agent is in the part that scrolls only. The title and the buttons have words of the page alone, in a font that a terminal's screen here does not have.
- "Allow" is the lowest button. The ones between it and the part that scrolls (deny, always) only open a step, so a thumb that scrolls and slips allows nothing. On a phone on its side the buttons share one row, and "Allow" stands apart at its end.
- A button that acts takes a tap once it stood in its place for 0.7 seconds, and only one that began after that. So the second tap of a double tap does not answer the next request, which comes to the same place, and a finger that came down before the card appeared answers nothing. When the reply field or the keyboard moves the card, the time starts again.
- With nothing below the card, its buttons stay above the strip at the bottom where the phone itself takes a swipe.
- "Always" shows the agent's choices in full, and takes choosing one. A question takes one answer to each question: options, other words, or both where several can be chosen. A denial takes a reason.
- When several requests wait in a session, the oldest is shown first and stays until it is over.
- The card can be put away to see the screen. While a reason or an answer to a question is written, the reply field gives it its place.

What is answered is what was shown. A request is sent to the page with a hash of its session, agent, tool, folder, input, choices and questions, and the hash comes back with the answer. The server reads the request again just before it answers. If it is over or has another hash, the server answers nothing and the page says so. Answers are taken one after another, and the daemon takes one for a request ([Permission requests](permissions.md#while-a-request-is-held)). Whoever comes second, another phone or the desk, is told how it ended.

### Files from the device

A picture or another file goes to the server as the body of one request. The server keeps it and answers with its path. The page then types that path into the session as a paste, without Enter. Text at the desk that was not sent is asked about first. The words written next on the page go with the path and are not asked about, until they are sent or the page leaves the session. When the session was used at the desk since, there may be other text by then, and the page asks. Nothing reaches an agent until the user sends it.

- It is kept as a window's upload to another machine is ([A window on another machine](remote.md)), by the same code (`remote/upload.rs` in `crates/proto`): a folder of its own under the temporary folder (0700), the file 0600, removed after 7 days. Of its name only the last part is used. Control characters and those that show nothing or turn the direction of the text become `_`, and the path is quoted for a shell.
- The place a picture was taken is removed before anything is written to the disk (`photo.rs` in `crates/proto`). JPEG, PNG and WebP are written anew with only what the picture is drawn from, its colour profile and, in a JPEG, which way up it is. In HEIC, AVIF, TIFF, MP4 and MOV the place is overwritten where it stands, as writing those anew needs all of their format. In a TIFF the words of IPTC go too, as they can name the place. A picture of these kinds that cannot be read is refused, as a place could be left in it. A JPEG cut off among its pixels is kept as far as it goes, as nothing but pixels follows there.
- What the picture shows stays, and so does a place written into it as text. Other kinds of file are kept as they are. The page says which of the two happened.
- The file is in memory while this is done, so one is taken at a time, and none over 100 MB whatever the setting says.

### New work

A device with that permission can start an agent with an instruction. `slc` of subline-code does it, as it knows how each agent is started and makes worktrees. The server runs `slc` when it is on `PATH` and does not depend on it: without it the page says what is missing.

- The projects and the agent of each are a list the user makes on this machine with `slc phone projects add`. It is empty at first. The page gets no folder to browse and no command to write. It sends back the word `slc` gave for a line of the list, which stands for that folder and that agent and not for a place in the list.
- The instruction goes through standard input. A line that starts with `!` is refused, as agents run it in a shell without asking.
- With the name of a new branch the agent gets a worktree of its own. Commands that the repository wants to run in a new worktree are left out unless the user approved them before, and the page says so.
- When no answer came in time the page says that it is not known whether work started. It does not try again by itself.

## Access

### The address listened on

The default is `127.0.0.1:7780`. `--listen` gives another address, but an address that means every network (`0.0.0.0`, `::`) is refused. The program does no TLS. Two ways are recommended.

- **An ssh tunnel**: a phone's ssh app carries the port with `ssh -L 7780:127.0.0.1:7780 HOST`. The phone opens `http://127.0.0.1:7780`.
- **A private network (a VPN)**: the HTTPS proxy that network provides passes requests to `127.0.0.1:7780`, and `--origin https://NAME` names its address.

`--listen` can also take the private network's address directly. The network then has to do the encryption, and a warning is printed at the start.

### Letting a device in

1. The start and `serve pair` print a link with 128 random bits, and its QR code. The random part is after the `#` of the address, so it is in no request line and no server's log. A link works once, for 10 minutes.
2. The page first removes the random part from the address and from what Back returns to, then sends it to the server and gets two secrets. One is a cookie that scripts cannot read, `HttpOnly; SameSite=Strict` (also `Secure` over HTTPS). The other is a key that the page keeps and sends in the header `X-Subline-Key`. The browser's own record of visited addresses may keep the link, which is of no use once it was opened or 10 minutes have passed.
3. Every request needs both. A cookie is shared by all ports of a host, so another server on 127.0.0.1 is sent it too. The key belongs to one origin, so that server does not get it.

- Only the SHA-256 of the secrets is on disk (`<the daemon's socket>.web/devices.json`, the file 0600, the folder 0700). They are compared in a time that does not depend on their value.
- A device expires 30 days after it was let in. `serve devices` lists the devices and `serve revoke` removes one or all. The open page of a removed device is cut within 3 seconds. A device can also leave from the page.
- After 10 wrong tokens within 10 minutes no device is let in for a while. Who sent them does not matter, because behind a tunnel or a proxy every request seems to come from this machine. Devices already let in go on.

### Reading, input and answers

Every device reads. Typing (`--input`, with files), answering what agents ask (`--answer`) and starting work (`--start`) are three permissions beside it, all off by default, and none brings another.

- A device has one only when the server was started with it and the link that let the device in gave it too. `serve pair` gives all that the server was started with, `serve pair --input`, `--answer` or `--start` what is named, and `serve pair --read-only` none.
- A device let in without one does not get it when the server is started again with it. It has to be let in again.
- The page says above the list which it has, and `serve devices` says it of each. Without typing there is no input box. Without answering the card shows the request and has no buttons.
- **A device that types can answer an agent without `--answer` too**, with keys on the agent's own screen. Withholding `--answer` takes away the card's buttons, not that.

A link made inside a session is on that session's screen. The server covers its random part and its QR code before a screen or the list goes to a device. Otherwise a device that only reads could let itself in again as one that types. A request with such a link in it is covered as well, and can then only be denied from the page, as not all of it was shown.

### What is checked of a request

Every request is checked, before who sent it is looked at. The stream is no exception.

- **`Host`**: accepted are the very address the connection reached, `localhost` and the loopback addresses when that connection is on loopback, and the names given with `--origin`. DNS rebinding, an attacker's name pointed at this address, is refused because the name is another. The port may be any, as the other end of a tunnel may have its own.
- **`Origin` and `Sec-Fetch-Site`**: requests from another origin are refused. A request that changes something (POST) must have `Origin`, and its body must be `application/json`, or `application/octet-stream` for a file. A page of another origin cannot send either without asking first, which is refused. No CORS header is sent.
- **The response's headers**: `Content-Security-Policy` allows this server's files only, and forbids inline scripts and styles and being put inside another page. There are also `no-store`, `nosniff` and `no-referrer`.
- The terminal's text is always inserted as text (`textContent`). Only `http` and `https` addresses become links, and the page they open is not told of this one. A row's cells stay in the terminal's order from left to right, and characters that turn the direction of text are left out of the states in the list and written out in the names. Without that a command waiting for permission could read as another.
- Commands run without a shell. A session is taken by its number only and a key by one of the fixed names, and text goes through standard input. Control characters in the text are refused. An answer goes as the arguments of `answer`, so on this machine other users may see a reason or an answer in the list of processes while that command runs.

### Limits

| What | The limit |
| --- | --- |
| Connections | 64 |
| Open streams | 24, and 4 for a device (past that its oldest is cut) |
| A request's headers | 16 KiB, 10 seconds |
| A request's body | 64 KiB, 10 seconds |
| Text sent | 32 KiB, 16 KiB in an answer to a request, 8000 characters in an instruction |
| A file | `remote.upload_limit`, at most 100 MB. One at a time, cut after 20 seconds of silence and after 15 minutes |
| Rows of a screen | 3000 |
| Whoever does not read an answer or the stream | cut after 30 seconds |
| One command | 20 seconds, 5 minutes for the start of work. One start at a time |
| Devices, links | 32, 8 |

## Threat model

What is protected is the text of the sessions (source code, output with secrets in it) the ability to type into them, the answers to what agents ask, and the start of agents. Typing is the same as running commands as that user. Answering and starting come close to it, as below.

| Who | What they can do | What stops the rest |
| --- | --- | --- |
| Another person or program that reaches the port | Get the page's files. They cannot tell whether there are sessions. They can take connections up to the limit, and hold up letting in new devices for 10 minutes at a time with wrong tokens | 128-bit secrets, the limits, listening on loopback by default |
| Another website open in the user's browser | Read nothing and send nothing | The checks of `Host` and `Origin`, `SameSite`, the page key |
| Text printed by a program in a session | Choose the text and the http(s) links shown. Draw something like a card on the screen | Inserting it as text only, the CSP. Pressing what is drawn does nothing. A real card is below the screen, and the list marks its session |
| An agent that wants a request allowed | Choose all of the request's text: a long one, one that says it is harmless | Showing all of it, writing out what cannot be seen, words of the page alone outside of it |
| Someone who watches the network | Behind an ssh tunnel or TLS, learn only how much passes and when | The default address, the recommended ways, the warning |
| Someone who opens the link first | Be let in as that device. The intended device sees that the link was used | 10 minutes, once. `serve devices` shows it and `serve revoke` removes it |
| Whoever has a device that was let in, a stolen phone | Read all sessions, type into them, leave files, answer or start work, as that device may | Expiry after 30 days, `serve revoke`, reading alone |

**A stolen phone that may answer** can, until it is revoked:

- allow whatever an agent asks, and take its "always" choices, which stay in the agent's settings after the phone is revoked;
- tell the agent what to do, as the reason of a denial and the free text of a question reach it as the user's words, and then allow what it asks next. While an agent works that asks, this comes to running commands as the user;
- not start anything where no agent asks, unless it has that permission too, nor answer more than the agents' requests offer.

**A stolen phone that may start work** can, until it is revoked:

- have the agent of an allowed project do anything it does without asking. `slc` never starts it in a mode that asks for nothing. But what the agent's own settings files allow without asking still holds, and where they allow everything this is the same as running commands as the user. So allow for a phone only what you would leave alone on this machine;
- start as many as it likes, one after another, and leave branches and worktrees;
- not choose another folder or agent, nor give options or commands. With `--answer` as well it can allow what its own agents ask.

A device that is removed while its file is on the way leaves no file, and while its work waits for its turn starts none. The terminal `serve` runs in has a line for each start.

**A file is what the device says it is.** The server reads kinds of pictures with code of its own that keeps within the bytes, never runs a file and never shows one on the page. Whatever reads it afterwards, an agent or a viewer, reads a file of a stranger if the phone was stolen. Text in a picture is read by an agent as text the user gave it.

`serve revoke` takes effect with the next answer. After it, look through the permissions the agents have kept. The terminal `serve` runs in has a line for each answer: the device, the request's number, and which kind of answer.

What is not protected against:

- **Programs that run as the same user**: they can use the daemon's socket directly, and do the same without this page.
- **What already controls the machine or the phone**: a browser extension, a malicious app, an unlocked phone.
- **`--listen` directly on a network that does not encrypt**: someone who watches it gets both secrets and can use them.
- **The phone's end of an ssh tunnel**: other apps on that phone reach the port too. They still need the secrets.
- **Permissions for single sessions**: a device that was let in sees all sessions. A secret that a session prints is seen too. Of links, one piped through another program and then wrapped in a narrow session is not recognised, so run `serve pair` there without a pipe.
- **Requests that are not what they seem**: any program of the same user can hold a request, in the name of any agent and session. Allowing it tells that program yes and does nothing else, but the card cannot tell it from a real one. Nor are letters marked that look like others (a Cyrillic а).
- **What a command does**: the card shows the command, not what the script it runs has in it.
- **A record**: who typed what is not kept. `serve devices` shows only when a device was last seen.
- **Availability**: someone who reaches the port and fills the limit of connections can keep other devices out. A device that types can fill the temporary folder with files.
