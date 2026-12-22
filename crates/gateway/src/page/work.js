// Starting an agent with an instruction in a project the computer's user allowed.

import { put } from "./visible.js";
import { words } from "./words.js";

const $ = (id) => document.getElementById(id);

export class Work {
  #ask;
  #started;
  #busy = false;
  /** Asked for last: an answer to an earlier look comes too late. */
  #look = 0;

  /** `ask` posts to the server; `started` is told the session and what is to be known of it. */
  constructor(ask, started) {
    this.#ask = ask;
    this.#started = started;
    $("work-form").addEventListener("submit", (e) => {
      e.preventDefault();
      this.#start();
    });
  }

  /** Reads anew what may be started. What was written stays. */
  async show() {
    const mine = (this.#look += 1);
    this.#trouble(null);
    const chosen = this.#chosen();
    const told = await this.#told("/api/projects", {});
    if (mine !== this.#look || !told) return;
    const items = told.projects.map((project) => {
      const label = document.createElement("label");
      const input = document.createElement("input");
      input.type = "radio";
      input.name = "project";
      input.value = project.id;
      input.checked = project.id === chosen || told.projects.length === 1;
      const name = put(document.createElement("b"), project.project);
      const agent = put(document.createElement("span"), project.agent);
      label.append(input, name, agent);
      return label;
    });
    $("work-projects").replaceChildren(...items);
    $("work-rest").hidden = false;
  }

  /** Nothing of a device that is no longer let in stays. */
  clear() {
    this.#look += 1;
    $("work-projects").replaceChildren();
    $("work-rest").hidden = true;
    $("work-form").reset();
    this.#trouble(null);
  }

  #chosen() {
    return $("work-form").querySelector("input[name=project]:checked")?.value;
  }

  #trouble(text) {
    $("work-trouble").hidden = !text;
    $("work-trouble").textContent = text ?? "";
  }

  /** What the server answers; null when it did not do it, which is said. */
  async #told(path, body) {
    let response;
    try {
      response = await this.#ask(path, body);
    } catch {
      this.#trouble(path === "/api/start" ? words.workUnsure : words.workLost);
      return null;
    }
    const told = await response.json().catch(() => ({}));
    if (response.ok) return told;
    const why = { slc: words.workNoSlc, start: words.workMay, branch: words.workBranchWrong, control: words.control, work: told.said, server: words.workUnsure }[told.refused];
    this.#trouble(why ?? words.workRefused);
    return null;
  }

  async #start() {
    if (this.#busy) return;
    const project = this.#chosen();
    const text = $("work-text").value;
    const branch = $("work-branch").value.trim();
    if (!project) return this.#trouble(words.workChoose);
    if (!text.trim()) {
      $("work-text").focus();
      return this.#trouble(words.workEmpty);
    }
    this.#trouble(null);
    this.#busy = true;
    $("work-start").disabled = true;
    $("work-start").textContent = words.workStarting;
    const told = await this.#told("/api/start", { project, branch: branch || null, text });
    this.#busy = false;
    $("work-start").disabled = false;
    $("work-start").textContent = words.workStart;
    if (!told) return;
    if ($("work-text").value === text) $("work-text").value = "";
    $("work-branch").value = "";
    this.#started(told.session, told.notes);
  }
}
