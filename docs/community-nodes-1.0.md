# NEXPLAY Community Nodes 1.0

Status: proposal / implementation contract  
Scope: public community providers, free-to-join coordination, Linux game-session capacity

## 1. Product goal

NEXPLAY must not require the project maintainer's personal computer to remain online. Compute capacity is supplied by independently operated community providers (individuals, schools, universities, labs, non-profits, and other organizations) that choose when to contribute machines.

NEXPLAY coordinates discovery and sessions. Providers retain administration of their own machines. A provider can withdraw a node at any time.

This project does not claim that community capacity is unlimited, always available, or guaranteed to include a GPU.

## 2. Non-negotiable principles

- No mandatory paid hosting plan for community participation.
- Open-source node agent and documented provider protocol.
- Provider-owned infrastructure; no central machine operated by the NEXPLAY maintainer is required.
- Explicit provider consent before a node is registered or used.
- Nodes advertise only capabilities that have been measured or configured by the operator.
- Offline nodes are not schedulable.
- No arbitrary public inbound ports are required for node registration; agents initiate outbound HTTPS connections.
- No execution of untrusted game workloads until isolation, resource limits, and provider policy are enforced.
- Never expose provider credentials, private addresses, or control-plane secrets to players.
- A provider can pause, drain, revoke, or delete its node registration.

## 3. Components

### NEXPLAY Control Plane

A small hosted coordination API (Cloudflare Worker + D1 are candidate components, not a compute provider). It stores provider registrations, node metadata, capability snapshots, heartbeat timestamps, availability state, and session assignments.

The control plane MUST NOT execute Linux processes, games, containers, or NELRoot workloads.

### Community Node Agent

A Rust service installed and operated by the provider on a Linux machine. It makes outbound HTTPS requests to the control plane, sends heartbeats, reports approved capabilities, polls for authorized work, and reports lifecycle events.

The agent MUST NOT expose an unauthenticated remote shell or accept arbitrary commands from players. Commands are typed, versioned, scoped to a session, and validated locally.

### Runtime adapter

NELRoot is the preferred runtime adapter where its supported isolation and networking features are sufficient. Until those capabilities are verified, the node must report the relevant feature as unsupported and must not be selected for workloads that require it.

A runtime adapter may later support other open-source backends. NELRoot is not itself a source of physical compute capacity.

### Streaming adapter

Sunshine / Moonlight or another compatible open-source streaming stack may be used where the host GPU, drivers, network path, and client support are available. A node is not considered stream-ready merely because Sunshine is installed or a diagnostic endpoint responds.

## 4. Node lifecycle

States:

- pending: registration created; provider verification/approval incomplete.
- offline: no recent authenticated heartbeat.
- online: authenticated heartbeat received and agent is healthy.
- draining: provider has stopped new assignments; active sessions may finish.
- busy: assigned capacity is occupied.
- degraded: agent is reachable but one or more required capabilities are unhealthy.
- revoked: provider has withdrawn the node; it cannot receive new work.

State transitions must be validated by the control plane. A stale heartbeat must never keep a node online indefinitely.

## 5. Capability model

Each node reports a versioned capability document:

- operating system and architecture;
- CPU model and logical core count;
- memory total and currently available;
- GPU vendor, model, driver, and supported graphics/encoder APIs, when detectable;
- runtime adapters and their versions;
- streaming adapter and verified readiness;
- available disk capacity;
- network reachability class and measured bandwidth/latency where safely measurable;
- supported workload profiles;
- agent version and health status.

Capability reporting is informational, not proof of performance. GPU capability must be verified before a node is advertised as GPU-ready. Unknown values remain unknown; the agent must not invent defaults.

## 6. Scheduling rules

The scheduler selects only nodes that are:

1. online;
2. not draining or revoked;
3. compatible with the requested architecture, runtime, graphics, and streaming requirements;
4. within provider-defined resource limits;
5. healthy and not already overcommitted.

Initial release should use transparent deterministic scoring: compatibility first, then available memory/CPU/GPU profile, provider availability, and recent health. Do not promise a session when no suitable node exists.

A free community pool may be first-come-first-served with fair-use limits. The initial version must not introduce payments, cryptocurrency rewards, or hidden billing.

## 7. Security requirements

- Per-node cryptographically random credentials, stored hashed or otherwise securely verifiable by the control plane.
- Short-lived session-scoped credentials for agent operations.
- TLS for all control-plane traffic.
- Typed command allowlist; no shell-string execution from API payloads.
- Provider-configured CPU, memory, disk, process, and session limits.
- Workload isolation must be verified before accepting untrusted public users.
- Do not expose host filesystem paths or host network details to players.
- Rate limits, replay protection, request size limits, and audit events.
- Provider can revoke credentials immediately.
- Secrets must never be committed to the repository or printed in logs.

## 8. API contract (initial draft)

All endpoints are versioned under /api/v1/community.

- POST /providers/register: create a provider profile and issue a one-time node enrollment flow.
- POST /nodes/enroll: exchange a one-time enrollment token for a node credential.
- POST /nodes/heartbeat: report health, state, agent version, and capability snapshot.
- POST /nodes/capabilities: update the versioned capability document.
- POST /nodes/drain: stop new scheduling assignments.
- POST /nodes/revoke: revoke a node credential and registration.
- GET /nodes/assignments/next: agent polls for a typed assignment.
- POST /nodes/assignments/{id}/events: report accepted, started, ready, failed, or completed lifecycle events.
- GET /providers/nodes: authenticated provider view of that provider's nodes.

Every endpoint requires authentication and authorization. Player-facing APIs must not expose enrollment tokens, node credentials, private IP addresses, or administrative controls.

## 9. Availability and privacy

A provider chooses whether its node is public, private, or invite-only. Public listing must show only coarse region, broad capability class, and availability—not street address, local username, hostname, or private network data.

Heartbeats expire after a configurable short TTL. A disconnected node becomes offline and is excluded from scheduling. The provider can configure maintenance windows and maximum concurrent sessions.

## 10. Release phases

### Phase A — registry and protocol
Provider registration, node enrollment, authenticated heartbeat, capability schema, node states, and revocation. No game execution.

### Phase B — safe agent operations
Typed polling, provider limits, audit log, drain mode, and integration tests. No arbitrary remote shell.

### Phase C — runtime qualification
NELRoot adapter qualification for isolation, resource limits, guest networking, and lifecycle management. Unsupported features remain disabled.

### Phase D — streaming qualification
Sunshine/Moonlight integration tests on real GPU-capable provider hardware, including video encoding, network connectivity, and client decoding.

### Phase E — community pilot
Small invited group of providers, clear consent and acceptable-use rules, capacity reporting, and incident/revocation procedures.

## 11. Current limitations

- A community network does not create free GPUs; volunteers and organizations must contribute real hardware, electricity, and connectivity.
- Public free GPU capacity is not guaranteed.
- NELRoot's current capabilities must be tested against the isolation, networking, and graphics requirements before public game workloads are enabled.
- Cloudflare Workers and object storage are coordination/storage services, not Linux game hosts.
- This specification does not claim that cloud gaming is operational.

## 12. Acceptance criteria for 1.0 registry

- A provider can enroll a node without opening an inbound port on their network.
- An authenticated node can heartbeat and publish a validated capability snapshot.
- Expired heartbeats move nodes to offline.
- Providers can drain and revoke nodes.
- Scheduler excludes offline, revoked, draining, unhealthy, and incompatible nodes.
- Player-facing responses never contain node secrets or private network identifiers.
- No game workload is launched until runtime isolation and streaming qualification gates pass.
