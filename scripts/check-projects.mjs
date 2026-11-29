// Checks the project path rule: the same folder spelled two ways must be one project.
// Run with `node --experimental-strip-types` (Node 22.6+), the way `pnpm build` does.
//
// The rule lives twice — `src/lib/projects.ts` and `plugins::path_key` in Rust — because the
// frontend has no OS to ask during a plain `vite build`. This pins the frontend half; the Rust
// test `path_keys_fold_case_only_for_a_windows_spelling` pins the other.
import assert from "node:assert/strict";
import { groupByProject, pathKey, samePath } from "../src/lib/projects.ts";

assert.equal(pathKey("/home/me/project/"), "/home/me/project");
assert.equal(pathKey("/Home/Me/Project"), "/Home/Me/Project");
assert.equal(pathKey("C:\\Work\\Project\\"), "c:\\work\\project");
assert.equal(pathKey("C:/Work/Project"), "c:/work/project");
assert.equal(pathKey("\\\\Server\\Share\\Project\\"), "\\\\server\\share\\project");

assert.ok(samePath("/a/b/", "/a/b"));
assert.ok(!samePath("/a/b", "/a/B"));
assert.ok(samePath("C:\\Work\\Proj", "c:\\work\\proj\\"));

const threads = [
  { id: "1", workspace: "/a/b/" },
  { id: "2", workspace: "/a/b" },
];
assert.equal(groupByProject(threads, "none").length, 1, "one folder, one group");

const windows = [
  { id: "1", workspace: "C:\\Work\\Proj" },
  { id: "2", workspace: "c:\\work\\proj\\" },
];
const groups = groupByProject(windows, "none");
assert.equal(groups.length, 1, "case does not split a Windows project");
assert.equal(groups[0].label, "Proj", "the label keeps the spelling that was seen first");

const mixed = [
  { id: "1", workspace: "/a/b" },
  { id: "2", workspace: "" },
];
const ordered = groupByProject(mixed, "none");
assert.equal(ordered.length, 2);
assert.equal(ordered[1].workspace, "", "threads without a project come last");

console.log("projects: ok");
