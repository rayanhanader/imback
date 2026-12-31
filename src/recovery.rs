//! What to do after a start or an outage. Everything that touches the Mac is behind `System`, so all of it is tested.
use crate::{
    config::{Config, Messages},
    outage::{Change, Watch},
};

/// First words of every message to the agent, to recognize it in the conversation. ASCII only: it is also typed.
pub const MARK: &str = "Automatic message from imback";
/// Before trying again when the agent did not come back.
const TRY_AGAIN: u64 = 600;

pub trait System {
    fn running(&mut self) -> bool;
    /// Working, as opposed to waiting for a choice.
    fn busy(&mut self) -> bool;
    /// Remembers where the conversation is: `answered` only looks for `mark` after that.
    fn remember(&mut self, mark: &str);
    /// Since then, the agent was given a message with `mark`, and answered.
    fn answered(&mut self, mark: &str) -> bool;
    fn online(&mut self) -> bool;
    /// The time of day, and the time spent awake, in seconds.
    fn clock(&mut self) -> (u64, u64);
    fn time(&mut self, at: u64) -> String;
    /// Opens the agent in a new tab, with this message.
    fn open(&mut self, message: &str) -> Result<(), String>;
    /// Gives this message to the agent that is already open.
    fn tell(&mut self, message: &str) -> Result<(), String>;
    fn before_runs(&mut self, i: usize) -> bool;
    fn before_open(&mut self, i: usize) -> Result<(), String>;
    /// Without the terminal, as a fallback.
    fn before_run(&mut self, i: usize) -> Result<(), String>;
    /// `imback on` was run, and the Mac has started since.
    fn used(&mut self) -> bool;
    fn health(&mut self) -> Result<(), String>;
    /// Leaves as soon as it can, without delaying the rest.
    fn notify(&mut self, text: &str);
    fn wait(&mut self, seconds: u64);
    fn log(&mut self, text: &str);
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Opened,
    Awake,
    /// Open and working, but it has not read the message yet.
    Busy,
    /// Open, but it did not answer: it may be waiting for a click.
    Silent,
    Failed,
}

/// Something the agent still has to be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    message: String,
    /// The agent may also learn it by itself, with these words.
    own_alert: Option<String>,
}

/// Looks every 5 s, for `seconds` at most.
fn watch_for<S: System>(s: &mut S, seconds: u64, seen: impl Fn(&mut S) -> bool) -> bool {
    (0..seconds / 5).any(|_| {
        s.wait(5);
        seen(s)
    })
}

fn is_back<S: System>(s: &mut S, t: &Task) -> bool {
    s.answered(MARK) || t.own_alert.as_ref().is_some_and(|a| s.answered(a))
}

/// Starts what has to run before the agent: in a tab, or else directly. Does not need the Internet.
pub fn prepare<S: System>(s: &mut S, i: usize) -> bool {
    if s.before_runs(i) {
        return true;
    }
    for _ in 0..2 {
        let opened = s.before_open(i);
        if watch_for(s, 30, |s| s.before_runs(i)) {
            return true;
        }
        match opened {
            Ok(()) => break,
            Err(e) => s.log(&format!("tab not opened: {e}")),
        }
    }
    if let Err(e) = s.before_run(i) {
        s.log(&format!("not started: {e}"));
    }
    s.before_runs(i) || watch_for(s, 30, |s| s.before_runs(i))
}

/// Opens the agent, or talks to it if it is already open, until it really answers.
fn bring_back<S: System>(s: &mut S, t: &Task) -> Outcome {
    s.remember(MARK);
    // An error does not prove that the tab stayed closed, nor a success that the agent started: only its presence
    // counts, and it is looked for before every new attempt.
    for pause in [60, 60, 120, 240, 300, 300] {
        if s.running() {
            return wake(s, t);
        }
        if let Err(e) = s.open(&t.message) {
            s.log(&format!("not opened: {e}"));
        }
        if !watch_for(s, pause, S::running) {
            s.log("the agent did not start");
        } else if watch_for(s, 900, |s| is_back(s, t)) {
            return Outcome::Opened;
        } else if s.running() {
            return unanswered(s);
        }
    }
    Outcome::Failed
}

fn wake<S: System>(s: &mut S, t: &Task) -> Outcome {
    for _ in 0..30 {
        // Its own alert may have come in the meantime, or a message have arrived in spite of an error.
        if is_back(s, t) {
            return Outcome::Awake;
        }
        match s.tell(&t.message) {
            Ok(()) if watch_for(s, 900, |s| is_back(s, t)) => return Outcome::Awake,
            Ok(()) => break,
            Err(e) => s.log(&format!("message not given: {e}")),
        }
        s.wait(60);
    }
    unanswered(s)
}

fn unanswered<S: System>(s: &mut S) -> Outcome {
    if s.busy() { Outcome::Busy } else { Outcome::Silent }
}

/// Tells the agent. When that fails, warns the owner if `warn`, and gives the task back for later.
fn hand_over<S: System>(s: &mut S, m: &Messages, t: Task, warn: bool) -> Option<Task> {
    let outcome = bring_back(s, &t);
    // The agent may need a moment to connect to what is checked here.
    let mut health = s.health();
    for _ in 0..5 {
        if health.is_ok() {
            break;
        }
        s.wait(20);
        health = s.health();
    }
    s.log(&format!("agent: {outcome:?}; health: {}", health.err().unwrap_or_else(|| "ok".into())));
    let warning = match outcome {
        Outcome::Opened | Outcome::Awake => return None,
        Outcome::Busy => return Some(t),
        Outcome::Silent => &m.silent,
        Outcome::Failed => &m.failed,
    };
    if warn {
        s.notify(warning);
    }
    Some(t)
}

fn announce<S: System>(s: &mut S, c: &Config, event: &str) {
    let m = &c.messages;
    let text = match s.running() {
        false => &m.opening,
        true if c.agent.open.is_some() => &m.still_open,
        true => &m.waking,
    };
    let mut text = text.replace("{event}", event);
    if s.used() {
        text = format!("{text} {}", m.used);
    }
    s.notify(&text);
}

/// When the Mac session opens. `started`: when the Mac did, None if only its session was opened again.
/// Gives back what remains to be told.
pub fn after_start<S: System>(s: &mut S, c: &Config, started: Option<u64>) -> Option<Task> {
    let ready: Vec<bool> = (0..c.before.len()).map(|i| prepare(s, i)).collect();
    // Without the Internet the agent would stop on an error: wait, for as long as it takes. Three times in a row,
    // because a box that restarts often comes and goes.
    let mut in_a_row = 0;
    loop {
        in_a_row = if s.online() { in_a_row + 1 } else { 0 };
        if in_a_row == 3 {
            break;
        }
        s.wait(5);
    }
    let event = match started {
        Some(at) => c.messages.started.replace("{time}", &s.time(at)),
        None => c.messages.reopened.clone(),
    };
    announce(s, c, &event);
    let message = format!("{MARK}: {event}. {}", c.messages.after_start);
    let rest = hand_over(s, &c.messages, Task { message, own_alert: None }, true);
    for (i, ready) in ready.into_iter().enumerate() {
        if !ready && !prepare(s, i) {
            s.log(&format!("{} does not run", c.before[i].name));
        }
    }
    rest
}

/// Does not touch [[before]]: the owner may have stopped it on purpose.
fn after_outage<S: System>(s: &mut S, c: &Config, from: u64, to: u64, tell_owner: bool) -> Option<Task> {
    let event = c.messages.outage.replace("{from}", &s.time(from)).replace("{to}", &s.time(to));
    if tell_owner {
        announce(s, c, &event);
    }
    if let Some(alert) = &c.agent.own_alert
        && s.running()
        && !s.answered(alert)
    {
        watch_for(s, 120, |s| s.answered(alert));
    }
    let message = format!("{MARK}: {event}. {}", c.messages.after_outage);
    hand_over(s, &c.messages, Task { message, own_alert: c.agent.own_alert.clone() }, tell_owner)
}

/// What is kept from one check of the Internet to the next.
#[derive(Default)]
pub struct Guard {
    watch: Watch,
    announced: Option<u64>,
    /// The agent is not back yet: what to tell it, and when to try again.
    rest: Option<(Task, u64)>,
}

impl Guard {
    pub fn new<S: System>(s: &mut S, rest: Option<Task>) -> Self {
        let mut guard = Self::default();
        guard.keep(s, rest);
        guard
    }

    fn keep<S: System>(&mut self, s: &mut S, rest: Option<Task>) {
        let next = s.clock().1 + TRY_AGAIN;
        self.rest = rest.map(|t| (t, next));
        self.watch = Watch::default();
    }

    /// The Internet works, and the agent has nothing left to be told: a good time for an update.
    pub fn quiet(&self) -> bool {
        self.rest.is_none() && self.watch.stable()
    }

    /// One check, and what follows.
    pub fn pass<S: System>(&mut self, s: &mut S, c: &Config) {
        // The time first: without the Internet, the check itself can be slow.
        let (now, awake) = s.clock();
        let online = s.online();
        let change =
            if c.internet.watch { self.watch.note((now, awake), online, c.internet.outage) } else { Change::None };
        match change {
            Change::Down => {
                if let Some(alert) = &c.agent.own_alert {
                    s.remember(alert);
                }
            }
            Change::Back { from, to } => {
                let tell_owner = self.announced.is_none_or(|a| awake >= a + c.internet.announce_every);
                if tell_owner {
                    self.announced = Some(awake);
                }
                let rest = after_outage(s, c, from, to, tell_owner);
                self.keep(s, rest);
            }
            Change::None if online && self.rest.as_ref().is_some_and(|(_, at)| awake >= *at) => {
                let Some((t, _)) = self.rest.take() else { return };
                // It may have answered since the last attempt.
                let rest = if is_back(s, &t) { None } else { hand_over(s, &c.messages, t, false) };
                self.keep(s, rest);
            }
            Change::None => {}
        }
    }
}

/// Sends one message, and again only while its exit code says that nothing left.
pub fn deliver(retry: &[i32], mut send: impl FnMut() -> Option<i32>, mut wait: impl FnMut(u64)) -> bool {
    for attempt in 1..=10 {
        match send() {
            Some(0) => return true,
            Some(code) if retry.contains(&code) && attempt < 10 => wait(75),
            _ => return false,
        }
    }
    false
}
