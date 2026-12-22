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

// The hook held open for what `input` asks: `then` is given what was decided elsewhere, if
// anything was. Returns what ends it, for when OpenCode has its answer.
function hold(input, then) {
  let out = ""
  const child = spawn("subline-terminal", ["hook", "opencode"], { stdio: ["pipe", "pipe", "ignore"] })
  child.on("error", () => {})
  child.stdin.on("error", () => {})
  child.stdout.on("data", (data) => (out += data))
  child.on("close", () => {
    if (!out) return
    // Answered in OpenCode at the same moment, its answer is refused here and stands there.
    try {
      Promise.resolve(then(JSON.parse(out))).catch(() => {})
    } catch {}
  })
  child.stdin.end(JSON.stringify(input))
  return () => child.kill()
}

export default {
  id: "subline-terminal",
  setup(ctx) {
    if (!process.env.SUBLINE_TERMINAL_ID) return
    const cwd = process.cwd()
    const calls = new Map()
    const held = new Map()
    const release = (id) => {
      held.get(id)?.()
      held.delete(id)
    }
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
      // Whatever this window shows by now.
      if (["permission.replied", "form.replied", "form.cancelled"].includes(type)) release(data.requestID ?? data.id)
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
          if (calls.has(data.id)) calls.get(data.id).input = data.input
          break
        case "session.tool.success": {
          const { tool_name, input } = calls.get(data.id) ?? {}
          tell(type, { ...of, tool_name, tool_input: { path: input?.path ?? input?.filePath } })
          calls.delete(data.id)
          break
        }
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
          tell(type, of)
          break
        case "permission.replied":
        case "form.replied":
        case "form.cancelled":
          tell(type, of)
          break
        case "permission.asked": {
          tell(type, { ...of, tool_name: data.action, tool_input: { command: (data.resources ?? []).join(" ") } })
          // The resources are what its rules look at: a command without what joins its parts, a
          // file without what is written. Whoever answers has to see the call itself, so one
          // that was made before this window listened is left to OpenCode's own prompt.
          const call = calls.get(data.source?.id)
          if (data.source && !call?.input) break
          const { action, resources, message, metadata } = data
          const what = call ? { tool: call.tool_name, input: call.input } : { metadata }
          held.set(
            data.id,
            hold(
              { hook_event_name: "permission.hold", cwd, tool_name: action, tool_input: { ...what, resources, message }, save: data.save },
              ({ decision, message }) =>
                ctx.client.permission.reply({ sessionID: data.sessionID, requestID: data.id, decision, ...(message ? { message } : {}) }),
            ),
          )
          break
        }
        case "form.created":
          tell(type, { ...of, message: data.form.fields?.map((f) => f.description ?? f.title ?? "").join("\n") || data.form.title })
          held.set(
            data.form.id,
            hold({ hook_event_name: "form.hold", cwd, title: data.form.title, fields: data.form.fields }, ({ answer, message }) => {
              const form = { sessionID: data.form.sessionID, formID: data.form.id }
              return answer
                ? ctx.data.session.form.reply({ ...form, answer })
                : ctx.data.session.form.cancel({ ...form, ...(message ? { message } : {}) })
            }),
          )
          break
      }
    }
    tell("start")
    const stop = ctx.data.listen(({ details }) => heard(details))
    return async () => {
      stop()
      for (const id of [...held.keys()]) release(id)
      await tell("end")
    }
  },
}
