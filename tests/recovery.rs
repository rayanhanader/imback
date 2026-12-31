use imback::{
    config::Config,
    outage::{Change, Watch},
    recovery::{Guard, MARK, System, Task, after_start, deliver, prepare},
};
use std::{
    cell::Cell,
    collections::{HashMap, VecDeque},
};

const NEVER: u64 = u64::MAX;
const ALERT: &str = "INTERNET IS BACK";

fn config() -> Config {
    Config::parse(&format!(
        "[agent]\nname = \"main\"\nown_alert = \"{ALERT}\"\n[[before]]\nname = \"awake\"\ncheck = \"\"\nrun = \"\"\n"
    ))
    .unwrap()
}

/// A Mac whose clock only moves when the program waits. Like the real one, the agent only answers a message if the
/// Internet holds for the 30 seconds that follow; otherwise it stops on an error.
struct Fake {
    time: u64,
    outages: Vec<(u64, u64)>,
    runs_from: u64,
    /// Between the tab and the session, None if it never comes.
    appears_after: Option<u64>,
    answers: bool,
    busy_until: u64,
    /// When its own alert woke it up.
    alert_at: u64,
    /// For each opening: whether the tab really opened, and whether an error came back.
    openings: VecDeque<(bool, bool)>,
    opened: usize,
    /// The message leaves, but an error comes back.
    tell_lies: bool,
    told: usize,
    answer_at: u64,
    marks: HashMap<String, u64>,
    before_from: u64,
    before_refusals: usize,
    before_works: bool,
    before_opened: usize,
    directly_works: bool,
    healthy_from: u64,
    used: bool,
    /// Everything that happens, in order.
    story: Vec<String>,
}

impl Default for Fake {
    fn default() -> Self {
        Fake {
            time: 0,
            outages: vec![],
            runs_from: NEVER,
            appears_after: Some(3),
            answers: true,
            busy_until: 0,
            alert_at: NEVER,
            openings: VecDeque::new(),
            opened: 0,
            tell_lies: false,
            told: 0,
            answer_at: NEVER,
            marks: HashMap::new(),
            before_from: NEVER,
            before_refusals: 0,
            before_works: true,
            before_opened: 0,
            directly_works: false,
            healthy_from: 0,
            used: false,
            story: vec![],
        }
    }
}

impl Fake {
    fn open_already() -> Self {
        Fake { runs_from: 0, ..Default::default() }
    }
    fn sent(&self) -> Vec<&str> {
        self.story.iter().filter_map(|l| l.strip_prefix("sent ")).collect()
    }
    fn given(&mut self, at: u64) {
        let cut = self.outages.iter().any(|(from, to)| *from < at + 30 && *to > at);
        self.answer_at = if self.answers && !cut { at + 10 } else { NEVER };
    }
    fn start(&mut self, started: Option<u64>, until: u64) {
        let rest = after_start(self, &config(), started);
        self.watch(rest, until);
    }
    fn watch(&mut self, rest: Option<Task>, until: u64) {
        let c = config();
        let mut guard = Guard::new(self, rest);
        while self.time < until {
            guard.pass(self, &c);
            self.time += 15;
        }
    }
}

impl System for Fake {
    fn running(&mut self) -> bool {
        self.time >= self.runs_from
    }
    fn busy(&mut self) -> bool {
        self.time < self.busy_until
    }
    fn remember(&mut self, mark: &str) {
        self.marks.insert(mark.into(), self.time);
    }
    fn answered(&mut self, mark: &str) -> bool {
        let answer = if mark == MARK { self.answer_at } else { self.alert_at };
        self.marks.get(mark).is_some_and(|from| (*from..=self.time).contains(&answer))
    }
    fn online(&mut self) -> bool {
        !self.outages.iter().any(|(from, to)| (*from..*to).contains(&self.time))
    }
    fn clock(&mut self) -> (u64, u64) {
        (self.time, self.time)
    }
    fn time(&mut self, at: u64) -> String {
        format!("t{at}")
    }
    fn open(&mut self, message: &str) -> Result<(), String> {
        assert!(!self.running(), "opened twice");
        assert!(message.starts_with(MARK));
        self.opened += 1;
        self.story.push("opened".into());
        let (really, error) = self.openings.pop_front().unwrap_or((true, false));
        if let (true, Some(delay)) = (really, self.appears_after) {
            self.runs_from = self.time + delay;
            self.given(self.runs_from);
        }
        if error { Err("refused".into()) } else { Ok(()) }
    }
    fn tell(&mut self, message: &str) -> Result<(), String> {
        assert!(message.starts_with(MARK) && self.running());
        if self.busy() {
            return Err("busy".into());
        }
        self.told += 1;
        self.given(self.time);
        if self.tell_lies { Err("no answer".into()) } else { Ok(()) }
    }
    fn before_runs(&mut self, _: usize) -> bool {
        self.time >= self.before_from
    }
    fn before_open(&mut self, _: usize) -> Result<(), String> {
        self.before_opened += 1;
        if self.before_opened <= self.before_refusals {
            return Err("refused".into());
        }
        if self.before_works {
            self.before_from = self.time + 2;
        }
        Ok(())
    }
    fn before_run(&mut self, _: usize) -> Result<(), String> {
        if self.directly_works {
            self.before_from = self.time;
        }
        Ok(())
    }
    fn used(&mut self) -> bool {
        self.used
    }
    fn health(&mut self) -> Result<(), String> {
        if self.time >= self.healthy_from { Ok(()) } else { Err("not connected".into()) }
    }
    fn notify(&mut self, text: &str) {
        self.story.push(format!("sent {text}"));
    }
    fn wait(&mut self, seconds: u64) {
        self.time += seconds;
    }
    fn log(&mut self, text: &str) {
        self.story.push(format!("log {text}"));
    }
}

// --- After a start

#[test]
fn tells_the_owner_then_opens_the_agent() {
    let mut f = Fake::default();
    f.start(Some(7), 3600);
    assert_eq!((f.opened, f.told, f.before_opened), (1, 0, 1));
    assert_eq!(f.story[..2], ["sent I'm back: the Mac started at t7. Opening your agent.", "opened"]);
    assert_eq!(f.sent().len(), 1);
}

#[test]
fn reminds_the_owner_that_filevault_is_no_longer_prepared() {
    let mut f = Fake { used: true, ..Default::default() };
    f.start(Some(7), 3600);
    assert!(f.sent()[0].ends_with("Run imback on again, or the next restart will stop at FileVault."));
}

#[test]
fn waits_for_the_internet() {
    let mut f = Fake { outages: vec![(0, 7200)], ..Default::default() };
    f.start(Some(0), 9000);
    assert_eq!((f.opened, f.told, f.sent().len()), (1, 0, 1));
}

#[test]
fn an_agent_already_open_is_woken_up_not_doubled() {
    let mut f = Fake { outages: vec![(0, 600)], runs_from: 300, ..Default::default() };
    f.start(Some(0), 3600);
    assert_eq!((f.opened, f.told, f.sent().len()), (0, 1, 1));
    assert!(f.sent()[0].contains("waking"));
}

#[test]
fn a_box_that_drops_again_during_the_opening_does_not_leave_the_agent_down() {
    let mut f = Fake { outages: vec![(0, 100), (125, 400)], ..Default::default() };
    f.start(Some(0), 7200);
    assert!(f.answer_at != NEVER, "never woken up");
    assert_eq!((f.opened, f.told), (1, 1));
}

#[test]
fn an_error_after_the_opening_does_not_open_twice() {
    let mut f = Fake { openings: [(true, true)].into(), appears_after: Some(45), ..Default::default() };
    f.start(None, 3600);
    assert_eq!((f.opened, f.told), (1, 0));
    assert!(f.sent()[0].contains("without a restart"));
}

#[test]
fn tries_again_when_the_tab_opens_without_the_agent() {
    let mut f = Fake { openings: [(false, false), (false, false)].into(), ..Default::default() };
    f.start(None, 3600);
    assert_eq!((f.opened, f.sent().len()), (3, 1));
}

#[test]
fn warns_once_and_never_gives_up_when_the_terminal_refuses() {
    let mut f = Fake { openings: (0..20).map(|_| (false, true)).collect(), ..Default::default() };
    f.start(Some(0), 6 * 3600);
    assert_eq!(f.opened, 21, "the 21st attempt works");
    assert_eq!(f.sent().len(), 2);
    assert!(f.sent()[1].contains("could not open"));
}

#[test]
fn a_silent_agent_is_reported_once_and_not_doubled() {
    let mut f = Fake { answers: false, ..Default::default() };
    f.start(Some(0), 4 * 3600);
    assert_eq!((f.opened, f.sent().len()), (1, 2));
    assert!(f.sent()[1].contains("does not answer"));
    assert!(f.told >= 3, "it keeps trying");
}

#[test]
fn gives_the_agent_time_to_connect_then_reports_what_is_wrong() {
    let mut f = Fake { healthy_from: 80, ..Default::default() };
    f.start(Some(0), 600);
    assert!(f.story.iter().any(|l| l.ends_with("health: ok")));
    let mut f = Fake { healthy_from: NEVER, ..Default::default() };
    f.start(Some(0), 600);
    assert!(f.story.iter().any(|l| l.ends_with("health: not connected")));
}

// --- After an outage

#[test]
fn does_nothing_without_an_outage_or_for_a_short_one() {
    let mut f = Fake { outages: vec![(1000, 1040), (2000, 2040)], ..Fake::open_already() };
    f.watch(None, 3600);
    assert!(f.story.is_empty() && f.told == 0);
}

#[test]
fn tells_the_owner_and_lets_the_agents_own_alert_work() {
    let mut f = Fake { outages: vec![(100, 400)], alert_at: 430, ..Fake::open_already() };
    f.watch(None, 3600);
    assert_eq!((f.sent().len(), f.told, f.opened), (1, 0, 0));
    assert!(f.sent()[0].contains("the Internet was down from t105 to t405"));
}

#[test]
fn a_slow_alert_causes_neither_a_second_message_nor_a_false_warning() {
    let mut f = Fake { outages: vec![(100, 400)], busy_until: 1200, alert_at: 1200, ..Fake::open_already() };
    f.watch(None, 7200);
    assert_eq!((f.sent().len(), f.told), (1, 0));
}

#[test]
fn a_very_busy_agent_gets_the_message_in_the_end_without_a_warning() {
    let mut f = Fake { outages: vec![(100, 400)], busy_until: 9000, ..Fake::open_already() };
    f.watch(None, 5 * 3600);
    assert_eq!((f.sent().len(), f.told), (1, 1));
}

#[test]
fn wakes_the_agent_when_its_own_alert_did_not() {
    // The alert of a previous outage does not count.
    let mut f = Fake { outages: vec![(100, 400)], alert_at: 50, ..Fake::open_already() };
    f.watch(None, 3600);
    assert_eq!((f.sent().len(), f.told, f.opened), (1, 1, 0));
}

#[test]
fn a_message_that_left_in_spite_of_an_error_is_not_typed_again() {
    let mut f = Fake { outages: vec![(100, 400)], tell_lies: true, ..Fake::open_already() };
    f.watch(None, 3600);
    assert_eq!(f.told, 1);
}

#[test]
fn opens_a_closed_agent_but_leaves_the_other_commands_alone() {
    let mut f = Fake { outages: vec![(100, 400)], ..Default::default() };
    f.watch(None, 3600);
    assert_eq!((f.opened, f.before_opened, f.sent().len()), (1, 0, 1));
}

#[test]
fn an_unstable_line_does_not_flood_the_owner() {
    let mut f = Fake { outages: vec![(100, 300), (314, 500)], ..Fake::open_already() };
    f.watch(None, 3600);
    assert_eq!((f.sent().len(), f.told), (1, 1));
    let outages = (1..40).map(|n| (n * 300, n * 300 + 90)).collect();
    let mut f = Fake { outages, ..Fake::open_already() };
    f.watch(None, 12_000);
    assert!((2..=8).contains(&f.sent().len()), "{}", f.sent().len());
}

#[test]
fn sleep_is_not_an_outage() {
    let mut w = Watch::default();
    assert_eq!(w.note((0, 0), true, 60), Change::None);
    assert_eq!(w.note((15, 15), false, 60), Change::Down);
    // An hour asleep, then Wi-Fi takes a moment.
    assert_eq!(w.note((3615, 20), false, 60), Change::Down);
    assert_eq!(w.note((3630, 35), true, 60), Change::None);
    assert_eq!(w.note((3645, 50), true, 60), Change::None);
}

#[test]
fn a_clock_set_back_does_not_invent_an_outage() {
    let mut w = Watch::default();
    assert_eq!(w.note((1000, 0), false, 60), Change::Down);
    assert_eq!(w.note((900, 15), true, 60), Change::None);
    assert_eq!(w.note((915, 30), true, 60), Change::None);
}

#[test]
fn another_agent_still_open_is_not_said_to_be_woken_up() {
    let c = Config::parse("[agent]\nopen = \"codex\"\nrunning = \"pgrep codex\"").unwrap();
    let mut f = Fake::open_already();
    after_start(&mut f, &c, Some(0));
    assert!(f.sent()[0].ends_with("still open."));
}

// --- What runs before the agent

#[test]
fn starts_it_once_and_only_if_needed() {
    let mut f = Fake { before_from: 0, ..Default::default() };
    assert!(prepare(&mut f, 0) && f.before_opened == 0);
    let mut f = Fake::default();
    assert!(prepare(&mut f, 0) && f.before_opened == 1);
    let mut f = Fake { before_refusals: 1, ..Default::default() };
    assert!(prepare(&mut f, 0) && f.before_opened == 2);
}

#[test]
fn does_without_the_terminal_as_a_last_resort() {
    let mut f = Fake { before_refusals: 99, directly_works: true, ..Default::default() };
    assert!(prepare(&mut f, 0) && f.before_opened == 2);
    let mut f = Fake { before_works: false, ..Default::default() };
    assert!(!prepare(&mut f, 0) && f.before_opened == 1 && f.time <= 60, "the agent must not wait for long");
}

// --- Messages

#[test]
fn sends_again_only_when_nothing_left() {
    let tries = |codes: &[Option<i32>]| {
        let (n, waited) = (Cell::new(0), Cell::new(0));
        let send = || {
            n.set(n.get() + 1);
            codes[(n.get() - 1).min(codes.len() - 1)]
        };
        (deliver(&[1], send, |s| waited.set(waited.get() + s)), n.get(), waited.get())
    };
    assert_eq!(tries(&[Some(0)]), (true, 1, 0));
    assert_eq!(tries(&[Some(1), Some(1), Some(0)]), (true, 3, 150));
    assert_eq!(tries(&[Some(4)]), (false, 1, 0));
    assert_eq!(tries(&[None]), (false, 1, 0), "no answer: it may have left");
    assert_eq!(tries(&[Some(1)]).1, 10);
}
