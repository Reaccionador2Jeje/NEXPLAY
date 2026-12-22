# NEXPLAY Gateway (Cloudflare Worker)

## Setup

1. Create a Cloudflare D1 database named `nexplay` and copy its database ID into `wrangler.toml`.
2. Set the admin secret: `npx wrangler secret put NEXPLAY_ADMIN_TOKEN`.
3. Install dependencies and apply migrations: `npm install`, then `npm run db:migrate:remote`.
4. Deploy: `npm run deploy`.

The migration directory is applied in order. Do not deploy the Worker before applying migrations.

## Provider registration

`POST /api/admin/providers` requires `Authorization: Bearer $NEXPLAY_ADMIN_TOKEN` and JSON:

```json
{"label":"community-host-01"}
```

Save the returned provider ID and one-time token. Configure them as `NEXPLAY_AGENT_ID` and `NEXPLAY_AGENT_TOKEN` on the provider host.

## Command queue

Create a command for one provider:

```sh
curl -X POST "$NEXPLAY_GATEWAY_URL/api/control/providers/$NEXPLAY_AGENT_ID/commands" \
  -H "Authorization: Bearer $NEXPLAY_ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"command":{"type":"ping"}}'
```

Supported command JSON:

- `{"type":"ping"}`
- `{"type":"list_instances"}`
- `{"type":"create_instance","name":"demo_01"}`
- `{"type":"delete_instance","name":"demo_01"}`

Names must begin with an ASCII letter or digit and contain only letters, digits, underscores or hyphens (maximum 63 characters). Unknown fields and command types are rejected. There is intentionally no shell/exec command.

The agent polls `GET /api/agents/v1/commands/next?agent_id=PROVIDER_ID` with its provider bearer token. The Worker atomically leases one command for 60 seconds; an expired lease can be retried, up to five attempts. An empty queue returns HTTP 204. The agent reports `succeeded` or `failed` to `POST /api/agents/v1/commands/{command_id}/result`; the provider identity is resolved from the command record and checked against the bearer token.

## Endpoints

- `GET /healthz` — health.
- `POST /api/admin/providers` — create provider credentials (admin).
- `GET /api/providers` — public provider inventory.
- `POST /api/agents/v1/heartbeat` — authenticated provider heartbeat.
- `POST /api/control/providers/{provider_id}/commands` — enqueue an allowlisted command (admin).
- `GET /api/agents/v1/commands/next?agent_id=...` — claim next command (provider).
- `POST /api/agents/v1/commands/{command_id}/result` — submit command result (provider).

Keep the admin token private. Provider tokens are stored as SHA-256 hashes and returned only once. This API is an experimental provider-control plane, not a complete cloud gaming service or a hardened multi-tenant execution boundary.
