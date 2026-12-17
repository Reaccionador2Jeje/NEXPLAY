# NEXPLAY streaming readiness

## Current contract

The Rust server exposes `GET /api/v1/streaming` as a local host diagnostic. It reports:

- whether the Sunshine executable or Flatpak installation is present;
- whether a process named `sunshine` is visible in Linux `/proc`;
- whether Sunshine's local web service accepts a TCP connection on loopback port 47990;
- whether a graphics device node is visible to the host;
- whether the NVIDIA diagnostic utility is present.

The endpoint never contacts a remote Sunshine web UI, reads Sunshine credentials, or returns a pairing secret. The probe is restricted to loopback and uses a short timeout.

## Readiness semantics

- `unavailable`: one or more local host checks did not pass.
- `host_diagnostics_passed`: Sunshine appears to be running and reachable locally and a GPU device node is visible.

Neither state means a game is playable. The response always reports `video_transport_supported: false` and includes the remaining platform blockers:

- NELRoot GPU/device passthrough is not implemented.
- NELRoot guest network publishing is not implemented.
- NEXPLAY client-to-host video transport is not implemented.

## Security boundary

Keep the Rust host diagnostics endpoint on a trusted local interface. Do not expose Sunshine's administration interface to the public internet, forward its ports broadly, or put Sunshine credentials in NEXPLAY API responses or logs. Remote clients must eventually use an authenticated, short-lived pairing flow and an encrypted media transport; this repository does not implement that flow yet.

## Next engineering milestones

1. Add provider capability negotiation for GPU vendor, encoder availability, and network reachability.
2. Implement and audit NELRoot device/network capabilities before advertising a provider as stream-capable.
3. Define a session-bound, expiring stream ticket with one-time use and explicit revocation.
4. Integrate a real Sunshine-compatible client transport and validate it on a trusted test host.
5. Add Android/desktop decoding, input forwarding, reconnect handling, and end-to-end tests.

Do not mark a session `streaming` or a provider `stream_ready` until the complete media path has been tested end-to-end.
