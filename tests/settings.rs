use imback::{
    config::{App, Config},
    process::{output, run, shell},
    setup::{Paths, init, plist, settings},
    update::{self, Trial},
};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(5);

#[test]
fn the_example_works_as_it_is() {
    let t = tempfile::tempdir().unwrap();
    let paths = Paths::new(t.path().into());
    assert_eq!(init(&paths), Ok(true));
    let c = Config::read(&paths.config).unwrap();
    assert_eq!((c.agent.name.as_str(), c.terminal.app), ("main", App::Terminal));
    assert!(c.internet.watch && c.internet.outage == 60 && c.notify.command.is_none());
    fs::write(&paths.config, "mine").unwrap();
    assert_eq!(init(&paths), Ok(false));
    assert_eq!(fs::read_to_string(&paths.config).unwrap(), "mine");
}

#[test]
fn every_commented_setting_of_the_example_is_real() {
    let text = include_str!("../examples/config.toml");
    let all: Vec<_> = text
        .lines()
        .map(|l| l.strip_prefix("# ").filter(|l| l.starts_with('[') || l.contains(" = ")).unwrap_or(l))
        .collect();
    let c = Config::parse(&all.join("\n")).unwrap();
    assert!(c.agent.model.is_some() && c.notify.command.is_some() && c.before.len() == 1);
}

#[test]
fn a_mistake_is_reported_not_ignored() {
    assert!(Config::parse("[agent]\nnmae = \"main\"").unwrap_err().contains("nmae"));
    assert!(Config::parse("[agent]").unwrap_err().contains("needs `name`"));
    assert!(Config::parse("[agent]\nopen = \"codex\"").unwrap_err().contains("together"));
    assert!(Config::parse("[agent]\nopen = \"codex\"\nrunning = \"pgrep codex\"").is_ok());
}

#[test]
fn the_service_file_is_valid_even_with_a_strange_home() {
    let text = plist(&Paths::new("/Users/a & <b>".into()));
    let mut lint = Command::new("/usr/bin/plutil")
        .args(["-lint", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    lint.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    assert!(lint.wait().unwrap().success());
}

#[test]
fn a_blocked_program_is_stopped() {
    let start = Instant::now();
    assert_eq!(run(Command::new("/bin/sleep").arg("20"), Duration::from_millis(300)).0, None);
    assert!(start.elapsed() < LIMIT);
}

#[test]
fn a_program_that_writes_a_lot_does_not_block() {
    let text = output(&mut shell("head -c 300000 /dev/zero | tr '\\0' x", None), LIMIT).unwrap();
    assert_eq!(text.len(), 300_000);
}

#[test]
fn a_program_that_leaves_something_running_does_not_block() {
    let start = Instant::now();
    assert_eq!(run(&mut shell("sleep 20 & echo done", None), LIMIT).0, Some(0));
    assert!(start.elapsed() < LIMIT);
}

#[test]
fn the_message_is_never_read_as_a_command() {
    let text = "it's $(touch /tmp/no) \"fine\"; `no`";
    assert_eq!(output(&mut shell("printf %s \"$1\"", Some(text)), LIMIT), Ok(text.into()));
}

#[test]
fn an_error_says_why() {
    let (code, text) = run(&mut shell("echo detail; exit 4", None), LIMIT);
    assert_eq!(code, Some(4));
    assert!(text.contains("detail"));
}

#[test]
fn the_other_example_and_the_documented_messages_are_real() {
    Config::parse(include_str!("../examples/ghostty-erudi-phone.toml")).unwrap();
    let doc = include_str!("../docs/configuration.md");
    let messages = doc.split("```toml\n").last().unwrap().split("```").next().unwrap();
    let documented = Config::parse(&format!("[agent]\nname = \"main\"\n{messages}")).unwrap();
    let default = Config::parse("[agent]\nname = \"main\"").unwrap();
    assert_eq!(format!("{:?}", documented.messages), format!("{:?}", default.messages));
}

#[test]
fn an_address_without_its_port_is_refused_since_it_would_never_answer() {
    let with = |hosts| Config::parse(&format!("[agent]\nname = \"main\"\n[internet]\nhosts = {hosts}"));
    assert!(with("[\"example.com:443\"]").is_ok());
    for hosts in ["[]", "[\"example.com\"]", "[\"example.com:\"]", "[\":443\"]"] {
        assert!(with(hosts).unwrap_err().contains("port"), "{hosts}");
    }
}

#[test]
fn a_mistake_made_later_does_not_keep_the_agent_down() {
    let t = tempfile::tempdir().unwrap();
    let paths = Paths::new(t.path().into());
    init(&paths).unwrap();
    fs::create_dir_all(&paths.state).unwrap();
    assert!(settings(&paths).unwrap().1.is_none());
    fs::write(&paths.config, "[agent\n").unwrap();
    let (config, mistake) = settings(&paths).unwrap();
    assert_eq!(config.agent.name, "main");
    assert!(mistake.is_some());
    fs::remove_file(paths.good_config()).unwrap();
    assert!(settings(&paths).is_err());
}

#[test]
fn a_blocked_command_is_stopped_with_everything_it_started() {
    let t = tempfile::tempdir().unwrap();
    let pid = t.path().join("pid");
    let line = format!("sleep 30 & echo $! > '{}'; wait", pid.display());
    assert_eq!(run(&mut shell(&line, None), Duration::from_millis(500)).0, None);
    let pid = fs::read_to_string(pid).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert!(output(Command::new("/bin/ps").args(["-p", pid.trim()]), LIMIT).is_err(), "still there");
}

fn program(path: &std::path::Path, version: &str) {
    let text = format!("#!/bin/sh\ncase $1 in --version) echo 'imback {version}';; settings) echo ok;; esac\n");
    fs::write(path, text).unwrap();
    let mut chmod = Command::new("/bin/chmod");
    output(chmod.arg("755").arg(path), LIMIT).unwrap();
    output(Command::new("/usr/bin/codesign").args(["-s", "-", "-i", "test.imback"]).arg(path), LIMIT).unwrap();
}

const TEST: &str = "=identifier \"test.imback\"";

#[test]
fn a_new_version_replaces_the_old_one_and_goes_back_if_it_does_not_hold() {
    let t = tempfile::tempdir().unwrap();
    let paths = Paths::new(t.path().into());
    fs::create_dir_all(paths.program.parent().unwrap()).unwrap();
    fs::create_dir_all(&paths.state).unwrap();
    let new = t.path().join("downloaded");
    let installed = || output(Command::new(&paths.program).arg("--version"), LIMIT).unwrap();
    program(&paths.program, "1.0.0");
    program(&new, "1.1.0");
    assert_eq!(update::trial(&paths), Trial::None);

    assert!(update::replace(&paths, &new, "1.1.0", update::OURS).unwrap_err().contains("not signed by us"));
    assert!(update::replace(&paths, &new, "1.2.0", TEST).unwrap_err().contains("claims"));
    assert_eq!(installed(), "imback 1.0.0");

    update::replace(&paths, &new, "1.1.0", TEST).unwrap();
    assert_eq!(installed(), "imback 1.1.0");
    for _ in 0..3 {
        assert_eq!(update::trial(&paths), Trial::Running);
    }
    assert_eq!(update::trial(&paths), Trial::Undone("1.1.0".into()));
    assert_eq!(installed(), "imback 1.0.0");
    assert_eq!(fs::read_to_string(paths.refused()).unwrap(), "1.1.0");
    assert_eq!(update::trial(&paths), Trial::Running, "the previous one starts quietly");
    update::keep(&paths);
    assert_eq!(update::trial(&paths), Trial::None);
}

#[test]
fn compares_versions_as_numbers() {
    assert!(update::newer("0.10.0", "0.9.9") && update::newer("1.0.0", "0.99.0"));
    assert!(!update::newer("0.1.0", "0.1.0") && !update::newer("0.0.9", "0.1.0"));
    assert!(!update::newer("1.0", "0.1.0") && !update::newer("", "0.1.0") && !update::newer("2.0.0-beta", "0.1.0"));
}

#[test]
fn the_installer_and_the_updates_want_the_same_signature() {
    assert!(include_str!("../scripts/install.sh").contains(update::OURS));
}
