//! `src/scripts/away.sh` with stand-ins for the commands of macOS: this Mac is never changed.
use imback::{
    away::{Away, SCRIPT, credentials, state},
    setup::Paths,
};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

struct Fake {
    dir: tempfile::TempDir,
}

impl Fake {
    fn new() -> Self {
        let f = Fake { dir: tempfile::tempdir().unwrap() };
        for d in ["bin", "prefs", "Library/LaunchDaemons", "Library/Preferences"] {
            fs::create_dir_all(f.path(d)).unwrap();
        }
        f.command("defaults", r#"case $1 in read) cat "$F/prefs/$3";; delete) rm "$F/prefs/$3";; write) [ "$5" = true ] && echo 1 > "$F/prefs/$3" || echo 0 > "$F/prefs/$3";; esac"#);
        f.command("launchctl", r#"echo "$1" >> "$F/launchctl""#);
        f.command("fdesetup", r#"echo "$*" > "$F/fdesetup"; cat > "$F/key"; [ ! -e "$F/refuse" ]"#);
        f.command("stat", r#"cat "$F/console""#);
        f.command("date", r#"cat "$F/now""#);
        f.command("curl", r#"cat >> "$F/calls"; [ ! -e "$F/offline" ]"#);
        f
    }
    fn path(&self, name: &str) -> std::path::PathBuf {
        self.dir.path().join(name)
    }
    fn set(&self, name: &str, text: &str) {
        fs::write(self.path(name), format!("{text}\n")).unwrap();
    }
    fn get(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap_or_default()
    }
    fn command(&self, name: &str, body: &str) {
        let p = self.path("bin").join(name);
        fs::write(&p, format!("#!/bin/bash\n{body}\n")).unwrap();
        Command::new("/bin/chmod").arg("755").arg(p).status().unwrap();
    }
    fn bash(&self, text: &str, action: &str, input: &str) -> (bool, String) {
        let root = self.dir.path().display();
        let text = text
            .replace("PATH=/usr/bin", &format!("PATH={root}/bin:/usr/bin"))
            .replace("ROOT=\n", &format!("ROOT={root}\n"))
            .replace("STATE=/var/run", &format!("STATE={root}/run"));
        let mut c = Command::new("/bin/bash");
        let c = c.args(["-c", &text]).arg(self.path("Library/Application Support/imback/watch.sh")).arg(action);
        let mut child = c.env("F", self.dir.path()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        let done = child.wait_with_output().unwrap();
        (done.status.success(), String::from_utf8(done.stdout).unwrap().trim().into())
    }
    fn watch(&self, now: u64, console: &str) -> usize {
        self.set("now", &now.to_string());
        self.set("console", console);
        let script = self.get("Library/Application Support/imback/watch.sh");
        self.bash(&script, "", "");
        self.get("calls").lines().count()
    }
}

const ADDRESS: &str = "https://example.com/me";
const FIRST: &str = "prefs/AutomaticallyInstallMacOSUpdates";
const SECOND: &str = "prefs/CriticalUpdateInstall";

#[test]
fn puts_everything_back_as_it_was() {
    let f = Fake::new();
    f.set(FIRST, "1");
    f.set(SECOND, "0");
    assert_eq!(f.bash(SCRIPT, "on", &format!("{ADDRESS}\nKEY")), (true, "prepared".into()));
    assert_eq!((f.get(FIRST).trim(), f.get("prefs/AutomaticDownload").trim()), ("0", "0"));
    assert_eq!((f.get("key").as_str(), f.get("fdesetup").trim()), ("KEY", "authrestart -inputplist -delayminutes -1"));
    // Twice on: the first values are the ones to put back.
    assert!(f.bash(SCRIPT, "on", &format!("{ADDRESS}\nKEY")).0);
    assert!(f.bash(SCRIPT, "off", "").0);
    assert_eq!((f.get(FIRST).trim(), f.get(SECOND).trim()), ("1", "0"));
    assert!(!f.path("prefs/AutomaticDownload").exists(), "it was not set before");
    assert_eq!(fs::read_dir(f.path("Library/LaunchDaemons")).unwrap().count(), 0);
    assert!(!f.path("Library/Application Support/imback").exists());
    assert!(f.bash(SCRIPT, "off", "").0, "off twice is harmless");
}

#[test]
fn says_when_filevault_could_not_be_prepared() {
    let f = Fake::new();
    f.set("refuse", "");
    let (fine, said) = f.bash(SCRIPT, "on", "\nKEY");
    assert!(!fine && said.contains("could not be prepared"));
    assert!(
        !f.path("Library/LaunchDaemons/io.github.rayanhanader.imback.away.plist").exists(),
        "no address, no service"
    );
}

#[test]
fn the_password_and_the_address_stay_private() {
    let f = Fake::new();
    f.bash(SCRIPT, "on", &format!("{ADDRESS}\nSECRET"));
    let found = Command::new("/usr/bin/grep").args(["-rl", "SECRET"]).arg(f.path("Library")).output().unwrap();
    assert!(found.stdout.is_empty());
    let heartbeat = f.path("Library/Application Support/imback/heartbeat");
    let mode = Command::new("/usr/bin/stat").args(["-f", "%Lp"]).arg(heartbeat).output().unwrap();
    assert_eq!(String::from_utf8(mode.stdout).unwrap().trim(), "600");
    let plist = f.path("Library/LaunchDaemons/io.github.rayanhanader.imback.away.plist");
    assert!(Command::new("/usr/bin/plutil").arg("-lint").arg(plist).stdout(Stdio::null()).status().unwrap().success());
}

#[test]
fn tells_that_all_is_well_then_that_the_mac_waits_for_its_password() {
    let f = Fake::new();
    f.bash(SCRIPT, "on", &format!("{ADDRESS}\n"));
    assert_eq!((f.watch(1000, "me"), f.watch(1060, "me"), f.watch(1300, "me")), (1, 1, 2), "every five minutes");
    assert_eq!(
        (f.watch(1360, "root"), f.watch(1420, "root"), f.watch(1480, "root")),
        (2, 3, 3),
        "once, after a minute"
    );
    assert!(f.get("calls").lines().last().unwrap().contains("example.com/me/fail\""));
    assert_eq!(f.watch(1540, "me"), 4, "back at once");
    assert!(f.get("calls").lines().last().unwrap().contains("example.com/me\""));
    f.set("offline", "");
    f.watch(1600, "root");
    assert_eq!((f.watch(1660, "root"), f.watch(1720, "root")), (5, 6), "again until it gets through");
}

#[test]
fn knows_when_the_preparation_was_used() {
    let t = tempfile::tempdir().unwrap();
    let paths = Paths::new(t.path().into());
    fs::create_dir_all(&paths.state).unwrap();
    assert_eq!(state(&paths, "A"), Away::Off);
    fs::write(paths.state.join("away"), "A").unwrap();
    assert_eq!((state(&paths, "A"), state(&paths, "B")), (Away::Ready, Away::Used));
}

#[test]
fn a_password_with_strange_characters_is_kept() {
    let t = tempfile::tempdir().unwrap();
    let file: &Path = &t.path().join("p");
    fs::write(file, credentials("me", "a<b>&\"'é\\")).unwrap();
    let out = Command::new("/usr/bin/plutil").args(["-extract", "Password", "raw"]).arg(file).output().unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "a<b>&\"'é\\");
}
