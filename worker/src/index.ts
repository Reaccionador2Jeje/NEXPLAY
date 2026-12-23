interface Env {
  DB: D1Database;
  NEXPLAY_ADMIN_TOKEN: string;
}

type RuntimeMode = "local" | "remote";

interface ProviderMetadata {
  architecture: string;
  operating_system: string;
  logical_cpus: number;
  memory_total_mb: number | null;
  gpu_detected: boolean;
  gpu_devices: string[];
  runtime: string;
  runtime_mode?: RuntimeMode;
  gpu_passthrough?: boolean;
  stream_ready?: boolean;
  agent_version: string;
}

function normalizeRuntimeMode(value: unknown): RuntimeMode {
  return value === "local" ? "local" : "remote";
}

function asBool(value: unknown): boolean {
  return value === true;
}

function parseMetadata(raw: string): ProviderMetadata {
  try {
    const parsed = JSON.parse(raw) as Partial<ProviderMetadata>;
    return {
      architecture: typeof parsed.architecture === "string" ? parsed.architecture : "unknown",
      operating_system: typeof parsed.operating_system === "string" ? parsed.operating_system : "unknown",
      logical_cpus: typeof parsed.logical_cpus === "number" ? parsed.logical_cpus : 0,
      memory_total_mb: typeof parsed.memory_total_mb === "number" ? parsed.memory_total_mb : null,
      gpu_detected: asBool(parsed.gpu_detected),
      gpu_devices: Array.isArray(parsed.gpu_devices) ? parsed.gpu_devices.filter((x): x is string => typeof x === "string") : [],
      runtime: typeof parsed.runtime === "string" ? parsed.runtime : "nelroot",
      runtime_mode: normalizeRuntimeMode(parsed.runtime_mode),
      gpu_passthrough: asBool(parsed.gpu_passthrough),
      stream_ready: asBool(parsed.stream_ready),
      agent_version: typeof parsed.agent_version === "string" ? parsed.agent_version : "unknown"
    };
  } catch {
    return {
      architecture: "unknown",
      operating_system: "unknown",
      logical_cpus: 0,
      memory_total_mb: null,
      gpu_detected: false,
      gpu_devices: [],
      runtime: "nelroot",
      runtime_mode: "remote",
      gpu_passthrough: false,
      stream_ready: false,
      agent_version: "unknown"
    };
  }
}

function isRemoteStreamReady(metadata: ProviderMetadata): boolean {
  return normalizeRuntimeMode(metadata.runtime_mode) === "remote"
    && metadata.gpu_passthrough === true
    && metadata.stream_ready === true;
}

function videoTransportSupported(mode: RuntimeMode, metadata: ProviderMetadata | null): boolean {
  if (mode === "local") return true;
  return metadata !== null && isRemoteStreamReady(metadata);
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
    "SELECT token_hash, approved, revoked FROM providers WHERE provider_id = ?"
  ).bind(providerId).first<{ token_hash: string; approved: number; revoked: number }>();
  if (!row || row.approved !== 1 || row.revoked !== 0) return false;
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

  if (request.method === "POST" && path === "/api/community/providers/register") {
    let body: { label?: unknown; region?: unknown; terms_accepted?: unknown };
    try { body = await request.json() as typeof body; }
    catch { return json({ error: "invalid_json" }, 400); }
    const label = typeof body.label === "string" ? body.label.trim() : "";
    const allowedRegions = ["unknown", "south-america", "north-america", "europe", "africa", "asia", "oceania"];
    const region = typeof body.region === "string" && allowedRegions.includes(body.region) ? body.region : "unknown";
    if (!label || label.length > 80 || body.terms_accepted !== true) {
      return json({ error: "label_required_and_terms_must_be_accepted" }, 400);
    }
    const ip = request.headers.get("cf-connecting-ip");
    if (!ip) return json({ error: "client_address_unavailable" }, 400);
    const now = Math.floor(Date.now() / 1000);
    const ipHash = await sha256(ip);
    const rate = await env.DB.prepare(
      "INSERT INTO provider_registration_limits (ip_hash, window_started_at, request_count) VALUES (?, ?, 1) ON CONFLICT(ip_hash) DO UPDATE SET window_started_at = CASE WHEN provider_registration_limits.window_started_at <= ? THEN excluded.window_started_at ELSE provider_registration_limits.window_started_at END, request_count = CASE WHEN provider_registration_limits.window_started_at <= ? THEN 1 ELSE provider_registration_limits.request_count + 1 END RETURNING request_count"
    ).bind(ipHash, now, now - 3600, now - 3600).first<{ request_count: number }>();
    if (!rate || rate.request_count > 3) return json({ error: "registration_rate_limited" }, 429);

    const providerId = crypto.randomUUID().replaceAll("-", "");
    const token = randomToken();
    await env.DB.prepare(
      "INSERT INTO providers (provider_id, label, token_hash, metadata_json, status, created_at, approved, revoked, region) VALUES (?, ?, ?, '{}', 'offline', ?, 0, 0, ?)"
    ).bind(providerId, label, await sha256(token), now, region).run();
    return json({
      provider_id: providerId,
      label,
      region,
      token,
      status: "pending_approval",
      note: "Save this token securely. It is shown only once. An administrator must approve this node before it can heartbeat or receive work."
    }, 201);
  }

  if (request.method === "GET" && path === "/api/admin/providers/pending") {
    const admin = bearer(request);
    if (!env.NEXPLAY_ADMIN_TOKEN || !admin || admin !== env.NEXPLAY_ADMIN_TOKEN) return json({ error: "unauthorized" }, 401);
    const result = await env.DB.prepare(
      "SELECT provider_id, label, region, created_at FROM providers WHERE approved = 0 AND revoked = 0 ORDER BY created_at ASC"
    ).all();
    return json({ providers: result.results || [] });
  }

  const approveMatch = path.match(/^\/api\/admin\/providers\/([A-Za-z0-9_-]{1,80})\/approve$/);
  if (request.method === "POST" && approveMatch) {
    const admin = bearer(request);
    if (!env.NEXPLAY_ADMIN_TOKEN || !admin || admin !== env.NEXPLAY_ADMIN_TOKEN) return json({ error: "unauthorized" }, 401);
    const result = await env.DB.prepare(
      "UPDATE providers SET approved = 1 WHERE provider_id = ? AND revoked = 0 AND approved = 0"
    ).bind(approveMatch[1]).run();
    if (!result.meta.changes) return json({ error: "pending_provider_not_found" }, 404);
    return json({ provider_id: approveMatch[1], status: "approved" });
  }

  const revokeMatch = path.match(/^\/api\/admin\/providers\/([A-Za-z0-9_-]{1,80})\/revoke$/);
  if (request.method === "POST" && revokeMatch) {
    const admin = bearer(request);
    if (!env.NEXPLAY_ADMIN_TOKEN || !admin || admin !== env.NEXPLAY_ADMIN_TOKEN) return json({ error: "unauthorized" }, 401);
    const result = await env.DB.prepare(
      "UPDATE providers SET revoked = 1, status = 'offline' WHERE provider_id = ? AND revoked = 0"
    ).bind(revokeMatch[1]).run();
    if (!result.meta.changes) return json({ error: "provider_not_found" }, 404);
    return json({ provider_id: revokeMatch[1], status: "revoked" });
  }

  if (request.method === "GET" && path === "/api/providers") {
    const cutoff = Math.floor(Date.now() / 1000) - 45;
    await env.DB.prepare("UPDATE providers SET status = 'offline' WHERE approved = 1 AND revoked = 0 AND (last_seen_at IS NULL OR last_seen_at < ?)").bind(cutoff).run();
    const result = await env.DB.prepare(
      "SELECT provider_id, label, region, accepting_sessions, metadata_json, runtime_mode, gpu_passthrough, stream_ready, status, last_seen_at FROM providers WHERE approved = 1 AND revoked = 0 ORDER BY status DESC, last_seen_at DESC"
    ).all<{ provider_id: string; label: string; region: string; accepting_sessions: number; metadata_json: string; runtime_mode: string; gpu_passthrough: number; stream_ready: number; status: string; last_seen_at: number | null }>();
    return json({
      providers: (result.results || []).map((row) => ({
        provider_id: row.provider_id,
        label: row.label,
        region: row.region,
        accepting_sessions: row.accepting_sessions === 1,
        runtime_mode: normalizeRuntimeMode(row.runtime_mode),
        gpu_passthrough: row.gpu_passthrough === 1,
        stream_ready: row.stream_ready === 1,
        status: row.status,
        last_seen_at: row.last_seen_at,
        metadata: parseMetadata(row.metadata_json)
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
    const runtimeMode = metadata.runtime_mode;
    if (typeof metadata.architecture !== "string"
      || typeof metadata.operating_system !== "string"
      || !Number.isInteger(metadata.logical_cpus)
      || metadata.logical_cpus < 1 || metadata.logical_cpus > 512
      || (metadata.memory_total_mb !== null && (!Number.isInteger(metadata.memory_total_mb) || metadata.memory_total_mb < 0 || metadata.memory_total_mb > 4_194_304))
      || typeof metadata.gpu_detected !== "boolean"
      || !Array.isArray(metadata.gpu_devices)
      || metadata.gpu_devices.length > 32
      || metadata.gpu_devices.some((item) => typeof item !== "string" || item.length > 64)
      || metadata.runtime !== "nelroot"
      || (runtimeMode !== undefined && runtimeMode !== "local" && runtimeMode !== "remote")
      || (metadata.gpu_passthrough !== undefined && typeof metadata.gpu_passthrough !== "boolean")
      || (metadata.stream_ready !== undefined && typeof metadata.stream_ready !== "boolean")) {
      return json({ error: "invalid_provider_metadata" }, 400);
    }

    const normalizedMode = normalizeRuntimeMode(runtimeMode);
    // A remote node is never stream-ready until GPU passthrough and the
    // streaming transport are verified; the control plane enforces this even
    // if an agent claims otherwise.
    const gpuPassthrough = normalizedMode === "local" ? false : asBool(metadata.gpu_passthrough);
    const streamReady = normalizedMode === "local" ? true : gpuPassthrough && asBool(metadata.stream_ready);
    const stored: ProviderMetadata = {
      ...metadata,
      runtime_mode: normalizedMode,
      gpu_passthrough: gpuPassthrough,
      stream_ready: streamReady,
    };

    const now = Math.floor(Date.now() / 1000);
    const update = await env.DB.prepare(
      "UPDATE providers SET metadata_json = ?, status = 'online', last_seen_at = ?, runtime_mode = ?, gpu_passthrough = ?, stream_ready = ? WHERE provider_id = ? AND approved = 1 AND revoked = 0"
    ).bind(JSON.stringify(stored), now, normalizedMode, gpuPassthrough ? 1 : 0, streamReady ? 1 : 0, body.agent_id).run();
    if (!update.meta.changes) return json({ error: "provider_not_found" }, 404);
    return json({ status: "online", last_seen_at: now });
  }

  if (request.method === "POST" && path === "/api/agents/v1/provider/availability") {
    let body: { agent_id?: unknown; accepting_sessions?: unknown };
    try { body = await request.json() as typeof body; }
    catch { return json({ error: "invalid_json" }, 400); }
    if (!validId(body.agent_id) || typeof body.accepting_sessions !== "boolean") {
      return json({ error: "invalid_availability_request" }, 400);
    }
    if (!await authenticateProvider(request, env, body.agent_id)) return json({ error: "unauthorized_provider" }, 401);
    const result = await env.DB.prepare(
      "UPDATE providers SET accepting_sessions = ? WHERE provider_id = ? AND approved = 1 AND revoked = 0"
    ).bind(body.accepting_sessions ? 1 : 0, body.agent_id).run();
    if (!result.meta.changes) return json({ error: "provider_not_found" }, 404);
    return json({ provider_id: body.agent_id, accepting_sessions: body.accepting_sessions, status: body.accepting_sessions ? "accepting" : "draining" });
  }

  if (request.method === "GET" && path === "/api/game-profiles") {
    const result = await env.DB.prepare(
      "SELECT profile_id, name, launcher, launch_target, created_at FROM game_profiles WHERE enabled = 1 ORDER BY name ASC"
    ).all();
    return json({ profiles: result.results || [] });
  }

  if (request.method === "POST" && path === "/api/control/game-profiles") {
    const admin = bearer(request);
    if (!env.NEXPLAY_ADMIN_TOKEN || !admin || admin !== env.NEXPLAY_ADMIN_TOKEN) {
      return json({ error: "unauthorized" }, 401);
    }
    let body: { profile_id?: unknown; name?: unknown; launcher?: unknown; launch_target?: unknown };
    try { body = await request.json() as typeof body; }
    catch { return json({ error: "invalid_json" }, 400); }
    const profileId = typeof body.profile_id === "string" ? body.profile_id : "";
    const name = typeof body.name === "string" ? body.name.trim() : "";
    const launcher = body.launcher;
    const target = typeof body.launch_target === "string" ? body.launch_target : "";
    if (!/^[a-z0-9][a-z0-9-]{1,47}$/.test(profileId)
      || !name || name.length > 100
      || (launcher !== "steam" && launcher !== "heroic")
      || (launcher === "steam" && !/^\\d{1,12}$/.test(target))
      || (launcher === "heroic" && !/^[a-z0-9](?:[a-z0-9-]{0,62}[a-z0-9])?$/.test(target))) {
      return json({ error: "invalid_game_profile" }, 400);
    }
    const existing = await env.DB.prepare("SELECT profile_id FROM game_profiles WHERE profile_id = ?")
      .bind(profileId).first<{ profile_id: string }>();
    if (existing) return json({ error: "game_profile_exists" }, 409);
    const now = Math.floor(Date.now() / 1000);
    await env.DB.prepare(
      "INSERT INTO game_profiles (profile_id, name, launcher, launch_target, enabled, created_at) VALUES (?, ?, ?, ?, 1, ?)"
    ).bind(profileId, name, launcher, target, now).run();
    return json({ profile_id: profileId, name, launcher, launch_target: target, enabled: true }, 201);
  }

  if (request.method === "POST" && path === "/api/control/sessions") {
    const admin = bearer(request);
    if (!env.NEXPLAY_ADMIN_TOKEN || !admin || admin !== env.NEXPLAY_ADMIN_TOKEN) {
      return json({ error: "unauthorized" }, 401);
    }
    let body: { game_profile_id?: unknown; provider_id?: unknown; runtime_mode?: unknown };
    try { body = await request.json() as typeof body; }
    catch { return json({ error: "invalid_json" }, 400); }
    if (typeof body.game_profile_id !== "string" || !/^[a-z0-9][a-z0-9-]{1,47}$/.test(body.game_profile_id)) {
      return json({ error: "invalid_game_profile_id" }, 400);
    }
    const requestedMode = body.runtime_mode === undefined ? "auto" : body.runtime_mode;
    if (requestedMode !== "local" && requestedMode !== "remote" && requestedMode !== "auto") {
      return json({ error: "invalid_runtime_mode" }, 400);
    }
    const gameProfile = await env.DB.prepare(
      "SELECT profile_id, name, launcher, launch_target FROM game_profiles WHERE profile_id = ? AND enabled = 1"
    ).bind(body.game_profile_id).first<{ profile_id: string; name: string; launcher: string; launch_target: string }>();
    if (!gameProfile) return json({ error: "game_profile_not_found" }, 404);
    if (body.provider_id !== undefined && !validId(body.provider_id)) {
      return json({ error: "invalid_provider_id" }, 400);
    }

    const now = Math.floor(Date.now() / 1000);
    const modeFilter = requestedMode === "auto" ? "" : " AND p.runtime_mode = ?";
    const modeBind = requestedMode === "auto" ? [] : [requestedMode];
    // Only a remote node that is verified stream-ready may receive a session;
    // a local node runs the game on the player's own host without streaming.
    const eligible = "p.approved = 1 AND p.revoked = 0 AND p.accepting_sessions = 1 AND p.status = 'online' AND p.last_seen_at >= ? AND (p.runtime_mode = 'local' OR p.stream_ready = 1)" + modeFilter;
    const provider = body.provider_id
      ? await env.DB.prepare("SELECT p.provider_id, p.runtime_mode, p.metadata_json FROM providers p WHERE p.provider_id = ? AND p.approved = 1 AND p.revoked = 0 AND p.status = 'online' AND p.last_seen_at >= ? AND (p.runtime_mode = 'local' OR p.stream_ready = 1)")
          .bind(body.provider_id, now - 45).first<{ provider_id: string; runtime_mode: string; metadata_json: string }>()
      : await env.DB.prepare(
          "SELECT p.provider_id, p.runtime_mode, p.metadata_json FROM providers p LEFT JOIN sessions s ON s.provider_id = p.provider_id AND s.status IN ('provisioning', 'ready', 'stopping') WHERE " + eligible + " GROUP BY p.provider_id ORDER BY CASE p.runtime_mode WHEN 'local' THEN 0 ELSE 1 END, COUNT(s.session_id) ASC, p.last_seen_at DESC LIMIT 1"
        ).bind(now - 45, ...modeBind).first<{ provider_id: string; runtime_mode: string; metadata_json: string }>();
    if (!provider) return json({ error: "no_online_provider" }, 503);
    const sessionMode: RuntimeMode = normalizeRuntimeMode(provider.runtime_mode);
    if (sessionMode === "remote" && !isRemoteStreamReady(parseMetadata(provider.metadata_json))) {
      return json({ error: "provider_not_stream_ready" }, 409);
    }

    const sessionId = crypto.randomUUID().replaceAll("-", "");
    const commandId = crypto.randomUUID().replaceAll("-", "");
    const instanceSuffix = "session-" + sessionId.slice(0, 16);
    const instanceName = "nexplay-" + instanceSuffix;
    const command = {
      type: "create_game_instance",
      name: instanceSuffix,
      launcher: gameProfile.launcher,
      launch_target: gameProfile.launch_target,
      session_id: sessionId,
      session_action: "start"
    };
    await env.DB.batch([
      env.DB.prepare("INSERT INTO sessions (session_id, provider_id, game_id, game_profile_id, instance_name, status, command_id, runtime_mode, created_at, updated_at) VALUES (?, ?, ?, ?, ?, 'provisioning', ?, ?, ?, ?)")
        .bind(sessionId, provider.provider_id, gameProfile.launch_target, gameProfile.profile_id, instanceName, commandId, sessionMode, now, now),
      env.DB.prepare("INSERT INTO provider_commands (command_id, provider_id, command_json, status, attempts, created_at) VALUES (?, ?, ?, 'queued', 0, ?)")
        .bind(commandId, provider.provider_id, JSON.stringify(command), now)
    ]);
    const note = sessionMode === "local"
      ? "The game is being launched on the player's own host. No video streaming is required."
      : "The NELRoot instance is being provisioned on a stream-ready provider.";
    return json({
      session_id: sessionId,
      provider_id: provider.provider_id,
      runtime_mode: sessionMode,
      video_transport_supported: videoTransportSupported(sessionMode, parseMetadata(provider.metadata_json)),
      game_profile_id: gameProfile.profile_id,
      game_name: gameProfile.name,
      launcher: gameProfile.launcher,
      launch_target: gameProfile.launch_target,
      instance_name: instanceName,
      status: "provisioning",
      launch_status: "queued",
      note
    }, 202);
  }

  if (request.method === "GET" && path === "/api/control/sessions") {
    const admin = bearer(request);
    if (!env.NEXPLAY_ADMIN_TOKEN || !admin || admin !== env.NEXPLAY_ADMIN_TOKEN) {
      return json({ error: "unauthorized" }, 401);
    }
    const result = await env.DB.prepare(
      "SELECT session_id, provider_id, runtime_mode, game_id, game_profile_id, instance_name, status, launch_status, command_id, created_at, updated_at, error FROM sessions ORDER BY created_at DESC LIMIT 100"
    ).all();
    return json({ sessions: result.results || [] });
  }

  const stopSessionMatch = path.match(/^\/api\/control\/sessions\/([A-Za-z0-9_-]{1,80})\/stop$/);
  if (request.method === "POST" && stopSessionMatch) {
    const admin = bearer(request);
    if (!env.NEXPLAY_ADMIN_TOKEN || !admin || admin !== env.NEXPLAY_ADMIN_TOKEN) {
      return json({ error: "unauthorized" }, 401);
    }
    const session = await env.DB.prepare(
      "SELECT session_id, provider_id, instance_name, status FROM sessions WHERE session_id = ?"
    ).bind(stopSessionMatch[1]).first<{ session_id: string; provider_id: string; instance_name: string; status: string }>();
    if (!session) return json({ error: "session_not_found" }, 404);
    if (session.status === "stopped") return json({ session_id: session.session_id, status: "stopped" });
    if (session.status === "stopping") return json({ session_id: session.session_id, status: "stopping" }, 202);
    if (session.status !== "ready") return json({ error: "session_not_ready", status: session.status }, 409);

    const now = Math.floor(Date.now() / 1000);
    const commandId = crypto.randomUUID().replaceAll("-", "");
    const command = { type: "delete_instance", name: session.instance_name, session_id: session.session_id, session_action: "stop" };
    await env.DB.batch([
      env.DB.prepare("UPDATE sessions SET status = 'stopping', command_id = ?, updated_at = ? WHERE session_id = ? AND status = 'ready'")
        .bind(commandId, now, session.session_id),
      env.DB.prepare("INSERT INTO provider_commands (command_id, provider_id, command_json, status, attempts, created_at) VALUES (?, ?, ?, 'queued', 0, ?)")
        .bind(commandId, session.provider_id, JSON.stringify(command), now)
    ]);
    return json({ session_id: session.session_id, status: "stopping", command_id: commandId }, 202);
  }

  const controlMatch = path.match(/^\/api\/control\/providers\/([A-Za-z0-9_-]{1,80})\/commands$/);
  if (request.method === "POST" && controlMatch) {
    const admin = bearer(request);
    if (!env.NEXPLAY_ADMIN_TOKEN || !admin || admin !== env.NEXPLAY_ADMIN_TOKEN) {
      return json({ error: "unauthorized" }, 401);
    }
    const providerId = controlMatch[1];
    const provider = await env.DB.prepare("SELECT provider_id FROM providers WHERE provider_id = ?")
      .bind(providerId).first<{ provider_id: string }>();
    if (!provider) return json({ error: "provider_not_found" }, 404);

    let body: { command?: unknown };
    try { body = await request.json() as { command?: unknown }; }
    catch { return json({ error: "invalid_json" }, 400); }
    const command = body.command;
    if (!command || typeof command !== "object" || Array.isArray(command)) {
      return json({ error: "invalid_command" }, 400);
    }
    const input = command as Record<string, unknown>;
    let normalized: Record<string, string>;
    if (input.type === "ping" || input.type === "list_instances") {
      if (Object.keys(input).length !== 1) return json({ error: "invalid_command_fields" }, 400);
      normalized = { type: input.type };
    } else if (input.type === "create_instance" || input.type === "delete_instance") {
      const name = input.name;
      if (Object.keys(input).length !== 2 || typeof name !== "string"
        || !/^[a-zA-Z0-9][a-zA-Z0-9_-]{0,62}$/.test(name)) {
        return json({ error: "invalid_instance_name_or_fields" }, 400);
      }
      normalized = { type: input.type, name };
    } else {
      return json({ error: "unsupported_command" }, 400);
    }

    const commandId = crypto.randomUUID().replaceAll("-", "");
    const now = Math.floor(Date.now() / 1000);
    await env.DB.prepare(
      "INSERT INTO provider_commands (command_id, provider_id, command_json, status, attempts, created_at) VALUES (?, ?, ?, 'queued', 0, ?)"
    ).bind(commandId, providerId, JSON.stringify(normalized), now).run();
    return json({ command_id: commandId, provider_id: providerId, status: "queued", command: normalized }, 202);
  }

  if (request.method === "GET" && path === "/api/agents/v1/commands/next") {
    const providerId = url.searchParams.get("agent_id") || "";
    if (!validId(providerId) || !await authenticateProvider(request, env, providerId)) {
      return json({ error: "unauthorized_provider" }, 401);
    }
    const now = Math.floor(Date.now() / 1000);
    const leaseUntil = now + 60;
    // One atomic UPDATE claims exactly one queued or expired lease. Commands
    // are bounded to five attempts so abandoned leases cannot loop forever.
    await env.DB.prepare(
      "UPDATE provider_commands SET status = 'failed', error = 'lease_attempts_exhausted', completed_at = ? WHERE provider_id = ? AND status = 'leased' AND lease_expires_at <= ? AND attempts >= 5"
    ).bind(now, providerId, now).run();
    const claimed = await env.DB.prepare(
      "UPDATE provider_commands SET status = 'leased', lease_expires_at = ?, attempts = attempts + 1 WHERE command_id = (SELECT command_id FROM provider_commands WHERE provider_id = ? AND attempts < 5 AND (status = 'queued' OR (status = 'leased' AND lease_expires_at <= ?)) ORDER BY created_at ASC LIMIT 1) AND provider_id = ? RETURNING command_id, command_json"
    ).bind(leaseUntil, providerId, now, providerId)
      .first<{ command_id: string; command_json: string }>();
    if (!claimed) return new Response(null, { status: 204, headers: { "cache-control": "no-store" } });
    return json({ command_id: claimed.command_id, command: JSON.parse(claimed.command_json) }, 200);
  }

  const resultMatch = path.match(/^\/api\/agents\/v1\/commands\/([A-Za-z0-9_-]{1,80})\/result$/);
  if (request.method === "POST" && resultMatch) {
    const commandId = resultMatch[1];
    let body: { status?: unknown; result?: unknown; error?: unknown; agent_id?: unknown };
    try { body = await request.json() as typeof body; }
    catch { return json({ error: "invalid_json" }, 400); }
    // Provider identity is derived from the command row, never trusted from
    // the result body. Check the bearer against that owning provider.
    const commandRow = await env.DB.prepare(
      "SELECT provider_id, status FROM provider_commands WHERE command_id = ?"
    ).bind(commandId).first<{ provider_id: string; status: string }>();
    if (!commandRow || !await authenticateProvider(request, env, commandRow.provider_id)) {
      return json({ error: "unauthorized_provider" }, 401);
    }
    if (commandRow.status !== "leased") return json({ error: "command_not_leased" }, 409);
    if (body.status !== "succeeded" && body.status !== "failed") {
      return json({ error: "invalid_result_status" }, 400);
    }
    const resultJson = body.result === undefined || body.result === null ? null : JSON.stringify(body.result);
    if (resultJson && resultJson.length > 16_384) return json({ error: "result_too_large" }, 413);
    const errorText = typeof body.error === "string" ? body.error.slice(0, 1000) : null;
    if (body.status === "failed" && !errorText) return json({ error: "failure_reason_required" }, 400);
    const now = Math.floor(Date.now() / 1000);
    const update = await env.DB.prepare(
      "UPDATE provider_commands SET status = ?, result_json = ?, error = ?, completed_at = ?, lease_expires_at = NULL WHERE command_id = ? AND provider_id = ? AND status = 'leased'"
    ).bind(body.status, resultJson, errorText, now, commandId, commandRow.provider_id).run();
    if (!update.meta.changes) return json({ error: "command_state_changed" }, 409);

    let command: { session_id?: unknown; session_action?: unknown };
    try { command = JSON.parse((await env.DB.prepare("SELECT command_json FROM provider_commands WHERE command_id = ?").bind(commandId).first<{ command_json: string }>())?.command_json || "{}") as typeof command; }
    catch { command = {}; }
    if (typeof command.session_id === "string" && (command.session_action === "start" || command.session_action === "stop")) {
      if (command.session_action === "start") {
        await env.DB.prepare(
          "UPDATE sessions SET status = ?, launch_status = ?, error = ?, updated_at = ? WHERE session_id = ? AND command_id = ? AND status = 'provisioning'"
        ).bind(body.status === "succeeded" ? "ready" : "failed", body.status === "succeeded" ? "process_started" : "failed", errorText, now, command.session_id, commandId).run();
      } else {
        await env.DB.prepare(
          "UPDATE sessions SET status = ?, launch_status = ?, error = ?, updated_at = ? WHERE session_id = ? AND command_id = ? AND status = 'stopping'"
        ).bind(body.status === "succeeded" ? "stopped" : "ready", body.status === "succeeded" ? "stopped" : "process_started", errorText, now, command.session_id, commandId).run();
      }
    }
    return json({ command_id: commandId, status: body.status, completed_at: now });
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
