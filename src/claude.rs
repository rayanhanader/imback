//! What Claude Code writes on the disk about its sessions: which one to reopen, whether it runs, whether it answered.
use serde_json::Value;
use std::{
    cmp::Reverse,
    fs::{self, File},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const TAIL: u64 = 4 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub directory: String,
    pub transcript: PathBuf,
}

/// The most recent session with this name, and the directory it started in.
pub fn find(projects: &Path, name: &str) -> Option<Session> {
    let mut files: Vec<_> = fs::read_dir(projects)
        .ok()?
        .flatten()
        .filter_map(|d| fs::read_dir(d.path()).ok())
        .flat_map(|d| d.flatten())
        .filter(|f| f.path().extension().is_some_and(|e| e == "jsonl"))
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .collect();
    files.sort_by_key(|f| Reverse(f.0));
    files.into_iter().find_map(|(_, transcript)| {
        if last_title(&transcript)? != name {
            return None;
        }
        let id = transcript.file_stem()?.to_str()?.to_owned();
        Some(Session { id, directory: first_directory(&transcript)?, transcript })
    })
}

/// The name is written again and again in the transcript: the end of the file is enough.
fn last_title(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(size.saturating_sub(TAIL))).ok()?;
    let mut tail = Vec::new();
    f.read_to_end(&mut tail).ok()?;
    tail.rsplit(|b| *b == b'\n').find_map(|line| {
        let v: Value = serde_json::from_slice(line).ok()?;
        (v["type"] == "custom-title").then(|| v["customTitle"].as_str().map(str::to_owned))?
    })
}

/// `claude --resume` looks in the current directory: it takes the one that gave its name to the transcript's folder.
fn first_directory(path: &Path) -> Option<String> {
    let wanted = path.parent()?.file_name()?.to_str()?;
    BufReader::new(File::open(path).ok()?).lines().map_while(Result::ok).find_map(|line| {
        let v: Value = serde_json::from_str(&line).ok()?;
        let cwd = v["cwd"].as_str()?;
        let folder: String = cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        (folder == wanted).then(|| cwd.to_owned())
    })
}

/// Status of the session with this name, None when it does not run. `started` gives the start time of a process
/// (`ps -o lstart=`, in UTC). It must be the one on record: after a crash, another process may have the same number.
pub fn status(records: &Path, name: &str, started: impl Fn(u64) -> Option<String>) -> Option<String> {
    let words = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    fs::read_dir(records).ok()?.flatten().filter(|f| f.path().extension().is_some_and(|e| e == "json")).find_map(|f| {
        let v: Value = serde_json::from_slice(&fs::read(f.path()).ok()?).ok()?;
        let wanted = v["procStart"].as_str()?;
        (v["name"] == name && words(&started(v["pid"].as_u64()?)?) == words(wanted))
            .then(|| v["status"].as_str().unwrap_or_default().to_owned())
    })
}

/// At rest, with or without a background task. When it works, typing would interrupt it; when it waits for a choice,
/// the text would answer in place of the owner.
pub fn may_type(status: &str) -> bool {
    matches!(status, "idle" | "shell")
}

/// Whether, past `from` bytes, the session was really given a message with `mark`, and the model answered after it.
/// Other lines (queues, reminders, copies of a skill) quote the same words and prove nothing.
pub fn answered(transcript: &Path, from: u64, mark: &str) -> bool {
    let Ok(mut f) = File::open(transcript) else { return false };
    if f.seek(SeekFrom::Start(from)).is_err() {
        return false;
    }
    let mut given = false;
    BufReader::new(f).split(b'\n').map_while(Result::ok).any(|line| {
        let Ok(v) = serde_json::from_slice::<Value>(&line) else { return false };
        if v["type"] == "user" || v["attachment"]["type"] == "queued_command" {
            given |= String::from_utf8_lossy(&line).contains(mark);
        }
        given && v["type"] == "assistant" && v["message"]["model"].as_str().is_some_and(|m| m != "<synthetic>")
    })
}

pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The message goes through a file: some terminals damage the accents of a command typed for them.
pub fn command(id: &str, model: Option<&str>, options: &str, message: &Path) -> String {
    let model = model.map(|m| format!(" --model {}", quote(m))).unwrap_or_default();
    // Some options take several values: "--" keeps them from taking the message too.
    let options = if options.is_empty() { String::new() } else { format!(" {options} --") };
    format!("claude --resume {}{model}{options} \"$(cat {})\"", quote(id), quote(&message.to_string_lossy()))
}
