// Checks the timeline grouping: which calls collapse into one row, and what the row says.
// Run with `node --experimental-strip-types`, the way `pnpm build` does.
import assert from "node:assert/strict";
import { callLine, entriesByMessage, groupTools, tallyTools } from "../src/lib/toolGroups.ts";

const tool = (id, name, extra = {}) => ({
  kind: "tool",
  tool: { id, name, arguments: "{}", ...extra },
});
const text = (value) => ({ kind: "text", text: value });

// A single call stays a single row: the ordinary chip is better than a group of one.
{
  const entries = groupTools([tool("a", "bash")]);
  assert.equal(entries.length, 1);
  assert.equal(entries[0].kind, "part");
}

// Sixteen calls in a row become one row that still knows it is sixteen.
{
  const parts = Array.from({ length: 16 }, (_, i) => tool(`b${i}`, "bash"));
  const entries = groupTools(parts);
  assert.equal(entries.length, 1);
  assert.equal(entries[0].kind, "tools");
  assert.equal(entries[0].tools.length, 16);
  assert.equal(entries[0].name, "bash");
}

// Alternation is information: bash, read, bash is three rows, not one.
{
  const entries = groupTools([tool("1", "bash"), tool("2", "read"), tool("3", "bash")]);
  assert.equal(entries.length, 3);
  assert.deepEqual(
    entries.map((entry) => (entry.kind === "part" ? entry.part.tool.name : entry.name)),
    ["bash", "read", "bash"],
  );
}

// Two in a row is already a group; one is not.
{
  const entries = groupTools([tool("1", "grep"), tool("2", "grep")]);
  assert.equal(entries.length, 1);
  assert.equal(entries[0].kind, "tools");
}

// Text between calls ends the run — the answer separates them for a reason.
{
  const entries = groupTools([tool("1", "bash"), tool("2", "bash"), text("done"), tool("3", "bash")]);
  assert.equal(entries.length, 3);
  assert.equal(entries[1].kind, "part");
  assert.equal(entries[1].part.kind, "text");
}

// The tally is what the header shows: a failure has to be visible without opening anything.
{
  const tally = tallyTools([
    { id: "1", name: "bash", durationMs: 10 },
    { id: "2", name: "bash", durationMs: 5, isError: true },
    { id: "3", name: "bash", durationMs: 7, running: true },
    { id: "4", name: "bash", durationMs: 3, cancelled: true },
  ]);
  assert.deepEqual(tally, { done: 1, failed: 2, running: 1, totalMs: 25 });
}

// The line inside a group names what the call did, not its whole JSON.
{
  assert.equal(
    callLine({ id: "1", name: "bash", arguments: '{"command":"cargo test --lib"}' }),
    "cargo test --lib",
  );
  assert.equal(callLine({ id: "2", name: "read", arguments: '{"path":"src/main.rs"}' }), "src/main.rs");
  assert.equal(
    callLine({ id: "3", name: "bash", arguments: '{"command":"ls -la\\nfind ."}' }),
    "ls -la",
    "only the first line: a group row is one row",
  );
  assert.equal(callLine({ id: "4", name: "bash", arguments: "not json" }), "not json");
  assert.equal(callLine({ id: "5", name: "bash" }), "");
}

// The regression that shipped for an hour: user messages got no entries and rendered as empty
// bubbles. Their text is a part like any other, so it has to survive grouping.
{
  const map = entriesByMessage([
    { id: "u1", parts: [{ kind: "text", text: "Wie ist der aktuelle Stand?" }] },
    { id: "u2", parts: [] },
    { id: "a1", parts: [{ kind: "text", text: "Antwort" }, tool("t1", "bash"), tool("t2", "bash")] },
  ]);
  const user = map.get("u1");
  assert.ok(user && user.length === 1, "a user message keeps its text part");
  assert.equal(user[0].part.kind, "text");
  assert.equal(user[0].part.text, "Wie ist der aktuelle Stand?");
  assert.deepEqual(map.get("u2"), [], "an empty message yields no entries, not undefined");
  assert.equal(map.get("a1").length, 2, "text plus one group");
}

console.log("tool groups: ok");
