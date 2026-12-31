<h1 align="center">imback</h1>
<p align="center"><b>Your Mac crashes at 3 a.m. At 3:01, your coding agent is back at work, and you know it.</b></p>

<p align="center">
  <a href="https://github.com/rayanhanader/imback/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/rayanhanader/imback?label=release"></a>
  <a href="https://github.com/rayanhanader/imback/actions/workflows/ci.yml"><img alt="Tests" src="https://github.com/rayanhanader/imback/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-green"></a>
  <img alt="macOS" src="https://img.shields.io/badge/platform-macOS-lightgrey">
</p>

You leave a Mac at home with an agent that works while you are away. Then it runs out of memory, restarts for an update, or the box drops the Internet. Everything stops, and you find out days later.

`imback` is a small program that starts with your session:

| What happens | What it does |
|---|---|
| **The Mac starts again**, after a crash, a power cut or an update | Waits for the Internet, tells you, reopens **the same conversation** in your terminal, and asks the agent to pick up where it was |
| **The Internet drops**, then comes back | Tells you from when to when, and asks the agent to check what was interrupted |
| **The agent does not answer** | Tells you once, and keeps trying, about every half hour |

It does not stop at opening a tab. It reads the conversation until the model has **really answered**, never opens the same session twice, and never types while the agent is working, waiting for your choice, or while you are using its tab.

It is about 1,400 lines of Rust, uses around 10 MB of memory, and has no telemetry.

## Install

You need a Mac with Apple silicon or Intel, and [Claude Code](https://code.claude.com). [Another agent](docs/configuration.md#another-agent) works too, with fewer checks.

```bash
curl -fsSL https://raw.githubusercontent.com/rayanhanader/imback/main/scripts/install.sh | bash
```

It downloads the latest release, checks it, and puts it in `~/.local`. Nothing starts yet. Then:

1. **Fill in the settings**, at least the name of your session, in `~/.config/imback/config.toml`.
2. **Check:** `imback check` shows what it would open. It opens and sends nothing.
3. **Start it**, with your agent already open: `imback install`. From now on, it starts with your session.
4. **Rehearse:** `imback rehearse` does everything as after a restart, without the restart. macOS asks whether `imback` may control your terminal: **accept now, while you are in front of the Mac.** Nobody will be there to click later.

<details><summary>Build it yourself</summary>

With [Rust](https://rustup.rs) 1.95 or newer:

```bash
cargo install --git https://github.com/rayanhanader/imback
imback init
```

</details>

## Before you leave

`imback` starts when your macOS session opens. For a Mac to come back with nobody in front of it:

- **The session must open by itself.** macOS only allows that without FileVault: System Settings > Users & Groups > Automatically log in as. Anyone who takes the Mac then has your data. Do it for a trip, somewhere safe, and undo it after.
- **It must stay awake.** [awake](https://github.com/rayanhanader/awake) does it, even with the lid closed, and `imback` can [turn it on](docs/configuration.md#before) after each start.
- **It must not stay at the login window.** When the display of macOS crashes, the Mac goes back there without restarting, and automatic login does not apply. [unattended.sh](scripts/unattended.sh) restarts it when nobody logs in for 3 minutes, once an hour at most:

  ```bash
  curl -fsSLO https://raw.githubusercontent.com/rayanhanader/imback/main/scripts/unattended.sh
  sudo bash unattended.sh on     # and off when you are back
  ```

- **Turn off automatic macOS updates**, so that it does not restart for nothing.
- **Do a real restart**, and touch nothing. A setting that was never tried does not work.

## What it cannot do

- **Ghostty is what we use every day.** Terminal is supported, but has been tried much less: rehearse, and [tell us](https://github.com/rayanhanader/imback/issues) what happens.
- **A frozen Mac stays frozen.** It cannot press the power button.
- **It cannot tell you that the Mac is off or offline**, only that it is back. For that, use a service that expects a sign of life, such as [Healthchecks](https://healthchecks.io).
- **The program is not notarized by Apple.** The script above works, but a copy downloaded with a browser is blocked by macOS.

## Updates

Nothing to do: once a day, `imback` installs the latest release, only if it is signed with the same certificate. macOS then sees the same program, and keeps its permissions. If the new version does not hold, the previous one comes back. [You can turn it off](docs/configuration.md#updates).

## How to be told

Without settings, you get a macOS notification, which is only useful in front of the Mac. Any command that sends a message will do:

```toml
[notify]
command = 'curl -fsS -d "$1" https://ntfy.sh/your-own-secret-topic'
```

With [Erudi Phone](https://github.com/erudi-app/erudi-phone), it is an iMessage, and you can answer the agent. [All the settings](docs/configuration.md) are on one page, and [this example](examples/ghostty-erudi-phone.toml) uses most of them.

## Documentation

[Settings](docs/configuration.md) · [How it works](docs/how-it-works.md) · [Contribute](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

[MIT](LICENSE)
