# STYLE: claude-taskbar
Tokens: `design/tokens.css` (single source). Sprites: `design/sprites/` (made by `design/tools/make_sprites.py`, spec in `states.json`). Mockup: `design/mockup.html` (screenshot `design/mockup.png`). Contrast check: `design/tools/contrast.py`.

## Point of view
**Personality: quiet, native, a little cheeky.** The strip is a Windows system gadget (like the clock) that happens to contain one small creature. All the playfulness lives in the sprite; everything else is plain Windows type and neutrals.

**References and what we take**
- **TrafficMonitor / RunCat365**: no pill, no background, text and motion straight on the taskbar, Segoe UI Variable, colour follows the theme. We take the transparent strip and the rule "motion carries mood, text carries facts".
- **Hopet**: the state vocabulary and priority order, one animation per state, short crossfade-free state swaps. We take the states; not its approve-from-pet.
- **Claude Status Bar**: "needs you outranks everything" and one amber signal. We take the priority rule and the elapsed-time label.
- Win11 system flyouts (Quick Settings, Calendar) for the hover card and popover: solid card, 1px edge, 8 px radius, soft shadow. We match them so it feels native, no frosted glass.

**Not like:** a gamified dashboard; neon or glow; gradients; frosted/blurred panels; a pill or card behind the strip; emoji or icon-per-label; bouncy or scaling hover effects; a purple/blue accent; Anthropic's logo, spark or Clawd (Pip is original: a squat terracotta bean with a cowlick, no claws); toggles and settings for things nobody needs; "Welcome / Seamlessly" copy.

**Signature detail:** Pip. Every state is readable from silhouette and one colour, not from a face (the face is 2 px).

## Measured (dev machine, 2026-12-09, `tools/measure_taskbar.ps1`)
Taskbar 2880x96 physical = **48 logical px at 200% (192 DPI)**. Dark theme. Fill **#232225** (samples #212022-#242326, Mica-like tint varies across the row). Accent D77800. Icon block starts at ~533 logical px, so ~530 px is free on the left here (varies with pinned apps; budget the strip at **<= 440 px**, shrink via "+N" first). **Light theme: not measured** (theme left unchanged); #F3F3F3 is Windows 11's documented light taskbar tint, to be verified on a light-theme machine.

## Type
One family: **Segoe UI Variable** (Small for 11-12 px, Text for 13-14 px), the OS face, so we match the shell. No web font. Sizes: 11 caption (agent name, subtext), 12 strip text and card detail, 13 card body, 14 card title, 20 stats numbers. Weight 600 for numbers and titles, 400 otherwise. **Tabular numerals on every changing number** (`font-variant-numeric: tabular-nums`) so the meter never jitters. Mono (Cascadia Mono, 12 px) only for the tool/file line in the hover card.

## Palette (tokens.css)
| role | dark | light (derived) |
|---|---|---|
| bar | #232225 (measured) | #F3F3F3 |
| text / secondary / tertiary | #F2F2F2 14.1 / #A8A8AE 6.7 / #8E8E96 4.9 | #1B1B1B 15.5 / #5C5C62 6.0 / #6B6B72 4.8 |
| **amber "needs you"** | #FFB224 8.8:1 | chip fill #FFB224 + text #1B1B1B (9.6:1) + 1px #8F5700 edge (5.4:1); amber as text/mark #8F5700 5.4:1 |
| usage 70-90% | amber | #8F5700 |
| usage >90% | #FF7A6B 6.2 | #B3261E 5.9 |
| ok | #6CCB8A 8.0 | #1E7A3C 4.9 |
Bright amber on the light bar is only **2.1:1**, so on light the "needs you" signal is always a self-contained chip (dark text on amber with an edge), never amber text. Amber is used for nothing but "needs you" and the 70-90% meter band. Mascot: body #D8724A, shade #B5532F, highlight #EE9A74, outline #4A2418 (outline keeps the sprite 3:1+ on both bars). Body on dark 4.8:1; on light the outline carries it (body alone 2.9).

## Sizes (logical px; all multiples of 4 except sprite grids)
Strip height 48 (fills the taskbar, 4 px safe margin). Main sprite 24x24 (art ~19 px tall); mini 14x14 (art ~10). Integer scaling only: 1x/2x/3x with nearest-neighbour; at 125%/150% DPI render the PNG at 2x then let the OS downscale is NOT allowed: snap to the next integer and crop padding. Radii: 4 (hover wells, chips) and 8 (cards). Spacing unit 4.

## Strip layout and collapse order (final)
**Window width = min(440, measured free width)**(the window is sized to its content, no dead gaps wider than ~8 px). The free width is measured, not assumed: the centred icon strip grows with open apps, so it can fall to ~360.
Full layout (left-aligned, x=12), widths in logical px:
1. **Usage meter**, 95 px, one click target: row 1 `42%` (15/600) + `5h`; 3 px bar; row 2 `resets 1h 12m` (11). Amber at 70%, red at 90%. Weekly lives in the tooltip and stats popover.
2. 16 px gap.
3. **Agent slots**, 58 px each (10 px between groups): sprite 24 + up to **4 minis** (2x2 grid of 14 px, 12 px pitch) (accessory on both). Optional 10 px short name below, shown only when ALL names fit whole, otherwise none. Order: needs-permission, error, working, thinking, done, asleep, stale; ties by latest event; positions reorder only when a state class changes.
4. **"+N" chip** (32 px) when sessions are folded; amber if a hidden session needs you.
5. A subagent in needs-permission puts a 6 px **amber dot** on its parent sprite.
**Collapse order** (apply in this order, stop as soon as the strip fits; the mockup's 360 px scene shows c1+c2+c3 together, 5 slots + "+1" = ~345 px):
- **c1** short names hidden (slot = sprites only; accessory and hover card identify the session).
- **c2** subagent minis fold into one count badge (`+4`, 16 px) beside the parent.
- **c3** meter drops its `resets` line (95 -> ~52 px; reset time moves to the tooltip).
- **c4** fewer slots: lowest-urgency sessions fold into "+N" (always shown if any are folded).
- Never collapsed: the amber well, the meter percentage, the "+N" chip. Below ~200 px (should not happen) show the meter and one "+N".
Needs-permission: Pip waves with a "!" mark on an amber-tinted slot well (see Session accessory).
Zero sessions: meter plus one sleeping sprite, NO caption under it ; hover `No Claude Code sessions running`; nothing else animates.
Usage unavailable: grey `usage unavailable` over `retrying in 4 min`, where the number is the real backoff to the next poll; if the next try time is unknown, `last updated 12 min ago` instead. Agents unaffected.

## Pip, refined (polish pass)
- **Light from the top-left, one ramp:** `HI #F3A27C` rim (top/left), `BODY #DB7650`, `SHADE #BC5A36` (right edge and bottom row), `DEEP #9A432A` (bottom-right corner and feet only). Usage tint steps use the same 4-tone ramp (3 redder sets in make_sprites.py).
- **Selective outline:** 1 px, lighter `#7A3A20` on the lit (top/left) edges and darker `#3E1D12` below/right, instead of one flat dark brown, so the edge stops looking muddy on orange and red bodies and still holds on both bars.
- **Silhouette:** dome top (two-step rounding), softly cut bottom corners, a curled two-pixel cowlick with a highlight. Same 24 px grid, same anchors (accessories and overlays are unchanged in position).
- **Faces:** eyes are 2x3 with a cream glint (left on x7-8, right on x15-16); states pick the eye shape: open, up (thinking), side glance (searching/running), closed arcs (asleep), arches (done), X (error), wide 3x3 (needs permission). A small mouth row at body-top + 7: flat (typing, running), smirk (thinking), gasp (searching, needs permission), smile (done), frown (error), none (asleep, stale). Pant (usage 97+) draws over the mouth.
- **Motion:** done now squashes on the first frame (11 rows) before stretching up; frame counts and fps are unchanged for every state.
- **Minis:** same ramp and rounded body; no mouth; no sweat.

## Session accessory (replaces captions and the per-project line)
Each session is told apart by an **accessory Pip wears**, not by colour: twelve overlays that differ by silhouette. A session's subagent minis wear the same accessory (14 px versions).
| # | accessory | silhouette | colours |
|---|---|---|---|
| 0 | cap | flat dome with a brim sticking out left | blue |
| 1 | headphones | band over the top, cups on the sides at ear height (never on the eyes) | slate |
| 2 | glasses | two round 6x6 rims AROUND the eyes (pupils show inside), bridge between; minis: light rims | navy rims, pale-blue glint |
| 3 | bow | butterfly bow on the upper left | pink |
| 4 | beanie | rounded knit hat, pom-pom and ribbed cuff | teal, cream |
| 5 | crown | three-spike crown with a gem | silver, violet gem |
| 6 | partyhat | striped cone with a pom, over the cowlick | violet, pink, cream |
| 7 | propeller | two-tone cap with a bar propeller | pink, blue, white blades |
| 8 | chefhat | puffy toque with a grey band | white, grey |
| 9 | catears | two pointed ears at the top corners | light grey, pink inner |
| 10 | flower | 8-petal flower on the upper right | light blue, cream centre |
| 11 | bandana | headband wrap with dots, tails at the back left | cyan, cream |
- **Assignment:** hash the project folder to an index into this list (order above); if a live session already wears it, take the next free one, kept for that session's life. New accessories are only ever appended (never reorder: saved choices and hashes index this list).
- **Colour-blind safe:** identity is shape. The colours are secondary and keep to blue, slate, pink, teal, silver, violet, white, cyan, which never collide with amber. No accessory is yellow, orange or gold (amber means needs-you), and none is red. Every overlay carries the sprite's dark outline against the background (glasses: the rim is the line), so it reads on the dark and the light bar.
- **Amber "!" stays visible:** the "!" badge sits at x 20-21, y 0-5 and the waving arm at x 19-21; no accessory pixel covers them (cap brim goes left; the right cup and flower outline skip the raised arm). Needs-permission is the sprite's "!" and wave, the chime, and a soft amber well behind the slot (`#FFB224` at 16% alpha on dark, `#8F5700` at 12% on light), not a name chip. If short names are shown (10 px, only when ALL fit whole, otherwise hidden), the needs-permission name keeps the amber chip.
- **Layout:** 10 px gap between groups (main sprite + its minis). No running line, no coloured underline.
- **Hover card:** the accessory icon (12x12, `sprites/acc/icon-<name>.png`) replaces the old colour dot before the project name.
- **Files** (all in `sprites/acc/`, generated by `tools/make_sprites.py`, list in `sprites/accessories.json`): `<accessory>-<state>.png` for the 9 states (24x24 frames) and `<accessory>-mini-<state>.png` for the 5 mini states (14x14 frames). Each strip has the same frame count and fps as the base strip of that state, with the head position of each frame already baked in, so there are no offsets to apply: stack the overlay on the base sprite, same box, same `steps()` animation. Contact sheets: `accessories-dark.png`, `accessories-light.png`; every frame: `acc-audit-after.png`; at 1x on the bar: `accessories-sheet.png`.
- **Not covered by accessories:** the sweat overlay and fx (z, dots, sparkles) are unchanged and draw above the accessory. The overlays are cut around fx, sparkles and the magnifier, so the effect is always in front.
- **Placement rules** (enforced by `py -I tools/acc_audit.py after`, which must print 0 issues): no pixel on the face (body rows >= t+2, where the eyes start when looking up), except glasses and the headphone cups at x 4-5 / 18-19; content no higher than t-2 so the outline fits in the done jump frame (t = 3), except x 12-13 at t-3, the cowlick's own pixels, so hats cover it; outline never drawn over a raised arm; every frame tracks the head (no 1 px jumps); no outline gaps or lone pixels; icons keep a 1 px margin. Regenerate accessories only with `py -I tools/make_sprites.py --acc` (leaves base, ctx/ and codex/ untouched).

## "Finished, not seen yet" sign
After a session finishes, a calm check sign stays on Pip until you look at that terminal (hover card open or terminal focused clears it). Overlay on top of the **done** and **asleep** poses (asleep plus a sign means "finished while you were away"): a cream 5x5 board with a green check (`#3FA66B`, never amber) on a stick left of Pip. In done the stick is held by the raised hand; in asleep it is planted in the ground. A 1 px sway on every other frame (calm, not blinking). Files `sprites/seen/sign-done.png` (4 frames, 6 fps) and `sign-asleep.png` (4 frames, 2 fps): same frame count and fps as the base, per-frame position baked in. Layer order: base, pack, accessory, sign, sweat, pant. Amber needs-you always replaces it (never both).

## Waiting timer (amber Pips only)
A tiny minutes label under the amber slot, centred under the sprite (not beside it, so it never meets the "!" or the minis): Segoe UI Variable 10 px/10 px, semibold, tabular figures, 2 px under the 24 px sprite row. Colour is the amber token (`--warn`: dark `#FFB224` on the bar, light `#8F5700` on the amber well). Text: hidden under 1 minute; `1m` to `59m`; `1h+` from an hour. Updated once a minute. It adds 12 px to the slot, so the slot padding drops from 6 to 4 px top/bottom and the strip stays 48 px. Hidden when the strip is in the 360 px collapse level c3. Mockup scene "1 needs permission".

## One-shot reactions (play once, 20 frames at 8 fps = 2.5 s, then back to the normal state)
Overlay strips, 24x24, same layer rules as other overlays; each works with any accessory and backpack (drawn above both). Skipped while the session is amber and while a sign overlay is showing; never covers the "!". Files and `states.json` entries: `react/react-commit.png`, `react/react-push.png`, `react/react-tests.png` (`loop: false`, `duration_ms`: 2500).
- **commit:** a violet pennant flag on a stick drops in from above on the left (frames 0-3), plants with a dust puff (4-5), waves twice (7-12), holds, then vanishes (18-19).
- **push:** a small rocket on the right shakes on the ground (0-3), lifts off 2 px per frame (4-14), leaves the slot at the top and leaves a smoke puff that fades (15-19).
- **tests passed:** a 16-piece confetti burst (pink, blue, teal, violet, cream, gold; 2 px bits) over Pip and a double happy hop. The hop is not baked: `states.json` carries `react-tests.hop_dy` (20 per-frame offsets, max 3 px up) which the app applies to base, pack, accessory, sweat and pant (not the confetti). Do not clip the slot; the 48 px bar leaves room above Pip. (The done squash and stretch is not reusable for this: it replaces the pose, so a hop offset is cheaper and works with every layer.)

## Accessory picker (Settings)
Section "Pip accessories" in the settings window (420x600): one row per project, name (82 px, ellipsis), six 28 px icon buttons (the 12 px icons shown at 2x, pixelated), and an "Auto" chip at the right. Selected = 2 px accent border plus a filled well (the same on the chip); unselected icons have no border. "Auto" (default) uses the project hash. See `settings-mockup.html`.

## Context backpack
Pip carries a green pack (`#5E8F6A`, flap `#3F6B4B`, highlight `#8DBF98`) on the left hip, with a **strap over the shoulder** up the left edge of the body. It fills up with that session's context (`contextPct`): **none < 40%; stage 1 small satchel (rounded, flap, one highlight) 40-69%; stage 2 fuller pack (flap with buckle, pocket, 2 px strap with buckle) 70-89%; stage 3 stuffed 90%+: lumpy lid, bulging pocket, a taut strap with a sheen, cream stress ticks ("about to compact")**. It never touches the amber "!" or the waving arm (right), and never sits on the head where the accessories are.
- Files `sprites/ctx/pack<1|2|3>-<state>.png` (24x24) and `pack<n>-mini-<state>.png` (14x14), same frames/fps as the base state, position baked per frame. Layer order, bottom to top: base (or tinted base), pack, accessory, sweat, pant, fx. Minis wear a simple 2-3 px pack (stages capped at 2, with stress ticks only at 3 inside the mini file). Spec in `sprites/context.json`.
- No backpack when `contextPct` is null or unknown: never guess. Contact sheets `context-dark.png`, `context-light.png`.

## Burn flame
A tiny blue flame (8x9, `sprites/flame.png`, three-tone: blue, light blue, white core; 3 frames at 4 fps, a slow flicker) sits at the **bottom-left of the sprite box, 7 px outside it** (in the 10 px group gap), on the one session hogging your limit (`burnHot`). Blue, not orange or amber: it is 100+ dE from the warn amber under normal, protan, deutan and tritan simulation, and the shape (a flame) plus its position carry the meaning. It has a dark outline so it holds on both bars. Subtle on purpose: 8 px, no glow, no pulse. At most one flame at a time. Pause with the rest of the animation. Hover card shows the 8x9 `flame-icon.png` before `Using 61% of your last hour`.

## Pace marker on the meter
A **1 px tick across the 3 px bar at the even-burn point** (elapsed share of the 5 h window: if 1h 12m remain, the tick sits at 76%). It is 7 px tall (2 px above and 2 px below the bar) in `--text-2` (dark #A8A8AE 6.7:1, light #5C5C62 6.0:1), with the 3 px that cross the bar cut out in the bar colour so it shows over both fill and track. Fill past the tick = burning faster than an even pace (the tooltip says `At this pace: limit at 3:40 pm`). The tick never changes colour and never animates; the fill keeps its 70/90 colour rules. Hidden when the reset time is unknown or the meter is `usage unavailable`.

## Usage tint, sweat and pant
Driver: `max(fiveHour, sevenDay)` utilisation. Three steps, not a ramp: **step 1 at `usageWarnPct` (default 80), step 2 at max(warn, 90), step 3 at max(warn, 97)**.
| step | body | cue |
|---|---|---|
| 0 | `#D8724A` | none |
| 1 | `#DD5642` coral-red | colour only |
| 2 | `#D84A42` red | + sweat on the cheeks (3 fps) |
| 3 | `#C8303A` deep red | + faster sweat (same strip at 7 fps) + a panting mouth |
Applies to every Pip and mini, in every state including asleep, done and error; only MAIN Pips sweat (minis redden but never sweat or pant); `stale` stays grey and gets no tint or sweat. The **sweat is the non-colour cue** (step 1 is colour only, but the meter number is already amber at 70% and the tint steps differ in luminance, 0.27 / 0.22 / 0.20 / 0.15). It is distinct from error (X eyes, orange) and never hides the amber "!" (the beads are on the cheeks inside the body, the "!" and arm outside it on the right); a waiting Pip is tinted but keeps its "!" and amber well.
- **Method: generated tinted strips (palette swap of the base only), not a CSS filter or mask.** Files `sprites/tint/tint<1|2|3>-<state>.png` and `tint<n>-mini-<state>.png` replace the base strip; accessories, pack, flame and fx are separate layers and keep their colours (a CSS tint or hue-rotate would also recolour the cap, the pack and the amber "!"). Cost: 39 PNGs of a few hundred bytes each, no runtime filter, no extra compositing, no JS: switching step is changing one `--img` URL. Sweat: `overlay-sweat.png` (main only, 4 frames; there is no mini sweat); pant: `pant/pant-<state>.png`, baked per pose (main only; too small on minis). Contact sheet: `usage-tint-dark.png`, `usage-tint-light.png` (steps 0-3 x states, with cap or crown on).

## Hover card rows (context, burn, cache)
Rows under `started 14:02`, each shown only when its value is known, otherwise **hidden with no gap and no placeholder**:
- `Context 72%  (144k / 200k)` + a 56 px, 3 px mini bar right-aligned (colour: text under 70, amber 70-89, red 90+, the meter's rules). If only the percent is known: `Context 72%`. Hidden when `contextPct` is null.
- `Using 61% of your last hour`, with the flame icon in front when this is the `burnHot` session. Hidden when the share is null or the data is still computing.
- `Cache 94%` (cache-hit share), secondary text. Hidden when null.
Number weight 600, labels `--text-2`, tabular numerals. Adopted sessions usually show none of the three.

## Settings window
Normal 420x520 window, Windows 11 Settings look, following the system theme (tokens `--win`, `--win-title`, `--row`, `--row-edge`, `--field*`, `--accent*`, `--btn*` in tokens.css; accent = the system accent colour, Windows default blue in the mockup, so it never adds a brand hue). Title bar 36 px with a 24 px Pip (thinking frames) and `Settings`. Section headers 14/600; each section is one 4 px-radius row card, 31 px rows, 40x20 toggles. Sections (no hotkey in v1): **Notifications** (Sound / Toast grid: needs permission, task finished, usage warning toast; `Warn at` slider 50-95, 80 default, value right in tabular 600), **Startup** (`Start with Windows`), **Claude Code hooks** (status dot + `Installed` / `Needs repair` / `Not installed`; buttons `Uninstall`, or `Repair` + `Uninstall`, or `Install`; line `Your settings file is backed up before any change.`). No scrolling at the default size; no icons per row; no descriptions except where a label is ambiguous. Mockup: `settings-mockup.html` and `.png` (dark and light, defaults and error states).

## Hover card and stats popover
Both open **above** the taskbar, left-aligned to their anchor, 8 px gap, 150 ms ease-out (opacity + 4 px rise), close 100 ms after pointer leaves. Solid card (tokens), no blur.
- **Hover card** (268 px): title row (folder name 14/600, state + turn time right, 12 secondary; "needs you" in amber 600 when asked); tool line in mono (`Edit src/routes/usage.ts`); `context 61% . started 14:02` (the context row is **optional**: hidden with no gap when unknown, P2; adopted sessions show `started before widget . elapsed unknown`); hairline; one row per subagent (mini sprite, name, state, elapsed); hint `Click to open this terminal` (permission state: `Click to answer in the terminal`).
- **Stats popover** (300 px, click meter): `Today`, date; three big numbers (sessions, tokens, est. cost) at 20/600; a 24-bar messages-by-hour chart in neutral with the peak hour in the text colour (the one custom visual); footer `Busiest hour 3 pm` / `12-day streak`. Cost is labelled "est."; tooltip says API-equivalent, not your bill. Click outside or Esc closes.

## States, frames, fps (9 states + a sweat overlay)
Sprites in `sprites/<state>.png`, horizontal strips, 24x24 frames; machine-readable in `sprites/states.json`.
| state | sprite file | frames @ fps | what you see |
|---|---|---|---|
| 1 working-edit | typing | 4 @ 8 | sits at a keyboard, hands alternate |
| 2 working-search | searching | 4 @ 4 | magnifier bobs, eyes follow |
| 3 working-run | running | 4 @ 8 | jogging, speed lines |
| 4 thinking | thinking | 4 @ 3 | eyes up, hand raised, 1-3 dots |
| 5 needs-permission | needs-permission | 4 @ 5 | wide eyes, waving arm, amber "!" |
| 6 done | done | 4 @ 6 | jumps, arms up, sparkles; held 10 s by the app |
| 7 asleep | asleep | 4 @ 2 | flat, eyes shut, droopy cowlick, rising z |
| 8 stale | stale | 1 @ 1 | grey, still, "?" |
| 9 error | error | 2 @ 2 | X eyes, droop; brief, then asleep |
| overlay (usage >= 85%) | overlay-sweat | 4 @ 3 | a drop falling beside the head, drawn over typing/searching/running/thinking only (never over amber, done or asleep) |
There is no separate `idle` state and sweat is not a state (it is the overlay). **Error look:** no red on the strip (red means usage >90%); X eyes plus a droop, deliberately dull. Priority and timers are defined by the state model (error and done hold 10 s, amber never times out).
Minis (14x14; max 4 per session): asleep 2@2, working 2@4 (typing/searching/running look the same at 14 px), thinking 3@3, needs-permission 2@5, done 2@6. No mini overlay or stale: a stale/error parent shows its own pose, children use the nearest mini.

## Motion rules
- Nothing moves when nothing runs (asleep animates at 2 fps; with zero agents nothing is drawn). Cap everything at 8 fps; animate with sprite steps, no easing, no scaling or glow.
- **Only needs-permission may draw the eye**: fastest-reading wave plus the chip. Done cheers once for 10 s then sleeps. No attention-pulsing on usage.
- State changes swap instantly (no crossfade; at 24 px it just blurs). Cards: 150 ms ease-out. Honour "reduce motion" (Windows animation effects off): freeze on frame 0, still show the amber chip.
- Pause all animation when the taskbar is hidden or the display is off (saves idle CPU).

## Sound and toast copy
Plain, specific, no emoji. **Sounds** is one tray toggle covering both chimes, default ON (permission chime louder than the done chime). Chime and toast are suppressed when the session's window is in front; done only if the turn took >= 10 s).
- Permission chime: two soft rising notes (E5 then B5, 560 ms with ring-out), once per prompt, never repeated.
- Done chime: single falling note (C5 then G4, 440 ms), quieter.
- Permission toast: title `api-server needs you`, body `Claude wants to run: npm test` (or `Edit src/routes/usage.ts`; for input requests `needs your input`). No buttons, no "click to": a toast click cannot focus the window; the sprite click does.
- Done toast: title `api-server finished`, body `Took 6m 12s`.
- Meter tooltip: `5-hour limit: 42% used, resets 14:32` / `Weekly limit: 18% used, resets Sat 09:00`. Unavailable tooltip: `Couldn't reach Anthropic. Last updated 12 min ago.` (reason variants: no token / expired / rate limited / network).
- Stale tooltip: `No signal from this session for 4 min`. Window not found: `Window not found`.
- Tray menu (see mockup): `Sounds` (on/off), `Start with Windows` (on/off), divider, `Uninstall hooks`, `Quit`.

## Build constraints
1. No click-through inside the strip (Tauri's is all-or-nothing): the strip window is sized to its content width. Hover card and stats popover live in a **second, lazily created transparent window above the bar**; if that costs more than ~10 MB RAM the strip window may instead grow the strip window upward while a card is open.
2. DPI: `s = max(1, round(devicePixelRatio))`; sprite CSS size = 24*s/dpr, `image-rendering: pixelated`, crop never resample. At 125% sprites are 24 device px (slightly small), 150% 48. Verify 100/125/150 in the first build task.
3. Theme: Rust reads `SystemUsesLightTheme` and watches it, pushes a `theme` event; frontend sets `data-theme` (tokens.css). Fixed token colours, no tint sampling; an accent-coloured taskbar is untested.
4. Animation pauses (play-state paused, window hidden) when the taskbar is hidden, a fullscreen app is up or the display is off; reduce-motion freezes on frame 0 and keeps the amber chip.

# Sprint 8: overnight polish (supersedes the older meter, accessory, backpack and flame rules above where they differ)
Why: the strip said too many things at once: 3 type sizes, 3 greys, clipped captions, a muddy amber tile, and up to four decorations on one 24 px sprite. Mockup `design/meters-mockup.html` (render `design/meters-mockup.png`); sprites `design/sprint8-robots.png`.

## Meter styles
Settings, "Meter style": `Lanes` (A, default), `Rings` (C), `Pill` (D). All px are logical (equal to physical at 100%; at 125/150/200% the strip is still 48 logical and everything is snapped to integer device px, never half px). Strip height 48, content centred on the strip's mid line. Grid 4 px.
**Shared rules (all three)**
- Colour is for state only. Fill: `--meter-fill` under 70%, `--warn` 70-89%, `--crit` 90%+, switching by step, never a gradient, never green. Track `--meter-track`. Identity markers (only when Codex is active; Claude alone shows none): a 4x4 Claude circle `--mk-claude` (terracotta) and a 4x4 Codex square `--mk-cx` (cyan), the same shapes and colours on lanes and rings. Shape differs as well as hue. Markers are identity, not state, so they are the one non-state colour on the strip. In style A the marker of the lane that drives the big number is full strength and the other is 50%.
- Type: two sizes only, 16/600 (the one big number, style A only) and 11 (everything else; ring numbers 600, rest 400). Two inks only: `--text` for values, `--text-2` for labels/units/countdowns. `--text-3` is not used on the strip. Tabular figures. Segoe UI Variable Small, `--font`.
- The big number is the worst of the visible 5-hour values (Claude 5h, Codex 5h). 7d is a 1 px tick on the lane/ring at the 7d value, drawn only when 7d >= 50% or on hover; the tick turns `--crit` at 7d >= 90%.
- Reset countdown is hidden below 70%; at 70%+ it shows as `41m` / `2h 5m` / `2d 4h` (11, `--text-2`, no "resets", never `0h41m`), 8 px right of the lanes (style A / D only; rings put it in the hover card). Hover always shows it.
- Codex lane/ring exists only if Codex was used in the last 5 h; otherwise the Claude lane is centred alone, never an empty second track.
- Unavailable: number slot shows `--` in `--text-2`, tracks empty, no sentence on the strip. The reason ("Couldn't reach Anthropic. Last updated 12 min ago.") lives in the hover tooltip only.
- Animation: fill changes ease over 200 ms; nothing else moves; reduce motion = instant.
**A, two stacked lanes (default)** Block 32 high. Number box 36 wide, left, `42` at 16/600 with `%` at 11/600 `--text-2` on the same baseline. 8 px gap, then the lane group: lane 1 Claude 5h (top), lane 2 Codex 5h; each lane = 4x4 marker (circle = Claude, square = Codex, tokens above; omitted when Claude is alone), 4 px gap, bar 32x4, radius 2. Lanes 4 px apart, group is 12 high, vertically centred (tops at y 10 and 18 in the 32 block). Width 84 (92 + `1h 12m` chip of ~44 when 70%+; the strip budget absorbs it: reset is the first thing c3 drops).
**C, rings** Ring 32 outer, stroke 3, radius 14.5, round caps, start 12 o'clock clockwise, track full circle. Inside: the % at 11/600 `--text`, two digits; 100% shows `99+`. Claude ring first, Codex ring after; with Codex a 4x4 marker sits 4 px left of each ring (and 8 px between the first ring and the second marker): total 32 (Claude only, no markers) or 88. No label inside. 7d tick: 2x5 px radial mark just outside the arc's start radius at the 7d angle. Render as SVG at the device scale (no CSS borders).
**D, pill = a neutral container around A (not C).** D wraps A: a 32 px ring in a 36 px pill leaves 2 px and fights the round shape, so rings never get a pill. Pill: height 36 (6 px margin top and bottom), radius 18, padding 0 12, fill `--pill-bg`, 1 px inset edge `--pill-edge`, no shadow, no blur, no accent. Width 84 + 24 = 108. Hover fill `--pill-bg-hover` in 120 ms, pressed `--pill-bg-press`, no scale. The pill never turns amber (amber is the sprite's job). Creatures stay outside the pill, 16 px gap.
**Hover (all styles)** Card per the hover-card rules: `Claude 5h  42%  resets 14:32`, `Claude 7d  18%  resets Sat 09:00`, `Codex 5h  31%  resets 15:10` (Codex line only if active); numbers 600, labels `--text-2`. Click opens the stats popover.

## One-type-scale and caption fix
- Strip text sizes: 11 and 16, nothing else. Greys: `--text`, `--text-2`. Old 15/600 + 3 greys + 3-line stack is removed.
- **Never clip.** A caption is all-or-nothing: measure the whole string (canvas `measureText`, fixed font); if it does not fit its box, do not draw it (no ellipsis, no `..`). The agent name caption follows the existing c1 collapse; the zero-session caption and the "usage unavailable" sentence are deleted from the strip (hover only). Boxes for changing numbers are fixed width so nothing shifts.

## Decoration rule (one per sprite)
State cues are not decorations: the amber `!`/wave, sleep z, done sign, reactions, and the heat cue (Pip tint + sweat/pant; robot steam).
Decorations: accessory (opt-in), context pack (Pip backpack / robot battery), burn flame. **At most one is drawn per sprite, by this priority: flame > pack > accessory.**
- **Accessory: off by default** (Settings "Session accessories", per-project override kept). When off, a session is identified by the hover card only.
- **Pack: only at context >= 70%** (`contextPct` known). Pip stages 1-3 as before; robot battery: stage 1 = 70-89% (2 of 4 segments, amber), 2 = 90-97% (1 segment, red), 3 = 98%+ (empty, red).
- **Flame: only at usage >= 90% (max of 5h/7d), only on the `burnHot` Pip.** Never on robots (steam is their heat cue) and never on minis.
- **Amber (needs-permission): no decoration at all**, so the signal is clean. Minis and drones never wear decorations.
- Needs-permission chip (replaces the brown tile): `--need-well` 10% fill + 1 px `--need-edge`, radius 6 (`--r-1` + 2, the one chip exception), 24 px sprite centred in a 32 wide chip. Light theme keeps dark text on it.

## Codex robots and drones (replace the blue Pips)
Generated by `design/tools/make_robots.py` (run after `make_sprites.py`). Same file names, frame counts and sizes as the old `sprites/codex/*`: robot 24x24 (art 18 w x 20 h), drone = `mini-*` 14x14 (art 9x9). Palette hue-free of Pip, amber and red: outline `#1C222B`, slate lifted so the body holds on the dark bar: `#9AA8BA / #6E7C91 / #47515F`, screen `#0E1A22`, cyan `#4DD6E8` (dim `#2A8FA0`), rivet `#9AA6B5`. Silhouette: boxy head with screen face, 2 px antenna, tread base (Pip is a blob on two feet, so shape and hue both differ).
- Faces: asleep dash eyes (dark, z), thinking 1-3 dots cycling, typing `>_`, searching eyes scanning + magnifier, running scrolling chevrons + speed lines, needs-permission amber `!` + amber antenna bulb + waving arm, done `^ ^` + hop, error `x x` + dark bulb, stale grey with screen off.
- Heat: `tint1-3` = 1, 2, 3 steam puffs rising from the side vent; at step 2+ the vent glows `--crit`, at 3 the bulb too. Do NOT draw sweat/pant on robots.
- Battery overlay `sprites/codex/ctx/pack<1-3>-<state>.png` (24x24, same frames, bob baked), layered above the base like the Pip pack. Stale has none.
- Drones: round body, single cyan eye, rotor bar that flickers between 2 frames (working, thinking, done, needs-permission); asleep = rotor stopped and drooped, eye a dash. needs-permission eye is amber. Heat tints add 1-3 vapour pixels.
- Sync: `scripts/sync-design.ps1` already copies `codex/*.png`; it does NOT copy `codex/ctx/` yet (one-line add for the UI owner).
