# Contributing

Bug reports from a fresh install are as useful as code. Add the output of `imback check` and the end of `~/.local/state/imback/imback.log`, without anything personal.

```bash
cargo test                      # opens nothing, sends nothing
cargo run -- check              # reads your settings, opens nothing
```

What happens after a start or an outage is decided in [`recovery.rs`](src/recovery.rs), and tested with a fake Mac whose clock jumps. Almost any problem can be written there as a test first.

**Good places to start:** a script for [another terminal](src/scripts), or real checks for another agent.

- One subject per pull request, with a test when behaviour changes.
- Commit messages like `fix(terminal): what changed`.
- Say what you tried on a real Mac: `imback rehearse`, a restart, a cut Wi-Fi.
- No personal data in tests or logs.

**Releases:** update `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md`, then push a tag such as `v0.1.0`. The release is built by [a workflow](.github/workflows/release.yml).
