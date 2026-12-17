# NEXPLAY Node Agent

The outbound-only Rust agent for NEXPLAY Incus hosts.

## Install

From the cloned repository:

```sh
cargo install --path agent
```

From crates.io after publication:

```sh
cargo install nexplay-agent
```

The executable is `nexplay-agent`.

## Configure

Set `NEXPLAY_GATEWAY_URL`, `NEXPLAY_AGENT_ID` and `NEXPLAY_AGENT_TOKEN`. Configure `NEXPLAY_INCUS_IMAGE` and optionally `NEXPLAY_INCUS_PROFILE` on the host. See the repository README for the full protocol and security model.

The production Cloudflare Worker/D1 gateway is not implemented yet, so a published agent binary alone does not provide remote node management.

## License

BSD-3-Clause. See the repository LICENSE file.
