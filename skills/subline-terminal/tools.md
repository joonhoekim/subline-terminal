# Tools that go well with sessions

None of these is needed: the last column does without. Use one when it is there already and fits the work. Do not install one, and do not suggest it unless the user asks about tools.

| When | Tool | Without it |
| --- | --- | --- |
| A member needs a git worktree of its own | [worktrunk](https://worktrunk.dev): `wt switch --create NAME --base @ --no-cd --format json`, then start the member in the `path` it prints | `git worktree add` |
| The user is to review a diff | [Plannotator](https://plannotator.ai): its own tool when you have it, otherwise `plannotator review --base BRANCH DIR`, DIR being the work tree and BRANCH what it was made from | Ask in the conversation |
| You need what an agent did in an earlier conversation | [ctx](https://ctx.rs): `ctx search 'the words'` | `git log`, or ask the user |
| You check a page that a session serves | [Chrome DevTools MCP](https://github.com/ChromeDevTools/chrome-devtools-mcp), as tools of your own | `curl`, or ask the user to look |

- worktrunk may ask for approval of commands the repository has it run. Leave that to the user, and use `git worktree add`.
- Plannotator opens a page in the user's browser. The command ends when the user has answered there, and prints the answer: run it in the background with your own tool for that. A member leaves it to its lead.
