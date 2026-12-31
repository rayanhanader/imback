//! The real Mac: processes, terminal, network, messages.
use crate::{
    away::{self, Away},
    claude::{self, Session},
    config::{App, Config},
    process::{output, run, shell},
    recovery::{MARK, System, deliver},
    setup::{Paths, boot_id},
};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    net::{TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{Receiver, Sender, channel},
    thread::{self, sleep},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SHORT: Duration = Duration::from_secs(20);

pub struct Mac {
    config: Config,
    paths: Paths,
    since: Instant,
    /// For each mark: the transcript, and its size when it was remembered.
    marks: HashMap<String, (PathBuf, u64)>,
    messages: Sender<String>,
}

pub fn log(text: &str) {
    let time = output(Command::new("/bin/date").arg("+%F %T"), SHORT).unwrap_or_default();
    // Not eprintln, which stops the program when the disk is full.
    let _ = writeln!(std::io::stderr(), "{time} {text}");
}

fn succeeds(line: &str) -> bool {
    output(&mut shell(line, None), SHORT).is_ok()
}

/// One at a time, on the side.
fn post(config: Config, texts: Receiver<String>) {
    for text in texts {
        let Some(command) = &config.notify.command else {
            let script = "on run argv\ndisplay notification (item 1 of argv) with title \"imback\"\nend run";
            if let Err(e) = output(Command::new("/usr/bin/osascript").args(["-e", script, &text]), SHORT) {
                log(&format!("not shown: {text} ({e})"));
            }
            continue;
        };
        if let Some(ready) = &config.notify.ready {
            // Right after a start, the messaging program may not answer yet.
            for _ in 0..60 {
                if succeeds(ready) {
                    break;
                }
                sleep(Duration::from_secs(5));
            }
        }
        let send = || {
            let (code, answer) = run(&mut shell(command, Some(&text)), Duration::from_secs(120));
            log(&if code == Some(0) { format!("sent: {text}") } else { format!("not confirmed ({code:?}): {answer}") });
            code
        };
        deliver(&config.notify.retry_codes, send, |s| sleep(Duration::from_secs(s)));
    }
}

impl Mac {
    pub fn new(config: Config, paths: Paths) -> Self {
        let (messages, inbox) = channel();
        let posting = config.clone();
        thread::spawn(move || post(posting, inbox));
        Self { config, paths, since: Instant::now(), marks: HashMap::new(), messages }
    }

    fn claude(&self) -> bool {
        self.config.agent.open.is_none()
    }

    fn session(&self) -> Result<Session, String> {
        let name = &self.config.agent.name;
        claude::find(&self.paths.home.join(".claude/projects"), name).ok_or_else(|| format!("no session named {name}"))
    }

    fn status(&self) -> Option<String> {
        claude::status(&self.paths.home.join(".claude/sessions"), &self.config.agent.name, |pid| {
            // In the form that Claude Code writes in its records.
            let mut ps = Command::new("/bin/ps");
            ps.args(["-o", "lstart=", "-p", &pid.to_string()]).env("LC_ALL", "C").env("TZ", "UTC");
            output(&mut ps, SHORT).ok()
        })
    }

    fn write_message(&self, message: &str) -> Result<PathBuf, String> {
        let file = self.paths.state.join("message.txt");
        fs::write(&file, message).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(file)
    }

    /// Where to open the agent, and with which command.
    fn opening(&self, message: &Path) -> Result<(String, String), String> {
        let agent = &self.config.agent;
        if let Some(open) = &agent.open {
            return Ok((self.paths.expand(&agent.directory), open.clone()));
        }
        let s = self.session()?;
        Ok((s.directory, claude::command(&s.id, agent.model.as_deref(), &agent.options, message)))
    }

    fn script(&self, own: &Option<String>, ghostty: &str, terminal: &str, arguments: &[&str]) -> Result<(), String> {
        let source = match own {
            Some(path) => fs::read_to_string(self.paths.expand(path)).map_err(|e| format!("{path}: {e}"))?,
            None if self.config.terminal.app == App::Ghostty => ghostty.into(),
            None => terminal.into(),
        };
        let mut c = Command::new("/usr/bin/osascript");
        output(c.args(["-e", &source]).args(arguments), Duration::from_secs(150)).map(drop)
    }

    fn open_tab(&self, directory: &str, command: &str, place: &str) -> Result<(), String> {
        self.script(
            &self.config.terminal.open_script,
            include_str!("scripts/ghostty-open.applescript"),
            include_str!("scripts/terminal-open.applescript"),
            &[directory, command, place],
        )
    }

    /// What it sees now. Opens nothing, sends nothing.
    pub fn report(&mut self) -> bool {
        let mut fine = true;
        let mut line = |name: &str, result: Result<String, String>| {
            fine &= result.is_ok();
            let (mark, text) = result.map_or_else(|e| ("PROBLEM", e), |t| ("ok     ", t));
            println!("{mark}  {name}: {text}");
        };
        let opening = self.opening(&self.paths.state.join("message.txt"));
        line("agent", opening.map(|(d, c)| format!("opens in {d} with\n           {c}")));
        for path in [&self.config.terminal.open_script, &self.config.terminal.type_script].into_iter().flatten() {
            line(
                "terminal",
                fs::read(self.paths.expand(path)).map(|_| path.clone()).map_err(|e| format!("{path}: {e}")),
            );
        }
        println!("         running now: {}", if self.running() { "yes" } else { "no" });
        for (i, b) in self.config.before.clone().iter().enumerate() {
            let runs = self.before_runs(i);
            line(
                &b.name,
                if runs { Ok("running".into()) } else { Err(format!("not running, starts with `{}`", b.run)) },
            );
        }
        println!(
            "         {}",
            match away::state(&self.paths, &boot_id()) {
                Away::Off => "imback on: no",
                Away::Ready => "imback on: yes, ready for one restart",
                Away::Used => "imback on: yes, but the Mac has started since. Run it again",
            }
        );
        line("Internet", if self.online() { Ok("reachable".into()) } else { Err("not reachable".into()) });
        if self.config.health.command.is_some() {
            line("health", self.health().map(|()| "ok".into()));
        }
        if let Some(ready) = &self.config.notify.ready {
            line("messages", if succeeds(ready) { Ok("ready".into()) } else { Err("not ready".into()) });
        }
        fine
    }
}

impl System for Mac {
    fn running(&mut self) -> bool {
        if !self.claude() {
            return self.config.agent.running.as_deref().is_some_and(succeeds);
        }
        self.status().is_some()
            || self.session().is_ok_and(|s| {
                // Stuck while starting, a session has no record yet.
                let line = format!("^claude --resume {}", s.id);
                output(Command::new("/usr/bin/pgrep").args(["-f", &line]), SHORT).is_ok()
            })
    }
    fn busy(&mut self) -> bool {
        self.claude() && self.status().is_some_and(|s| s == "busy")
    }
    fn remember(&mut self, mark: &str) {
        self.marks.remove(mark);
        if let Ok(s) = self.session()
            && let Ok(m) = s.transcript.metadata()
        {
            self.marks.insert(mark.into(), (s.transcript, m.len()));
        }
    }
    fn answered(&mut self, mark: &str) -> bool {
        // Nothing tells whether another agent answered: running is the best that can be known.
        if !self.claude() {
            return self.running();
        }
        self.marks.get(mark).is_some_and(|(transcript, from)| claude::answered(transcript, *from, mark))
    }
    fn online(&mut self) -> bool {
        self.config.internet.hosts.iter().any(|host| {
            host.to_socket_addrs()
                .is_ok_and(|mut a| a.any(|a| TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok()))
        })
    }
    fn clock(&mut self) -> (u64, u64) {
        // On a Mac, Instant stops during sleep.
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        (now, self.since.elapsed().as_secs())
    }
    fn time(&mut self, at: u64) -> String {
        let format = format!("+{}", self.config.messages.time_format);
        output(Command::new("/bin/date").args(["-r", &at.to_string(), &format]), SHORT).unwrap_or_else(|_| "?".into())
    }
    fn open(&mut self, message: &str) -> Result<(), String> {
        let file = self.write_message(message)?;
        let (directory, command) = self.opening(&file)?;
        self.open_tab(&directory, &command, "right")
    }
    fn tell(&mut self, message: &str) -> Result<(), String> {
        if !self.status().is_some_and(|s| claude::may_type(&s)) {
            return Err("the session is working, or waits for a choice".into());
        }
        if self.config.agent.do_not_disturb.as_deref().is_some_and(succeeds) {
            return Err("do not disturb".into());
        }
        let file = self.write_message(message)?;
        let text = format!("{MARK}: read {} and follow it.", file.display());
        self.script(
            &self.config.terminal.type_script,
            include_str!("scripts/ghostty-type.applescript"),
            include_str!("scripts/terminal-type.applescript"),
            &[&self.config.agent.name, &text, if recently_used() { "active" } else { "away" }],
        )
    }
    fn before_runs(&mut self, i: usize) -> bool {
        succeeds(&self.config.before[i].check)
    }
    fn before_open(&mut self, i: usize) -> Result<(), String> {
        self.open_tab(&self.paths.home.to_string_lossy(), &self.config.before[i].run, "left")
    }
    fn before_run(&mut self, i: usize) -> Result<(), String> {
        // Not waited for: it may be meant to stay.
        let mut c = shell(&self.config.before[i].run, None);
        let quiet = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = quiet.spawn().map_err(|e| e.to_string())?;
        thread::spawn(move || child.wait());
        Ok(())
    }
    fn used(&mut self) -> bool {
        away::state(&self.paths, &boot_id()) == Away::Used
    }
    fn health(&mut self) -> Result<(), String> {
        let Some(command) = &self.config.health.command else { return Ok(()) };
        output(&mut shell(command, None), Duration::from_secs(60)).map(drop)
    }
    fn notify(&mut self, text: &str) {
        let _ = self.messages.send(text.into());
    }
    fn wait(&mut self, seconds: u64) {
        sleep(Duration::from_secs(seconds));
    }
    fn log(&mut self, text: &str) {
        log(text);
    }
}

/// Keyboard or mouse used in the last ten minutes: a draft may be waiting in the tab on screen.
fn recently_used() -> bool {
    output(Command::new("/usr/sbin/ioreg").args(["-c", "IOHIDSystem", "-d", "4"]), SHORT)
        .ok()
        .and_then(|s| s.split("\"HIDIdleTime\" = ").nth(1)?.split_whitespace().next()?.parse::<u64>().ok())
        .is_none_or(|ns| ns < 600_000_000_000)
}
