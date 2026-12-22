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
| Colours | `config colors` |

- The bytes of `attach --here` are not used. An attached client sets the session's size and counts as having seen it. The window on the desk must not become narrow while a phone looks.
- `capture --json` reads without attaching. It changes neither the session's size, nor its `owner`, nor its mark of new output (`unseen`). So a session read on the page still has new output in the sidebar.
- The command that reads the list runs only while at least one device looks at the page, and the devices share one. A command that reads a screen runs for each page that has a session open, and ends when that page is closed or hidden. The colours are read when a page connects.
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
- Above the input (before `#reply`) is the place between the session's screen and the input. What has to be answered about a session first goes there.

It uses the stream of a `fetch`, not a WebSocket or `EventSource`, because the request can then have a header. That header carries the page key below.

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

### Reading and input

A device types only when the server was started with `--input` and the link that let it in allowed input too. `serve pair --read-only` lets in a device that only reads. A device let in to read keeps only reading when the server is started again with `--input`. The page says above the list which it has. With reading alone there is no input box.

A link made inside a session is on that session's screen. The server covers its random part and its QR code before a screen or the list goes to a device. Otherwise a device that only reads could let itself in again as one that types.

### What is checked of a request

Every request is checked, before who sent it is looked at. The stream is no exception.

- **`Host`**: accepted are the very address the connection reached, `localhost` and the loopback addresses when that connection is on loopback, and the names given with `--origin`. DNS rebinding, an attacker's name pointed at this address, is refused because the name is another. The port may be any, as the other end of a tunnel may have its own.
- **`Origin` and `Sec-Fetch-Site`**: requests from another origin are refused. A request that changes something (POST) must have `Origin`, and its body must be `application/json`. No CORS header is sent.
- **The response's headers**: `Content-Security-Policy` allows this server's files only, and forbids inline scripts and styles and being put inside another page. There are also `no-store`, `nosniff` and `no-referrer`.
- The terminal's text is always inserted as text (`textContent`). Only `http` and `https` addresses become links, and the page they open is not told of this one. A row's cells stay in the terminal's order from left to right, and characters that turn the direction of text are left out of the names and states in the list. Without that a command waiting for permission could read as another.
- Commands run without a shell. A session is taken by its number only and a key by one of the fixed names, and text goes through standard input. Control characters in the text are refused.

### Limits

| What | The limit |
| --- | --- |
| Connections | 64 |
| Open streams | 24, and 4 for a device (past that its oldest is cut) |
| A request's headers | 16 KiB, 10 seconds |
| A request's body | 64 KiB, 10 seconds |
| Text sent | 32 KiB |
| Rows of a screen | 3000 |
| Whoever does not read an answer or the stream | cut after 30 seconds |
| One command | 20 seconds |
| Devices, links | 32, 8 |

## Threat model

What is protected is the text of the sessions (source code, output with secrets in it) and the ability to type into them. Typing is the same as running commands as that user.

| Who | What they can do | What stops the rest |
| --- | --- | --- |
| Another person or program that reaches the port | Get the page's files. They cannot tell whether there are sessions. They can take connections up to the limit, and hold up letting in new devices for 10 minutes at a time with wrong tokens | 128-bit secrets, the limits, listening on loopback by default |
| Another website open in the user's browser | Read nothing and send nothing | The checks of `Host` and `Origin`, `SameSite`, the page key |
| Text printed by a program in a session | Choose the text and the http(s) links shown | Inserting it as text only, the CSP |
| Someone who watches the network | Behind an ssh tunnel or TLS, learn only how much passes and when | The default address, the recommended ways, the warning |
| Someone who opens the link first | Be let in as that device. The intended device sees that the link was used | 10 minutes, once. `serve devices` shows it and `serve revoke` removes it |
| Whoever has a device that was let in | Read all sessions or type into them, as that device may | Expiry after 30 days, `serve revoke`, reading alone |

What is not protected against:

- **Programs that run as the same user**: they can use the daemon's socket directly, and do the same without this page.
- **What already controls the machine or the phone**: a browser extension, a malicious app, an unlocked phone.
- **`--listen` directly on a network that does not encrypt**: someone who watches it gets both secrets and can use them.
- **The phone's end of an ssh tunnel**: other apps on that phone reach the port too. They still need the secrets.
- **Permissions for single sessions**: a device that was let in sees all sessions. A secret that a session prints is seen too. Of links, one piped through another program and then wrapped in a narrow session is not recognised, so run `serve pair` there without a pipe.
- **A record**: who typed what is not kept. `serve devices` shows only when a device was last seen.
- **Availability**: someone who reaches the port and fills the limit of connections can keep other devices out.
