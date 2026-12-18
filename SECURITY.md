# Security

## Threat model

ForgeServe receives untrusted HTTP input and starts user-selected, verified inference-engine binaries. It may expose a local API to tools and, only after explicit opt-in, to a local network.

## Controls

- Bind to localhost by default.
- Require a cryptographically generated API key for protected endpoints.
- Redact credentials and prompt bodies from normal logs.
- Enforce request-size, timeout, queue, concurrency, and rate limits.
- Validate all paths, model identifiers, quantization names, and process arguments.
- Do not provide shell, file, arbitrary tool, or remote-client execution through the inference API.
- Verify downloadable artifacts before use and retain interrupted downloads as distinct partial state.
- Stop child processes gracefully and report unexpected exits without exposing secrets.

LAN and remote exposure require a future explicit configuration flow and documentation of the transport and network controls in use.
