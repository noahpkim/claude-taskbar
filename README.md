# claude-taskbar

A small Windows 11 taskbar widget that shows your Claude Code and Codex sessions and usage limits at a glance.

![claude-taskbar on the taskbar](design/readme/hero.gif)

Claude Code sessions show up as **Pip**, a little pixel character that types, searches, runs, and falls asleep when the work is done. Codex sessions show up as silver robots with flying drones for their subtasks.

## What you get

- **Usage meter.** See 5-hour usage on the taskbar and hover for weekly limits and reset times. The meter includes Codex usage when recent data is available. Choose **Lanes**, **Rings**, or **Pill** under **Settings → Appearance → Meter style**. Old readings are dimmed, and the tooltip shows when they were last updated.
- **Pips that overheat.** As your plan nears its limit every Pip turns redder, starts sweating, and pants at 97%.

  ![heat steps](design/readme/heat.png)
- **Permission alerts.** When a session needs you, its sprite turns amber, with an optional chime and a Windows toast. A small timer shows how long it has been waiting when there's room. Click the sprite to bring its window forward and answer the prompt there. Click again to minimize the window. Chimes and toasts stay quiet in Windows Focus mode.
- **Pip celebrates your wins.** When a command succeeds, that session's Pip reacts once. A failed command gets nothing.

  | `git commit` | `git push` | tests pass | done, not seen yet |
  |:---:|:---:|:---:|:---:|
  | ![commit: Pip plants a flag](design/readme/react-commit.gif) | ![push: a rocket launches](design/readme/react-push.gif) | ![tests: confetti and a hop](design/readme/react-tests.gif) | ![done sign](design/readme/done-sign.gif) |
  | plants a flag | launches a rocket | confetti and a hop | holds a check sign |

  Tests are spotted from `cargo test`, `npm test`, `pytest`, `go test`, vitest, jest and friends.
- **Done until you've looked.** If a session finishes while you're in another window, its Pip holds up a check sign (and plants it beside him once he dozes off). It stays until you bring that terminal to the front or send it a new message, so you can see at a glance which sessions finished without you.
- **Up to five sessions at a glance.** A "+N" chip counts sessions that don't fit. Sprites keep their places, and sessions that need you get priority when space is tight. Minis and drones appear when subtasks start and disappear when they finish.
- **Pip accessories.** Turn on **Accessories** under **Settings → Appearance** to dress up Claude Code sessions. It's off by default. Pick from 12 accessories per active project under **Pip accessories**, or leave the project on **Auto**.
- **Context backpack.** Pip carries a pack that fills up with the session's context window, so you can see a compaction coming.
- **Burn flame.** The session eating most of your last hour gets a small blue flame.
- **Hover card.** Project, current tool and file or command, elapsed time, subtasks, context %, cache hit rate, share of your last hour, tokens and estimated cost.
- **Stats popover.** Click the meter for Today (sessions, tokens, estimated cost, streak) and This week (your 7-day limit, tokens per day, week total).
- **Done toast and chime** when a session finishes.
- **Taskbar placement.** The widget follows auto-hide taskbars, docks on top or bottom bars, and floats when the taskbar is on either side. It supports monitors with different display scaling.
- **Settings.** Right-click the widget or use the tray menu to change sounds and toasts per event, the usage warning level, **Start with Windows**, and hook setup.

## Screenshots

![Lanes, Rings, and Pill meter mockups on dark and light taskbars](design/meters-mockup.png)

![Codex robots and flying drones on the taskbar](design/sprint8-robots.png)

![The 12 Pip accessories](design/accessories-sheet.png)

| Hover card | Usage stats |
| --- | --- |
| ![Session hover card](design/readme/card.png) | ![Usage stats popover](design/readme/stats.png) |

## Requirements

- Windows 11
- Claude Code 2.1 or newer for Claude sessions, or Codex for Codex sessions
- To build: Rust (stable, MSVC toolchain with the Visual Studio Build Tools) and Node 24

## Build

```powershell
powershell -File scripts\build.ps1
```

This installs the UI dependencies, builds the UI and then the release exe at `src-tauri\target\release\claude-taskbar.exe`. It is a single file with everything embedded. To install it, copy it somewhere permanent (for example `%LOCALAPPDATA%\Programs\claude-taskbar\`), run it, turn on **Start with Windows** in Settings, and install the hooks from that copy so they point at it.

## Install and uninstall the hooks

Use **Install** or **Uninstall** in Settings, or run these commands from the folder where you put the exe.

```powershell
.\claude-taskbar.exe --install-hooks
.\claude-taskbar.exe --uninstall-hooks
```

The installer updates `~/.claude/settings.json`. If the Codex home folder exists, it also updates its `hooks.json` (by default `~/.codex/hooks.json`). After installing, review new or changed Codex hooks with `/hooks` in Codex.

For each file it changes, the installer checks the JSON, backs up the original if it exists (for example, `settings.json.claude-taskbar.bak.<timestamp>`), and verifies the merged result before replacing the file. Uninstall removes the widget's hook entries and keeps your other edits.

With the widget closed, the hooks do nothing: connection refused, Claude Code carries on without delay.

## How it works

Hooks send small JSON events to `127.0.0.1` (default port 47800, with a per-install token). The widget tracks session and subtask activity to draw the sprites. Permission prompts take priority. A session that goes quiet is shown as stale, and a closed terminal removes its sprite.

Claude usage comes from the same endpoint Claude Code's `/usage` reads, using the local credentials in `~/.claude/.credentials.json`. The widget polls it periodically and backs off when rate limited. Codex usage comes from local transcripts.

Stats are computed from your local transcripts in `~/.claude/projects`, de-duplicated per API response. Cost is an **estimate** (API-equivalent prices from a bundled table), not what you were billed.

## Privacy

- The only network traffic is to `api.anthropic.com` for the usage numbers.
- Only the access token and its expiry are read from the credentials file. The token is sent only to Anthropic, never logged or stored.
- Transcripts are read locally for counts and timestamps; their content is not kept.
- The hook server listens on localhost only.

## Known limits

- Windows Terminal tabs share one window, so clicking a sprite focuses or minimizes the whole window, not the exact tab.
- Memory is WebView2-bound: about 65-90 MB private working set in normal use, with rare spikes to about 108 MB.
- Toasts need Windows notifications to be on. The widget works without them.
- The light taskbar theme is only partly verified.
- Sessions in the Claude desktop app's Code tab show up too; clicking focuses the app window, not the specific chat. Regular (non-Code) chats only count toward the usage meter.
- Full-screen apps hide the widget; it comes back afterwards.
- Sessions that were already running when the widget started appear on their next event. Clicking them still works: the widget finds the Claude process by the folder the session was launched in, unless two such sessions share that folder.

### Shortcuts taken in the code

Deliberate simplifications, each marked `shortcut:` in the source:

- `src-tauri/src/config.rs` - non-Windows builds only run unit tests, so a time-derived token is enough there.
- `src-tauri/src/hook_cli.rs` - two pre-existing sessions launched in the same folder can't be told apart for click-to-focus.
- `src-tauri/src/installer.rs` - a hooks array or `hooks` object that was already empty before our install is dropped too on uninstall.
- `src-tauri/src/reducer.rs` - events for an unknown subtask only create an entry when they report activity, so amber is never missed.
- `src-tauri/src/stats.rs` - transcripts don't say whether a model has the 1M context window, so a session seen above 200k is assumed to.
- `src-tauri/src/usage.rs` - no extra usage poll right after a done notification; the regular cadence covers it.
- `ui/src/layout.ts` - below one slot the layout stops and overflows; Rust clamps the strip width anyway.
