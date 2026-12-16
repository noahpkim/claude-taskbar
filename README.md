# claude-taskbar

[![CI](https://github.com/noahpkim/claude-taskbar/actions/workflows/ci.yml/badge.svg)](https://github.com/noahpkim/claude-taskbar/actions/workflows/ci.yml)

**Your AI coding agents live on your Windows taskbar.**

Watch Claude Code and Codex work, see the moment one needs you, and jump back into the right terminal with one click.

<a href="design/readme/claude-taskbar.mp4">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="design/readme/hero.png">
  <img src="design/readme/hero.gif" width="640" alt="Pip types beside the usage bars. A Codex robot joins, then Pip waves for permission in amber and holds up a check mark when done.">
</picture>
</a>

[Watch the 20-second demo](design/readme/claude-taskbar.mp4)

<img src="design/popover.png" width="640" alt="Usage popover with Claude and Codex five-hour and weekly limits, in dark and light themes">

## Why keep it on the taskbar?

- **Spot permission prompts.** The waiting session turns amber. Jump straight to its window and answer there.
- **Know when to come back.** Get a chime or a Windows notification when a task finishes.
- **Plan your next run.** Check five-hour and weekly usage for Claude and Codex. If you reach your warning threshold, you can get a notification when the five-hour limit resets.

Pip is the little orange character for each Claude Code session. Codex gets a silver robot. Codex jobs launched from Claude Code appear as drones beside Pip.

| Commit | Push | Tests pass | Finished while you were away |
| :---: | :---: | :---: | :---: |
| <img src="design/readme/react-commit.gif" width="96" alt="Pip plants a flag"> | <img src="design/readme/react-push.gif" width="96" alt="Pip launches a rocket"> | <img src="design/readme/react-tests.gif" width="96" alt="Pip jumps through confetti"> | <img src="design/readme/done-sign.gif" width="96" alt="Pip holds up a check mark"> |

## Install

You need Windows 11 and Claude Code or Codex.

- **Installer** — Download `claude-taskbar_*_x64-setup.exe` from the [latest release](https://github.com/noahpkim/claude-taskbar/releases/latest) and run it. It installs for your account under `%LOCALAPPDATA%\Programs\claude-taskbar\`. The installer isn't code-signed yet, so Windows SmartScreen may ask you to confirm: click **More info → Run anyway**.
- **From source** — See [Build from source](#build-from-source). If you use the standalone `claude-taskbar.exe`, copy it to a permanent folder before installing hooks. They point to that copy.

## Setup

1. Launch the app. The first time, **Settings** opens on its own (later, right-click the widget to open it).
2. Under **Hooks (Claude Code and Codex)**, click **Install**. Or run `.\claude-taskbar.exe --install-hooks` from the app folder.
3. If you use Codex, review new or changed hooks with `/hooks` in Codex.

For exact readings, turn on **Read exact usage from Claude Code's status line** under **Settings → Usage**. This optional setting wraps any existing status line command so it still runs.

Uninstalling from **Windows Settings → Apps** removes the hooks and restores your status line. If you used the standalone exe, click **Uninstall** under **Hooks** (or run `.\claude-taskbar.exe --uninstall-hooks`) before deleting it.

## Usage tips

- **Hover a session** to see the project, current tool, file or command, and elapsed time.
- **Click a session** to bring its window forward. Click again to minimize it.
- **Ctrl+Alt+J** jumps to the session that's waited longest. If none are waiting, it brings up the last session that finished while you were away.
- **Click the meter** for reset times, weekly percentages and today's Claude session count, tokens and estimated API cost. Pick **Readout**, **Rings**, **Pill** or **Blocks** in **Settings → Appearance**, and choose whether the strip shows Pips, usage, or both.

<img src="design/readme/taskbar.png" width="300" alt="Readout meter: Claude at 42% in orange and Codex at 80% in blue with its reset time, beside Pip and a Codex robot">

## Privacy

Hook events stay on `127.0.0.1`. The widget reads transcripts locally from `~/.claude/projects/` and `~/.codex/sessions/` for activity and usage. It never uploads transcripts.

The only external request checks Claude plan usage at `api.anthropic.com`. It uses the access token from `~/.claude/.credentials.json` without saving or logging it.

- Hook setup backs up existing files before editing `~/.claude/settings.json` and, if the Codex home folder exists, `~/.codex/hooks.json`. Codex paths follow `CODEX_HOME` when set.
- `%APPDATA%\claude-taskbar\` holds preferences, the local hook endpoint, session-to-window mappings, logs and the original status line setting if enabled.

## macOS

On a Mac the strip wraps around the notch: a Pip on the left, Claude usage on the right. The Pip is the session that most needs you (asleep when none is running); hover it to see them all and click one to jump there. Displays without a notch get the same strip at the top centre.

- **Build:** install Node.js, stable Rust and the Xcode Command Line Tools, run `scripts/build-mac.sh`, then copy `src-tauri/target/release/bundle/macos/claude-taskbar.app` to `/Applications`.
- **Set up:** open the app, choose **Install** under **Hooks**, and turn on **Read exact usage from Claude Code's status line**. On a Mac that setting is the only source of Claude usage, because the login token is in the Keychain and the widget doesn't read it.
- **Click a session** to jump to its Terminal tab. macOS asks once for permission to control Terminal. VS Code and Cursor open the project's window; other terminals only come forward as an app.
- **Control+Option+J** jumps to the session that's waited longest.
- **Files** are in `~/Library/Application Support/claude-taskbar/`. Before deleting the app, choose **Uninstall** under **Hooks** and turn the status line setting off.

## Build from source

Use Node.js 24, stable Rust (MSVC) and Visual Studio Build Tools with C++ support. Run one command in PowerShell from the repository root.

| Build | Command | Output under `src-tauri\target\release\` |
| --- | --- | --- |
| Per-user NSIS installer | `powershell -File scripts\package.ps1` | `bundle\nsis\*-setup.exe` |
| Standalone executable | `powershell -File scripts\build.ps1` | `claude-taskbar.exe` |

## Known limits

- Windows Terminal tabs share a window. You may still need to select the right tab.
- Codex usage only updates while Codex runs. The meter dims readings older than 10 minutes and drops them after five hours.
- **Today** estimates cost at API rates. Your actual bill may differ.

## License

[MIT](LICENSE)

Demo music by [Sascha Ende](https://ende.app), *Happy Beats / Business Moves Vol. 10* ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)). The video uses a 20-second excerpt mixed with sound effects and faded out.
