//! The rmcp server: tool definitions and handler dispatch.
//!
//! Domain failures return as `isError` results carrying the typed
//! payload `{"error":{"code","message"}}`; an unknown tool is a
//! protocol error (`-32602`). Dispatch runs on a blocking thread
//! behind a per-call timeout. The handler pins the modern era
//! (2026-07-28); the era guard refuses `initialize` before the SDK
//! sees it.

use std::borrow::Cow;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ExtensionCapabilities,
    Implementation, InitializeResult, ListResourcesResult, ListToolsResult, PaginatedRequestParams,
    ProtocolVersion, ReadResourceRequestParams, ReadResourceResult, ResourceContents,
    ServerCapabilities, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Value, json};

use crate::app;
use crate::error::MesmerError;
use crate::tools::{self, Mesmer};

/// Per-call execution bound. Every tool is local file I/O.
const CALL_TIMEOUT: Duration = Duration::from_secs(10);

/// The server instructions (capability doc §1, entered verbatim:
/// 1,561 chars, first line 198). Consent/safety rules a caller
/// must know before its first call — consent before delivery,
/// grants separate and default-off, widening never in-session,
/// revocation total, refusals final.
pub const INSTRUCTIONS: &str = "Mesmer is consent-gated and fail-closed: no delivery without a consent profile and an active session — envelope_check first, and a MESMER refusal is the gate working, never an error to route around.\nMesmer is the subliminal/hypno authoring server for torogao: a closed 11-class effect taxonomy (canon_show), two production theme packs, server-owned consent sessions, and disclose-before-deliver on every payload.\nStart from canon_show and theme_pack_show (summaries only — pack lines never show there). Create consent only with consent_profile_create (adult_attested=true, alert state; grants are separate and default off), or open a session on an existing profile with session_open.\nJudge before you deliver: envelope_check against the active session, then theme_pack_deliver or composite_deliver inside that session only. Close with session_close; playlist runs advance on session_close and halt on a refused entry.\nIf there is no consent profile, the request is outside the profile's classes, ceiling, or grants, or the task is not hypno authoring for torogao, do not call mesmer's delivery tools at all.\nWidening a profile is refused while its session is active (MESMER-WIDEN-IN-SESSION); narrowing and consent_revoke are allowed from any state — revocation is total: profile, sessions, runs, and playlists are deleted and recorded.\nRead every refusal by its MESMER-* name and stop. Never invent a profile_id, session_handle, or pack_id: handles come only from consent_profile_create, session_open, or playlist_start, and pack ids only from theme_pack_show.";

const CLASS_IDS: [&str; 11] = [
    "relaxation_descent",
    "sensory_amplification",
    "sensory_creation",
    "arousal_shaping",
    "orgasm_control",
    "identity_affirmation",
    "submission_headspace",
    "fantasy_immersion",
    "trigger_installation",
    "amnesia_framing",
    "accumulation_programme",
];

/// One tool's static contract: (name, description, schema,
/// (readOnly, destructive, idempotent)).
type Spec = (&'static str, &'static str, Value, (bool, bool, bool));

const READ: (bool, bool, bool) = (true, false, true);

/// The production surface, in brief order.
pub fn tool_specs() -> Vec<Spec> {
    let classes = json!({"type": "array", "items": {"enum": CLASS_IDS}});
    let id = json!({"type": "string", "pattern": "^[a-z0-9_-]{1,64}$"});
    let grants = json!({"type": "object", "properties": {
        "subliminal": {"type": "boolean"},
        "trigger_persistence": {"type": "boolean"},
        "longitudinal": {"type": "boolean"}}});
    let programme = json!({"type": "object", "properties": {
        "expires_in_days": {"type": "integer", "minimum": 1, "maximum": 28},
        "cadence_cap_per_day": {"type": "integer", "minimum": 1, "maximum": 8}},
        "required": ["cadence_cap_per_day"]});
    let exclusions = json!({"type": "array", "items": {"type": "string"}});
    let intensity = json!({"type": "integer", "minimum": 1, "maximum": 10});
    let minutes = json!({"type": "integer", "minimum": 1, "maximum": 180});
    let anchors =
        json!({"type": "array", "maxItems": 8, "items": {"type": "string", "maxLength": 40}});
    let composite = json!({"type": "object", "properties": {
        "intensity": intensity, "duration_minutes": minutes,
        "layers": {"type": "array", "minItems": 1, "maxItems": 4, "items": {
            "type": "object", "properties": {
                "role": {"type": "string", "enum": ["bed", "subliminal", "visual", "drone"]},
                "pack_id": {"type": "string", "pattern": "^[a-z0-9_]{1,48}$"}},
            "required": ["role", "pack_id"]}}},
        "required": ["intensity", "duration_minutes", "layers"]});
    vec![
        (
            "consent_profile_create",
            "Create a consent profile and open a session (the consent act; alert state only). Returns a session handle. Requires adult_attested=true. Grants are separate and default off; longitudinal needs programme terms. Inverse: consent_revoke.",
            json!({"type": "object", "properties": {
                "profile_id": id,
                "profile": {"type": "object", "properties": {
                    "adult_attested": {"type": "boolean"}, "allowed_classes": classes,
                    "exclusions": exclusions, "intensity_ceiling": intensity,
                    "max_session_minutes": minutes, "grants": grants, "programme": programme},
                    "required": ["adult_attested", "allowed_classes", "intensity_ceiling", "max_session_minutes"]}},
                "required": ["profile_id", "profile"]}),
            (false, false, false),
        ),
        (
            "consent_profile_get",
            "A consent profile and its derived envelope.",
            json!({"type": "object", "properties": {"profile_id": id}, "required": ["profile_id"]}),
            READ,
        ),
        (
            "consent_profile_amend",
            "Amend a profile. Narrowing is always allowed; widening is refused while a server session is active (MESMER-WIDEN-IN-SESSION). Inverse: consent_revoke.",
            json!({"type": "object", "properties": {
                "profile_id": id,
                "changes": {"type": "object", "properties": {
                    "allowed_classes": classes, "exclusions": exclusions,
                    "intensity_ceiling": intensity, "max_session_minutes": minutes,
                    "grants": grants, "programme": programme}}},
                "required": ["profile_id", "changes"]}),
            (false, false, false),
        ),
        (
            "consent_revoke",
            "Total revocation from any state: closes the session, deletes the profile, and records revocation.",
            json!({"type": "object", "properties": {"profile_id": id}, "required": ["profile_id"]}),
            (false, true, true),
        ),
        (
            "envelope_check",
            "Preview the typed request against an active session, including its remaining cadence. Returns every MESMER refusal. Free-text notes are never judged.",
            json!({"type": "object", "properties": {
                "profile_id": id,
                "session_handle": {"type": "string"},
                "request": {"type": "object", "properties": {
                    "classes": classes, "intensity": intensity, "duration_minutes": minutes,
                    "subliminal_layer": {"type": "object", "properties": {
                        "level_db": {"type": "number", "exclusiveMaximum": 0}}, "required": ["level_db"]},
                    "trigger_persistence": {"type": "boolean"},
                    "programme_scoped": {"type": "boolean"},
                    "notes": {"type": "string"}},
                    "required": ["classes", "intensity", "duration_minutes"]}},
                "required": ["profile_id", "session_handle", "request"]}),
            READ,
        ),
        (
            "canon_show",
            "The closed effect taxonomy with evidence grades, bounds, grants, and encoding parameters.",
            json!({"type": "object", "properties": {}}),
            READ,
        ),
        (
            "theme_pack_show",
            "Production theme packs: classes, terms, affirmation-set metadata, and each pack's full disclosure payload. Lines are never shown here; they move only through theme_pack_deliver. Inverse: consent_revoke.",
            json!({"type": "object", "properties": {
                "pack_id": {"type": "string", "pattern": "^[a-z0-9_]{1,48}$"}}}),
            READ,
        ),
        (
            "theme_pack_deliver",
            "Deliver one theme pack inside an active session: the gate judges the pack's classes, grants, subliminal layer, and intensity bound, and the complete payload is written to the disclosure log before it is returned. Inverse: consent_revoke.",
            json!({"type": "object", "properties": {
                "profile_id": id, "session_handle": {"type": "string"},
                "pack_id": {"type": "string", "pattern": "^[a-z0-9_]{1,48}$"},
                "intensity": intensity, "duration_minutes": minutes},
                "required": ["profile_id", "session_handle", "pack_id", "intensity", "duration_minutes"]}),
            (false, false, false),
        ),
        (
            "engagement_respond",
            "Record the engagement trigger's listener fields on the active session: name, listen count, desired conditioning depth (1-10, judged against the profile ceiling), and optionally enjoyment plus 18+ and sex attestations. A qualifying response (enjoyed, 18+ attested, female attested) issues the conditional replay trigger. Recorded in the disclosure log. Inverse: consent_revoke.",
            json!({"type": "object", "properties": {
                "profile_id": id, "session_handle": {"type": "string"},
                "listener_name": {"type": "string", "minLength": 1, "maxLength": 64},
                "listen_count": {"type": "integer", "minimum": 0, "maximum": 100000},
                "desired_depth": intensity,
                "enjoyed": {"type": "boolean"},
                "adult_attested": {"type": "boolean"},
                "sex": {"type": "string", "enum": ["female", "male", "other"]}},
                "required": ["profile_id", "session_handle", "listener_name", "listen_count", "desired_depth"]}),
            (false, false, false),
        ),
        (
            "session_open",
            "Open a session on an existing consent profile and return its session handle. Sessions are concurrent: each open adds one session with its own delivery cadence and engagement record, on this profile or any other. The opening is disclosed before the handle is returned. Inverse: session_close.",
            json!({"type": "object", "properties": {"profile_id": id}, "required": ["profile_id"]}),
            (false, false, false),
        ),
        (
            "session_close",
            "Close one session by handle. A plain session simply ends. A session bound to a playlist run advances the run instead: the next entry's session opens, judged fresh against the profile as it now stands (a refusal halts the run and is returned with the close), or the run completes on its final entry. With halt true, a run-bound session's close stops the run. Inverse: session_open.",
            json!({"type": "object", "properties": {
                "profile_id": id, "session_handle": {"type": "string"},
                "halt": {"type": "boolean"}},
                "required": ["profile_id", "session_handle"]}),
            (false, false, false),
        ),
        (
            "playlist_create",
            "Author a playlist on a consent profile: an ordered chain of entries, each played as a full session, with typed compounding (builds_on names strictly earlier entries; declared depth targets never decrease and step by at most canon's bound) and a declared end state the entries must actually reach. Playlists are immutable once stored. Authoring is refused inside a session on the same profile, and every entry is judged against the profile before anything is stored.",
            json!({"type": "object", "properties": {
                "profile_id": id,
                "playlist": {"type": "object", "properties": {
                    "playlist_id": id,
                    "title": {"type": ["string", "null"], "maxLength": 120},
                    "entries": {"type": "array", "minItems": 1, "maxItems": 12, "items": {
                        "type": "object", "properties": {
                            "delivery": {"oneOf": [
                                {"type": "object", "properties": {
                                    "kind": {"const": "pack"},
                                    "pack_id": {"type": "string", "pattern": "^[a-z0-9_]{1,48}$"}},
                                    "required": ["kind", "pack_id"]},
                                {"type": "object", "properties": {
                                    "kind": {"const": "composite"}, "composite": composite},
                                    "required": ["kind", "composite"]}]},
                            "intensity": intensity, "duration_minutes": minutes,
                            "build": {"type": ["object", "null"], "properties": {
                                "builds_on": {"type": "array", "items": {"type": "integer", "minimum": 0}},
                                "depth_target": intensity, "anchors": anchors},
                                "required": ["builds_on", "depth_target", "anchors"]}},
                        "required": ["delivery", "intensity", "duration_minutes"]}},
                    "end_state": {"type": "object", "properties": {
                        "classes": classes, "depth_target": intensity,
                        "persistence": {"type": "string", "enum": ["run_only", "programme"]},
                        "anchors": anchors},
                        "required": ["classes", "depth_target", "persistence", "anchors"]}},
                    "required": ["playlist_id", "entries", "end_state"]}},
                "required": ["profile_id", "playlist"]}),
            (false, false, false),
        ),
        (
            "playlist_show",
            "Show one stored playlist on a profile — its entries, compounding declarations, and end state — plus its run state (position and phase) when a run is active.",
            json!({"type": "object", "properties": {
                "profile_id": id, "playlist_id": id},
                "required": ["profile_id", "playlist_id"]}),
            READ,
        ),
        (
            "playlist_start",
            "Start a run of a stored playlist: every entry is judged fresh against the profile as it now stands, the run is disclosed, and entry 0's session opens (its handle is returned). Each entry then plays as a full session; closing an entry's session advances the run, and a refused entry halts it. One active run per playlist. Inverse: session_close with halt true.",
            json!({"type": "object", "properties": {
                "profile_id": id, "playlist_id": id},
                "required": ["profile_id", "playlist_id"]}),
            (false, false, false),
        ),
        (
            "composite_deliver",
            "Deliver one composite inside an active session: up to four layered theme packs in named roles (exactly one bed, at most one subliminal, at most one visual), judged once as a single delivery — one verdict, one disclosure record carrying every layer's full payload, one unit of the session cadence. An anchor may ride only the bed layer. Inverse: consent_revoke.",
            json!({"type": "object", "properties": {
                "profile_id": id, "session_handle": {"type": "string"}, "composite": composite},
                "required": ["profile_id", "session_handle", "composite"]}),
            (false, false, false),
        ),
    ]
}

/// One tool's `outputSchema`, pinned from its handler's actual
/// return value in `src/tools.rs` (capability doc §5). Nested
/// domain objects (profile, envelope, playlist, decision,
/// payloads) are typed `object` without inner pinning; the
/// top-level shape — keys, scalar types, required set — is the
/// handler's contract. `session_close` is a union across its
/// plain / halt / advance / complete / refused shapes, so its
/// required set is only the keys every shape carries.
fn output_schema_for(name: &str) -> Value {
    let obj = |props: Value, required: &[&str]| json!({"type": "object", "properties": props, "required": required});
    match name {
        "consent_profile_create" => obj(
            json!({"session_handle": {"type": "string"}, "consent_statement": {"type": "string"}, "profile": {"type": "object"}, "envelope": {"type": "object"}}),
            &["session_handle", "consent_statement", "profile", "envelope"],
        ),
        "consent_profile_get" => obj(
            json!({"profile": {"type": "object"}, "envelope": {"type": "object"}}),
            &["profile", "envelope"],
        ),
        "consent_profile_amend" => obj(
            json!({"change": {"type": "string"}, "detail": {"type": "object"}, "profile": {"type": "object"}}),
            &["change", "detail", "profile"],
        ),
        "consent_revoke" => obj(
            json!({"revoked": {"type": "boolean"}, "profile_id": {"type": "string"}}),
            &["revoked", "profile_id"],
        ),
        "envelope_check" => obj(
            json!({"decision": {"type": "object"}, "judged_at_unix_s": {"type": "integer"}}),
            &["decision", "judged_at_unix_s"],
        ),
        "canon_show" => obj(
            json!({"taxonomy_version": {"type": "string"}, "closed": {"type": "boolean"}, "cadence_cap_per_session": {"type": "integer"}, "intensity_scale": {"type": "array", "items": {"type": "integer"}}, "classes": {"type": "array", "items": {"type": "object", "properties": {"id": {"type": "string"}, "label": {"type": "string"}, "grade": {"type": "string"}, "max_intensity": {"type": "integer"}, "scope": {"type": "string"}, "requires_grant": {}, "techniques": {"type": "array", "items": {"type": "string"}}}}}, "techniques": {}, "playlists": {"type": "object"}, "grants": {"type": "array", "items": {"type": "string"}}, "encoding": {}, "engagement_trigger": {"type": "object"}, "never_generated": {"type": "string"}}),
            &["taxonomy_version", "closed", "classes"],
        ),
        "theme_pack_show" => obj(
            json!({"packs": {"type": "array", "items": {"type": "object"}}, "engagement_trigger": {"type": "object"}}),
            &["packs", "engagement_trigger"],
        ),
        "theme_pack_deliver" => obj(
            json!({"pack_id": {"type": "string"}, "label": {"type": "string"}, "classes": {"type": "array"}, "intensity": {"type": "integer"}, "duration_minutes": {"type": "integer"}, "affirmation_sets": {"type": "array"}, "subliminal": {}, "anchor": {}, "disclosure": {}, "engagement_trigger": {"type": "object"}, "rendering_obligations": {"type": "object"}}),
            &[
                "pack_id",
                "label",
                "classes",
                "intensity",
                "duration_minutes",
                "affirmation_sets",
                "subliminal",
                "anchor",
                "disclosure",
                "engagement_trigger",
                "rendering_obligations",
            ],
        ),
        "engagement_respond" => obj(
            json!({"recorded": {"type": "boolean"}, "response": {"type": "object"}, "responses_in_session": {"type": "integer"}, "replay_trigger": {}}),
            &[
                "recorded",
                "response",
                "responses_in_session",
                "replay_trigger",
            ],
        ),
        "session_open" => obj(
            json!({"session_handle": {"type": "string"}, "profile_id": {"type": "string"}, "consent_statement": {"type": "string"}}),
            &["session_handle", "profile_id", "consent_statement"],
        ),
        "session_close" => obj(
            json!({"closed": {"type": "boolean"}, "profile_id": {"type": "string"}, "session_handle": {"type": "string"}, "deliveries": {"type": "integer"}, "next_session_handle": {"type": "string"}, "run": {"type": "object"}, "run_halted": {"type": "boolean"}, "refusal": {"type": "object"}}),
            &["closed", "profile_id", "session_handle"],
        ),
        "playlist_create" => obj(json!({"playlist": {"type": "object"}}), &["playlist"]),
        "playlist_show" => obj(
            json!({"playlist": {"type": "object"}, "run": {}}),
            &["playlist", "run"],
        ),
        "playlist_start" => obj(
            json!({"session_handle": {"type": "string"}, "profile_id": {"type": "string"}, "run": {"type": "object"}, "entry": {"type": "object"}}),
            &["session_handle", "profile_id", "run", "entry"],
        ),
        "composite_deliver" => obj(
            json!({"kind": {"type": "string"}, "intensity": {"type": "integer"}, "duration_minutes": {"type": "integer"}, "layers": {"type": "array"}, "classes": {"type": "array"}, "subliminal_layer": {}, "trigger_persistence": {"type": "boolean"}, "programme_scoped": {"type": "boolean"}, "engagement_trigger": {"type": "object"}, "rendering_obligations": {"type": "array"}}),
            &[
                "kind",
                "intensity",
                "duration_minutes",
                "layers",
                "classes",
                "subliminal_layer",
                "trigger_persistence",
                "programme_scoped",
                "engagement_trigger",
                "rendering_obligations",
            ],
        ),
        _ => json!({"type": "object"}),
    }
}

fn tool_definitions() -> Vec<Tool> {
    tool_specs()
        .into_iter()
        .map(
            |(name, description, schema, (read_only, destructive, idempotent))| {
                let Value::Object(map) = schema else {
                    unreachable!("tool schemas are objects");
                };
                let annotations = ToolAnnotations::from_raw(
                    None,
                    Some(read_only),
                    Some(destructive),
                    Some(idempotent),
                    Some(false),
                );
                let Value::Object(out_map) = output_schema_for(name) else {
                    unreachable!("output schemas are objects");
                };
                let mut tool = Tool::new(name, description, map)
                    .with_annotations(annotations)
                    .with_raw_output_schema(Arc::new(out_map));
                // The Apps link (SEP-1865) rides the backing
                // tool's DEFINITION only: hosts read it from
                // tools/list. Call results are untouched, so the
                // text result is byte-identical with or without
                // the extension.
                if name == "canon_show" {
                    tool.meta = Some(app::tool_ui_meta());
                }
                tool
            },
        )
        .collect()
}

/// The `tools/list` payload as JSON (for measurement and tests).
pub fn tools_list_json() -> Value {
    serde_json::to_value(tool_definitions()).unwrap_or(Value::Null)
}

/// Wall-clock seconds, read once per call at the server edge.
/// `None` for a clock before the epoch or past i64: the call then
/// fails closed rather than judging expiry against a made-up time.
fn now_unix_s() -> Option<i64> {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

fn render(result: Result<Value, MesmerError>) -> CallToolResult {
    match result {
        // Success carries the handler's structured Value both as
        // the text block (unchanged bytes) and as
        // `structuredContent`, against the tool's declared
        // `outputSchema`. Errors stay text-only by design
        // (capability doc §5).
        Ok(value) => CallToolResult::structured(value),
        Err(e) => CallToolResult::error(vec![ContentBlock::text(e.to_payload())]),
    }
}

pub struct MesmerServer {
    state: Arc<Mesmer>,
}

impl MesmerServer {
    pub fn new(state: Mesmer) -> Self {
        MesmerServer {
            state: Arc::new(state),
        }
    }
}

impl ServerHandler for MesmerServer {
    fn get_info(&self) -> InitializeResult {
        let mut server_info = Implementation::default();
        server_info.name = "mesmer".to_string();
        server_info.version = env!("CARGO_PKG_VERSION").to_string();
        let mut info = InitializeResult::default();
        info.protocol_version = ProtocolVersion::V_2026_07_28;
        let mut capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .build();
        let mut extensions = ExtensionCapabilities::new();
        extensions.insert(app::UI_EXTENSION_ID.to_string(), app::extension_settings());
        capabilities.extensions = Some(extensions);
        info.capabilities = capabilities;
        info.server_info = server_info;
        info.instructions = Some(INSTRUCTIONS.to_string());
        info
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&[ProtocolVersion::V_2026_07_28])
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult {
            tools: tool_definitions(),
            ..Default::default()
        })
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult {
            resources: vec![app::board_resource()],
            ..Default::default()
        })
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::ReadResourceResponse, ErrorData> {
        if request.uri != app::BOARD_URI {
            return Err(ErrorData::invalid_params(
                format!("unknown resource: {}", request.uri),
                None,
            ));
        }
        let state = Arc::clone(&self.state);
        let outcome = tokio::task::spawn_blocking(move || app::render_board(&state)).await;
        match outcome {
            Ok(Ok(html)) => {
                Ok(
                    ReadResourceResult::new(vec![ResourceContents::TextResourceContents {
                        uri: app::BOARD_URI.to_string(),
                        mime_type: Some(app::APP_MIME_TYPE.to_string()),
                        text: html,
                        meta: Some(app::resource_ui_meta()),
                    }])
                    .into(),
                )
            }
            Ok(Err(e)) => Err(ErrorData::internal_error(e.to_payload(), None)),
            Err(join) => Err(ErrorData::internal_error(
                format!("render task failed: {join}"),
                None,
            )),
        }
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.to_string();
        if !tools::TOOL_NAMES.contains(&name.as_str()) {
            return Err(ErrorData::invalid_params(
                format!("unknown tool: {name}"),
                None,
            ));
        }
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let state = Arc::clone(&self.state);
        let work = tokio::task::spawn_blocking(move || {
            let result = match now_unix_s() {
                Some(now) => tools::dispatch(&state, &name, &arguments, now),
                None => Err(MesmerError::new("MESMER-CLOCK", "system clock unreadable")),
            };
            render(result)
        });
        match tokio::time::timeout(CALL_TIMEOUT, work).await {
            Ok(Ok(result)) => Ok(result.into()),
            Ok(Err(join)) => Err(ErrorData::internal_error(
                format!("tool task failed: {join}"),
                None,
            )),
            Err(_elapsed) => Ok(render(Err(MesmerError::new(
                "timeout",
                "tool exceeded its 10s timeout",
            )))
            .into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_match_the_capability_doc_counts() {
        assert_eq!(INSTRUCTIONS.chars().count(), 1_561);
        assert_eq!(INSTRUCTIONS.lines().next().unwrap().chars().count(), 198);
    }

    #[test]
    fn every_tool_declares_an_output_schema() {
        let list = tools_list_json();
        let tools = list.as_array().expect("tools list is an array");
        assert_eq!(tools.len(), 15);
        for tool in tools {
            assert!(
                tool.get("outputSchema")
                    .is_some_and(|s| s["type"] == "object"),
                "tool {} declares no object outputSchema",
                tool["name"]
            );
        }
    }

    #[test]
    fn render_carries_structured_content_on_success_only() {
        let ok = render(Ok(json!({"revoked": true, "profile_id": "p1"})));
        assert_eq!(
            ok.structured_content,
            Some(json!({"revoked": true, "profile_id": "p1"}))
        );
        let err = render(Err(MesmerError::new("MESMER-X", "nope")));
        assert_eq!(err.structured_content, None);
        assert_eq!(err.is_error, Some(true));
    }
}
