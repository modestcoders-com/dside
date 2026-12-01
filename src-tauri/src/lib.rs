use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

mod browser;
mod capture;
mod child_env;
mod db;
mod engine;
mod git_panel;
mod jsonrpc;
mod logs;
mod memory_check;
mod plugins;
mod preview;
#[cfg(target_os = "linux")]
mod portal;
mod pty;
mod secret;
mod skills;
mod tray;
mod test_bridge;
mod update;

// ---------------------------------------------------------------------------
// Editor detection
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorCandidate {
    id: String,
    label: String,
    family: String,
    exec: String,
    args: Vec<String>,
    source: String,
}

struct KnownEditor {
    id: &'static str,
    label: &'static str,
    family: &'static str,
    bin: &'static str,
    tokens: &'static [&'static str],
}

const KNOWN_EDITORS: &[KnownEditor] = &[
    KnownEditor {
        id: "code-insiders",
        label: "Visual Studio Code Insiders",
        family: "vscode",
        bin: "code-insiders",
        tokens: &["code-insiders", "visual studio code - insiders"],
    },
    KnownEditor {
        id: "code-oss",
        label: "Code - OSS",
        family: "vscode",
        bin: "code-oss",
        tokens: &["code-oss", "code - oss"],
    },
    KnownEditor {
        id: "codium",
        label: "VSCodium",
        family: "vscode",
        bin: "codium",
        tokens: &["codium", "vscodium"],
    },
    KnownEditor {
        id: "code",
        label: "Visual Studio Code",
        family: "vscode",
        bin: "code",
        tokens: &["code", "visual studio code"],
    },
    KnownEditor {
        id: "zed",
        label: "Zed",
        family: "zed",
        bin: "zed",
        tokens: &["zed"],
    },
    KnownEditor {
        id: "cursor",
        label: "Cursor",
        family: "cursor",
        bin: "cursor",
        tokens: &["cursor"],
    },
    KnownEditor {
        id: "windsurf",
        label: "Windsurf",
        family: "windsurf",
        bin: "windsurf",
        tokens: &["windsurf"],
    },
];

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn split_command_line(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in input.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                } else if ch.is_whitespace() {
                    if !current.is_empty() {
                        parts.push(std::mem::take(&mut current));
                    }
                } else {
                    current.push(ch);
                }
            }
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn strip_field_codes(command: &str) -> String {
    split_command_line(command)
        .into_iter()
        .filter(|part| !part.starts_with('%'))
        .collect::<Vec<_>>()
        .join(" ")
}

fn match_known(file_stem: &str, exec_first: &str) -> Option<&'static KnownEditor> {
    let stem = file_stem.to_lowercase();
    let exec = exec_first.to_lowercase();
    let mut best: Option<(&'static KnownEditor, usize)> = None;

    for known in KNOWN_EDITORS {
        for token in known.tokens {
            let token = token.to_lowercase();
            let hit = stem == token
                || stem.starts_with(&format!("{token}."))
                || stem.starts_with(&format!("{token}-"))
                || stem.ends_with(&format!(".{token}"))
                || stem.ends_with(&format!("_{token}"))
                || stem.ends_with(&format!("-{token}"))
                || exec == token;
            if hit && best.map(|(_, len)| token.len() > len).unwrap_or(true) {
                best = Some((known, token.len()));
            }
        }
    }

    best.map(|(known, _)| known)
}

fn desktop_directories() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    if let Some(home) = home_dir() {
        dirs.push(home.join(".local/share/applications"));
        dirs.push(home.join(".local/share/flatpak/exports/share/applications"));
    }
    dirs
}

fn parse_desktop_entry(content: &str) -> Option<(String, String)> {
    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Name=") {
            if name.is_none() {
                name = Some(rest.trim().to_string());
            }
        } else if let Some(rest) = line.strip_prefix("Exec=") {
            if exec.is_none() {
                exec = Some(rest.trim().to_string());
            }
        }
    }
    Some((name?, exec?))
}

fn detect_editors_impl() -> Vec<EditorCandidate> {
    let mut found: Vec<EditorCandidate> = Vec::new();

    // 1) Binaries on PATH (native installs).
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for known in KNOWN_EDITORS {
                let candidate = dir.join(known.bin);
                if is_executable_file(&candidate) {
                    // Windows' canonicalize yields a `\\?\` path; the launcher below wants
                    // a plain path. Unix keeps the resolved target (symlinks, AppImages).
                    let resolved = if cfg!(windows) {
                        candidate.clone()
                    } else {
                        fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone())
                    };
                    found.push(EditorCandidate {
                        id: known.id.to_string(),
                        label: known.label.to_string(),
                        family: known.family.to_string(),
                        // Quote it: the exec goes through the same command-line splitter as
                        // the desktop entries, and `C:\Program Files\…` must stay one part.
                        exec: format!("\"{}\"", resolved.to_string_lossy()),
                        args: Vec::new(),
                        source: "path".to_string(),
                    });
                }
            }
        }
    }

    // 2) Desktop entries (covers Flatpak/Snap/AppImage and non-PATH installs).
    for dir in desktop_directories() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !file_name.ends_with(".desktop") {
                continue;
            }
            let stem = file_name.trim_end_matches(".desktop").to_string();
            if stem.ends_with("-url-handler") {
                continue;
            }
            let Ok(content) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let Some((_name, exec)) = parse_desktop_entry(&content) else {
                continue;
            };
            let parts = split_command_line(&exec);
            if parts
                .iter()
                .any(|part| part == "--open-url" || part == "--unity-launch")
            {
                continue;
            }
            let Some(first) = parts.first() else { continue };
            if first.ends_with(".desktop") {
                continue;
            }
            // A `.desktop` file can outlive its program: a package removed without cleaning up,
            // or an AppImage moved to another folder. The listing used to trust the entry, so a
            // dead launcher appeared as an installed editor and every click on it failed with
            // "No such file or directory". The PATH branch has always checked; this one now
            // does too. `flatpak` and `snap` are launchers, so they are checked by name.
            if resolve_program(first).is_none() {
                continue;
            }
            let Some(known) = match_known(&stem, first) else {
                continue;
            };
            let source = if exec.contains("flatpak") {
                "flatpak"
            } else {
                "desktop"
            };
            found.push(EditorCandidate {
                id: known.id.to_string(),
                label: known.label.to_string(),
                family: known.family.to_string(),
                exec: strip_field_codes(&exec),
                args: Vec::new(),
                source: source.to_string(),
            });
        }
    }

    // 3) Deduplicate by resolved program, then disambiguate repeated labels.
    let mut best: Vec<EditorCandidate> = Vec::new();
    for candidate in found {
        let key = dedupe_key(&candidate);
        match best
            .iter()
            .position(|existing| dedupe_key(existing) == key)
        {
            Some(index) => {
                if rank(&candidate) < rank(&best[index]) {
                    best[index] = candidate;
                }
            }
            None => best.push(candidate),
        }
    }
    let mut unique = best;

    let mut seen_labels: Vec<String> = Vec::new();
    for candidate in unique.iter_mut() {
        if seen_labels.iter().any(|label| label == &candidate.label) {
            candidate.label = format!("{} ({})", candidate.label, source_label(&candidate.source));
        }
        seen_labels.push(candidate.label.clone());
    }

    unique.sort_by(|a, b| {
        rank(a).cmp(&rank(b)).then_with(|| a.label.cmp(&b.label))
    });
    unique
}

fn source_label(source: &str) -> &'static str {
    match source {
        "path" => "native",
        "flatpak" => "Flatpak",
        "desktop" => "Desktop",
        _ => "other",
    }
}

fn rank(candidate: &EditorCandidate) -> u8 {
    match candidate.source.as_str() {
        "path" => 0,
        "flatpak" => 1,
        "desktop" => 2,
        _ => 3,
    }
}

fn resolve_program(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        return fs::canonicalize(program).ok();
    }
    let path_var = std::env::var("PATH").ok()?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if is_executable_file(&candidate) {
            return Some(fs::canonicalize(&candidate).unwrap_or(candidate));
        }
    }
    None
}

fn dedupe_key(candidate: &EditorCandidate) -> String {
    let program = split_command_line(&candidate.exec)
        .into_iter()
        .next()
        .unwrap_or_default();
    let base = Path::new(&program)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| program.clone());

    // Flatpak/Snap share one launcher binary, so the app identity lives in the
    // arguments — keep the full command line as the key.
    if base == "flatpak" || base == "snap" {
        return candidate.exec.clone();
    }

    resolve_program(&program)
        .map(|resolved| resolved.to_string_lossy().to_string())
        .unwrap_or(program)
}

#[tauri::command]
fn detect_editors() -> Vec<EditorCandidate> {
    let found = detect_editors_impl();
    // One line per call: "no editor found" in the UI is otherwise impossible to tell apart
    // from "the scan found nothing in this environment".
    crate::log_line!(
        "editors: {} found [{}]",
        found.len(),
        found
            .iter()
            .map(|candidate| candidate.id.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    found
}

#[tauri::command]
fn open_workspace_in_editor(editor_id: String, workspace: String) -> Result<(), String> {
    let candidates = detect_editors_impl();
    let chosen = candidates
        .into_iter()
        .find(|candidate| candidate.id == editor_id)
        .ok_or_else(|| format!("editor not found: {editor_id}"))?;

    let mut parts = split_command_line(&chosen.exec);
    if parts.is_empty() {
        return Err("empty editor command".to_string());
    }
    let program = parts.remove(0);
    let mut args = parts;
    args.extend(chosen.args);
    crate::log_line!(
        "editor: opening {program} in {}",
        if workspace.is_empty() {
            "(no workspace)"
        } else {
            &workspace
        }
    );
    if !workspace.is_empty() {
        args.push(workspace);
    }

    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;

        // PATH advertises VS Code and friends as a `code` shim next to `code.cmd`.
        // Windows cannot execute either directly; prefer the .cmd sibling and hide the
        // console window the shim would otherwise flash.
        let extension = Path::new(&program)
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase());
        let script = match extension.as_deref() {
            Some("cmd") | Some("bat") => Some(PathBuf::from(&program)),
            _ if extension.is_none() => {
                let sibling = PathBuf::from(format!("{program}.cmd"));
                sibling.is_file().then_some(sibling)
            }
            _ => None,
        };
        let mut command = match script {
            Some(shim) => {
                let mut command = Command::new("cmd");
                command.arg("/C").arg(shim);
                command
            }
            None => Command::new(&program),
        };
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        command
    };
    #[cfg(not(windows))]
    let mut command = Command::new(&program);

    command
        .args(args)
        .spawn()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                format!("{program} is not there any more — the editor was removed or moved. Choose another one.")
            } else {
                format!("{program}: {error}")
            }
        })?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Workspace filesystem
// ---------------------------------------------------------------------------

const IGNORED_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    "dist",
    ".cache",
    "__pycache__",
    ".venv",
    "venv",
    ".svn",
    ".hg",
    ".pnpm-store",
];

const MAX_CHILDREN: usize = 400;
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeDto {
    name: String,
    path: String,
    is_folder: bool,
    children: Vec<NodeDto>,
    expanded: bool,
    language: Option<String>,
    /// Whether `children` were actually read. Folders beyond the depth limit are not
    /// loaded yet, and the frontend fetches them when the user expands them.
    loaded: bool,
}

fn read_dir_nodes(dir: &Path, depth: u32) -> Vec<NodeDto> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut collected: Vec<(String, PathBuf, bool)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if IGNORED_DIRS.contains(&name.as_str()) {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        collected.push((name, entry.path(), file_type.is_dir()));
    }

    collected.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));

    let mut folders: Vec<NodeDto> = Vec::new();
    let mut files: Vec<NodeDto> = Vec::new();

    for (name, path, is_folder) in collected.into_iter().take(MAX_CHILDREN) {
        let descend = is_folder && depth > 0;
        let children = if descend {
            read_dir_nodes(&path, depth - 1)
        } else {
            Vec::new()
        };
        let node = NodeDto {
            name,
            path: path.to_string_lossy().to_string(),
            is_folder,
            children,
            expanded: false,
            language: None,
            loaded: descend,
        };
        if is_folder {
            folders.push(node);
        } else {
            files.push(node);
        }
    }

    folders.extend(files);
    folders
}

#[tauri::command]
fn read_workspace_tree(root: String, depth: Option<u32>) -> Result<Vec<NodeDto>, String> {
    let path = PathBuf::from(&root);
    match fs::metadata(&path) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(format!("workspace {root} is not a directory")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!("workspace {root} does not exist"));
        }
        Err(error) => return Err(format!("workspace {root}: {error}")),
    }
    Ok(read_dir_nodes(&path, depth.unwrap_or(1).min(6)))
}

/// One directory level. The file tree calls this when a folder is expanded, so opening a
/// small subfolder never means walking the whole tree first.
#[tauri::command]
fn read_dir_children(path: String) -> Result<Vec<NodeDto>, String> {
    let target = PathBuf::from(&path);
    if !target.is_dir() {
        return Err(format!("path {path} does not exist or is not a directory"));
    }
    Ok(read_dir_nodes(&target, 0))
}

#[tauri::command]
fn read_text_file(path: String) -> Result<String, String> {
    let target = PathBuf::from(&path);
    let meta = fs::metadata(&target).map_err(|error| error.to_string())?;
    if !meta.is_file() {
        return Err("not a file".to_string());
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err("file too large".to_string());
    }
    fs::read_to_string(&target).map_err(|error| error.to_string())
}

/// The folders a project base contains, for the dropdown in the left rail. Directories only,
/// nothing filtered by name: deciding which folder "is a project" would be a guess, and a
/// hidden folder the user expects to see is worse than one that is not a project.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectFolder {
    name: String,
    path: String,
}

#[tauri::command]
fn list_project_folders(root: String) -> Result<Vec<ProjectFolder>, String> {
    // A dropdown cannot show an unbounded list, and a wrong base (the home directory) is
    // exactly the case that produces one.
    const MAX_FOLDERS: usize = 500;

    let target = PathBuf::from(&root);
    if !target.is_dir() {
        return Err(format!("path {root} does not exist or is not a directory"));
    }

    let mut folders = Vec::new();
    for entry in fs::read_dir(&target).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        folders.push(ProjectFolder {
            name: entry.file_name().to_string_lossy().to_string(),
            path: path.to_string_lossy().to_string(),
        });
        if folders.len() >= MAX_FOLDERS {
            break;
        }
    }
    folders.sort_by_key(|folder| folder.name.to_lowercase());
    Ok(folders)
}

/// Reads a binary file as base64 so the webview can preview it (PDF). Capped, so a stray
/// click on a huge file cannot eat the webview's memory.
#[tauri::command]
fn read_file_base64(path: String) -> Result<String, String> {
    const MAX_BYTES: u64 = 40 * 1024 * 1024;

    let target = PathBuf::from(&path);
    let meta = std::fs::metadata(&target).map_err(|error| error.to_string())?;
    if !meta.is_file() {
        return Err("not a file".to_string());
    }
    if meta.len() > MAX_BYTES {
        return Err("file too large for preview".to_string());
    }

    let bytes = std::fs::read(&target).map_err(|error| error.to_string())?;
    Ok(base64_encode(&bytes))
}

/// The snapshots of one file, newest first. The path is normalized with the same helper the
/// engine used when it recorded the snapshot, so separators from the tree and the model agree.
#[tauri::command]
fn file_versions(
    db: tauri::State<'_, db::Db>,
    path: String,
    limit: Option<i64>,
) -> Result<Vec<db::FileVersionInfo>, String> {
    let path = engine::tools::stable_path(Path::new(&path));
    db.file_versions(&path, limit.unwrap_or(80))
}

#[tauri::command]
fn file_version_content(db: tauri::State<'_, db::Db>, id: i64) -> Result<Option<String>, String> {
    Ok(db.file_version(id)?.content)
}

/// Puts a snapshot back. The current state is saved as another snapshot first, so a revert
/// is itself undoable. A snapshot from before the file existed removes the file again.
fn revert_file_version(db: &db::Db, id: i64, session_id: &str) -> Result<String, String> {
    let version = db.file_version(id)?;
    let path = PathBuf::from(&version.info.path);

    match fs::read_to_string(&path) {
        Ok(current) => {
            let _ = db.insert_file_version(
                &version.info.path,
                Some(&current),
                true,
                session_id,
                "revert",
                "",
                None,
            );
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let _ = db.insert_file_version(
                &version.info.path,
                None,
                false,
                session_id,
                "revert",
                "",
                None,
            );
        }
        Err(error) => return Err(error.to_string()),
    }

    if version.info.existed {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(&path, version.content.unwrap_or_default())
            .map_err(|error| error.to_string())?;
    } else {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }

    Ok(version.info.path)
}

#[tauri::command]
fn file_revert(
    db: tauri::State<'_, db::Db>,
    id: i64,
    session_id: Option<String>,
) -> Result<String, String> {
    revert_file_version(db.inner(), id, &session_id.unwrap_or_default())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TurnFileDiff {
    path: String,
    before: String,
    after: String,
    existed_before: bool,
    exists_after: bool,
    origin: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TurnDiff {
    turn_id: String,
    files: Vec<TurnFileDiff>,
    can_undo: bool,
}

/// The changed files of the most recent turn that touched the disk. The first snapshot per
/// path is the state before the turn; the file on disk is the state after it.
fn build_turn_diff(db: &db::Db, session_id: &str) -> Result<Option<TurnDiff>, String> {
    let Some(turn_id) = db.latest_turn_id(session_id)? else {
        return Ok(None);
    };
    let versions = db.turn_versions(session_id, &turn_id)?;
    if versions.is_empty() {
        return Ok(None);
    }

    let mut files = Vec::new();
    let mut can_undo = true;
    for version in versions {
        if db.has_later_version(&version.path, version.id, &turn_id)? {
            can_undo = false;
        }
        let path = PathBuf::from(&version.path);
        let exists_after = path.exists();
        let after = if exists_after {
            fs::read_to_string(&path).map_err(|error| error.to_string())?
        } else {
            String::new()
        };
        files.push(TurnFileDiff {
            path: version.path,
            before: if version.existed {
                version.content.unwrap_or_default()
            } else {
                String::new()
            },
            after,
            existed_before: version.existed,
            exists_after,
            origin: version.origin,
        });
    }

    Ok(Some(TurnDiff {
        turn_id,
        files,
        can_undo,
    }))
}

#[tauri::command]
fn turn_diff(db: tauri::State<'_, db::Db>, session_id: String) -> Result<Option<TurnDiff>, String> {
    build_turn_diff(db.inner(), &session_id)
}

/// Reverts every file of a turn to its first snapshot. The current state is backed up by
/// `revert_file_version` first, so a turn undo is itself undoable from the file history.
fn revert_turn(db: &db::Db, session_id: &str, turn_id: &str) -> Result<Vec<String>, String> {
    let versions = db.turn_versions(session_id, turn_id)?;
    if versions.is_empty() {
        return Err("no file changes in this turn".to_string());
    }
    for version in &versions {
        if db.has_later_version(&version.path, version.id, turn_id)? {
            return Err(format!(
                "{} changed after this turn; use the file history",
                version.path
            ));
        }
    }

    let mut restored = Vec::new();
    for version in versions {
        restored.push(revert_file_version(db, version.id, session_id)?);
    }
    Ok(restored)
}

#[tauri::command]
fn turn_revert(
    db: tauri::State<'_, db::Db>,
    session_id: String,
    turn_id: String,
) -> Result<Vec<String>, String> {
    revert_turn(db.inner(), &session_id, &turn_id)
}

/// Hand-rolled to avoid another dependency; sixteen lines and easy to test.
pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);

    for chunk in bytes.chunks(3) {
        let first = chunk[0] as u32;
        let second = *chunk.get(1).unwrap_or(&0) as u32;
        let third = *chunk.get(2).unwrap_or(&0) as u32;
        let combined = (first << 16) | (second << 8) | third;

        out.push(TABLE[(combined >> 18) as usize & 63] as char);
        out.push(TABLE[(combined >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(combined >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[combined as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Where the app keeps its state: database, attachments, screenshots, the secret fallback.
///
/// A packaged build normally gets its own directory — Flatpak points at
/// `~/.var/app/<id>/data`. That is right for isolation and wrong for a user who already ran the
/// AppImage: two installations, two empty conversations, and the honest question why the chat
/// is gone. So the sandboxed build uses the same directory as the other one; the manifest mounts
/// it (`--filesystem=xdg-data/com.deepvibe.ds-ide`).
///
/// Only one of them should run at a time. Both write the same SQLite file, and while WAL and a
/// busy timeout keep that from breaking, two windows fighting over one conversation is a
/// misunderstanding waiting to happen.
pub fn data_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    if std::env::var_os("FLATPAK_ID").is_some() {
        if let Some(home) = home_dir() {
            let shared = home.join(".local/share/com.deepvibe.ds-ide");
            if shared.is_dir() || std::fs::create_dir_all(&shared).is_ok() {
                return Ok(shared);
            }
        }
    }
    app.path().app_data_dir().map_err(|error| error.to_string())
}

/// Puts the project into the window title. Several instances can be open at once, and the
/// task bar lists them by title — "DS·IDE" twice tells the user nothing about which is which.
/// A window without a project keeps the plain name.
/// The window title for a workspace, split out so the rule is testable without a window.
fn project_window_title(workspace: &str) -> String {
    let trimmed = workspace.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed == "/" {
        return "DS·IDE".to_string();
    }
    match trimmed.rsplit(['/', '\\']).next().filter(|name| !name.is_empty()) {
        Some(project) => format!("DS·IDE — {project}"),
        None => "DS·IDE".to_string(),
    }
}

#[tauri::command]
fn set_project_title(window: tauri::Window, workspace: String) -> Result<(), String> {
    window
        .set_title(&project_window_title(&workspace))
        .map_err(|error| error.to_string())
}

/// The user's home directory, on every platform.
///
/// This used to be `std::env::var("HOME")` in eight places, with `"."` as the fallback. Windows
/// does not set `HOME`, so a packaged build fell back to a single dot — which then became the
/// workspace, the skills folder and the folder picker's starting point. Measured on Windows 11:
/// both path fields in Settings showed `.`, and the picker could not list anything because there
/// is no directory named `.` to open from there.
pub fn home_dir() -> Option<PathBuf> {
    for key in ["HOME", "USERPROFILE"] {
        if let Some(value) = std::env::var_os(key).filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(value));
        }
    }
    // A Windows service account has neither: it gets drive and path separately.
    let drive = std::env::var_os("HOMEDRIVE").filter(|value| !value.is_empty())?;
    let path = std::env::var_os("HOMEPATH").filter(|value| !value.is_empty())?;
    let mut combined = drive;
    combined.push(path);
    Some(PathBuf::from(combined))
}

#[tauri::command]
fn default_workspace() -> String {
    // An empty answer is honest: the picker then starts at the home directory and the user
    // chooses. A dot is not a folder anyone can name.
    home_dir()
        .map(|home| home.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// The name pool the partner may browse. Embedded at compile time, so it works the same in a
/// packaged build as in the repository — no path to get wrong.
const NAME_POOL: &str = include_str!("../../src/assets/namen.json");

#[derive(serde::Deserialize)]
struct NameIdea {
    name: String,
    origin: String,
    meaning: String,
}

fn search_names(needle: Option<&str>, origin: Option<&str>, limit: usize) -> Vec<String> {
    let pool: Vec<NameIdea> = match serde_json::from_str(NAME_POOL) {
        Ok(pool) => pool,
        Err(_) => return Vec::new(),
    };
    let needle = needle.map(str::to_lowercase).filter(|text| !text.is_empty());
    let origin = origin.map(str::to_lowercase).filter(|text| !text.is_empty());

    pool.into_iter()
        .filter(|entry| {
            needle.as_ref().is_none_or(|text| entry.meaning.to_lowercase().contains(text))
        })
        .filter(|entry| {
            origin.as_ref().is_none_or(|text| entry.origin.to_lowercase().contains(text))
        })
        .take(limit)
        .map(|entry| format!("{} ({}) — {}", entry.name, entry.origin, entry.meaning))
        .collect()
}

/// Names to choose from, by what they mean. Not a menu: a place to look when nothing comes
/// to mind. Kept out of the system prompt on purpose — 947 entries would ride along in every
/// single request.
/// Writes an attachment next to the database and hands back its path. The conversation keeps
/// the path, not the bytes: a chat log should not grow by megabytes per picture.
#[tauri::command]
fn attachment_save(app: AppHandle, name: String, mime: String, data_base64: String) -> Result<String, String> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?
        .join("attachments");
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;

    let bytes = base64_decode(&data_base64).ok_or_else(|| "attachment: unreadable data".to_string())?;
    // The content type decides the extension: it is what the file actually is, while a name
    // can say anything.
    let extension = match mime.as_str() {
        "image/png" => "png".to_string(),
        "image/jpeg" => "jpg".to_string(),
        "image/webp" => "webp".to_string(),
        "image/gif" => "gif".to_string(),
        _ => name
            .rsplit('.')
            .next()
            .filter(|value| value.len() <= 5 && value.chars().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or("bin")
            .to_lowercase(),
    };
    let stem: String = name
        .trim_end_matches(&format!(".{extension}"))
        .chars()
        .map(|character| if character.is_ascii_alphanumeric() { character } else { '-' })
        .collect();
    let stem = stem.trim_matches('-').chars().take(40).collect::<String>();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let file = directory.join(format!("{stamp}-{stem}.{extension}"));
    std::fs::write(&file, bytes).map_err(|error| error.to_string())?;
    Ok(file.to_string_lossy().to_string())
}

/// One picture taken out of the clipboard, in the shape the composer already handles.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PastedImage {
    name: String,
    mime: String,
    data_base64: String,
}

/// Reads the file behind a path that was pasted as text.
///
/// A picture copied in a file manager does not reach the field as a file object: the clipboard
/// carries a `file://` URI, WebKit inserts it as text and hands the webview no `File` at all, so
/// `clipboardData.files` stays empty and the composer looked as if the paste had failed. The
/// field lifts the URI back out and asks here for the bytes.
///
/// Images only. The composer's job is pictures, and a paste should not quietly become a way to
/// pull any file on disk into a conversation — the picker and `read` have their own rules.
#[tauri::command]
fn attachment_read(path: String) -> Result<PastedImage, String> {
    let file = std::path::PathBuf::from(path.trim());
    if !file.is_file() {
        return Err(format!("no such file: {}", file.display()));
    }
    let mime = crate::preview::mime_for(&file).to_string();
    if !mime.starts_with("image/") {
        return Err(format!(
            "{} is not an image ({mime})",
            file.file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| file.display().to_string())
        ));
    }
    let bytes = std::fs::read(&file).map_err(|error| error.to_string())?;
    Ok(PastedImage {
        name: file
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "image".to_string()),
        mime,
        data_base64: base64_encode(&bytes),
    })
}

fn base64_decode(value: &str) -> Option<Vec<u8>> {
    fn digit(character: u8) -> Option<u8> {
        match character {
            b'A'..=b'Z' => Some(character - b'A'),
            b'a'..=b'z' => Some(character - b'a' + 26),
            b'0'..=b'9' => Some(character - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let cleaned: Vec<u8> = value
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let mut out = Vec::with_capacity(cleaned.len() / 4 * 3);
    for chunk in cleaned.chunks(4) {
        let mut buffer = 0u32;
        let mut count = 0;
        for (index, byte) in chunk.iter().enumerate() {
            if *byte == b'=' {
                break;
            }
            buffer |= (digit(*byte)? as u32) << (18 - 6 * index);
            count += 1;
        }
        if count >= 2 { out.push((buffer >> 16) as u8); }
        if count >= 3 { out.push((buffer >> 8) as u8); }
        if count >= 4 { out.push(buffer as u8); }
    }
    Some(out)
}

#[tauri::command]
fn name_ideas(meaning: Option<String>, origin: Option<String>, limit: Option<usize>) -> Vec<String> {
    search_names(meaning.as_deref(), origin.as_deref(), limit.unwrap_or(40).min(200))
}

/// What the About page shows: the version and the packages the app is actually built from.
///
/// Both manifests are embedded at compile time, so the list cannot go stale the way a
/// hand-maintained one would — and there is no build step to forget.
#[derive(serde::Serialize, Debug)]
#[serde(rename_all = "camelCase")]
struct AboutPackage {
    name: String,
    version: String,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AboutInfo {
    version: String,
    frontend: Vec<AboutPackage>,
    backend: Vec<AboutPackage>,
}

#[tauri::command]
fn about_info() -> AboutInfo {
    AboutInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        frontend: frontend_packages(include_str!("../../package.json")),
        backend: backend_packages(include_str!("../Cargo.toml")),
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticsInfo {
    app_version: String,
    os: String,
    arch: String,
    keyring_present: bool,
    keyring_backend: String,
    workspace: String,
    base_url: String,
    model: String,
    database_path: String,
    database_bytes: u64,
    editors: Vec<String>,
}

/// What the support page shows. Everything here is local; the provider call is the only
/// network step and the UI triggers it separately, so opening the page stays cheap.
#[tauri::command]
fn diagnostics(app: AppHandle) -> DiagnosticsInfo {
    let (keyring_present, keyring_backend) = app
        .try_state::<secret::SecretStore>()
        .map(|store| {
            let status = store.status();
            (status.present, status.backend)
        })
        .unwrap_or((false, "none".to_string()));

    let (workspace, base_url, model) = app
        .try_state::<db::Db>()
        .and_then(|db| db.all_settings().ok())
        .map(|settings| {
            let read = |key: &str| {
                settings
                    .get(key)
                    .and_then(|raw| serde_json::from_str::<String>(raw).ok())
                    .unwrap_or_default()
            };
            (read("workspace"), read("baseUrl"), read("model"))
        })
        .unwrap_or_default();

    // The same directory the app actually uses, not the one the platform suggests.
    let database = data_dir(&app).ok().map(|directory| directory.join("ds-ide.sqlite3"));
    let database_path = database
        .as_ref()
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_default();
    let database_bytes = database
        .as_ref()
        .and_then(|path| fs::metadata(path).ok())
        .map(|metadata| metadata.len())
        .unwrap_or(0);

    DiagnosticsInfo {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        keyring_present,
        keyring_backend,
        workspace,
        base_url,
        model,
        database_path,
        database_bytes,
        editors: detect_editors_impl()
            .into_iter()
            .map(|candidate| format!("{} ({})", candidate.label, candidate.source))
            .collect(),
    }
}

fn tidy_version(version: &str) -> String {
    version.trim().trim_start_matches(['^', '~', '=']).to_string()
}

fn frontend_packages(manifest: &str) -> Vec<AboutPackage> {
    let parsed: serde_json::Value = match serde_json::from_str(manifest) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };

    let mut packages: Vec<AboutPackage> = parsed
        .get("dependencies")
        .and_then(|value| value.as_object())
        .map(|dependencies| {
            dependencies
                .iter()
                .map(|(name, version)| AboutPackage {
                    name: name.clone(),
                    version: tidy_version(version.as_str().unwrap_or("")),
                })
                .collect()
        })
        .unwrap_or_default();
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    packages
}

/// Reads the `[dependencies]` block of the crate manifest. Enough TOML for our own file, and
/// it names the crates the way a reader expects them rather than by their full spec.
fn backend_packages(manifest: &str) -> Vec<AboutPackage> {
    let mut packages = Vec::new();
    let mut section = String::new();

    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line.trim_matches(['[', ']']).to_string();
            continue;
        }
        if section != "dependencies" || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };

        // Either `crate = "1"` or `crate = { version = "1", features = [...] }`.
        let value = value.trim();
        let version = if value.starts_with('"') {
            value.split('"').nth(1).unwrap_or("").to_string()
        } else {
            value
                .split_once("version")
                .map(|(_, tail)| tail)
                .and_then(|tail| tail.split('"').nth(1))
                .unwrap_or("")
                .to_string()
        };

        packages.push(AboutPackage {
            name: name.trim().trim_matches('"').to_string(),
            version: if version.is_empty() {
                "—".to_string()
            } else {
                tidy_version(&version)
            },
        });
    }

    packages.sort_by(|a, b| a.name.cmp(&b.name));
    packages
}

/// A channel for the frontend to write into the same log. A desktop app without a console
/// needs one, and "the UI did nothing" is otherwise indistinguishable from "the UI never ran".
#[tauri::command]
fn log_message(text: String) {
    crate::log_line!("ui: {text}");
}

// ---------------------------------------------------------------------------
// Plugins
// ---------------------------------------------------------------------------

/// Every plugin the two roots contain — broken ones included, with their reason. Reading this
/// starts nothing: discovery only reads manifests.
#[tauri::command]
fn plugins_list(app: AppHandle, root: Option<String>) -> Vec<plugins::PluginInfo> {
    plugins::list(&app, root.as_deref().unwrap_or(""))
}

/// Starts one plugin's server, asks what it offers, kills it. Without this, checking a plugin
/// would need a model turn, and a broken one would only be noticed in a conversation.
#[tauri::command]
async fn plugins_probe(
    app: AppHandle,
    root: Option<String>,
    id: String,
) -> Result<plugins::ProbeReport, String> {
    plugins::probe(&app, root.as_deref().unwrap_or(""), &id).await
}

/// The folder the panel offers to open. Created on demand: an empty folder the user can drop a
/// plugin into is a better first run than an error saying it does not exist.
#[tauri::command]
fn plugins_root(app: AppHandle) -> Result<String, String> {
    let directory = plugins::default_root(&app)?;
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    Ok(directory.to_string_lossy().to_string())
}

#[tauri::command]
fn plugins_open_root(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let directory = plugins::default_root(&app)?;
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    app.opener()
        .open_path(directory.to_string_lossy().to_string(), None::<String>)
        .map_err(|error| error.to_string())
}

/// Kills a running server. Not shown in the first panel, but a plugin whose binary was replaced
/// needs it, and a stale process is worse than no process.
#[tauri::command]
fn plugins_forget(id: String) {
    plugins::forget(&id);
}

/// Shows the splash only once its artwork is on screen — the window is created hidden for
/// exactly this reason, so nobody sees a black rectangle while the webview boots.
#[tauri::command]
fn splash_visible(app: AppHandle) {
    if let Some(splash) = app.get_webview_window("splash") {
        let _ = splash.show();
        let _ = splash.set_focus();
        crate::log_line!("startup: splash shown");
    }
}

/// Set as the last statement of `setup`. The frontend waits for this before it calls anything
/// that needs a database or the keyring, which removes the start-up race on slow machines.
static READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Deliberately takes no `tauri::State`: it has to answer at any moment, including before the
/// state it would ask about exists.
#[tauri::command]
fn app_ready() -> bool {
    READY.load(std::sync::atomic::Ordering::SeqCst)
}

/// Called by the splash window once it has painted. Idempotent, so a late call is harmless.
#[tauri::command]
fn splash_ready(app: AppHandle) {
    show_main_window(&app);
}

fn show_main_window(app: &AppHandle) {
    if let Some(splash) = app.get_webview_window("splash") {
        let _ = splash.close();
        crate::log_line!("startup: splash closed");
    }
    if let Some(main) = app.get_webview_window("main") {
        if !main.is_visible().unwrap_or(false) {
            let _ = main.show();
            let _ = main.set_focus();
            // The composer mounted while this window was still hidden, so its focus call was
            // dropped. The frontend listens for this event and puts the cursor in the field.
            let _ = app.emit("main-shown", ());
            crate::log_line!("startup: main window shown");
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin: it decides whether this process is the one that keeps
        // running. A second start brings the existing window forward instead of opening another
        // copy — before this, every click on the icon added an instance, a tray icon and another
        // writer on the same database.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            crate::log_line!("instance: second start, raising the existing window");
            show_main_window(app);
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        // Size, position and maximised state of the main window survive a restart. Visibility
        // is deliberately left out: the splash decides when the main window appears, and a
        // restored "visible" flag would show it over the splash.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .with_denylist(&["splash"])
                .build(),
        )
        // Closing the main window hides it while the tray is there, so the scheduler and
        // reminders keep working; "Quit" in the tray menu is the way out.
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if tray::hides_on_close(&window.app_handle()) {
                    api.prevent_close();
                    let _ = window.hide();
                    crate::log_line!("window: hidden to the tray");
                }
            }
        })
        .manage(engine::EngineState::default())
        .manage(pty::PtyState::default())
        .manage(preview::PreviewState::default())
        .manage(test_bridge::TestBridgeState::default())
        .manage(tray::TrayState::default())
        .setup(|app| {
            let directory = data_dir(app.handle())?;
            // The first line of every start, and the only place that says where the data lives.
            // "My settings are gone" cannot be answered without knowing which folder was read,
            // and the path differs per platform and per installation (Flatpak, portable, dev).
            crate::log_line!("data: {} ({})", directory.display(), std::env::consts::OS);
            let database = db::Db::open(&directory.join("ds-ide.sqlite3"))?;
            app.manage(database);
            app.manage(secret::SecretStore::new(directory.join("secrets.json")));

            // Tray icon: with one, closing the window hides it and the app keeps running —
            // that is what lets a reminder set by the partner fire while nothing is open.
            // Without one the process must not survive a close, so `hides_on_close` stays false.
            tray::install(app.handle());

            // Interval scheduler: check for due runs every 30 seconds. It only lives as
            // long as the app does — there is no OS daemon.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                    engine::run_due_schedules(&handle).await;
                    // Once a day, and only while the app runs: a deterministic memory pass
                    // that counts rot and changes nothing.
                    let _ = memory_check::run(&handle, false);
                }
            });

            // Dev-only UI test bridge: a localhost channel into the main webview. It is
            // compiled only into debug builds and starts only when explicitly requested.
            #[cfg(debug_assertions)]
            if std::env::var("DS_IDE_TEST_BRIDGE").ok().as_deref() == Some("1") {
                let port = std::env::var("DS_IDE_TEST_BRIDGE_PORT")
                    .ok()
                    .and_then(|value| value.parse::<u16>().ok())
                    .unwrap_or(9333);
                let bridge_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    test_bridge::serve(bridge_handle, port).await;
                });
            }

            // Splash: the main window stays hidden until the splash says it has painted.
            // The fallback makes sure a broken frontend cannot leave the user windowless.
            let fallback_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(12)).await;
                if let Some(main) = fallback_handle.get_webview_window("main") {
                    if !main.is_visible().unwrap_or(false) {
                        crate::log_line!("startup: splash fallback fired");
                        show_main_window(&fallback_handle);
                    }
                }
            });

            // Everything `setup` has to manage is managed now. The flag is the one thing the
            // frontend can ask before it touches `Db` or `SecretStore`: on an older Windows
            // machine the webview asked first, state-free commands answered, stateful ones
            // failed, and the app looked like a fresh installation.
            READY.store(true, std::sync::atomic::Ordering::SeqCst);
            crate::log_line!("startup: ready");

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            detect_editors,
            open_workspace_in_editor,
            read_workspace_tree,
            read_dir_children,
            list_project_folders,
            read_text_file,
            read_file_base64,
            file_versions,
            file_version_content,
            file_revert,
            turn_diff,
            turn_revert,
            default_workspace,
            set_project_title,
            engine::engine_set_config,
            engine::engine_configured,
            engine::engine_clear_session_grants,
            engine::engine_trusted_tools,
            engine::trust_status,
            engine::engine_clear_tool_grants,
            engine::engine_send,
            engine::engine_retry,
            engine::session_compact,
            engine::context_status,
            engine::engine_models,
            engine::provider_balance,
            browser::open_browser_window,
            browser::browser_windows,
            browser::browser_action,
            browser::browser_close,
            browser::browser_read,
            browser::browser_fill,
            browser::browser_click,
            splash_visible,
            log_message,
            splash_ready,
            engine::engine_answer,
            engine::engine_abort,
            engine::engine_reset,
            db::sessions_list,
            db::sessions_archived,
            db::session_archive,
            db::session_create,
            db::session_set_workspace,
            db::session_history,
            db::session_resume,
            db::session_delete,
            db::session_delete_many,
            db::session_update,
            db::session_todos,
            db::settings_all,
            db::settings_set,
            db::partner_name,
            db::partner_name_set,
            about_info,
            app_ready,
            update::update_check,
            diagnostics,
            db::default_display_name,
            db::memories_list,
            db::memories_retired,
            db::memory_add,
            db::memory_update,
            db::memory_retire,
            db::memory_restore,
            name_ideas,
            attachment_save,
            attachment_read,
            db::memory_report,
            db::memory_prune,
            memory_check::memory_check_status,
            memory_check::memory_check_now,
            db::search,
            db::schedules_list,
            db::schedule_create,
            db::schedule_delete,
            db::schedule_toggle,
            skills::skills_list,
            skills::skills_root_path,
            skills::skill_read,
            skills::skill_write,
            plugins_list,
            plugins_probe,
            plugins_root,
            plugins_open_root,
            plugins_forget,
            secret::secret_status,
            secret::secret_set,
            secret::secret_clear,
            pty::pty_open,
            pty::pty_write,
            pty::pty_resize,
            pty::pty_close,
            git_panel::git_panel_status,
            git_panel::git_panel_diff,
            git_panel::git_panel_stage,
            git_panel::git_panel_unstage,
            git_panel::git_panel_stage_all,
            git_panel::git_panel_commit,
            git_panel::git_panel_branches,
            git_panel::git_panel_checkout,
            git_panel::git_panel_pull,
            capture::capture_screen,
            capture::capture_window,
            logs::log_tail,
            tray::tray_set_labels,
            preview::preview_start,
            test_bridge::test_bridge_report,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        // An exit handler, because a plugin server started during a turn is a child process:
        // dropping the handle kills it, but a clean quit never drops anything on purpose.
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                plugins::shutdown();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path pasted out of a file manager is a path the app never saw before, so this is where
    /// the "images only" rule is enforced rather than assumed.
    #[test]
    fn a_pasted_path_yields_bytes_only_for_an_image() {
        let directory = std::env::temp_dir().join(format!("ds-ide-paste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();

        let picture = directory.join("shot.png");
        // The smallest thing that is still a real PNG: signature plus an empty IDAT would be
        // enough for a reader — here only the bytes have to survive the round trip.
        let bytes = b"\x89PNG\r\n\x1a\n test-payload";
        std::fs::write(&picture, bytes).unwrap();

        let read = attachment_read(picture.to_string_lossy().to_string()).expect("png is an image");
        assert_eq!(read.mime, "image/png");
        assert_eq!(read.name, "shot.png");
        assert_eq!(base64_decode(&read.data_base64).unwrap(), bytes);

        let notes = directory.join("notes.txt");
        std::fs::write(&notes, "just text").unwrap();
        let refused = attachment_read(notes.to_string_lossy().to_string());
        assert!(refused.is_err(), "a text file is not an attachment");
        assert!(
            refused.unwrap_err().contains("not an image"),
            "the refusal says what the problem is"
        );

        let missing = attachment_read(directory.join("gone.png").to_string_lossy().to_string());
        assert!(missing.is_err(), "a vanished file is refused, not read");

        let _ = std::fs::remove_dir_all(&directory);
    }

    /// The About page reads the manifests, so a broken parser would show an empty list and
    /// nobody would notice until someone opened it.
    #[test]
    fn about_reads_both_manifests() {
        let frontend = frontend_packages(include_str!("../../package.json"));
        assert!(
            frontend.iter().any(|entry| entry.name == "vue" && !entry.version.is_empty()),
            "frontend packages: {frontend:?}"
        );
        assert!(
            frontend.iter().all(|entry| !entry.version.starts_with('^')),
            "versions are shown without the range prefix: {frontend:?}"
        );

        let backend = backend_packages(include_str!("../Cargo.toml"));
        assert!(
            backend.iter().any(|entry| entry.name == "tauri" && entry.version == "2"),
            "tauri version: {backend:?}"
        );
        assert!(
            backend.iter().any(|entry| entry.name == "rusqlite" && !entry.version.is_empty()),
            "named dependency with a version table: {backend:?}"
        );
        assert!(
            !backend.iter().any(|entry| entry.name.contains("dependencies")),
            "sections are not packages: {backend:?}"
        );
    }

    /// The title is what the task bar shows, and several windows can be open at once. The
    /// rule: a project name when there is one, the plain name otherwise — and the project is
    /// the last segment, whatever separators the platform uses.
    #[test]
    fn the_window_title_names_the_project() {
        assert_eq!(project_window_title(""), "DS·IDE");
        assert_eq!(project_window_title("   "), "DS·IDE");
        assert_eq!(project_window_title("/"), "DS·IDE");
        assert_eq!(project_window_title("/home/me/Projects/TallyGrip"), "DS·IDE — TallyGrip");
        assert_eq!(project_window_title("/home/me/Projects/TallyGrip/"), "DS·IDE — TallyGrip");
        assert_eq!(project_window_title(r"C:\work\Website"), "DS·IDE — Website");
        assert_eq!(project_window_title("relative-folder"), "DS·IDE — relative-folder");
    }

    /// The project dropdown is fed from here: directories only, sorted, and a wrong base path
    /// has to fail loudly instead of showing an empty list that looks like "no projects".
    /// The workspace default must be a real, absolute folder on every platform. It used to be
    /// `HOME`-or-dot, and Windows has no `HOME` — so a fresh install there began with `.`, which
    /// names nothing. This test would have caught it on Linux only in the sense that it asserts
    /// the property that was missing: the result is absolute and exists.
    #[test]
    fn the_default_workspace_is_a_real_folder() {
        let home = home_dir().expect("a home directory exists");
        assert!(home.is_absolute(), "home must be absolute: {}", home.display());
        assert!(home.is_dir(), "home must exist: {}", home.display());
        let workspace = default_workspace();
        assert!(!workspace.is_empty(), "the default workspace must not be empty");
        assert_ne!(workspace, ".", "a dot names no folder");
        assert!(std::path::Path::new(&workspace).is_absolute(), "{workspace}");
    }

    #[test]
    fn the_project_folders_are_directories_sorted_by_name() {
        let base = std::env::temp_dir().join(format!("ds-ide-folders-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("zeta")).unwrap();
        fs::create_dir_all(base.join("Alpha")).unwrap();
        fs::create_dir_all(base.join(".hidden")).unwrap();
        fs::write(base.join("notes.txt"), b"not a folder").unwrap();

        let folders = list_project_folders(base.to_string_lossy().to_string()).unwrap();
        let names: Vec<&str> = folders.iter().map(|folder| folder.name.as_str()).collect();
        // Case-insensitive order, hidden folders included: nothing is filtered by name.
        assert_eq!(names, vec![".hidden", "Alpha", "zeta"]);
        assert!(folders.iter().all(|folder| folder.path.starts_with(&base.to_string_lossy().to_string())));

        assert!(list_project_folders(base.join("missing").to_string_lossy().to_string()).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    /// The pool is embedded and searched by meaning; if the file or the field names ever
    /// change, this fails instead of the tool quietly returning nothing.
    #[test]
    fn the_name_pool_can_be_searched() {
        let all = search_names(None, None, 5000);
        assert!(all.len() > 900, "pool size: {}", all.len());
        assert!(all.iter().all(|line| line.contains(" — ")), "each line carries a meaning");

        let light = search_names(Some("licht"), None, 40);
        assert!(!light.is_empty());
        assert!(light.iter().all(|line| line.to_lowercase().contains("licht")));

        let nordic = search_names(None, Some("nordisch"), 200);
        assert!(!nordic.is_empty(), "origin filter works");

        assert!(search_names(Some("zzzz"), None, 10).is_empty());
        assert_eq!(search_names(None, None, 3).len(), 3, "limit is respected");
    }

    /// The guard that keeps a dead launcher out of the editor list. `resolve_program` is the
    /// one thing it trusts: a name on PATH or a path that really exists.
    #[test]
    fn a_removed_program_does_not_count_as_installed() {
        // The program that is running right now: a path that exists on every platform. An
        // earlier version of this test used `/bin/sh`, which does not exist on Windows — the
        // only place the difference shows, and exactly what AGENTS.md warns about.
        let running = std::env::current_exe().expect("the test binary has a path");
        assert!(
            resolve_program(&running.to_string_lossy()).is_some(),
            "a path that exists must pass: {}",
            running.display()
        );
        assert!(
            resolve_program("/nonexistent/editor-that-was-removed").is_none(),
            "a path that is not there must not pass"
        );
        assert!(
            resolve_program("definitely-not-an-editor-binary-xyz").is_none(),
            "a name outside PATH must not pass"
        );
    }

    #[test]
    fn detect_editors_smoke() {
        let found = detect_editors_impl();
        println!("detected {} editor installation(s):", found.len());
        for candidate in &found {
            println!(
                "  {:<14} {:<28} {:<8} {}",
                candidate.id, candidate.label, candidate.source, candidate.exec
            );
        }
    }

    /// RFC 4648 test vectors — a hand-rolled encoder is exactly the place where an
    /// off-by-one hides until a PDF fails to load.
    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    /// Compares against the system encoder on a real binary file. Opt-in, because it needs
    /// a path from the user's disk: `DS_IDE_TEST_IMAGE=/path/to.png cargo test -- --ignored`.
    #[test]
    #[ignore = "needs DS_IDE_TEST_IMAGE"]
    fn base64_matches_the_system_on_a_real_file() {
        let Ok(path) = std::env::var("DS_IDE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(&path).expect("read test image");
        let ours = base64_encode(&bytes);

        let reference = std::process::Command::new("base64")
            .arg("-w")
            .arg("0")
            .arg(&path)
            .output()
            .expect("run system base64");
        let expected = String::from_utf8(reference.stdout).expect("system base64 is utf-8");

        assert_eq!(ours, expected.trim(), "encoder differs on {path}");
        println!("{} bytes encoded identically", bytes.len());
    }

    #[test]
    fn reverting_a_snapshot_restores_and_backs_up_the_current_state() {
        let directory =
            std::env::temp_dir().join(format!("ds-ide-revert-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let target = directory.join("note.txt");
        fs::write(&target, "aktuell").unwrap();
        let db = db::Db::open(&directory.join("test.sqlite3")).unwrap();
        let path = target.to_string_lossy().to_string();

        let old = db
            .insert_file_version(&path, Some("vorher"), true, "s1", "edit", "c1", None)
            .unwrap();
        assert_eq!(revert_file_version(&db, old, "s1").unwrap(), path);
        assert_eq!(fs::read_to_string(&target).unwrap(), "vorher");

        let history = db.file_versions(&path, 10).unwrap();
        assert_eq!(history.len(), 2, "the current state was backed up");
        assert_eq!(history[0].origin, "revert");
        let backup = db.file_version(history[0].id).unwrap();
        assert_eq!(backup.content.as_deref(), Some("aktuell"));

        // A snapshot from before the file existed removes it again.
        let created = db
            .insert_file_version(&path, None, false, "s1", "write", "c2", None)
            .unwrap();
        revert_file_version(&db, created, "s1").unwrap();
        assert!(!target.exists());

        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn a_turn_diff_and_undo_cover_all_files() {
        let directory =
            std::env::temp_dir().join(format!("ds-ide-turn-revert-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let note = directory.join("note.txt");
        let created = directory.join("new.txt");
        fs::write(&note, "vorher").unwrap();
        let db = db::Db::open(&directory.join("test.sqlite3")).unwrap();
        let note_path = note.to_string_lossy().to_string();
        let created_path = created.to_string_lossy().to_string();

        db.insert_file_version(
            &note_path,
            Some("vorher"),
            true,
            "s1",
            "edit",
            "c1",
            Some("m1"),
        )
        .unwrap();
        fs::write(&note, "nachher").unwrap();
        db.insert_file_version(
            &created_path,
            None,
            false,
            "s1",
            "write",
            "c2",
            Some("m1"),
        )
        .unwrap();
        fs::write(&created, "neu").unwrap();

        let diff = build_turn_diff(&db, "s1").unwrap().expect("a turn diff");
        assert_eq!(diff.turn_id, "m1");
        assert_eq!(diff.files.len(), 2);
        assert!(diff.can_undo);
        let changed = diff.files.iter().find(|file| file.path == note_path).unwrap();
        assert_eq!(changed.before, "vorher");
        assert_eq!(changed.after, "nachher");
        let added = diff.files.iter().find(|file| file.path == created_path).unwrap();
        assert!(!added.existed_before);
        assert_eq!(added.after, "neu");

        let restored = revert_turn(&db, "s1", "m1").unwrap();
        assert_eq!(restored.len(), 2);
        assert_eq!(fs::read_to_string(&note).unwrap(), "vorher");
        assert!(!created.exists());

        let _ = fs::remove_dir_all(&directory);
    }
}
