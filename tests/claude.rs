use imback::claude::{Session, answered, command, find, may_type, status};
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, SystemTime},
};

const ID: &str = "11111111-2222-3333-4444-555555555555";
const CWD: &str = r#"{"type":"user","cwd":"/Users/me"}"#;
const TITLE: &str = r#"{"type":"custom-title","customTitle":"main"}"#;

fn transcript(projects: &Path, id: &str, lines: &[&str], age: u64) {
    let folder = projects.join("-Users-me");
    fs::create_dir_all(&folder).unwrap();
    let f = folder.join(format!("{id}.jsonl"));
    fs::write(&f, lines.join("\n")).unwrap();
    let when = SystemTime::now() - Duration::from_secs(age);
    fs::File::options().write(true).open(&f).unwrap().set_modified(when).unwrap();
}

#[test]
fn takes_the_most_recent_session_with_this_name() {
    let t = tempfile::tempdir().unwrap();
    transcript(t.path(), "older", &[CWD, TITLE], 900);
    transcript(t.path(), ID, &[CWD, TITLE], 60);
    let transcript = t.path().join("-Users-me").join(format!("{ID}.jsonl"));
    assert_eq!(find(t.path(), "main"), Some(Session { id: ID.into(), directory: "/Users/me".into(), transcript }));
}

#[test]
fn ignores_a_session_that_only_quotes_the_name() {
    let t = tempfile::tempdir().unwrap();
    let quote = r#"{"type":"user","message":{"content":"{\"type\":\"custom-title\",\"customTitle\":\"main\"}"}}"#;
    transcript(t.path(), "other", &[CWD, quote], 0);
    assert_eq!(find(t.path(), "main"), None);
}

#[test]
fn a_renamed_session_no_longer_counts() {
    let t = tempfile::tempdir().unwrap();
    transcript(t.path(), ID, &[CWD, TITLE, r#"{"type":"custom-title","customTitle":"other"}"#], 0);
    assert_eq!(find(t.path(), "main"), None);
}

#[test]
fn keeps_the_first_directory_when_the_session_moved() {
    let t = tempfile::tempdir().unwrap();
    transcript(t.path(), ID, &[r#"{"type":"user","cwd":"/elsewhere"}"#, CWD, TITLE], 0);
    assert_eq!(find(t.path(), "main").unwrap().directory, "/Users/me");
}

#[test]
fn survives_a_last_line_cut_by_the_crash_and_a_big_transcript() {
    let t = tempfile::tempdir().unwrap();
    let big = format!(r#"{{"type":"user","text":"{}"}}"#, "x".repeat(2 << 20));
    transcript(t.path(), ID, &[CWD, TITLE, &big, r#"{"type":"assis"#], 0);
    assert!(find(t.path(), "main").is_some());
}

const START: &str = "Fri Jan  1 09:00:00 2027";

fn record(folder: &Path, file: &str, pid: u64, status: &str) {
    let text = format!(r#"{{"pid":{pid},"name":"main","status":"{status}","procStart":"{START}"}}"#);
    fs::write(folder.join(file), text).unwrap();
}

#[test]
fn runs_only_if_its_own_process_does() {
    let t = tempfile::tempdir().unwrap();
    record(t.path(), "42.json", 42, "idle");
    assert_eq!(status(t.path(), "main", |_| Some(format!("{START}    \n"))), Some("idle".into()));
    assert_eq!(status(t.path(), "main", |_| None), None);
    assert_eq!(status(t.path(), "other", |_| Some(START.into())), None);
    // The number of a dead session, taken by another process.
    assert_eq!(status(t.path(), "main", |_| Some("Fri Jan  1 09:00:01 2027".into())), None);
}

#[test]
fn reads_the_live_record_not_the_one_from_before_the_crash_nor_the_keys() {
    let t = tempfile::tempdir().unwrap();
    record(t.path(), "41.json", 41, "idle");
    record(t.path(), "42.json", 42, "busy");
    record(t.path(), "42.secret.key", 43, "idle");
    assert_eq!(status(t.path(), "main", |pid| (pid != 41).then(|| START.into())), Some("busy".into()));
}

#[test]
fn types_only_into_a_session_at_rest() {
    assert!(may_type("idle") && may_type("shell"));
    assert!(!may_type("busy") && !may_type("waiting") && !may_type(""));
}

const MARK: &str = "Automatic message from imback";
const GIVEN: &str = r#"{"type":"user","message":{"content":"Automatic message from imback: ..."}}"#;
const ANSWER: &str = r#"{"type":"assistant","message":{"model":"claude-opus-5-6"}}"#;
const FAILURE: &str = r#"{"type":"assistant","message":{"model":"<synthetic>"}}"#;

fn after(before: &str, lines: &[&str]) -> bool {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("t.jsonl");
    fs::write(&f, format!("{before}{}\n", lines.join("\n"))).unwrap();
    answered(&f, before.len() as u64, MARK)
}

#[test]
fn an_answer_comes_after_the_message_and_from_the_model() {
    assert!(after("", &[GIVEN, ANSWER]));
    assert!(!after("", &[GIVEN]));
    assert!(!after("", &[ANSWER, GIVEN]));
    assert!(!after("", &[GIVEN, FAILURE]), "an error shown by Claude Code is not an answer");
    assert!(!after(&format!("{GIVEN}\n{ANSWER}\n"), &[ANSWER]), "nor is the answer to a previous message");
}

#[test]
fn quoting_the_message_proves_nothing() {
    for line in [
        r#"{"type":"last-prompt","lastPrompt":"Automatic message from imback: ..."}"#,
        r#"{"type":"queue-operation","operation":"enqueue","content":"Automatic message from imback"}"#,
    ] {
        assert!(!after("", &[line, ANSWER]), "{line}");
    }
    let given =
        r#"{"type":"attachment","attachment":{"type":"queued_command","prompt":"Automatic message from imback"}}"#;
    assert!(after("", &[given, ANSWER]));
}

#[test]
fn the_typed_command_is_plain_and_the_message_arrives_intact() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("it's here");
    let text = "L'ordinateur « $(rm) » a démarré";
    fs::write(&f, text).unwrap();
    let c = command(ID, Some("claude-opus-5-6"), "--add-dir ~/x", &f);
    assert!(
        c.is_ascii() && c.starts_with(&format!("claude --resume '{ID}' --model 'claude-opus-5-6' --add-dir ~/x -- "))
    );
    let script = format!("claude() {{ for last; do :; done; print -rn -- \"$last\" }}; {c}");
    let got = Command::new("/bin/zsh").args(["-fc", &script]).output().unwrap();
    assert_eq!(String::from_utf8(got.stdout).unwrap(), text);
    assert!(command(ID, None, "", &f).starts_with(&format!("claude --resume '{ID}' \"$(cat ")));
}
