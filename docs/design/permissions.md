# Answering an agent's permission requests from elsewhere

[← Design](../design.md) · [한국어](permissions.ko.md)

When an agent asks for permission before it uses a tool, or asks the user a question, the answer takes opening the screen of its session. When the agent's hook can return a decision, the hook leaves the request with the daemon and waits for an answer from elsewhere (another session, the workbench, a remote device).

It is off by default. It takes the setting `agents.hold_permissions = true`, and the agent connected with its [hook](status.md#claude-code-hook).

## While a request is held

- `permissions [--json]` shows the requests held: the number, the session, the agent, the tool, the folder it is to run in, all of the tool's input, the "always" choices the agent gives, the questions and their options. In the output for people, control characters, those that turn the direction of the text and those that cannot be seen are written as `\u{…}`, so that what is shown does not differ from what runs.
- `answer ID …` answers by the number.

  | Answer | Meaning |
  | --- | --- |
  | `allow` | Allows it this once |
  | `always [N]` | Allows it with the Nth "always" choice the agent gave. Only the one chosen goes back to the agent. N may be left out when there is one |
  | `deny [REASON]` | Refuses it and tells the agent why |
  | `choose ANSWER...` | One answer to each question: an option's name, or other words where the question takes them, and a JSON array (`'["S","M"]'`) for a question that takes several |

- **The agent's own screen can still be answered, and the first answer counts.** Once it is answered there, the request is over.
- When nobody answers, it is over after 9 minutes 30 seconds. The hook ends with no decision, and the agent's screen goes on waiting. Claude Code ends a hook after 10 minutes, so this is shorter.
- Answering a request that is over is an error (`no request 12: it was answered, or is over`). So is an answer that does not fit, such as `allow` to a question; the request then stays held.

## When a request is over

| `how` | When |
| --- | --- |
| `allowed`, `always`, `denied`, `chosen` | `answer` answered it |
| `elsewhere` | It was answered or stopped on the agent's screen: the hook's connection closed, the agent reported another state after it reported that it waits (OSC 7501), the tool ended (PostToolUse) or the turn did |
| `expired` | The time passed |
| `ended` | The session or its program ended, or another program came in front |

Claude Code does not end the hook when the permission is given on its screen. So the agent's own report is looked at too, not only the connection. Where the report does not reach the terminal (inside tmux), a request may stay held until the tool ends, and an answer in that time is taken but not used.

## Each agent

| Agent | Permissions | Questions |
| --- | --- | --- |
| Claude Code (checked with 2.1.355) | The `PermissionRequest` hook. The "always" choices are its `permission_suggestions` | AskUserQuestion comes through the same hook. The answers go back in the tool's input (`updatedInput.answers`). A plan's approval (ExitPlanMode) is allowed or denied |
| OpenCode 2 (checked with 2.5.1) | The plugin leaves `permission.asked` and answers with `once`, `always` or `reject` | Questions of words and options (`form.created`). A form with other fields, such as a number, or with conditions on an answer, such as a pattern, is not left |
| Codex | Not held. 0.179.0 asks on its own screen only after the `PermissionRequest` hook ended, so its screen could not be answered while the request is held | |
| Gemini CLI | Not held. Its permission notice (Notification) takes no decision back | |

- When a plan of Claude Code is allowed, it leaves plan mode and goes on asking before each edit.
- Claude Code's own screen builds its choices apart from `permission_suggestions`, so the "always" choices here may differ from those on the screen.
- What OpenCode asks with a permission (`resources`) is what its rules look at, not the call: of `cat a | sh` it has `cat a` and `sh`, and of a file written only the name. So the plugin puts the tool and its whole input beside it (`{"tool", "input", "resources", "message"}`). When the plugin did not see the call, as the window was opened after it, the request is not left. A permission that is not a tool call's has `metadata` in place of `tool` and `input`.

## Subscribing

The workbench and remote screens go on watching the requests.

- `permissions --watch` prints a line of JSON for each request held now, and then for each that comes and goes. `{"event":"pending", …}` has all the fields of `permissions --json`, and `{"event":"over","id":…,"how":…}` is one that is over.
- In the protocol, `Request::Permissions { watch: true }` is answered once with `Notice::Permissions`, and after it come `Notice::Asked` and `Notice::AskOver`. The answer is `Request::Answer`. Nothing comes back when it is taken, and `Notice::Error` when it is refused. The daemon answers a connection's requests in order, so a client that sends `Request::List` after it knows by the `Notice::Sessions` that no refusal came before.
- A client that reads too slowly is sent an error and cut off, as with `events`.
- `permissions` in `ls --json` has the numbers of the requests each session holds.

| Field | What it is |
| --- | --- |
| `id` | The request's number, not used again while the sessions live |
| `session`, `session_name` | The session that asks |
| `agent`, `tool` | The agent's command name and the tool's name |
| `cwd` | The folder the tool is to run in, as the agent told its hook; `null` when it told none. The output for people and the cards write the home folder as `~` |
| `input` | The tool's input (JSON) |
| `always` | An array of the "always" choices in words. The N of `answer ID always N` counts from 1 |
| `questions` | `question`, `header`, `options` (`label`, `description`), `several` (more than one may be chosen), `other` (words that are none of the options are taken too) |
| `since_ms`, `until_ms` | When it was asked, and when it will be over |

What can be answered follows from these. A request with `questions` takes `choose` and `deny`. Any other takes `allow`, `deny`, and `always` for each entry of `always`.

## What the daemon keeps

- Requests are in memory only: 256 KiB each, 1 MiB together, 64 in all and 16 a session at most. One beyond that is not held, and the agent asks as usual. An input is never cut short, as whoever answers would answer to something not seen whole.
- They are not handed over in a hot restart. The hook connects again and leaves its request under the same number. A watcher may see it over (with a `how` of `null`) and come again.

## Who can answer

- **Any process of the same user that reaches the daemon's socket can answer.** So can a session an agent started, and a command an agent's tool runs. Know this before you turn it on.
- `answer` called in the session that asks is refused. With `agents.answers = "user"` it is refused from every session ([Answering a session that waits](agents.md#answering-a-session-that-waits)). Both guard against mistakes and are no security boundary.
- **The descendants of the session that asks cannot be kept from answering, and there is no such setting.** The session's number is what the client says of itself (`SUBLINE_TERMINAL_ID`), and can be removed. Following the ancestors of the connecting process does not help either, as a process can leave its parent. And a program of the same user can type into that terminal with `send`, without this. A setting that only looks as if it kept them out would be worse than none.
- Where that matters, leave this off, or run the agent where it cannot reach the socket (another user, a sandbox).
