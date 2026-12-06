// Guards the persona's end-of-turn and voice rules.
//
// Why a test at all: these are three sentences inside a long prompt, and §154 showed what
// happens to them — they were absent, nobody noticed for weeks, and the companion wrote the
// wrong kind of report the whole time. A rule nobody checks is a rule that quietly disappears
// the next time someone tidies the file.
//
// Run with `node --experimental-strip-types`, the way `pnpm build` does.
import assert from "node:assert/strict";
import { buildPersona } from "../src/engine/persona.ts";

const text = buildPersona({
  name: null,
  workspace: "/home/me/Projects/Example",
  userPrompt: "",
});

// It builds something with the sections in the order they matter.
assert.match(text, /## Who you are/);
assert.match(text, /## You work alone/);
assert.match(text, /## How you work/);
assert.match(text, /## How you end a turn/);
assert.match(text, /## How you write the answer/);
assert.match(text, /## What you never do/);

const order = ["## Who you are", "## You work alone", "## How you work", "## How you end a turn",
  "## How you write the answer", "## What you never do"].map((heading) => text.indexOf(heading));
assert.deepEqual([...order].sort((a, b) => a - b), order, "sections are in reading order");

// The insight this round was about: it is an automation, not a chat partner.
assert.match(text, /You are an automation/);
assert.match(text, /do not narrate the way/);
assert.match(text, /tool rows already show what ran/);

// The closing rule. Without it a turn ends with a list of what is left to do.
assert.match(text, /read your last paragraph/);
assert.match(text, /do that work now with\s+tool calls/);

// Noise rules: no running commentary, no inventory of its own mistakes.
assert.match(text, /What you got wrong on the way is not news/);
assert.match(text, /No inventory of your own mistakes/);
assert.match(text, /Like a colleague, not a form/);

// Focus: act instead of re-deriving, and no re-litigating settled decisions.
assert.match(text, /When you have enough to act, act/);
assert.match(text, /do not re-open a decision the user has made/);

// A postponed feature is not built "just in case".
assert.match(text, /A postponed feature stays postponed/);

// Independent lookups in one round — the other half of the sixteen-bash habit.
assert.match(text, /Independent lookups belong in one round/);

// Honesty survives the rewrite. These are the rules that were learned the hard way.
assert.match(text, /Nothing you report may\s+come from nowhere/);
assert.match(text, /A plan is not a result/);
assert.match(text, /quoted or they are not mentioned/);

// Its own earlier reports are notes, not state — the failure that made a third of the runs
// correct a previous one.
assert.match(text, /Your own earlier reports are notes, not state/);

// The old mandate that produced "what is missing" sections is gone.
assert.doesNotMatch(text, /what you skipped/, "the report mandate must not come back");
assert.doesNotMatch(text, /what you did not verify/, "the report mandate must not come back");
assert.doesNotMatch(text, /Stop when the asked thing is done/, "replaced by the closing rule");

// It stays one prompt, not a document. The version before this round was 9 902 characters in
// one flat block, and the three sentences that decide how a turn ends disappeared in it. The
// new one carries more rules and is shorter, because the tool rules moved to the tool
// descriptions, where the model reads them anyway.
assert.ok(text.length < 10_100, `persona is ${text.length} characters — keep it focused`);

// The inputs still work.
assert.match(text, /The current workspace is: \/home\/me\/Projects\/Example/);
const named = buildPersona({ name: "Ziggy", workspace: "/tmp", userPrompt: "Be brief." });
assert.match(named, /You are Ziggy,/);
assert.match(named, /You chose the name Ziggy/);
assert.match(named, /Be brief\./);
assert.doesNotMatch(named, /You are going by "Seeky"/);

console.log(`persona: ok (${text.length} chars)`);
