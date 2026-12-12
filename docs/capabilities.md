# Capability doc — mesmer

- **Server:** mesmer 0.2.0 (`io.github.NTRanch/mesmer`)
- **Implementation:** rmcp (=3.8.0, fleet pin in `Cargo.toml`)
- **Protocol era:** 2026-07-28
- **Transport:** stdio (deployment: systemd user socket activation, `mesmer.socket` → `mesmer@.service`, per the agent card)
- **Surface of record:**
  - The installed server at `/opt/mesmer/bin/mesmer` (specs at `/opt/mesmer/specs/`, generated from the Apps build)
  - This repo's source at `main` tip `5f1af47` — local `main`, `origin/main`, and the Apps branch tip are the same commit, so the installed surface is reproducible from `main`; no divergence
  - Probe date: 2026-12-11, live probe (basis stated per claim below)
- **Evidence rule:** every claim below traces to a live probe of the installed server (2026-12-11) or to source in this tree — file named where it matters.
- **Scope:** this doc is descriptive and prescriptive only; it changes no code. Adult-content project data is treated as shape evidence only throughout.

---

## Format spec — the fixed section set for every fleet capability doc

- Every fleet MCP server carries one capability doc in its repo's docs, following this exact section set, in this order:
  - **0. Header**
    - Server name, version, registry name, implementation, protocol era, transport
    - The surface of record (installed binary / card / specs) and the date of the probe the doc rests on
    - Example:
    ```markdown
    # Capability doc — mesmer

    - **Server:** mesmer 0.2.0 (`io.github.NTRanch/mesmer`)
    - **Implementation:** rmcp
    - **Protocol era:** 2026-07-28
    - **Transport:** stdio
    - **Surface of record:** the installed server at `/opt/mesmer/bin/mesmer` (probe date 2026-12-11)
    ```
  - **1. Instructions**
    - The server's `instructions` string, drafted to the surveyed pattern (see the fleet instructions survey)
    - First line ≤ 250 chars carrying the key rule (some clients show only the first 250 chars of a deferred server's first line)
    - Call rules paired with skip rules
    - Failure behaviour stated
    - Total ≤ 2,048 chars (the known client truncation ceiling)
    - The doc prints the string verbatim and its two counts
    - Example (excerpt — the string as entered, first and last lines shown):
    ```json
    "instructions": "Mesmer is consent-gated and fail-closed: no delivery without a consent profile and an active session — envelope_check first, and a MESMER refusal is the gate working, never an error to route around.\n…\nRead every refusal by its MESMER-* name and stop. Never invent a profile_id, session_handle, or pack_id: handles come only from consent_profile_create, session_open, or playlist_start, and pack ids only from theme_pack_show."
    ```
  - **2. Capability declarations**
    - Field by field, alphabetical (completions, experimental, extensions, logging, prompts, resources, tools)
    - Current declaration (from a live discover/probe or the code)
    - Recommended declaration
    - The behaviour that backs it — or why it stays undeclared
    - No recommended declaration without the behaviour that backs it
    - Example (one field, entered as mesmer enters it):
    ```json
    "resources": {}
    ```
    - Example (the field's doc entry):
    ```markdown
    - **Current:** declared `{}`
    - **Recommended:** keep `{}`
    - **Why:** `resources/list` returns exactly one resource and `resources/read` renders it from live state; no `subscribe` (no update notifications exist) and no `listChanged` (the list is static per build).
    ```
  - **3. Per-tool annotations**
    - A table over *every* tool from a live `tools/list`
    - The four hints (readOnly, destructive, idempotent, openWorld)
    - Current value (or "unset → spec default") and recommended value
    - Each justified by what the tool does in code
    - The meaning of each hint, with its spec citation
    - Example (one tool's row, and the profile it comes from):
    ```markdown
    | canon_show | T | F | T | F | The closed effect taxonomy; pure read over compiled-in canon. |
    ```
    ```json
    "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
    ```
  - **4. Completions candidates**
    - Which prompt arguments / resource-template variables should complete, and from which server-held set
    - If no surface exists where completions apply, the doc says so plainly, with the evidence
    - Example (the exchange a candidate would serve):
    ```json
    → { "method": "completion/complete",
        "params": {
          "ref": { "type": "ref/prompt", "name": "recall" },
          "argument": { "name": "note", "value": "dec" } } }

    ← { "result": { "completion": {
          "values": ["decisions.md", "december-walk.md"],
          "total": 2, "hasMore": false } } }
    ```
    - Example (the no-surface verdict, as mesmer's doc states it):
    ```markdown
    - **Verdict: none.** Live probes return `-32601` for `prompts/list` and for `resources/templates/list`, and the single resource is a fixed URI with no template variables — there is no argument surface a `completion/complete` handler could serve.
    ```
  - **5. Structured-output candidates**
    - Which tools should declare `outputSchema` and return `structuredContent` (schema shape sketched for the top candidates)
    - Which stay text, and why
    - Example (one candidate's declaration):
    ```json
    "outputSchema": { "type": "object", "properties": { "session_handle": { "type": "string" }, "profile_id": { "type": "string" } }, "required": ["session_handle", "profile_id"] }
    ```
  - **6. Gaps summary**
    - The delta between current and recommended, ordered by value
    - The implementation backlog this doc creates
    - Example (one gap entry):
    ```markdown
    - **1. No `instructions`.**
      - The highest-leverage gap: every client session currently meets mesmer as a bare tool list, and its non-negotiable consent rules are exactly what the field exists to carry.
      - Fix: set the §1 string in `get_info`. One string, no surface change.
    ```

---

## 1. Instructions

- **Current state: none.**
  - A live `server/discover` against the installed server returns `supportedVersions`, `capabilities`, and `_meta` carrying `io.modelcontextprotocol/serverInfo` — no `instructions`.
  - In source, `get_info` (`src/server.rs`, `impl ServerHandler for MesmerServer`) sets protocol version, capabilities, extensions, and server info only; no instructions are set anywhere in the tree.
- **Counts:** 1,561 chars total; first line 198 chars.
- **Cite:** [MCP schema — `instructions` on the discover/initialize result](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter:**

```json
"instructions": "Mesmer is consent-gated and fail-closed: no delivery without a consent profile and an active session — envelope_check first, and a MESMER refusal is the gate working, never an error to route around.\nMesmer is the subliminal/hypno authoring server for torogao: a closed 11-class effect taxonomy (canon_show), two production theme packs, server-owned consent sessions, and disclose-before-deliver on every payload.\nStart from canon_show and theme_pack_show (summaries only — pack lines never show there). Create consent only with consent_profile_create (adult_attested=true, alert state; grants are separate and default off), or open a session on an existing profile with session_open.\nJudge before you deliver: envelope_check against the active session, then theme_pack_deliver or composite_deliver inside that session only. Close with session_close; playlist runs advance on session_close and halt on a refused entry.\nIf there is no consent profile, the request is outside the profile's classes, ceiling, or grants, or the task is not hypno authoring for torogao, do not call mesmer's delivery tools at all.\nWidening a profile is refused while its session is active (MESMER-WIDEN-IN-SESSION); narrowing and consent_revoke are allowed from any state — revocation is total: profile, sessions, runs, and playlists are deleted and recorded.\nRead every refusal by its MESMER-* name and stop. Never invent a profile_id, session_handle, or pack_id: handles come only from consent_profile_create, session_open, or playlist_start, and pack ids only from theme_pack_show."
```

- **Drafting notes** — corrections against the brief's working premises, each forced by the live surface:
  - There is no `mesmer_context` tool. A live `tools/call` for it answers `-32602` with `unknown tool: mesmer_context` (`src/server.rs` dispatch). The context tool on the real surface is `canon_show`, and the string above names it.
  - The Apps-census premise that this crate has no `get_info` override and answers discover through a bespoke stub reporting protocol version 2025-03-26 is **not confirmed** — see the correction in §6, item 2's companion note and the era posture in §2. The string above describes the installed server as probed.

## 2. Capability declarations

- **Era posture, plainly:** the installed server is era-correct on discover.
  - Live `server/discover` returns `supportedVersions: ["2026-07-28"]` and `_meta` carrying `io.modelcontextprotocol/serverInfo` (`mesmer`, `0.2.0`).
  - In source, `get_info` (`src/server.rs`) pins `ProtocolVersion::V_2026_07_28` and `supported_protocol_versions` returns only that version.
  - An `initialize` frame (any version) is refused at the stdio front door by the era guard (`src/guard.rs`) with `-32022`, `data: {"requested": "2025-03-26", "supported": ["2026-07-28"]}` for the legacy version probed — the connection and the process stay up.
- **Source:** the live `server/discover` result (installed server, 2026-12-11).
- **Current declarations, as returned:**

```json
"capabilities": {
  "extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } },
  "resources": {},
  "tools": {}
}
```

- **Net:**
  - The declared set is already honest.
  - The capability-class gaps are not in this object: the missing `instructions` (§1), and the guard-level `-32601` answers to `prompts/list` and `resources/templates/list` (§6, item 2), which no declaration change fixes.

### completions

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - No surface exists for completions to attach to: live `prompts/list` and `resources/templates/list` both answer `-32601` (see §4), and there are no prompt arguments or template variables.
  - Declaring it would promise a handler with nothing to complete.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (only if a surface existed — mesmer enters nothing):

```json
"completions": {}
```

### experimental

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server offers no experimental, non-standard capability.
  - Everything it does is in the era's core surface or the one declared extension.
- **Cite:** [MCP schema — `experimental` capability map](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter** (mesmer enters nothing):

```json
"experimental": {}
```

### extensions

- **Current:** `io.modelcontextprotocol/ui` with `mimeTypes: ["text/html;profile=mcp-app"]`
- **Recommended:** keep, unchanged
- **Why:**
  - Backed in code: `src/app.rs` serves the canon/session board as the `ui://mesmer/canon-session-board` resource (`BOARD_URI`, `extension_settings()`).
  - `canon_show`'s tool definition carries the `_meta.ui.resourceUri` link — verified live in `tools/list`.
  - Verified live: the resource is in `resources/list` and `resources/read` renders it from live state, with pack payloads stripped by design (the board is state only; lines move only through the gated deliver tools).
- **Cite:** [MCP — Extensions overview](https://modelcontextprotocol.io/extensions/overview)
- **What you enter:**

```json
"extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } }
```

### logging

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server emits no `notifications/message`; startup failures go to stderr (`src/main.rs`).
  - Logging is also deprecated in the 2026-07-28 era.
  - Nothing to declare.
- **Cite:** [MCP — Logging](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/logging)
- **What you enter** (mesmer enters nothing):

```json
"logging": {}
```

### prompts

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server defines no prompts.
  - Its guidance to callers belongs in `instructions` (§1), not in prompt templates it does not have.
  - Separate defect, recorded in §6 item 2: a live `prompts/list` does not reach a handler at all — the era guard (`src/guard.rs`) forwards only `server/discover`, `ping`, `tools/list`, `tools/call`, `resources/list`, and shape-validated `resources/read`, and answers everything else itself with `-32601` `method not found`.
- **Cite:** [MCP — Prompts](https://modelcontextprotocol.io/specification/2026-07-28/server/prompts)
- **What you enter** (mesmer enters nothing):

```json
"prompts": { "listChanged": false }
```

### resources

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: `list_resources` (`src/server.rs`) returns exactly one resource (the Apps board) and `read_resource` renders it from live state; any other URI is a typed refusal (`invalid_params`, `unknown resource: …`).
  - No `subscribe` — no resource-update notifications exist.
  - No `listChanged` — the list is one static entry per build; both flags correctly absent.
- **Cite:** [MCP — Resources](https://modelcontextprotocol.io/specification/2026-07-28/server/resources)
- **What you enter:**

```json
"resources": {}
```

### tools

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: 15 tools served from compiled-in definitions (`tool_specs()` / `tool_definitions()` in `src/server.rs`; `TOOL_NAMES` in `src/tools.rs`).
  - The live `tools/list` matches the agent card's 15-tool list exactly.
  - No `listChanged` — the tool list cannot change within a build, so the flag's absence is accurate.
- **Cite:** [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter:**

```json
"tools": {}
```

## 3. Per-tool annotations

- **Source:** live `tools/list` against the installed server — **15 tools**, and every one carries all four hints explicitly.
- **In source:** `tool_specs()` in `src/server.rs` carries a `(readOnly, destructive, idempotent)` triple per tool, and `tool_definitions()` builds annotations with `openWorldHint: false` for all:
  - `READ` = readOnly T / destructive F / idempotent T
  - The generic write triple = F / F / F
  - `consent_revoke` alone = F / T / T
- **Defaults:** "spec default" never applies, because nothing is unset.
- **Cite:** [MCP — Tools (annotations)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter — the read profile:**

```json
"annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
```

- **What you enter — the write profile:**

```json
"annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false }
```

- **What you enter — the destructive-write profile** (only `consent_revoke` carries it):

```json
"annotations": { "readOnlyHint": false, "destructiveHint": true, "idempotentHint": true, "openWorldHint": false }
```

- **What each hint means** (spec wording, [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)):
  - **`readOnlyHint`** — if true, the tool does not modify its environment.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`destructiveHint`** — if true, the tool may perform destructive updates to its environment; if false, the tool performs only additive updates.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`idempotentHint`** — if true, calling the tool repeatedly with the same arguments will have no additional effect on its environment.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`openWorldHint`** — if true, the tool may interact with an "open world" of external entities; if false, the tool's domain of interaction is closed.
    - The schema's own example: the world of a web search tool is open, whereas that of a memory tool is not.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **Standing caveat (the schema's own note):** all annotation properties are *hints* — they are not guaranteed to faithfully describe tool behaviour, and clients should never make tool-use decisions based on annotations received from untrusted servers.
    - Cite: [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

### Reads

- **Verdict:** the current profile is correct for all five; no change recommended.
- **Why:** each is a pure read over server-held state with no side effects — verified in the handlers in `src/tools.rs`, not just in the descriptions. `envelope_check` in particular only *judges*: it reads the profile and the session's delivery count, appends no disclosure record, and consumes no cadence.

| Tool | readOnly | destructive | idempotent | openWorld | Justification (from the tool definitions and handlers) |
|---|---|---|---|---|---|
| consent_profile_get | T | F | T | F | One stored profile and its derived envelope, by id. |
| envelope_check | T | F | T | F | Previews a typed request against an active session via `gate::decide_delivery`; judges only — no disclosure write, no cadence consumed. |
| canon_show | T | F | T | F | The closed 11-class effect taxonomy with grades, bounds, grants, and encoding parameters, from compiled-in canon; also the Apps board's backing tool (the `_meta.ui` link is not an annotation concern). |
| theme_pack_show | T | F | T | F | Pack summaries, affirmation-set metadata, and disclosure specs; pack lines are never shown here by design. |
| playlist_show | T | F | T | F | One stored playlist plus its run state (position and phase) when a run is active. |

### Writes

- **Verdict:** the current profiles are correct for all ten; no change recommended.
- **The one profile worth arguing, argued:**
  - `consent_profile_amend` overwrites the stored profile with an amended candidate — but the amendment is a revisioned, disclosure-logged patch derived from the current profile, not a wholesale replacement or a deletion, so destructive F stands.
  - Its idempotent F is load-bearing: a repeat amend bumps the revision and appends a second disclosure record, so a blind retry is not the same call.
  - `consent_revoke`'s idempotent T is verified in code (`revoke` in `src/tools.rs`): a repeat call on a gone profile returns `{"revoked": false, …}` with no disclosure appended and no additional effect — it converges, unlike a named-refusal repeat.

| Tool | readOnly | destructive | idempotent | openWorld | Justification |
|---|---|---|---|---|---|
| consent_profile_create | F | F | F | F | Creates a profile and opens a session; additive, and a duplicate id is refused by name (`MESMER-PROFILE-EXISTS`), so not idempotent. |
| consent_profile_amend | F | F | F | F | Revisioned, disclosed patch to a profile (narrowing always; widening refused in-session). Not idempotent — see the argument above. |
| consent_revoke | F | **T** | **T** | F | Deletes the profile, closes all its sessions, kills its runs, and deletes its playlists in one act — the clearest destructive write on the surface. Idempotent T — a repeat converges to `revoked: false` with no further effect. |
| theme_pack_deliver | F | F | F | F | Judged delivery inside a session: writes the full payload to the disclosure log before returning it and consumes one unit of session cadence — a repeat is a second delivery, so not idempotent; nothing is deleted, so not destructive. |
| engagement_respond | F | F | F | F | Records listener fields on the session in the disclosure log and may issue the conditional replay trigger; an exact replay inside the session is refused as a duplicate. |
| session_open | F | F | F | F | Opens one more concurrent session on an existing profile and discloses the opening before returning the handle; each open adds a session, so not idempotent. |
| session_close | F | F | F | F | Ends one session — or, for a run-bound session, advances the playlist run (a refused next entry halts the run). A repeat finds the handle gone and refuses, so not idempotent. |
| playlist_create | F | F | F | F | Authors and stores an immutable playlist, judged against the profile before anything is stored; refused inside a session on the same profile. |
| playlist_start | F | F | F | F | Starts a run (one active run per playlist), discloses it, and opens entry 0's session; a repeat is refused while the run is active. |
| composite_deliver | F | F | F | F | One judged composite delivery (up to four layered packs): one verdict, one disclosure record carrying every layer's payload, one unit of cadence — a repeat is a second delivery. |

- **openWorld F is correct for all 15:** mesmer interacts only with its own canon, consent store, disclosure log, and in-memory sessions, never with an external or open set of entities.

## 4. Completions candidates

- **Verdict: none — plainly, with the evidence.**
- **Why:**
  - Completions attach to prompt arguments and resource-template variables.
  - Live probes of the installed server return `-32601` `method not found` for both `prompts/list` and `resources/templates/list` — the era guard answers them itself and forwards neither (see §6 item 2).
  - The single resource is a fixed URI (`ui://mesmer/canon-session-board`) with no template variables.
  - There is no argument surface a `completion/complete` handler could serve, so the `completions` capability stays undeclared (§2).
- **The near-misses worth recording:**
  - `theme_pack_deliver`'s and `theme_pack_show`'s `pack_id`, and the `profile_id` / `playlist_id` arguments across the surface, are all chosen from server-held sets (the canon's packs; the store's profiles and playlists), which *looks* like a completions candidate.
  - But completions do not apply to tool arguments — only to prompt arguments and resource-template variables.
  - If mesmer ever grows prompts (e.g. a "compose a session" prompt taking a pack argument), that argument becomes the first real candidate, completing from the canon's pack list.
  - Until then: nothing to build.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (the exchange shape, for when a surface exists — mesmer serves none today):

```json
→ { "method": "completion/complete",
    "params": {
      "ref": { "type": "ref/prompt", "name": "recall" },
      "argument": { "name": "note", "value": "dec" } } }

← { "result": { "completion": {
      "values": ["decisions.md", "december-walk.md"],
      "total": 2, "hasMore": false } } }
```

## 5. Structured-output candidates

- **The state, verified live and in source:**
  - **0 of 15 tools declares `outputSchema`**, and **no tool returns `structuredContent`**.
  - Every handler in `src/tools.rs` returns a structured `serde_json::Value`; the generic `render()` wrapper in `src/server.rs` flattens it to a single text block (`CallToolResult::success(vec![ContentBlock::text(value.to_string())])`).
  - Verified live: a `canon_show` call returns `content` text only, with no `structuredContent` key.
  - Failures stay `isError` results carrying the typed payload `{"error": {"code", "message"}}` as text — by design, and correctly so.
- **Recommendation:** declare `outputSchema` and set `structuredContent` in `render()` — the payload discipline already exists; only the last-step flattening and the declarations are missing.
- **Cite:** [MCP — Tools (`outputSchema` / `structuredContent`)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

- **Candidate 1 — canon_show** (the context call every authoring session starts from)
  - Shape per `canon_show()` in `src/tools.rs`, observed live.
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "taxonomy_version": { "type": "string" }, "closed": { "type": "boolean" }, "cadence_cap_per_session": { "type": "integer" }, "intensity_scale": { "type": "array", "items": { "type": "integer" } }, "classes": { "type": "array", "items": { "type": "object", "properties": { "id": { "type": "string" }, "label": { "type": "string" }, "grade": { "type": "string" }, "max_intensity": { "type": "integer" }, "scope": { "type": "string" }, "requires_grant": {}, "techniques": { "type": "array", "items": { "type": "string" } } } } }, "grants": { "type": "array", "items": { "type": "string" } } }, "required": ["taxonomy_version", "closed", "classes"] }
```

- **Candidate 2 — consent_profile_create / session_open / playlist_start** (the session-handle receipts; the handle is the caller's only grip on the session)
  - Shapes per the handlers' return values in `src/tools.rs`.
  - **What you enter** (the `session_open` form; create adds `consent_statement`, `profile`, and `envelope`, start adds `run` and `entry`):

```json
"outputSchema": { "type": "object", "properties": { "session_handle": { "type": "string" }, "profile_id": { "type": "string" }, "consent_statement": { "type": "string" } }, "required": ["session_handle", "profile_id"] }
```

- **Candidate 3 — envelope_check** (the pre-flight verdict callers branch on)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "decision": { "type": "object" }, "judged_at_unix_s": { "type": "integer" } }, "required": ["decision", "judged_at_unix_s"] }
```

- **Candidate 4 — theme_pack_deliver / composite_deliver** (the payload is the product; clients render it as data, not prose)
  - The payload shape is the pack/composite payload built in `src/tools.rs` (`theme_pack_payload`, the composite payload) — to be pinned field-by-field at implementation time.
  - **What you enter** (envelope sketch):

```json
"outputSchema": { "type": "object", "properties": { "pack_id": { "type": "string" }, "payload": { "type": "object" } }, "required": ["payload"] }
```

- **Candidate 5 — consent_revoke** (the receipt is the whole result)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "revoked": { "type": "boolean" }, "profile_id": { "type": "string" } }, "required": ["revoked", "profile_id"] }
```

- **The remaining tools** (consent_profile_get, consent_profile_amend, theme_pack_show, engagement_respond, session_close, playlist_create, playlist_show):
  - Follow the same pattern at lower urgency — declare once the shape is pinned from the handler's return value.
- **What stays text: error results, deliberately.**
  - A refusal is a sentence with a name (`MESMER-PROFILE-EXISTS`, `MESMER-WIDEN-IN-SESSION`, `MESMER-THEME-UNKNOWN`, the gate's `MESMER-*` refusal codes).
  - Forcing it into a schema would spend the schema budget where no client needs machine shape.
  - The `isError` flag plus the typed `{"error": {"code", "message"}}` payload already carry the machine-readable part.

## 6. Gaps summary — the backlog this doc creates, ordered by value

- **Landed (feature wave 2026-12-11, branch `pax/mesmer-mcp-features-20261211`):** gaps 1-3 below are closed on that branch — instructions wired verbatim in `get_info` (`INSTRUCTIONS` in `src/server.rs`, live-probed: present, 1,561 chars, first line 198); the guard answers `ping` with `{}`, `prompts/list` with `{"prompts": []}`, and `resources/templates/list` with `{"resourceTemplates": []}` (`src/guard.rs` — guard-level because rmcp 3.8's modern-era dispatch refuses `ping` outright); `render()` returns `CallToolResult::structured`, and all 15 tools declare `outputSchema` pinned from their handlers' actual returns (`output_schema_for` in `src/server.rs`; `session_close`'s required set is the intersection of its five return shapes). Gaps 4 and 5 are **carried**, not cured: the `server.json` fix is a metadata line in a file this lane did not otherwise touch, and the `session_handle` type change alters refusal behaviour for a missing handle (serde input error vs the typed invalid-session refusal), so both wait for their own ruling. Battery on the branch: 168/168 (baseline 164/164 + 4 new pinning tests); clippy and fmt clean.

- **1. No `instructions`.**
  - The highest-leverage gap: every client session currently meets mesmer as a bare tool list, and this server's rules are safety rules — consent before delivery, grants separate and default-off, widening never in-session, revocation total, refusals final.
  - A caller that does not know them learns them by hitting refusals, on the one surface in the fleet where a misunderstood call is a consent failure, not a nuisance.
  - Fix: set the §1 string in `get_info`. One string, no surface change.
- **2. `prompts/list` and `resources/templates/list` answer `-32601` instead of empty lists — and `ping` is broken the same way.**
  - The era guard (`src/guard.rs`) forwards only `server/discover`, `ping`, `tools/list`, `tools/call`, `resources/list`, and shape-validated `resources/read`; everything else gets the guard's own `-32601` `method not found`.
  - So a standard client probing for prompts or resource templates cannot distinguish "mesmer has none" from "mesmer does not speak this method" — and `ping`, which the guard *does* forward, is answered by the SDK with `-32601` and the message `ping` (verified live), so even the forwarded liveness check fails.
  - Fix: return empty lists for the two list methods (guard forwarding plus handler defaults, or guard-level empty answers), and make `ping` answer an empty result.
  - Companion correction, not a gap: the census premise that discover itself is a wrong-era stub (2025-03-26, no `_meta` keys, no `get_info`) is **disproven** by the live probe and by `src/server.rs` — discover is era-correct, and the legacy version appears only inside the guard's `-32022` refusal data, as the *requested* version. No discover work is owed.
- **3. `outputSchema` declared on 0 of 15 tools, and `structuredContent` returned by none, while every handler already returns a structured `Value`.**
  - The one flattening site is `render()` in `src/server.rs`.
  - Fix: set `structured_content` there and pin + declare each tool's shape, reads and handle receipts first (§5).
  - Pure declaration-and-plumbing work against an existing behaviour.
- **4. The startup contract is misdeclared: `MESMER_DATA_DIR` is required in code, optional on paper.**
  - `/opt/mesmer/specs/server.json` lists `MESMER_DATA_DIR` with `isRequired: false`, and the agent card's invocation carries no environment — but `load_state()` in `src/main.rs` refuses to start without it (`MESMER_DATA_DIR is not set; refusing to guess a data directory`).
  - The deployed service works only because its systemd unit sets the variable; a bare invocation from the card or the server.json fails before serving anything. This probe had to set it by hand.
  - Fix: mark the variable required in server.json (and state it in the card), or give the binary an XDG-default data directory. Either way, declaration and code must agree.
- **5. Five tools' `inputSchema` requires `session_handle`; their handlers type it as optional.**
  - `envelope_check`, `theme_pack_deliver`, `engagement_respond`, `session_close`, and `composite_deliver` list `session_handle` under `required` in `tool_specs()`, while their argument structs in `src/tools.rs` (`CheckArgs`, `ThemeDeliverArgs`, `EngagementArgs`, `SessionCloseArgs`, `CompositeArgs`) type it `Option<String>` and pass `as_deref()` to `require_session` — which then refuses a missing handle with the invalid-session refusal, so the drift is type-level, not a live bypass.
  - The schema is the stricter, safer contract for a consent surface — a delivery judged against no session should not be expressible — so the recommended direction is to make the handlers match the schema, not the reverse.
  - Low value, but on this server the schema/handler drift direction matters.
- **Everything else probed needs no work:**
  - The capability declarations (§2) — honest as returned
  - The extensions declaration — backed live by the board resource and the `canon_show` `_meta.ui` link
  - All 15 tools' annotations (§3) — explicit, and verified against the handlers
  - The era posture — discover pins 2026-07-28, `initialize` is refused with `-32022` naming the supported versions, and the installed surface is reproducible from `main` at `5f1af47` (no apps-lineage divergence)
  - The absence of completions and prompts (§4)
