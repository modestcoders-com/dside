/**
 * Grouping for the timeline: consecutive calls of one tool become one row.
 *
 * A companion that runs sixteen `bash` calls in a row produced sixteen identical chips — two
 * screens of "bash done" with the work between them pushed out of sight. The calls are still
 * sixteen, they are just one thing to look at.
 *
 * Only *consecutive* calls of the *same* tool group. `bash, read, bash` stays three rows,
 * because the alternation is information: it says the result of the first changed what came
 * next. A single call is never a group — the ordinary chip is the better row for it.
 *
 * Pure functions, no Vue: the list is long and this is the part worth testing.
 */
import type { MessagePart, ToolActivity } from "../types";

export type ToolEntry =
  | { kind: "part"; key: string; part: MessagePart }
  | { kind: "tools"; key: string; name: string; tools: ToolActivity[] };

export function groupTools(parts: MessagePart[]): ToolEntry[] {
  const out: ToolEntry[] = [];
  let run: ToolActivity[] = [];
  let runName = "";

  const flush = (): void => {
    if (run.length === 0) return;
    if (run.length === 1) {
      out.push({ kind: "part", key: `single:${run[0].id}`, part: { kind: "tool", tool: run[0] } });
    } else {
      out.push({ kind: "tools", key: `group:${run[0].id}`, name: runName, tools: [...run] });
    }
    run = [];
    runName = "";
  };

  for (const part of parts) {
    if (part.kind === "tool") {
      if (runName === part.tool.name) {
        run.push(part.tool);
        continue;
      }
      flush();
      run = [part.tool];
      runName = part.tool.name;
      continue;
    }
    flush();
    out.push({ kind: "part", key: `${out.length}-${part.kind}`, part });
  }
  flush();
  return out;
}

export interface GroupTally {
  done: number;
  failed: number;
  running: number;
  totalMs: number;
}

/**
 * Entries for every message, keyed by message id.
 *
 * This exists as a function rather than a `computed` in the component so that the one thing
 * worth guarding can be guarded: **every message gets entries, including user messages.** A
 * version that filled only assistant messages was shipped for an hour and left every user
 * bubble empty — the request was in the database, in the DOM, and invisible. `check-tool-groups`
 * fails if a message with a text part comes back with no entries.
 */
export function entriesByMessage<
  T extends { id: string; parts?: MessagePart[] },
>(messages: T[]): Map<string, ToolEntry[]> {
  const map = new Map<string, ToolEntry[]>();
  for (const message of messages) map.set(message.id, groupTools(message.parts ?? []));
  return map;
}

/** How a group went. `cancelled` counts as failed: the call did not produce a result. */
export function tallyTools(tools: ToolActivity[]): GroupTally {
  const tally: GroupTally = { done: 0, failed: 0, running: 0, totalMs: 0 };
  for (const tool of tools) {
    if (tool.running) tally.running += 1;
    else if (tool.isError || tool.cancelled) tally.failed += 1;
    else tally.done += 1;
    tally.totalMs += tool.durationMs ?? 0;
  }
  return tally;
}

/**
 * The one line that identifies a call inside a group: what it ran, not all of its arguments.
 * Falls back to the first line of the raw argument JSON, because a tool the app does not know
 * still has to be listed as something.
 */
export function callLine(tool: ToolActivity): string {
  if (!tool.arguments) return "";
  const firstLine = (value: string) => value.trim().split("\n")[0];
  try {
    const args = JSON.parse(tool.arguments) as Record<string, unknown>;
    for (const key of ["command", "path", "pattern", "query", "url", "claim"]) {
      const value = args[key];
      if (typeof value === "string" && value.trim()) return firstLine(value);
    }
    const anyString = Object.values(args).find(
      (value): value is string => typeof value === "string" && value.trim().length > 0,
    );
    return anyString ? firstLine(anyString) : firstLine(tool.arguments);
  } catch {
    return firstLine(tool.arguments);
  }
}
