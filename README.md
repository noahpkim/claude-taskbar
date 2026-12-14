# claude-taskbar

[![CI](https://github.com/noahpkim/claude-taskbar/actions/workflows/ci.yml/badge.svg)](https://github.com/noahpkim/claude-taskbar/actions/workflows/ci.yml)

**Your AI coding agents live on your Windows taskbar.**

Watch Claude Code and Codex work, see the moment one needs you, and jump back into the right terminal with one click.

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="design/readme/hero.png">
  <img src="design/readme/hero.gif" width="640" alt="Pip types beside the usage bars. A Codex robot joins, then Pip waves for permission in amber and holds up a check mark when done.">
</picture>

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

You need Windows 11 and Claude Code or Codex. [Build the installer or standalone executable](#build-from-source), then pick the matching step below.

- **Installer** — Run the generated `*-setup.exe`. It installs for your account under `%LOCALAPPDATA%\Programs\claude-taskbar\`.
- **Manual** — Copy `claude-taskbar.exe` to a permanent folder before installing hooks. They point to that copy.

## Setup

1. Launch `claude-taskbar.exe` and right-click the widget to open **Settings**.
2. Under **Claude Code hooks**, click **Install**. Or run `.\claude-taskbar.exe --install-hooks` from the app folder.
3. If you use Codex, review new or changed hooks with `/hooks` in Codex.

For exact readings, turn on **Read exact usage from Claude Code's status line** under **Settings → Usage**. This optional setting wraps any existing status line command so it still runs.

Before removing the app, turn off the status line option and click **Uninstall** under **Claude Code hooks** (or run `.\claude-taskbar.exe --uninstall-hooks`).

## Usage tips

- **Hover a session** to see the project, current tool, file or command, and elapsed time.
- **Click a session** to bring its window forward. Click again to minimize it.
- **Ctrl+Alt+J** jumps to the session that's waited longest. If none are waiting, it brings up the last session that finished while you were away.
- **Click the meter** for reset times, weekly percentages and today's Claude session count, tokens and estimated API cost. Switch between **Lanes**, **Rings** and **Pill** in **Settings → Appearance**.

<img src="design/readme/taskbar.png" width="364" alt="Pill meter with an orange Claude bar and a blue Codex bar showing 61% usage, beside Pip wearing headphones">

## Privacy

Hook events stay on `127.0.0.1`. The widget reads transcripts locally from `~/.claude/projects/` and `~/.codex/sessions/` for activity and usage. It never uploads transcripts.

The only external request checks Claude plan usage at `api.anthropic.com`. It uses the access token from `~/.claude/.credentials.json` without saving or logging it.

- Hook setup backs up existing files before editing `~/.claude/settings.json` and, if the Codex home folder exists, `~/.codex/hooks.json`. Codex paths follow `CODEX_HOME` when set.
- `%APPDATA%\claude-taskbar\` holds preferences, the local hook endpoint, session-to-window mappings, logs and the original status line setting if enabled.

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
