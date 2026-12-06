//! The evidence ledger: what a tool result actually showed, kept apart from what the model said.
//!
//! The failure this exists for: a long conversation gets compressed, the summary is written from
//! prose, the tool outputs are gone — and the model's own earlier *claims* survive as facts. From
//! then on every report is built on the previous one, and a commit hash that never existed keeps
//! being cited. Measured on a real project: in 54 of 183 turns the model had to admit that its
//! previous report was invented.
//!
//! So what a tool proved is recorded here, at the moment it is proved, by code — not by the model,
//! and not later from the transcript. The block goes into every system prompt. A claim that is not
//! in the block is not verified, and the model knows it, because the block says so.
//!
//! What is extracted is deliberately narrow. Only things a tool output *states*, in a form that
//! can be re-read: a commit line, a test summary, a file the write tool accepted, a verdict. A
//! fuzzy "the model probably checked this" would be exactly the guess this module replaces.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The kinds of fact worth keeping. Each has its own line in the block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A commit hash that appeared in a git command's own output.
    Commit,
    /// A test or check run and how it ended.
    Test,
    /// A path the write/edit tool accepted without error.
    File,
    /// A verdict from the independent reader.
    Verdict,
    /// The exit status of a command that is worth remembering (build, lint, deploy).
    Command,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Commit => "commit",
            Kind::Test => "test",
            Kind::File => "file",
            Kind::Verdict => "verdict",
            Kind::Command => "command",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        Some(match value {
            "commit" => Kind::Commit,
            "test" => Kind::Test,
            "file" => Kind::File,
            "verdict" => Kind::Verdict,
            "command" => Kind::Command,
            _ => return None,
        })
    }

    /// The heading in the prompt block — plural, because every line under it is one.
    fn heading(self) -> &'static str {
        match self {
            Kind::Commit => "commits that exist",
            Kind::Test => "checks that ran",
            Kind::File => "files written",
            Kind::Verdict => "independent verdicts",
            Kind::Command => "commands that ran",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub kind: Kind,
    /// The thing itself: the hash, the path, the normalised command.
    pub key: String,
    /// What the output said about it, short enough for a prompt line.
    pub detail: String,
}

/// The most a detail may carry. A prompt line that wraps three times is noise.
const DETAIL_MAX: usize = 140;

fn clip(value: &str) -> String {
    let cleaned = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.chars().count() <= DETAIL_MAX {
        return cleaned;
    }
    let cut: String = cleaned.chars().take(DETAIL_MAX - 1).collect();
    format!("{cut}…")
}

/// The exit status a `bash` transcript starts with, if it has one.
fn exit_code(output: &str) -> Option<String> {
    output
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("exit code: "))
        .map(|value| value.trim().to_string())
}

/// The command a `bash` call ran, from its arguments.
fn command_of(arguments: &str) -> Option<String> {
    let value: Value = serde_json::from_str(arguments).ok()?;
    value.get("command").and_then(Value::as_str).map(str::to_string)
}

fn path_of(arguments: &str) -> Option<String> {
    let value: Value = serde_json::from_str(arguments).ok()?;
    value.get("path").and_then(Value::as_str).map(str::to_string)
}

/// True for a line that begins with a git hash: 7–40 hex characters, then a break or a space.
fn commit_line(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim_start();
    let hash_len = trimmed
        .chars()
        .take_while(|character| character.is_ascii_hexdigit())
        .count();
    if !(7..=40).contains(&hash_len) {
        return None;
    }
    let rest = &trimmed[hash_len..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let hash = &trimmed[..hash_len];
    // "deadbeefcafe" is a hash; "cafebabe" alone on a line is still a hash, but a line of pure
    // digits ("1234567890123") is a timestamp, not a commit.
    if hash.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    Some((hash, rest.trim()))
}

/// True for a line that reads like a test summary. Deliberately literal: the shapes cargo, npm,
/// node's assert output and the project's own check scripts print.
fn test_summary(line: &str) -> bool {
    let lowered = line.to_lowercase();
    lowered.contains("test result:")
        || lowered.starts_with("tests:")
        || lowered.contains("passing")
        || lowered.contains("all tests pass")
        || lowered.contains("prüfungen bestanden")
        || lowered.contains("checks passed")
        || (lowered.contains("passed") && lowered.contains("failed"))
}

/// The first line of a command, so `cd x && cargo test --workspace | tail` is remembered as
/// `cargo test --workspace` and not as the whole pipeline.
fn command_key(command: &str) -> String {
    let first_segment = command
        .split("&&")
        .map(str::trim)
        .find(|segment| !segment.is_empty() && !segment.starts_with("cd "))
        .unwrap_or(command.trim());
    clip(first_segment)
}

/// What one tool result proved.
///
/// `is_error` is the tool's own verdict, not the exit code's: a failing command is a successful
/// tool call with evidence in it, and that evidence is what this keeps.
pub fn extract(name: &str, arguments: &str, output: &str, is_error: bool) -> Vec<Fact> {
    let mut facts = Vec::new();
    match name {
        "bash" => {
            let code = exit_code(output);
            let command = command_of(arguments).unwrap_or_default();
            let lowered = command.to_lowercase();

            // A git command's own listing is the only place a hash counts as existing. A hash
            // quoted from a report would never reach here — there is no report to parse.
            if lowered.contains("git ") {
                for line in output.lines() {
                    if let Some((hash, subject)) = commit_line(line) {
                        facts.push(Fact {
                            kind: Kind::Commit,
                            key: hash.to_string(),
                            detail: clip(if subject.is_empty() { "(no subject)" } else { subject }),
                        });
                    }
                }
            }

            // A check that ran: the summary line says what happened, the exit code says whether
            // the shell agreed. Both are needed — a test binary can print "failed" and exit 0.
            let summary = output.lines().find(|line| test_summary(line));
            if let Some(summary) = summary {
                let status = match (&code, is_error) {
                    (Some(code), _) if code == "0" && !is_error => "exit 0",
                    (Some(code), _) => &format!(
                        "exit {code}",
                        code = code
                    ),
                    (None, true) => "errored",
                    (None, false) => "no exit code",
                };
                facts.push(Fact {
                    kind: Kind::Test,
                    key: command_key(&command),
                    detail: clip(&format!("{status} — {}", summary.trim())),
                });
            } else if let Some(code) = code.as_deref() {
                // A build or a deploy: the command and its status, no interpretation.
                if lowered.contains("build") || lowered.contains("lint") || lowered.contains("deploy") {
                    facts.push(Fact {
                        kind: Kind::Command,
                        key: command_key(&command),
                        detail: format!("exit {code}"),
                    });
                }
            }
        }
        "write" | "edit" => {
            // The tool accepted the change; that is the fact. Its *content* is not recorded —
            // the file itself is the record, and a copy here would go stale.
            if !is_error {
                if let Some(path) = path_of(arguments) {
                    facts.push(Fact {
                        kind: Kind::File,
                        key: path,
                        detail: if name == "write" { "written" } else { "edited" }.to_string(),
                    });
                }
            }
        }
        "verify" => {
            let verdict = output
                .lines()
                .find(|line| line.contains("VERDICT:"))
                .map(|line| line.trim().to_string());
            if let Some(verdict) = verdict {
                let key = serde_json::from_str::<Value>(arguments)
                    .ok()
                    .and_then(|value| value.get("claim").and_then(Value::as_str).map(str::to_string))
                    .unwrap_or_else(|| "claim".to_string());
                facts.push(Fact {
                    kind: Kind::Verdict,
                    key: clip(&key),
                    detail: clip(&verdict),
                });
            }
        }
        _ => {}
    }
    facts
}

/// One row as it comes back from the database.
#[derive(Debug, Clone)]
pub struct Row {
    pub kind: Kind,
    pub key: String,
    pub detail: String,
}

/// How many entries each group may show. The newest are kept; an older hash that fell out is
/// still in the database and can be looked up, which is the point of asking the model to check.
const CAPS: [(Kind, usize); 5] = [
    (Kind::Commit, 12),
    (Kind::Test, 8),
    (Kind::File, 18),
    (Kind::Verdict, 6),
    (Kind::Command, 6),
];

/// The block for the system prompt. `None` when nothing has been proved yet — an empty heading
/// would only teach the model that the heading means nothing.
pub fn block(rows: &[Row]) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let mut text = String::from(
        "\n\n## Verified in this conversation\n\
         These facts come from tool output in this conversation — not from your own earlier reports, \
         and not from the summary. A commit hash, a file, a test count or a \"done\" that is not \
         listed here is **not verified**: look it up before you state it, or say that you could not \
         check it. If a line here contradicts something you remember saying, the line is right.\n",
    );
    for (kind, cap) in CAPS {
        let group: Vec<&Row> = rows.iter().filter(|row| row.kind == kind).take(cap).collect();
        if group.is_empty() {
            continue;
        }
        text.push_str(&format!("\n**{}**\n", kind.heading()));
        for row in group {
            text.push_str(&format!("- `{}` — {}\n", row.key, row.detail));
        }
    }
    Some(text)
}

/// Hash-shaped tokens in an answer: 7–40 hex characters, and it must mix digits with letters.
///
/// The digit requirement is what keeps German prose out: `defaced` is seven characters and every
/// one of them is a hex digit, so a rule that only looked at the alphabet would report an English
/// word as an unverified commit. A real short hash nearly always carries a digit.
pub fn claimed_hashes(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for token in text.split(|character: char| !character.is_ascii_alphanumeric()) {
        if !(7..=40).contains(&token.len()) {
            continue;
        }
        let hex = token.chars().all(|character| character.is_ascii_hexdigit());
        if !hex {
            continue;
        }
        let has_digit = token.chars().any(|character| character.is_ascii_digit());
        let has_letter = token.chars().any(|character| character.is_ascii_alphabetic());
        if !(has_digit && has_letter) {
            continue;
        }
        let lowered = token.to_ascii_lowercase();
        if !found.contains(&lowered) {
            found.push(lowered);
        }
    }
    found
}

/// File names an answer mentions: a word with a known source suffix.
///
/// Only names, not paths — a path is checked against the workspace directly, a bare name against
/// the tracked files. Both are things a reader takes as "this exists", and both are easy to invent
/// (the report this was built for named `BenutzerView.vue` and `benutzer.test.js`, neither of which
/// existed).
pub fn claimed_files(text: &str) -> Vec<String> {
    const SUFFIXES: [&str; 14] = [
        ".vue", ".js", ".mjs", ".ts", ".tsx", ".jsx", ".rs", ".py", ".sql", ".json", ".md", ".css",
        ".html", ".toml",
    ];
    let mut found: Vec<String> = Vec::new();
    for token in text.split(|character: char| {
        !(character.is_ascii_alphanumeric() || character == '_' || character == '-' || character == '.' || character == '/')
    }) {
        // A sentence ends in a period, and a file name at the end of a sentence would otherwise
        // never match: `src/main.rs.` is not `src/main.rs`. Trailing punctuation is not part of
        // the name.
        let token = token.trim_end_matches('.');
        let lowered = token.to_ascii_lowercase();
        if !SUFFIXES.iter().any(|suffix| lowered.ends_with(suffix)) {
            continue;
        }
        // `x.y.vue` is fine; a token that is only a suffix (`.vue`) is not a name.
        let stem = token.rsplit('/').next().unwrap_or(token);
        if stem.starts_with('.') || stem.len() < 5 {
            continue;
        }
        if !found.iter().any(|entry| entry.eq_ignore_ascii_case(token)) {
            found.push(token.to_string());
        }
    }
    found
}

/// Which of the named files nothing accounts for.
///
/// Pure, so the rule can be tested without a repository: a name is fine when the ledger saw it
/// written or when the repository tracks that base name; `tracked = None` means the repository
/// could not be read, and then nothing is claimed about it.
pub fn unknown_files(
    claimed: &[String],
    ledger: &[String],
    tracked: Option<&std::collections::HashSet<String>>,
) -> Vec<String> {
    let mut unknown = Vec::new();
    for name in claimed.iter().take(CLAIM_LIMIT) {
        let lowered = name.to_ascii_lowercase();
        let base = lowered.rsplit('/').next().unwrap_or(&lowered).to_string();
        let in_ledger = ledger.iter().any(|entry| {
            let entry = entry.to_ascii_lowercase();
            entry == lowered || entry.rsplit('/').next() == Some(base.as_str())
        });
        if in_ledger {
            continue;
        }
        match tracked {
            Some(names) if names.contains(&base) => {}
            None => {}
            Some(_) => unknown.push(name.clone()),
        }
    }
    unknown
}

/// The most hashes worth checking in one answer. Beyond that the answer is not a report, it is a
/// list, and eight is already more than a reader can follow.
pub const CLAIM_LIMIT: usize = 8;

/// The hashes an answer states that nothing in this turn supports.
///
/// `known` holds the ledger's commit facts and any hash git confirmed — lowercased. A hash that is
/// in neither is reported, not removed: the point is that the reader learns which number to doubt,
/// and the model learns the same in its next prompt.
pub fn unverified_claims(candidates: &[String], known: &[String]) -> Vec<String> {
    candidates
        .iter()
        .filter(|candidate| !known.iter().any(|entry| entry == *candidate))
        .take(CLAIM_LIMIT)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bash_args(command: &str) -> String {
        serde_json::json!({ "command": command }).to_string()
    }

    #[test]
    fn a_git_log_line_becomes_a_commit_fact() {
        let output = "exit code: 0\nstdout:\n576989d feat(user): admin can log in, and the marker\n\
                      0cfa743 test(recurring): two concurrent runs\n";
        let facts = extract("bash", &bash_args("git log --oneline -3"), output, false);
        assert_eq!(facts.len(), 2, "{facts:?}");
        assert_eq!(facts[0].kind, Kind::Commit);
        assert_eq!(facts[0].key, "576989d");
        assert!(facts[0].detail.starts_with("feat(user)"), "{:?}", facts[0]);
    }

    #[test]
    fn a_hash_quoted_nowhere_but_in_output_is_still_a_fact_and_nothing_else_is() {
        // No git command, no commit facts — even though the output contains hex-looking text.
        let output = "exit code: 0\nstdout:\n576989d feat(user): admin\n";
        let facts = extract("bash", &bash_args("cat report.txt"), output, false);
        assert!(facts.iter().all(|fact| fact.kind != Kind::Commit), "{facts:?}");
    }

    #[test]
    fn a_pure_number_is_not_a_commit() {
        let output = "exit code: 0\nstdout:\n1796552568 something\n";
        let facts = extract("bash", &bash_args("git log --format='%ct %s'"), output, false);
        assert!(facts.is_empty(), "{facts:?}");
    }

    #[test]
    fn a_test_run_keeps_its_summary_and_exit_code() {
        let output = "exit code: 0\nstdout:\ntest result: ok. 547 passed; 0 failed; 14 ignored\n";
        let facts = extract("bash", &bash_args("cd x && cargo test --workspace"), output, false);
        let test = facts.iter().find(|fact| fact.kind == Kind::Test).expect("a test fact");
        assert_eq!(test.key, "cargo test --workspace", "the `cd` is dropped: {:?}", test);
        assert!(test.detail.starts_with("exit 0"), "{:?}", test);
        assert!(test.detail.contains("547 passed"), "{:?}", test);
    }

    #[test]
    fn a_failing_test_is_recorded_as_failing() {
        let output = "exit code: 1\nstdout:\ntest result: FAILED. 28 passed; 1 failed\n";
        let facts = extract("bash", &bash_args("node check.mjs"), output, true);
        let test = facts.iter().find(|fact| fact.kind == Kind::Test).expect("a test fact");
        assert!(test.detail.starts_with("exit 1"), "{:?}", test);
        assert!(test.detail.contains("1 failed"), "{:?}", test);
    }

    #[test]
    fn a_write_that_worked_is_a_file_fact_and_a_failed_one_is_not() {
        let args = serde_json::json!({ "path": "src/main.rs" }).to_string();
        let ok = extract("write", &args, "wrote 120 byte(s)", false);
        assert_eq!(ok.len(), 1);
        assert_eq!(ok[0].kind, Kind::File);
        assert_eq!(ok[0].key, "src/main.rs");
        let failed = extract("edit", &args, "old_string not found", true);
        assert!(failed.is_empty(), "a refused edit proves nothing: {failed:?}");
    }

    #[test]
    fn a_verdict_is_kept_with_its_claim() {
        let args = serde_json::json!({ "claim": "the tests pass" }).to_string();
        let facts = extract("verify", &args, "…\nVERDICT: PASS", false);
        assert_eq!(facts[0].kind, Kind::Verdict);
        assert_eq!(facts[0].detail, "VERDICT: PASS");
    }

    #[test]
    fn reading_proves_nothing() {
        let facts = extract("read", "{\"path\":\"a.rs\"}", "fn main() {}", false);
        assert!(facts.is_empty(), "{facts:?}");
    }

    #[test]
    fn the_block_names_the_rule_and_groups_the_facts() {
        let rows = vec![
            Row { kind: Kind::Commit, key: "576989d".into(), detail: "feat(user): admin".into() },
            Row { kind: Kind::Test, key: "cargo test".into(), detail: "exit 0 — 547 passed".into() },
        ];
        let block = block(&rows).expect("a block");
        assert!(block.contains("not from your own earlier reports"), "{block}");
        assert!(block.contains("commits that exist"));
        assert!(block.contains("`576989d` — feat(user): admin"));
        assert!(block.contains("checks that ran"));
    }

    #[test]
    fn a_hash_in_the_answer_is_found_and_a_word_is_not() {
        let text = "Committet als 576989d, davor 8af1930. Die Datei ist defaced worden, \
                    und 1796552568 ist ein Zeitstempel.";
        let found = claimed_hashes(text);
        assert_eq!(found, vec!["576989d", "8af1930"], "word, digits-only and timestamps stay out");
    }

    #[test]
    fn the_same_hash_twice_is_reported_once() {
        assert_eq!(claimed_hashes("576989d … 576989D").len(), 1, "case does not matter");
    }

    #[test]
    fn a_hash_from_the_ledger_is_verified() {
        let known = vec!["576989d".to_string()];
        assert!(unverified_claims(&["576989d".to_string()], &known).is_empty());
    }

    #[test]
    fn a_hash_nobody_can_point_at_is_reported() {
        let known = vec!["576989d".to_string()];
        let unknown = unverified_claims(&["ea3b8be".to_string()], &known);
        assert_eq!(unknown, vec!["ea3b8be"]);
    }

    #[test]
    fn the_report_stays_short() {
        let candidates: Vec<String> = (0..20).map(|index| format!("abc12{index:02}")).collect();
        assert_eq!(unverified_claims(&candidates, &[]).len(), CLAIM_LIMIT);
    }

    #[test]
    fn file_names_are_found_and_words_are_not() {
        let text = "Ich habe BenutzerView.vue und benutzer.test.js angelegt, dazu src/main.rs.";
        let files = claimed_files(text);
        assert_eq!(
            files,
            vec!["BenutzerView.vue", "benutzer.test.js", "src/main.rs"],
            "{files:?}"
        );
    }

    #[test]
    fn a_named_file_nothing_accounts_for_is_reported() {
        use std::collections::HashSet;
        let tracked: HashSet<String> = ["main.js".to_string(), "readme.md".to_string()].into();
        let claimed = vec![
            "src/main.js".to_string(),
            "BenutzerView.vue".to_string(),
            "benutzer.test.js".to_string(),
        ];
        let unknown = unknown_files(&claimed, &[], Some(&tracked));
        assert_eq!(unknown, vec!["BenutzerView.vue", "benutzer.test.js"], "{unknown:?}");
    }

    #[test]
    fn a_file_the_ledger_saw_written_is_fine_even_if_git_does_not_track_it() {
        use std::collections::HashSet;
        let tracked: HashSet<String> = HashSet::new();
        let ledger = vec!["tally_tauri/ui/src/BenutzerView.vue".to_string()];
        assert!(unknown_files(&["BenutzerView.vue".to_string()], &ledger, Some(&tracked)).is_empty());
    }

    #[test]
    fn without_a_repository_nothing_is_claimed() {
        let claimed = vec!["Irgendwas.vue".to_string()];
        assert!(unknown_files(&claimed, &[], None).is_empty(), "cannot tell is not a no");
    }

    #[test]
    fn a_bare_suffix_is_not_a_file() {
        assert!(claimed_files("Das Format ist .vue und .js.").is_empty());
    }

    #[test]
    fn nothing_proved_means_no_block() {
        assert!(block(&[]).is_none());
    }

    #[test]
    fn the_caps_keep_the_block_readable() {
        let rows: Vec<Row> = (0..40)
            .map(|index| Row {
                kind: Kind::Commit,
                key: format!("{index:07x}"),
                detail: "x".into(),
            })
            .collect();
        let block = block(&rows).expect("a block");
        assert_eq!(block.matches("\n- `").count(), 12, "the cap is 12 commits");
    }
}
