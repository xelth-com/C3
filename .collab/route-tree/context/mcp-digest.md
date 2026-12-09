# MCP digest (research date 2026-12-08)

P = primary source, S = secondary. All URLs fetched on 2026-12-08.

## 1. What "the new MCP" is

- It is the spec revision **2026-07-28**, published 2026-07-28. The official post never calls it "MCP 2.0"; it says "the next version of the specification". (P) https://blog.modelcontextprotocol.io/posts/2026-07-28/
- "MCP 2.0" is a community/blogger label. Likely source: SDK major versions (Python `mcp` 2.x, TypeScript SDK 2.0, C# v2.0). (S) https://py.sdk.modelcontextprotocol.io/whats-new/index.md (P, SDK docs); https://devblogs.microsoft.com/dotnet/announcing-v20-of-the-official-mcp-csharp-sdk/ (S)
- Claude's own post: "MCP moves from a bidirectional stateful protocol to a request/response model." Support "rolling out across Claude products soon". (P, vendor) https://claude.com/blog/bringing-mcp-2026-07-28-to-claude (2026-07-28)
- The operator's phrase ("protocol controlled by programming, context not cluttered") does NOT describe this revision. It matches **code execution with MCP / code mode** (section 3b), a client pattern, not a protocol change.

## 2. Revision 2026-07-28: changes (all P: https://modelcontextprotocol.io/specification/2026-07-28/changelog)

- Protocol-level sessions and `Mcp-Session-Id` removed (SEP-2567). Cross-call state = server-minted handles passed as ordinary tool arguments.
- `initialize`/`notifications/initialized` removed (SEP-2575). Every request carries `_meta` `io.modelcontextprotocol/protocolVersion` and `.../clientCapabilities`; clients SHOULD send `clientInfo`.
- New mandatory RPC `server/discover` (versions, capabilities, identity, optional `instructions`). Optional for clients to call. Version mismatch returns `UnsupportedProtocolVersionError` (code -32022).
- `ping`, `logging/setLevel`, `roots/list_changed` removed. `resources/subscribe` and the HTTP GET stream replaced by `subscriptions/listen`.
- Server-to-client requests (sampling, elicitation, roots) replaced by Multi Round-Trip Requests: result `resultType: "input_required"`, client retries. Every result now has required `resultType`.
- Tasks moved to extension `io.modelcontextprotocol/tasks` (Beta). MCP Apps (Stable), OAuth Client Credentials (Stable), Enterprise-Managed Authorization (Stable) are official extensions; Skills over MCP is Beta. (P) https://modelcontextprotocol.io/extensions/overview.md
- Auth: RFC 9207 `iss` validation, credentials bound to issuer; Dynamic Client Registration deprecated in favour of Client ID Metadata Documents.
- Lists: `tools/list`, `prompts/list`, `resources/list`, `resources/read`, `server/discover` results require `ttlMs` and `cacheScope`; servers SHOULD return tools in deterministic order (also helps LLM prompt-cache hits).
- `inputSchema`/`outputSchema` may use any JSON Schema 2020-12 keywords; `structuredContent` may be any JSON value.
- HTTP: `Mcp-Method`/`Mcp-Name` headers required; SSE resumability removed.
- Deprecated (min. 12-month window under the lifecycle policy, SEP-2596): Roots, Sampling, Logging, HTTP+SSE transport, DCR. (P) https://modelcontextprotocol.io/community/feature-lifecycle.md
- Next spec release targeted 2027-03-30. (P) https://modelcontextprotocol.io/development/roadmap.md (updated 2026-11-16)

### stdio specifics and compatibility (P) https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio.md and .../basic/versioning.md

- Framing unchanged: newline-delimited JSON-RPC on stdin/stdout, logs to stderr. Server MUST NOT write JSON-RPC requests to stdout (server-to-client asks go via `input_required`). Server SHOULD exit on stdin EOF. If the process dies the client restarts it and retries.
- Backward-compat on stdio: a dual-era client sends `server/discover` first. A `DiscoverResult` or a modern error (e.g. UnsupportedProtocolVersion) = modern server. Any other error or a timeout = legacy, so it falls back to `initialize`.
- Matrix: Modern client + legacy server FAILS; legacy client + modern-only server FAILS; any client + dual-era server works. A dual-era server picks behaviour by how the client opens (per-request `_meta` vs `initialize`).
- **Deadline for old revisions: not found.** No date forces servers off 2025-11-25. Spec says a server "MAY implement both". The 12-month window applies to deprecated features (Roots/Sampling/Logging), not to the `initialize` handshake.
- Minimum for a stdio server to stay compatible with modern clients: implement `server/discover`, read version/capabilities from per-request `_meta`, add `resultType` to results, stop relying on initialize state and server-initiated requests. To keep old clients: keep the `initialize` path too. Python SDK 2.x "serves both revisions at once" with no configuration. (P, SDK docs) https://py.sdk.modelcontextprotocol.io/whats-new/index.md

## 3. Context-window mechanisms

### Protocol level (2026-07-28)
- `tools/list` supports cursor pagination (page size server-chosen) and `listChanged` via `subscriptions/listen`. (P) https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/pagination.md
- `server/discover` carries optional `instructions`: "natural-language guidance for LLMs on how to use this server effectively". (P) https://modelcontextprotocol.io/specification/2026-07-28/server/discover.md
- **No tool search, namespaces, groups, or deferred schemas in the core spec or any stable extension.** Tool names: only SHOULD-level format (1-128 chars; dot allowed, e.g. `admin.tools.list`). (P) .../server/tools.md
- Skills over MCP (`io.modelcontextprotocol/skills`, SEP-2640 Final, extension Beta): `skills/list` returns name+description only; `SKILL.md` and files are read on demand via `resources/read`; hosts MUST NOT prefetch. This is the only official progressive-disclosure mechanism; host support still being implemented. (P) https://modelcontextprotocol.io/extensions/skills/overview.md
- Work in progress: Progressive Disclosure WG (renamed 2026-09-21, "Active Exploration"; strategies "grouping, tool-search, code-mode"; explicitly "rather than picking a single canonical pattern early"). Roadmap lists "progressive discovery" with "an experimental server-side discovery mechanism" for the next cycle. (P) https://modelcontextprotocol.io/community/working-groups/progressive-disclosure.md ; roadmap above. Experimental repos include `experimental-ext-variants`, `-interceptors`. (P) extensions overview.

### Client side
(a) Tool search / deferred loading
- Claude API: `defer_loading: true` on tools; regex or BM25 search tool; for MCP connector set it on `mcp_toolset` `default_config`. Up to 5 results per search by default, 10,000 deferred tools max. Guidance: keep 3-5 core tools non-deferred, "Use consistent namespacing in tool names", add keywords to descriptions, system-prompt a list of categories. (P) https://platform.claude.com/docs/en/agents-and-tools/tool-use/tool-search-tool ; https://www.anthropic.com/engineering/advanced-tool-use (2025-11-24)
- Claude Code: default ON, all MCP tools deferred; at session start "Only tool names and server instructions load". `ENABLE_TOOL_SEARCH=auto[:N]` defers only above N% (default 10%) of context. Server author levers: server instructions ("when Claude should search for your tools"), per-tool `_meta["anthropic/alwaysLoad"]`. Truncation: instructions and upfront descriptions 4,096 chars; descriptions of deferred tools 16,384 chars (was 2,048 before v2.1.296). Output: >50,000 chars saved to file unless `_meta["anthropic/maxResultSizeChars"]` (ceiling 500,000); `MAX_MCP_OUTPUT_TOKENS`. No fixed per-server tool cap. (P) https://code.claude.com/docs/en/mcp
(b) Code execution with MCP / programmatic tool calling
- Anthropic engineering: present MCP servers "as code APIs rather than direct tool calls"; one file per tool under `./servers/<name>/`; agent reads only needed files; intermediate data stays in the sandbox; example 150,000 to 2,000 tokens; needs "a secure execution environment" with sandboxing and monitoring. (P) https://www.anthropic.com/engineering/code-execution-with-mcp (2025-11-04)
- Claude API programmatic tool calling: tool needs `allowed_callers`; code runs in Anthropic's container; tools appear as async Python functions returning a string; tool results from programmatic calls are not counted as tokens. **Tools from the MCP connector cannot be called programmatically.** Guidance: "document the format (JSON structure and field types)" and "Return structured data". The page does not mention MCP `outputSchema`. (P) https://platform.claude.com/docs/en/agents-and-tools/tool-use/programmatic-tool-calling
(c) Other official
- Anthropic "Writing effective tools": consolidate tools, prefer `search_*` over `list_*`, namespace by prefix, `response_format` concise/detailed, Claude Code caps responses at 25,000 tokens (2025-09-11 figure; Claude Code docs now say 50,000 chars). (P) https://www.anthropic.com/engineering/writing-tools-for-agents

## 4. Support matrix (documented only)

| Client | MCP rev | Tool search / deferred | Code mode | Limits | Source (P) |
|---|---|---|---|---|---|
| Claude Code | 2026-07-28 via "v2 runtime" (TS SDK 2.0), probes HTTP/stdio, falls back to classic; `MCP_PROTOCOL_NEGOTIATION=legacy` | Yes, default ON | not found | 4,096 / 16,384 chars; 50k-char output | code.claude.com/docs/en/mcp |
| Codex CLI | not found | Per-surface `direct`/`deferred`/`code_mode` exist (`omit_tools_from`, PR merged 2026-08-03); the CLI docs page shows no tool-search setting; a blog says default since v0.142.2 (S, unverified) | code_mode exists (PR) | per-tool output token budget | github.com/openai/codex/pull/36781 ; learn.chatgpt.com/docs/extend/mcp.md |
| Gemini CLI | links 2025-06-18 | not found | not found | tool names >63 chars truncated | raw.githubusercontent.com/google-gemini/gemini-cli/main/docs/tools/mcp-server.md |
| Kimi Code | not found | Yes: `select_tools`; docs say on by default, per-server `deferred`; model needs `dynamically_loaded_tools` (an earlier snippet said experimental flag - conflict) | not found | not found | kimi.com/code/docs/en/kimi-code-cli/customization/mcp |
| Qwen Code | links 2025-06-18; stdio `auto` = `server/discover` probe, default `legacy` | not found | not found | name 63 chars | qwenlm.github.io/qwen-code-docs/en/developers/tools/mcp-server/ |
| Grok (Grok Build/CLI) | not stated | Yes: built-in `search_tool` + `use_tool`, catalog key `server__tool` | not found | key 256 chars; result 20,000 bytes | github.com/xai-org/grok-build ... 07-mcp-servers.md |
| Mistral Vibe | not stated | not found | not found | `enabled_tools`/`disabled_tools` filters | docs.mistral.ai/vibe/code/cli/mcp-servers |
| MiniMax Code | not stated | "search for relevant tools on demand" when many are configured; no threshold or setting | not found | not found | code.minimax.io/docs/code/agents/mcp.md |
| Z Code | not found | not found | not found | not found | no official page found |
| OpenCode | probes 2026-07-28 by default, setting `protocol` auto/legacy/2026-07-28 | not found | Code Mode default ON (`codemode:false` to disable); tools exposed as `tools.<server>.<tool>(...)`; where it runs and schema needs not documented | "MCP tools consume model context" | opencode.ai/docs/mcp-servers |

## 5. Guidance for a server with 10-15 tools (quotes <= 40 words)

- Tool search is client-side, so the server cannot force lazy loading. Levers: clear names/descriptions, server `instructions`, `anthropic/alwaysLoad`.
- Claude API: use tool search "when you have 10 or more tools" or definitions exceed 10k tokens; below ~10 tools standard loading "is a better fit". (P, tool-search-tool page)
- Claude Code: "Server instructions help Claude understand when to search for your tools" - state task categories, when to search, key capabilities. "put critical details near the start". (P, Claude Code MCP page)
- Anthropic: "Namespacing (grouping related tools under common prefixes) can help delineate boundaries between lots of tools." (P, writing-tools)
- For code-execution consumers: "document the format (JSON structure and field types)". (P, PTC page) The spec's own text: output schemas give "type information for better integration with programming languages". (P, tools.md)
- Router-tool pattern (few entry tools + describe/search step): Grok's built-in `search_tool`/`use_tool` and Anthropic's `search_tools` with detail levels (name / name+description / full schema) are client or harness patterns; no source recommends a server-side router as the primary approach. The MCP WG calls any canonical pattern premature.

## Conflicts and unknowns

- Kimi: one search snippet said deferral needs an experimental flag; the fetched official page says on by default. Treat the fetched page as current; verify on the installed version.
- Codex: tool-search default is only from a blog (S); the official MCP page has no tool-search switch. The Codex PR shows `deferred` and `code_mode` surfaces exist.
- Claude Code's "MCP client runtimes" text doesn't mention `server/discover` by name; the spec requires it for stdio probing. Claude Code's v2 runtime default rollout depends on version/flags (v2.1.232+ with flags; v2.1.274+ otherwise).
- MCP client-matrix page (modelcontextprotocol.io/extensions/client-matrix.md) lost its check marks in conversion; not used.
- Response caps differ: 25,000 tokens (2025 post) vs 50,000 characters (current Claude Code docs).
- Not found: any hard date forcing stdio servers off the `initialize` handshake; Gemini/Mistral/MiniMax/Z Code revision support; Z Code docs; whether OpenCode Code Mode needs `outputSchema`.
