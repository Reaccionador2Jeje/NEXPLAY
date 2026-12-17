interface Env {
  DB: D1Database;
  NEXPLAY_ADMIN_TOKEN: string;
}

interface ProviderMetadata {
  architecture: string;
  operating_system: string;
  logical_cpus: number;
  memory_total_mb: number | null;
  gpu_detected: boolean;
  gpu_devices: string[];
  runtime: string;
  agent_version: string;
}

const json = (body: unknown, status = 200) =>
  Response.json(body, { status, headers: { "cache-control": "no-store" } });

function bearer(request: Request): string | null {
  const value = request.headers.get("authorization") || "";
  return value.startsWith("Bearer ") ? value.slice(7) : null;
}

async function sha256(value: string): Promise<string> {
  const bytes = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(value));
  return [...new Uint8Array(bytes)].map((part) => part.toString(16).padStart(2, "0")).join("");
}

function randomToken(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(32));
  return [...bytes].map((part) => part.toString(16).padStart(2, "0")).join("");
}

function validId(value: unknown): value is string {
  return typeof value === "string" && /^[A-Za-z0-9_-]{1,80}$/.test(value);
}

async function authenticateProvider(request: Request, env: Env, providerId: string) {
  const token = bearer(request);
  if (!token || token.length < 32) return false;
  const row = await env.DB.prepare(
    "SELECT token_hash FROM providers WHERE provider_id = ?"
  ).bind(providerId).first<{ token_hash: string }>();
  if (!row) return false;
  return (await sha256(token)) === row.token_hash;
}

async function handle(request: Request, env: Env): Promise<Response> {
  const url = new URL(request.url);
  const path = url.pathname;

  if (request.method === "GET" && path === "/healthz") {
    return json({ status: "ok", service: "nexplay-gateway" });
  }

  if (request.method === "POST" && path === "/api/admin/providers") {
    const admin = bearer(request);
    if (!env.NEXPLAY_ADMIN_TOKEN || !admin || admin !== env.NEXPLAY_ADMIN_TOKEN) {
      return json({ error: "unauthorized" }, 401);
    }
    let body: { label?: unknown };
    try { body = await request.json() as { label?: unknown }; }
    catch { return json({ error: "invalid_json" }, 400); }
    const label = typeof body.label === "string" ? body.label.trim() : "";
    if (!label || label.length > 80) return json({ error: "label_required_max_80" }, 400);

    const providerId = crypto.randomUUID().replaceAll("-", "");
    const token = randomToken();
    const now = Math.floor(Date.now() / 1000);
    await env.DB.prepare(
      "INSERT INTO providers (provider_id, label, token_hash, metadata_json, status, created_at) VALUES (?, ?, ?, '{}', 'offline', ?)"
    ).bind(providerId, label, await sha256(token), now).run();

    return json({
      provider_id: providerId,
      label,
      token,
      status: "offline",
      note: "Save this token now. It cannot be retrieved later."
    }, 201);
  }

  if (request.method === "GET" && path === "/api/providers") {
    const cutoff = Math.floor(Date.now() / 1000) - 45;
    await env.DB.prepare("UPDATE providers SET status = 'offline' WHERE last_seen_at IS NULL OR last_seen_at < ?").bind(cutoff).run();
    const result = await env.DB.prepare(
      "SELECT provider_id, label, metadata_json, status, last_seen_at FROM providers ORDER BY status DESC, last_seen_at DESC"
    ).all<{ provider_id: string; label: string; metadata_json: string; status: string; last_seen_at: number | null }>();
    return json({
      providers: (result.results || []).map((row) => ({
        provider_id: row.provider_id,
        label: row.label,
        status: row.status,
        last_seen_at: row.last_seen_at,
        metadata: JSON.parse(row.metadata_json) as ProviderMetadata
      }))
    });
  }

  if (request.method === "POST" && path === "/api/agents/v1/heartbeat") {
    let body: { agent_id?: unknown; metadata?: ProviderMetadata };
    try { body = await request.json() as typeof body; }
    catch { return json({ error: "invalid_json" }, 400); }
    if (!validId(body.agent_id) || !body.metadata || typeof body.metadata !== "object") {
      return json({ error: "invalid_heartbeat" }, 400);
    }
    if (!await authenticateProvider(request, env, body.agent_id)) {
      return json({ error: "unauthorized_provider" }, 401);
    }

    const metadata = body.metadata;
    if (typeof metadata.architecture !== "string"
      || typeof metadata.operating_system !== "string"
      || !Number.isInteger(metadata.logical_cpus)
      || metadata.logical_cpus < 1 || metadata.logical_cpus > 512
      || (metadata.memory_total_mb !== null && (!Number.isInteger(metadata.memory_total_mb) || metadata.memory_total_mb < 0 || metadata.memory_total_mb > 4_194_304))
      || typeof metadata.gpu_detected !== "boolean"
      || !Array.isArray(metadata.gpu_devices)
      || metadata.gpu_devices.length > 32
      || metadata.gpu_devices.some((item) => typeof item !== "string" || item.length > 64)
      || metadata.runtime !== "nelroot") {
      return json({ error: "invalid_provider_metadata" }, 400);
    }

    const now = Math.floor(Date.now() / 1000);
    const update = await env.DB.prepare(
      "UPDATE providers SET metadata_json = ?, status = 'online', last_seen_at = ? WHERE provider_id = ?"
    ).bind(JSON.stringify(metadata), now, body.agent_id).run();
    if (!update.meta.changes) return json({ error: "provider_not_found" }, 404);
    return json({ status: "online", last_seen_at: now });
  }

  if (request.method === "GET" && path === "/api/agents/v1/commands/next") {
    const providerId = url.searchParams.get("agent_id") || "";
    if (!validId(providerId) || !await authenticateProvider(request, env, providerId)) {
      return json({ error: "unauthorized_provider" }, 401);
    }
    // Provider discovery ships before the durable command queue. An empty
    // queue is represented by 204, which the current Rust agent understands.
    return new Response(null, { status: 204, headers: { "cache-control": "no-store" } });
  }

  return json({ error: "not_found" }, 404);
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    try {
      return await handle(request, env);
    } catch (error) {
      console.error("NEXPLAY gateway error", error);
      return json({ error: "internal_error" }, 500);
    }
  }
};
