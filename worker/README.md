# NEXPLAY Gateway (Cloudflare Worker)

## Setup

1. Create a Cloudflare D1 database named `nexplay` and copy its database ID into `wrangler.toml`.
2. Set the admin secret: `npx wrangler secret put NEXPLAY_ADMIN_TOKEN`.
3. Install dependencies and apply migrations: `npm install`, then `npm run db:migrate:remote`.
4. Deploy: `npm run deploy`.

The migration directory is applied in order (0001–0005). Do not deploy the Worker before applying migrations.

## Provider registration

`POST /api/admin/providers` requires `Authorization: Bearer $NEXPLAY_ADMIN_TOKEN` and JSON `{"label":"community-host-01"}`. Save the returned provider ID and one-time token. Configure them as `NEXPLAY_AGENT_ID` and `NEXPLAY_AGENT_TOKEN` on the provider host.

## Game profile catalog

Game profiles are admin-managed records; clients cannot submit arbitrary launch commands or arguments.

Create a Steam profile (numeric App ID):

```sh
curl -X POST "$NEXPLAY_GATEWAY_URL/api/control/game-profiles" \
  -H "Authorization: Bearer $NEXPLAY_ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"profile_id":"steam-example","name":"Example Steam game","launcher":"steam","launch_target":"570"}'
```

For a Heroic profile, use `"launcher":"heroic"` and a validated installed-game slug as `launch_target`. List enabled profiles publicly with `GET /api/game-profiles`.

Create sessions using a catalog ID, not a free-form game ID:

```sh
curl -X POST "$NEXPLAY_GATEWAY_URL/api/control/sessions" \
  -H "Authorization: Bearer $NEXPLAY_ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"game_profile_id":"steam-example"}'
```

The session records the selected profile and provisions its NELRoot instance. The agent then selects a fixed Steam or Heroic executable inside the guest and passes only the validated App ID or slug. `launch_status` becomes `process_started` when NELRoot spawns the launcher process; this is not a game-ready signal. The executable must exist in the registered guest image. GPU access, guest network publishing, and Sunshine streaming remain unsupported.

## Session orchestration

Create a session and let the orchestrator choose the least-loaded online provider:

```sh
curl -X POST "$NEXPLAY_GATEWAY_URL/api/control/sessions" \
  -H "Authorization: Bearer $NEXPLAY_ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"game_profile_id":"steam-example"}'
```

Optionally pin it to a specific online provider with `{"game_profile_id":"steam-example","provider_id":"PROVIDER_ID"}`. A successful session start means the guest launcher process was spawned; it does not confirm game readiness or streaming.

Lifecycle: `provisioning` → `ready` → `stopping` → `stopped`. Provisioning failures become `failed`; failed stop operations return the session to `ready`. List sessions with `GET /api/control/sessions`; stop a ready session with `POST /api/control/sessions/{session_id}/stop`. Both require the admin bearer token.

Provider selection requires a heartbeat within 45 seconds and prefers the provider with the fewest active sessions. This is a basic scheduler, not GPU-aware placement: memory, GPU capability, game compatibility, region, bandwidth and provider capacity reservations are not yet considered.

## Provider command queue

Create a command for one provider:

```sh
curl -X POST "$NEXPLAY_GATEWAY_URL/api/control/providers/$NEXPLAY_AGENT_ID/commands" \
  -H "Authorization: Bearer $NEXPLAY_ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"command":{"type":"ping"}}'
```

Supported commands:

- `{"type":"ping"}`
- `{"type":"list_instances"}`
- `{"type":"create_instance","name":"demo-01"}` — provider-local suffix.
- `{"type":"delete_instance","name":"nexplay-demo-01"}` — full NEXPLAY-managed instance name.

The NELRoot agent further restricts suffixes to lowercase letters, digits and hyphens. Unknown fields and command types are rejected. There is intentionally no shell/exec command.

The orchestrator internally queues `create_game_instance` for sessions; this command is not exposed through the generic admin command endpoint. The agent polls `GET /api/agents/v1/commands/next?agent_id=PROVIDER_ID` with its provider bearer token. The Worker atomically leases one command for 60 seconds; an expired lease can be retried, up to five attempts. An empty queue returns HTTP 204. The agent reports `succeeded` or `failed` to `POST /api/agents/v1/commands/{command_id}/result`.

## Endpoints

- `GET /healthz` — health.
- `POST /api/admin/providers` — create provider credentials (admin).
- `GET /api/providers` — public provider inventory.
- `POST /api/agents/v1/heartbeat` — authenticated provider heartbeat.
- `POST /api/control/providers/{provider_id}/commands` — enqueue an allowlisted command (admin).
- `GET /api/agents/v1/commands/next?agent_id=...` — claim next command (provider).
- `POST /api/agents/v1/commands/{command_id}/result` — submit command result (provider).
- `GET /api/game-profiles` — list enabled game profiles.
- `POST /api/control/game-profiles` — register a validated profile (admin).
- `POST /api/control/sessions` — schedule a session by `game_profile_id` (admin).
- `GET /api/control/sessions` — list sessions (admin).
- `POST /api/control/sessions/{session_id}/stop` — stop a session (admin).

Keep the admin token private. Provider tokens are stored as SHA-256 hashes and returned only once. This is an experimental control plane, not a hardened multi-tenant execution boundary.

## Community provider onboarding

Community operators can request enrollment without receiving an administrator secret:

```sh
curl -X POST "$NEXPLAY_GATEWAY_URL/api/community/providers/register" \
  -H "Content-Type: application/json" \
  -d '{"label":"community-node-01","region":"south-america","terms_accepted":true}'
```

The response contains a one-time provider token. Store it securely; it cannot be retrieved again. Set the returned `provider_id` and `token` as `NEXPLAY_AGENT_ID` and `NEXPLAY_AGENT_TOKEN` on the provider's own Linux machine. The node remains pending until an administrator approves it. Pending nodes cannot heartbeat, receive commands, appear in public discovery, or be scheduled.

The registration endpoint accepts a coarse region from `south-america`, `north-america`, `europe`, `africa`, `asia`, `oceania`, or `unknown`. It requires explicit acceptance of provider terms and limits each Cloudflare-observed client IP to three registration attempts per hour. Only a SHA-256 digest of that IP is stored for rate limiting.

Administrator moderation:

```sh
curl "$NEXPLAY_GATEWAY_URL/api/admin/providers/pending" \
  -H "Authorization: Bearer $NEXPLAY_ADMIN_TOKEN"

curl -X POST "$NEXPLAY_GATEWAY_URL/api/admin/providers/PROVIDER_ID/approve" \
  -H "Authorization: Bearer $NEXPLAY_ADMIN_TOKEN"

curl -X POST "$NEXPLAY_GATEWAY_URL/api/admin/providers/PROVIDER_ID/revoke" \
  -H "Authorization: Bearer $NEXPLAY_ADMIN_TOKEN"
```

Approval enables the provider token. Revocation immediately disables authentication and removes the provider from public discovery and scheduling. The public inventory returns only approved, non-revoked providers and exposes a coarse region rather than a host address.

Apply migration 0006 after migrations 0001–0005. Existing administrator-created providers remain approved for backwards compatibility. Do not deploy the updated Worker until all six migrations have been applied.

### Provider availability and draining

A provider can stop receiving new sessions without shutting down its node. Use the provider token to set availability:

```sh
curl -X POST "$NEXPLAY_GATEWAY_URL/api/agents/v1/provider/availability" \\
  -H "Authorization: Bearer $NEXPLAY_AGENT_TOKEN" \\
  -H "Content-Type: application/json" \\
  -d '{"agent_id":"'$NEXPLAY_AGENT_ID'","accepting_sessions":false}'
```

Set `accepting_sessions` to `true` to resume. Draining nodes remain visible to the public inventory but are excluded from new session scheduling. This does not terminate an existing session. The public provider inventory exposes only the coarse region, advertised hardware metadata, online state, and whether the provider accepts new sessions.
