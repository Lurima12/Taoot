# AGENTS.md

**Project:** Tumbu (`io.github.Lurima12.Tumbu`, GPL-3.0) — a native GNOME GUI for scrcpy.
**Stack:** Rust + GTK4 + libadwaita. **Ship:** Flatpak (local `.flatpak` first, Flathub later).
**Audience:** Linux/GNOME users who mirror and control Android phones with scrcpy and adb.
**Your role:** build it one milestone at a time, keep the spec and the code in agreement.

## Read order
1. `PROGRESS.md` — STATE block first (top 15 lines).
2. `DESIGN.md` — what the user receives (R1..R13).
3. `CRITERIA.md` — checks and Definition of Done (C1..C10).
4. `ARCHITECTURE.md` — environment, layout, Flatpak plan, open decisions (D1-D5, D7 closed; D6 open).
Skip files the task does not touch. `CHANGELOG.md` is history only.

## Settled decisions (do not reopen without the user)
- Mirroring runs scrcpy as a **separate window**; this app is launcher + controls. No embedded video.
- Distribution: local `.flatpak` / own repo first; Flathub is a later milestone.
- UI language: English only (strings wrapped so i18n can be added later).
- Name Tumbu; app ID `io.github.Lurima12.Tumbu`; licence GPL-3.0 (SPDX or-later vs only: default or-later, see D4).
- One phone and one mirroring session at a time. No interactive `adb shell` in v1 (console only).
- Sandbox-restricted scrcpy options are not enabled by us: show a warning with the `flatpak override` command; the user applies it.
- An AI agent writes the code; the user reviews. Keep steps small and reviewable.

## Precedence
| Rank | Source | Note |
| --- | --- | --- |
| 1 | The user's latest explicit instruction | Log it in PROGRESS "Key decisions" |
| 2 | `CRITERIA.md` | Limits and checks |
| 3 | `DESIGN.md` | Behaviour and screens |
| 4 | `ARCHITECTURE.md` | Suggested layout; may change with a logged note |
| 5 | `PROGRESS.md` | State only; never overrides a spec |

Conflicts are reported, never resolved silently. If DESIGN breaks a CRITERIA limit, flag it and offer an alternative; do not quietly drop it or build it.

## Start
- **No PROGRESS state yet:** read the pack, restate the plan in five lines, wait for approval.
- **Resuming:** restate STATE in five lines, confirm the exact `next` step, continue. Do not redo finished work or reopen settled decisions.

## Rules
1. One milestone at a time; smallest end-to-end slice first (device appears in list -> info -> mirror -> rest).
2. Run the checks in `CRITERIA.md` before calling a stage done.
3. Never invent scrcpy/adb options, Android properties, crate APIs, versions or licence terms. Check the bundled `scrcpy --help`, the docs, or mark `unverified`.
4. Never build commands with a shell string. Always an argument vector (C3).
5. `core/` must not import GTK. UI talks to core through async channels.
6. Ask one focused question when blocked.

## Stop and ask when
- a fact is unknowable from the pack or the docs (e.g. licence terms, runtime contents),
- scope would grow beyond DESIGN (new wish -> change request),
- the same check fails twice.

## After each stage
Update `PROGRESS.md` (STATE first) and `CHANGELOG.md`, then one Conventional Commit (`feat(scope): ...`). Before a long or risky step (e.g. Flatpak build, device-wide adb command), write STATE with `in flight` filled. Unverified work is committed as `wip(scope): ...`.

## Change control
A new wish becomes `CR-n` in PROGRESS with its cost (files touched, milestone shift). Get a yes, log it, then build. No silent scope.

## Drift
When code and spec disagree, fix one and update the other in the same change.

## Safety
- Secrets stay out of files: never store or log Wi-Fi pairing codes; keep adb keys out of the repo.
- Tracked files, commit messages and the changelog must never contain the real phone model/serial, a KDE device ID, a local IP address or the machine host name: write "the phone" or a documentation address (`192.0.2.x`). Live-verification notes are the usual leak; check `git diff` for these before every commit.
- adb gives full control of a phone: confirm destructive commands (see DESIGN S4); never auto-run commands on a device the user did not pick.
- Licences: Tumbu is GPL-3.0 (LICENSE file + SPDX header per source file); scrcpy is Apache-2.0 (verified), run as a separate process; ship its notice. Android platform-tools terms are `unverified` (see D3). Do not use Genymobile/Google logos or imply endorsement.
- Parallel workers: one owner per file, one branch per milestone.
