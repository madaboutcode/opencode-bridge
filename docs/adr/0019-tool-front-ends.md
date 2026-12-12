# ADR-0019: One Rust op layer, two thin tool front-ends: a plugin MCP server for Claude, extension-registered tools for OMP

Status: accepted (team-lead, 2026-10-08)
Date: 2026-10-08

## Context
The Claude mod API cannot register model tools; a plugin-manifest MCP server can, has the Claude pid as parent, gets a correct `CLAUDE_CODE_SESSION_ID`, and survives mod reload (F45, F46, verified at process level). OMP loads MCP only from `.omp/mcp.json`, does not auto-connect, and gives the server no session id; extension-registered tools receive the session id and the OMP pid (F47, verified). One extension tool was not offered to the model in a session launched without `--tools` (F47, cause unknown).

## Decision
All operations (`list`, `send`, `status`, `interrupt`, `kill`, `launch`, `options`) are Rust functions in `grid::ops`. Claude exposes them through `agentgrid grid mcp`, listed in the plugin manifest. OMP exposes them as six extension-registered tools that run `agentgrid grid <op> --json`. In both cases the op process binds its caller identity from its parent pid (Claude for MCP, OMP for the CLI child) and that process's OS start time, then checks it against the registry. A caller that cannot bind gets `not registered`.

## Options considered
- MCP for both: OMP needs a manual `/mcp reconnect` and gives no session id.
- Extension tools for both: impossible on Claude (F45).
- Caller identity passed as a model-visible argument: the model could choose another sender (R24).

## Consequences
Easier: one implementation of every op and result shape. Harder: two schema front-ends (MCP tool list, OMP `registerTool` definitions) must describe the same tools; both are generated from one Rust table (`agentgrid grid tools --json`). Known limitation: OMP extension tools may not be offered under some launch flags (F47); verification step recorded in design.md.
