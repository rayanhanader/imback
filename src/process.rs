//! Runs other programs, and never waits for them forever: a macOS permission request can block one with nobody there.
use std::{
    io::{Read, Result},
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    thread::{sleep, spawn},
    time::{Duration, Instant},
};

/// Its exit code, None if it could not finish, and what it wrote.
pub fn run(command: &mut Command, limit: Duration) -> (Option<i32>, String) {
    let name = command.get_program().to_string_lossy().into_owned();
    match finish(command, limit) {
        Ok((Some(0), text)) => (Some(0), text),
        Ok((code, text)) => (code, format!("{name}: {text}")),
        Err(e) => (None, format!("{name}: {e}")),
    }
}

fn finish(command: &mut Command, limit: Duration) -> Result<(Option<i32>, String)> {
    let mut child =
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0).spawn()?;
    // Read as it comes: a program stops when nobody empties its pipe. Not joined, since a child of it may keep it open.
    let (out, err) = (reader(child.stdout.take()), reader(child.stderr.take()));
    let start = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait()? {
            break status.code();
        }
        if start.elapsed() >= limit {
            // With everything it started.
            let _ = Command::new("/bin/kill").args(["-KILL", "--", &format!("-{}", child.id())]).status();
            let _ = child.kill();
            let _ = child.wait();
            return Ok((None, format!("no answer in {} s", limit.as_secs())));
        }
        sleep(Duration::from_millis(20));
    };
    let get = |r: std::sync::mpsc::Receiver<Vec<u8>>| {
        let text = r.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
        String::from_utf8_lossy(&text).trim().to_owned()
    };
    let (out, err) = (get(out), get(err));
    Ok((code, if code == Some(0) || err.is_empty() { out } else { err }))
}

fn reader(pipe: Option<impl Read + Send + 'static>) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    spawn(move || {
        let mut text = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut text);
        }
        let _ = tx.send(text);
    });
    rx
}

pub fn output(command: &mut Command, limit: Duration) -> std::result::Result<String, String> {
    match run(command, limit) {
        (Some(0), text) => Ok(text),
        (_, text) => Err(text),
    }
}

/// A command from the settings. launchd gives a short PATH: the usual places are added.
pub fn shell(line: &str, argument: Option<&str>) -> Command {
    let home = std::env::home_dir().unwrap_or_default();
    let mut c = Command::new("/bin/sh");
    c.args(["-c", line, "imback"]).args(argument).current_dir(&home).env(
        "PATH",
        format!("{}/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin", home.display()),
    );
    c
}
