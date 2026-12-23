# ADR-0001: NEXPLAY runtime modes — local-first, remote when available, GUI-only UX

Status: accepted (proposal)
Date: 2026-12-22
Owners: NEXPLAY maintainers

## Context

NEXPLAY is a Linux-based cloud gaming platform for Android and desktop clients.
The existing codebase already implements:

- a Cloudflare Worker + D1 control plane with provider registry, durable command
  queue and session orchestrator;
- a Rust `nexplay-agent` that runs on a Linux host, authenticates outbound, and
  executes a strict command allowlist (`ping`, `list_instances`,
  `create_instance`, `delete_instance`);
- a provider discovery and scheduling model described in
  `docs/community-nodes-1.0.md`;
- a legacy Rust server and a `nexplay-cli` developer tool.

Two hard blockers are documented in `docs/streaming-readiness.md`:

1. NELRoot does not yet implement GPU/device passthrough or guest network
   publishing, so a NELRoot guest cannot run and stream a game today.
2. NEXPLAY has no client-to-host video transport; the Android/desktop
   applications are diagnostics only.

This raises a product question that must be answered before more engineering
work is spent: **should a game run on a remote Linux provider (cloud) or on the
player's own Linux host (local)?**

## Decision

NEXPLAY does not choose one. It treats both as **runtime modes** of the same
scheduling model and makes the **local** mode the first-class, default path:

| Mode   | Where the game runs            | Requirements                     |
|--------|--------------------------------|----------------------------------|
| local  | The player's own Linux host    | GPU on that host, game installed |
| remote | A community/provider Linux host| GPU passthrough + stream-ready   |

1. **Local-first.** When the player's own machine can run the game, NEXPLAY
   runs it there. This avoids the unresolved NELRoot GPU/network blockers,
   removes streaming latency, keeps anti-cheat behavior native, and gives the
   product a playable MVP without a hardware pool.
2. **Remote when available.** The community-node architecture remains the
   target for "play without installing" and weak/mobile clients. The scheduler
   only selects a remote node whose capability document reports
   `gpu_passthrough: true` and `stream_ready: true`. Until those are verified,
   remote sessions must not be marked `streaming`.
3. **Capability-based scheduling.** Both modes are advertised as capabilities;
   the scheduler applies `runtime_mode` as a compatibility filter rather than
   hardcoding a product default. Clients may request `local`, `remote`, or
   `auto` (prefer local, fall back to remote when available).
4. **GUI-only player UX.** Players use the Android/desktop application. The
   `nexplay-cli` remains an operator/developer tool and is not part of the
   player-facing product or public "how to use NEXPLAY" documentation.

## Consequences

### Positive

- A playable NEXPLAY path exists without waiting on NELRoot GPU/network work.
- Remote mode activates incrementally by capability, not by a rewrite.
- Anti-cheat, latency and installation cost are correct by default for players
  with capable machines.
- The same agent binary serves both a player's PC and a community provider.

### Negative / risks

- Local mode is closer to "game orchestrator" than a differentiated cloud
  product; it is primarily the validation path.
- Remote mode still depends on volunteers with GPU hosts and on resolving
  NELRoot passthrough plus Sunshine transport; anti-cheat in virtualized
  environments remains a permanent constraint.
- Two modes increase the scheduler and client test matrix.

## Implementation notes

- Add `runtime_mode` (`local` | `remote`), `gpu_passthrough` and `stream_ready`
  to the node capability document (see `community-nodes-1.0.md` §5).
- Scheduler: reject a `remote` assignment unless `stream_ready` is true; allow
  `local` on the player's own registered node without a NELRoot guest.
- Agent: in local mode, launch the launcher directly on the host; in remote
  mode, keep the NELRoot guest path.
- `docs/streaming-readiness.md`: derive `video_transport_supported` from the
  session mode instead of reporting a single global `false`.
- Clients: expose a single "Play here / Play in the cloud" control; no CLI is
  required for players.

## Acceptance criteria

- A player can register their own Linux host as a `local` node from the GUI
  and launch a game on it without using a terminal.
- The scheduler never returns a `remote` node that lacks verified
  `stream_ready`.
- Public player documentation does not instruct players to use a CLI.
