# Settings

They are in `~/.config/imback/config.toml`, which `imback init` creates. After a change, run `imback check`, then `imback install` to apply it. A setting with a mistake in its name is refused, not ignored. If the file is broken when the Mac restarts, the last settings that worked are used, and the log says so.

Commands run with `/bin/sh`, from your home directory. `~/.local/bin` and Homebrew are in their `PATH`, but your shell settings are not read.

## agent

| Setting | |
|---|---|
| `name` | Name of the Claude Code session, given with `claude --name main` or `/rename`. The most recent session with this name is reopened, so its id can change |
| `model` | Model to reopen it with |
| `options` | More options for `claude`, as you would type them. `imback` adds `--` after them, then its message |
| `do_not_disturb` | A command. When it succeeds, nothing is typed into the session. For example, while you are on the phone with the agent |
| `own_alert` | If the session already watches the Internet by itself: the first words it receives when it is back. `imback` then gives it two minutes before stepping in |

### Another agent

```toml
[agent]
open = "codex resume --last"
running = "pgrep -x codex"   # succeeds when it runs
directory = "~/work"
```

`imback` opens it when it is not running, and tells you. It cannot know whether it answered, and does not type into it.

## terminal

| Setting | |
|---|---|
| `app` | `"terminal"` (default) or `"ghostty"` |
| `open_script`, `type_script` | Your own AppleScript files, for another terminal. The [ones we use](../src/scripts) show the arguments they receive |

## before

What has to run before the agent. It opens in a tab on the left, or without a terminal if that fails. Repeat the block for several commands.

```toml
[[before]]
name = "awake"
check = "awake status | grep -q 'awake ON'"   # succeeds when it already runs
run = "awake on"
stop = "awake off"   # optional, for `imback off`
```

It is started after a start of the Mac, not after an outage: you may have stopped it on purpose.

## notify

| Setting | |
|---|---|
| `command` | Sends `"$1"`, the message, to you. Keep the quotes. Without a command: a macOS notification |
| `ready` | A command to wait for before sending, five minutes at most |
| `retry_codes` | Exit codes that mean "nothing was sent": it tries again after 75 seconds, 10 times at most. With any other code the message may have left, so it is not sent twice |

## health

`command` runs once the agent is back, up to six times until it succeeds. The result is in the log.

## internet

| Setting | Default | |
|---|---|---|
| `watch` | `true` | Watch for outages |
| `hosts` | Anthropic, Apple, Google | The Internet is down when none answers. With their port: `"example.com:443"` |
| `outage` | `60` | Shorter outages are ignored, in seconds |
| `announce_every` | `1800` | At most one message in this time, in seconds, if the line is unstable |

A Mac that sleeps is not an outage.

## away

For [`imback on`](../README.md#before-you-leave-and-when-you-are-back).

```toml
[away]
heartbeat = "https://hc-ping.com/your-own-address"

[[away.require]]
name = "remote desktop"
check = "pgrep -x remoting_me2me_host"   # succeeds when it works
```

`heartbeat` is called every five minutes while someone is logged in. When the Mac waits at the login window for a minute, the same address is called with `/fail` at the end, which is how [Healthchecks](https://healthchecks.io) sends an alert at once. When the Mac is off or offline, nothing is called, and the service notices by itself: with a period of 5 minutes and a grace time of 15, after about 20 minutes.

Each `require` is checked by `imback on`, which says "Ready" only if all of them succeed.

## updates

`automatic = false` turns updates off; `imback update` still works. By default, once a day, `imback` installs the latest release if it is signed with the same certificate as the one that runs, and accepts your settings. If the new one stops three times in its first five minutes, the previous one comes back. It never updates while the agent is still coming back. A program you built yourself is left alone.

## messages

Every sentence can be changed or translated. The defaults:

```toml
[messages]
time_format = "%H:%M"
# What happened. It replaces {event} below, and starts the message to the agent.
started = "the Mac started at {time}"
reopened = "the Mac session was opened again, without a restart"
outage = "the Internet was down from {from} to {to}"
# To you. `used` is added when `imback on` has to be run again.
used = "Run imback on again, or the next restart will stop at FileVault."
opening = "I'm back: {event}. Opening your agent."
waking = "I'm back: {event}. Your agent is open, I am waking it up."
silent = "imback: your agent is open but does not answer. It may be waiting for a click. I keep trying."
failed = "imback: I could not open your agent. I keep trying."
still_open = "I'm back: {event}. Your agent is still open."  # for another agent
# To the agent.
after_start = "Check what was interrupted, find out why if you can, and carry on with the work in progress."
after_outage = "Check what was interrupted, and carry on with the work in progress."
```

Ask the agent to message you once everything works again, and you get two messages: the Mac is back, then the work is.
