// Tells subline-terminal what the OpenCode in this window does: its status, its prompts and
// what it waits for. It goes with this folder; outside a subline-terminal session it does
// nothing.
import { spawn } from "node:child_process"

const LONGEST = 65536

function hook(input) {
  return new Promise((done) => {
    const child = spawn("subline-terminal", ["hook", "opencode"], { stdio: ["pipe", "ignore", "ignore"] })
    child.on("error", () => done())
    child.on("close", () => done())
    child.stdin.on("error", () => {})
    child.stdin.end(JSON.stringify(input))
  })
}

export default {
  id: "subline-terminal",
  setup(ctx) {
    if (!process.env.SUBLINE_TERMINAL_ID) return
    const cwd = process.cwd()
    const calls = new Map()
    let answer = ""
    // One at a time, so that the session is told in the order things happened.
    let last = Promise.resolve()
    const tell = (name, more = {}) => (last = last.then(() => hook({ hook_event_name: name, cwd, ...more })))

    // The conversation the event is of, when this window shows it or it is a subagent's of the
    // one shown.
    const shown = (id) => {
      const route = ctx.ui.router.current()
      if (!id || route?.type !== "session") return undefined
      const root = ctx.data.session.root(id) ?? id
      return root === (ctx.data.session.root(route.sessionID) ?? route.sessionID) ? { session_id: root, subagent: root !== id } : undefined
    }

    const heard = ({ type, data }) => {
      const of = shown(data?.sessionID ?? data?.form?.sessionID)
      if (!of) return
      switch (type) {
        case "session.inbox.enqueued":
          if (data.item?.type === "user") tell(type, { ...of, prompt: data.item.payload?.text ?? "" })
          break
        case "session.text.ended":
          if (!of.subagent) answer = String(data.text ?? "").slice(-LONGEST)
          break
        case "session.tool.input.started":
          calls.set(data.id, { tool_name: data.name })
          break
        case "session.tool.called":
          if (calls.has(data.id)) calls.get(data.id).tool_input = { path: data.input?.path ?? data.input?.filePath }
          break
        case "session.tool.success":
          tell(type, { ...of, ...calls.get(data.id) })
          calls.delete(data.id)
          break
        case "session.tool.failed":
          calls.delete(data.id)
          break
        case "session.execution.started":
          if (!of.subagent) answer = ""
          tell(type, of)
          break
        case "session.execution.succeeded":
          tell(type, { ...of, answer })
          break
        case "session.execution.failed":
        case "session.execution.interrupted":
        case "permission.replied":
        case "form.replied":
        case "form.cancelled":
          tell(type, of)
          break
        case "permission.asked":
          tell(type, { ...of, tool_name: data.action, tool_input: { command: (data.resources ?? []).join(" ") } })
          break
        case "form.created":
          tell(type, { ...of, message: data.form.fields?.map((f) => f.description ?? f.title ?? "").join("\n") || data.form.title })
          break
      }
    }
    tell("start")
    const stop = ctx.data.listen(({ details }) => heard(details))
    return async () => {
      stop()
      await tell("end")
    }
  },
}
