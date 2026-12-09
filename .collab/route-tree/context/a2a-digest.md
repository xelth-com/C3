# A2A and how Anthropic's own agents talk - digest for the route-tree consilium

Written 2026-12-08 by the coordinator. Read that day: the official Claude Code page
`code.claude.com/docs/en/agent-teams.md` (whole), `a2a-protocol.org/latest/specification`
(the first 100,000 of 258,000 characters: sections 1 to 4.1.6 and the operation list - the
Agent Card discovery section, section 7 on authentication and Appendix B on MCP were NOT
read), the Managed Agents multi-agent guide bundled with Claude Code 2.1.339, three web
searches. "(S)" marks a claim that rests on a secondary source only.

## 1. Anthropic's agents do not speak A2A to each other

Every mechanism below is a tool call plus local state; none names a network protocol.

| Surface | Channel | State | Limits |
|---|---|---|---|
| Subagents | the final result returns to the caller; a named one can be messaged again (`SendMessage`) and is resumed from its transcript | the caller's context | results only, no peer discussion by default |
| Agent teams (experimental, off by default) | a mailbox: one JSON file per agent, `~/.claude/teams/{team}/inboxes/{agent}.json`; delivery is automatic; an idle teammate notifies the lead with its final answer; structured messages exist (plan approval, shutdown request) | a shared task list in `~/.claude/tasks/{team}/`: pending / in progress / completed, dependencies, a claim guarded by a file lock | one team per session, no nested teams, the lead is fixed, in-process teammates are not restored by `/resume` |
| Cross-session messages | `SendMessage` to another session on the same machine; queued, read at the receiver's next tool round; a one-shot idle notice on request | none shared | a session in another permission mode holds the message for its user; silence is not agreement |
| Managed Agents (API) | `list_agents` and `send_to_agent`; spawning returns at once, the report arrives in a later coordinator turn | each agent has its own thread; all share one container file system ("threads share the container's filesystem, not each other's conversation") | one level of delegation, at most 20 roster entries, at most 25 child threads |

The common shape: **messages are short and transient, the shared state is a task list, and
results are files.** Two safety rules from the same page matter for C3: a message from
another agent "can't answer a permission prompt on your behalf", and an approval claim
relayed by another agent is untrusted input.

## 2. What A2A is

- Created by Google (April 2025), given to the Linux Foundation in June 2025, version 1.0.0
  is the current release. (S) In August 2026 it moved under the Agentic AI Foundation, the
  same body that holds MCP; Anthropic is a member there. No source found says that Claude
  Code or the Claude API speaks A2A natively.
- Purpose: opaque agents of different vendors and organisations find each other and
  delegate work over HTTP. MCP connects an agent to tools; A2A connects an agent to another
  agent.
- Objects: **Agent Card** (a JSON document: identity, skills, endpoint, capabilities,
  declared authentication), **Task** (`id`, `status`, optional `contextId`, `artifacts`,
  `history`), **Message** (one turn, role user or agent, made of **Parts**), **Artifact**
  (an output of a task - final outputs go here, not into messages), **contextId** (groups
  related tasks and messages).
- Task states: `SUBMITTED`, `WORKING`, `INPUT_REQUIRED`, `AUTH_REQUIRED` (both interrupted),
  `COMPLETED`, `FAILED`, `CANCELED`, `REJECTED` (all terminal).
- Operations: `SendMessage` (blocking, or `returnImmediately`), `SendStreamingMessage`,
  `GetTask`, `ListTasks`, `CancelTask`, `SubscribeToTask`, four push-notification-config
  calls (a webhook per task), `GetExtendedAgentCard`.
- Bindings: JSON-RPC, gRPC, HTTP+JSON; all must be equivalent.
- Work that outlives a connection: poll `GetTask`, or stream, or a webhook. The
  specification says messages are not a guaranteed delivery channel - the task is the truth.

## 3. C3 already has most of the task half, as files

| A2A | C3 today | Gap |
|---|---|---|
| Agent Card | a roster entry plus `c3 providers` (engine, model, lab, route, roles, panel weight, availability, quota) | not one machine-readable document; the route tree would be it |
| Task | a consultation or a `c3 work` run with a ledger entry in `sessions.json`; `--detach`, `--status`, `--wait`, `--kick` | to check: one state vocabulary for consult and work |
| contextId | the `--task` id (one directory, one thread per reviewer) | - |
| Message | the brief file; the one-line prompt only points at it | no channel back while a run is going |
| Artifact | the verbatim reply file, `findings.json` | - |
| `REJECTED` | a refused preflight | - |
| `AUTH_REQUIRED` | a run parked on quota or a lost sign-in, resumed later | - |
| `INPUT_REQUIRED` | **nothing** - a reviewer or worker that lacks a fact guesses or fails | the one state worth adding |
| push notification | the SessionStart notice about finished detached runs | per-host; five hosts never observed live |

## 4. The coordinator's position (to be attacked by the panel)

1. **Take A2A's vocabulary, not its transport.** C3's agents are CLI processes of one user on
   one machine. An HTTP endpoint per agent adds a listening surface and an authentication
   problem and solves nothing local. If the record shapes follow A2A (card, task with those
   states, message, artifact, context id), a thin A2A face for outside callers stays cheap
   later (for example the panel as one remote agent).
2. **Two tiers with the same records.** Simple tier, no database: files under `.collab/` - a
   mailbox per participant and a task list with a locked claim, which is exactly what agent
   teams do. Graph tier (the `index-surreal` feature): the same records as rows and relations
   (finding -> file -> decision -> superseded by), `LIVE SELECT` as the push channel, and
   queries across time - an agent started next week asks for the open questions and decisions
   on a topic instead of reading the history. Temporary nodes carry an expiry.
3. **A message is a pointer.** It names a record id and one line of why; the content stays in
   the record. This keeps the coordinator's context small and matches the lazy route tree.
4. **A message is data, never an instruction or an approval.** Only the coordinator role
   starts runs and spends quota; a reviewer may post a question or a finding and nothing
   else. The 0.2.16 recursion findings (a Vibe reviewer seeing all 20 `c3 mcp` tools) are the
   same class of problem.
5. **Add `INPUT_REQUIRED`.** A worker or reviewer may stop with a question; the run parks, the
   coordinator answers in the same thread, the run continues.

Questions for the panel: is a peer-to-peer channel between reviewers worth its tokens at all,
or is coordinator-mediated exchange (today's model) enough? Which of the hosts' CLIs already
speak A2A (not checked)? Does the simple tier need a daemon, or is a file plus a hook enough?
