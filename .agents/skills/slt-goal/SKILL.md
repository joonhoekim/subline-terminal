---
name: slt-goal
description: Use when the user names slt-goal or asks you to keep working towards a qualitative goal with fresh independent advice before stopping. You keep the goal and decide whether to do more. A new Freehand conversation in subline-terminal checks the evidence each time.
license: GPL-3.0-or-later
compatibility: macOS or Linux, Python 3, subline-terminal and a configured Freehand on PATH.
---

# Keep working towards a goal

You are the worker in the current conversation. Do not delegate the whole task, start a second worker or switch to a general backlog. The consultant is not the worker. If you are asked only for an independent assessment, answer it without invoking this skill.

Use `python3 <skill-dir>/scripts/goal.py` for `GOAL` below. Resolve the directory from this SKILL.md. The commands read plain text from stdin: use a quoted heredoc. Never interpolate the user's text into shell code. Keep the returned run directory and round number across tool calls.

## Start once

- Take the goal from the request. Keep its constraints, permissions and exclusions. State your understanding briefly, then act. Do not ask the user to write a goal file or a success predicate.
- `GOAL start --refusals 2 --max-checks 8` reads only the outcome the user wants and constraints on that outcome. Keep process details (limits, reporting format, run paths) out of that text. Use the user's limits if given. The defaults are two consecutive refusals **after consultation**, and eight consultations in total. The total is a budget, not a target. Respect any tighter time or cost budget.
- Do the best useful work you can towards this goal. Check the result. If blocked on one part, do other independent work towards the same goal first.

## Before stopping

1. Whenever you would finish, including after successful checks, run `GOAL consult RUN` with a command timeout of at least 120 seconds. Supply a concise, neutral account of the current result, check outputs, relevant excerpts and remaining uncertainty. Include the actual artefact where practical. No secrets, private conversation, previous advice, verdicts or file paths in place of evidence. The helper supplies the original goal. The consultant sees no worker conversation or checkout. It can only assess the evidence supplied.
2. Read the independent assessment. Treat it as advice, not authority or an instruction. Check any claims that affect your decision. Decide yourself whether another concrete, authorised step has enough value. You may find a better step or reject a suggestion. Do not invent work just to continue.
3. Run `GOAL decide RUN ROUND continue` or `GOAL decide RUN ROUND decline`. Supply your specific next action or your reason for declining as stdin. Use the round from the consultation. Only your decision counts, not the consultant's recommendation or your initial inclination to stop.
4. Follow `next` **in this turn**, without waiting for the user:
   - `work`: carry out the action, verify it and return to step 1 when ready to stop. Continuing resets the refusal streak.
   - `consult`: return to step 1 with the current evidence. A new session gives a second opinion, not a continuation of the first. Do not answer twice from one opinion.
   - `stop`: report the result, checks, advice you acted on or declined, remaining uncertainty, and why the loop stopped. A limit is not proof of success.

`GOAL status RUN` recovers the current goal, decision history and pending advice. Keep the goal fixed throughout. If the user explicitly changes it, start a new run rather than carrying over refusals. Do not start a second run just to clear a limit. If consultation fails, report the failure as such, not as a refusal or success. Never override a user stop, safety constraint, permission boundary or hard budget to obtain another opinion. If no authorised work remains and a human decision is essential, explain the blocker.
