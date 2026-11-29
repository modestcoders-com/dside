/**
 * Project helpers. A "project" is a folder under the project base; a thread belongs to at
 * most one. Nothing here guesses: a thread whose folder is gone still gets a group, so it
 * does not silently disappear from the rail.
 */

export interface ProjectFolder {
  name: string;
  path: string;
}

/** The last segment of a path — how a project is called in the rail. */
export function projectLabel(path: string): string {
  return path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || path;
}

/** A folder path without its trailing separators, for display. */
export function trimPath(path: string): string {
  return path.trim().replace(/[\\/]+$/, "");
}

/**
 * A path spelled the way Windows spells one: a drive letter or a UNC prefix. The file system
 * on such a drive ignores case, so `C:\Work\Proj` and `c:\work\proj` are the same folder.
 * The rule is decided by the path, not by the OS this code runs on, so it is the same in a
 * `vite build` (which knows no platform) and in the Rust `plugins::path_key` — keep the two in
 * sync when either changes.
 */
const WINDOWS_SPELLING = /^(?:[a-zA-Z]:|[\\/]{2})/;

/** The comparison key for a folder. Display the path itself, compare this. */
export function pathKey(path: string): string {
  const trimmed = trimPath(path);
  return WINDOWS_SPELLING.test(trimmed) ? trimmed.toLowerCase() : trimmed;
}

/** Compares two folders the way the file system might spell them (trailing slashes, case). */
export function samePath(a: string, b: string): boolean {
  return pathKey(a) === pathKey(b);
}

/** True when `path` is a direct child of `root`. */
export function isDirectChild(root: string, path: string): boolean {
  if (!root || !path) return false;
  const trim = (value: string) => value.replace(/[\\/]+$/, "");
  const parent = trim(root);
  const child = trim(path);
  const rest = child.startsWith(`${parent}/`) || child.startsWith(`${parent}\\`)
    ? child.slice(parent.length + 1)
    : "";
  return rest.length > 0 && !/[\\/]/.test(rest);
}

export interface ProjectGroup<T> {
  /** Empty for the "no project" group. */
  workspace: string;
  label: string;
  threads: T[];
}

/**
 * Threads grouped by their project, in the order the groups first appear. Threads without a
 * workspace collect in one group at the end — the same place the dropdown offers them.
 */
export function groupByProject<T extends { id: string; workspace: string }>(
  threads: T[],
  emptyLabel: string,
): ProjectGroup<T>[] {
  const groups = new Map<string, ProjectGroup<T>>();
  const loose: ProjectGroup<T> = { workspace: "", label: emptyLabel, threads: [] };

  for (const thread of threads) {
    if (!thread.workspace.trim()) {
      loose.threads.push(thread);
      continue;
    }
    // The key folds case on a Windows path; the group keeps the first spelling for display
    // and for the folder a click activates.
    const key = pathKey(thread.workspace);
    const group = groups.get(key) ?? {
      workspace: trimPath(thread.workspace),
      label: projectLabel(thread.workspace),
      threads: [],
    };
    group.threads.push(thread);
    groups.set(key, group);
  }

  const ordered = [...groups.values()];
  if (loose.threads.length) ordered.push(loose);
  return ordered;
}
