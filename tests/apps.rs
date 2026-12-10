//! The MCP Apps protocol proof (SEP-1865) for the canon /
//! theme-pack + session board.
//!
//! A scripted client drives the real binary over stdio through
//! two sessions against a fixture data dir:
//! - Session A declares `io.modelcontextprotocol/ui` in its
//!   client capabilities: discover must advertise the extension
//!   back, the board must be listable and readable as a `ui://`
//!   resource with the Apps MIME type, and `canon_show`'s
//!   definition must carry the `_meta.ui.resourceUri` link.
//! - Session B withholds the extension: `canon_show` must still
//!   return the complete canon as ordinary text, BYTE-IDENTICAL
//!   to session A's — the App is an enhancement, never the only
//!   path.
//!
//! Plus the adversarial half: an unknown `ui://` URI is a typed
//! refusal, a URI-less read is refused at the era guard, and —
//! the Bloch case — pack PAYLOAD content (an affirmation line,
//! a cue phrase, a disclosure summary from the real canon) must
//! not appear anywhere in the board page, even though the
//! pack's state (id, classes, line counts) does.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use rmcp::ServerHandler;
use serde_json::{Value, json};

use mesmer::app;
use mesmer::canon::Canon;
use mesmer::server::MesmerServer;
use mesmer::store::Store;
use mesmer::tools::Mesmer;

const TIMEOUT: Duration = Duration::from_secs(60);

// Payload strings from the real canon (canon/themes.toml, pack
// `bimbo_glamour`): an affirmation line, its set's cue phrase,
// and the pack's disclosure summary. None may ride the board.
const PACK_LINE: &str = "I love feeling glossy, pink, and pretty.";
const PACK_CUE: &str = "Pink and pretty, head to toe.";
const PACK_DISCLOSURE: &str = "Audible affirmation loops celebrating glamour";

// ---------- fixture ----------

fn fixture_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mesmer-apps-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture_state(dir: &PathBuf) -> Mesmer {
    Mesmer::new(Canon::embedded().unwrap(), Store::open(dir).unwrap())
}

// ---------- scripted client ----------

struct Session {
    stdin: std::process::ChildStdin,
    lines: mpsc::Receiver<String>,
    next_id: i64,
    _child: Child,
}

fn spawn_server(dir: &PathBuf) -> Session {
    let mut child = Command::new(env!("CARGO_BIN_EXE_mesmer"))
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("MESMER_DATA_DIR", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn mesmer");
    let stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if tx.send(line.clone()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    Session {
        stdin,
        lines: rx,
        next_id: 0,
        _child: child,
    }
}

fn meta(client_capabilities: Value) -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": client_capabilities,
    })
}

impl Session {
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let frame = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let mut line = serde_json::to_string(&frame).unwrap();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).unwrap();
        self.stdin.flush().unwrap();
        loop {
            let line = self
                .lines
                .recv_timeout(TIMEOUT)
                .unwrap_or_else(|_| panic!("no response to {method} within {TIMEOUT:?}"));
            let frame: Value = serde_json::from_str(&line).expect("response is JSON");
            if frame.get("id").and_then(Value::as_i64) == Some(id) {
                return frame;
            }
        }
    }

    fn discover(&mut self, client_capabilities: Value) -> Value {
        let frame = self.rpc(
            "server/discover",
            json!({"_meta": meta(client_capabilities)}),
        );
        assert!(frame.get("result").is_some(), "discover failed: {frame}");
        frame["result"].clone()
    }

    /// One tools/call; returns the raw text of the first content
    /// block, unparsed — the degradation comparison is on bytes.
    fn call_text(&mut self, name: &str, arguments: Value, caps: &Value) -> String {
        let frame = self.rpc(
            "tools/call",
            json!({
                "name": name,
                "arguments": arguments,
                "_meta": meta(caps.clone()),
            }),
        );
        let result = frame
            .get("result")
            .unwrap_or_else(|| panic!("no result for {name}: {frame}"));
        assert_ne!(
            result.get("isError").and_then(Value::as_bool),
            Some(true),
            "{name} errored: {frame}"
        );
        result["content"][0]["text"]
            .as_str()
            .expect("text content")
            .to_string()
    }
}

fn ui_caps() -> Value {
    json!({"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}})
}

fn bimbo_profile() -> Value {
    json!({"adult_attested": true,
           "allowed_classes": ["identity_affirmation", "fantasy_immersion",
                               "sensory_amplification", "arousal_shaping"],
           "intensity_ceiling": 10, "max_session_minutes": 60})
}

// ---------- validation half ----------

#[test]
fn capabilities_advertise_the_apps_extension() {
    let dir = fixture_dir("caps");
    let server = MesmerServer::new(fixture_state(&dir));
    let info = server.get_info();
    let caps = &info.capabilities;
    assert!(caps.tools.is_some(), "tools capability kept");
    assert!(caps.resources.is_some(), "resources capability added");
    let extensions = caps.extensions.as_ref().expect("extensions advertised");
    let ui = extensions
        .get(app::UI_EXTENSION_ID)
        .expect("Apps extension advertised");
    assert_eq!(ui["mimeTypes"], json!([app::APP_MIME_TYPE]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn board_renders_state_and_never_payloads() {
    let dir = fixture_dir("render");
    let state = fixture_state(&dir);
    // A profile with an open session, authored outside any
    // session (playlist_create refuses in-session authoring).
    let created: Value = serde_json::from_str(
        &mesmer::tools::dispatch(
            &state,
            "consent_profile_create",
            &json!({"profile_id": "ada", "profile": bimbo_profile()}),
            1_790_000_000,
        )
        .map(|v| v.to_string())
        .unwrap_or_else(|e| panic!("create: {}", e.to_payload())),
    )
    .unwrap();
    let handle = created["session_handle"]
        .as_str()
        .expect("handle")
        .to_string();
    mesmer::tools::dispatch(
        &state,
        "session_close",
        &json!({"profile_id": "ada", "session_handle": handle}),
        1_790_000_000,
    )
    .expect("close");
    mesmer::tools::dispatch(
        &state,
        "playlist_create",
        &json!({"profile_id": "ada", "playlist": {
            "playlist_id": "morning",
            "entries": [{
                "delivery": {"kind": "pack", "pack_id": "bimbo_glamour"},
                "intensity": 3, "duration_minutes": 20,
                "build": {"builds_on": [], "depth_target": 5, "anchors": []},
            }],
            "end_state": {"classes": ["identity_affirmation"], "depth_target": 5,
                          "persistence": "run_only", "anchors": []},
        }}),
        1_790_000_000,
    )
    .expect("author playlist");
    mesmer::tools::dispatch(
        &state,
        "session_open",
        &json!({"profile_id": "ada"}),
        1_790_000_000,
    )
    .expect("reopen session");

    let html = app::render_board(&state).expect("render");
    // State is rendered: canon taxonomy, the pack catalogue,
    // the profile, its playlist, and the open session.
    assert!(
        html.contains("canon-session-board") || html.contains("Canon"),
        "page title"
    );
    assert!(
        html.contains("\"bimbo_glamour\""),
        "pack state in payload: {html}"
    );
    assert!(
        html.contains("\"line_count\":6"),
        "set metadata (count) in payload"
    );
    assert!(html.contains("\"ada\""), "profile state in payload");
    assert!(html.contains("\"morning\""), "playlist state in payload");
    assert!(html.contains("\"sessions\":[{"), "open session in payload");
    // Payloads are not: no line, no cue phrase, no disclosure.
    assert!(!html.contains(PACK_LINE), "affirmation line leaked: {html}");
    assert!(!html.contains(PACK_CUE), "cue phrase leaked: {html}");
    assert!(
        !html.contains(PACK_DISCLOSURE),
        "disclosure spec leaked: {html}"
    );
    assert!(
        !html.contains("src=\"http"),
        "no external resources: the CSP promise is kept by construction"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn apps_session_negotiates_fetches_and_falls_back() {
    let dir = fixture_dir("proto");
    let caps = ui_caps();

    // Session A — the client declares the Apps extension.
    let mut a = spawn_server(&dir);
    let discovered = a.discover(caps.clone());
    let extensions = &discovered["capabilities"]["extensions"];
    assert_eq!(
        extensions["io.modelcontextprotocol/ui"]["mimeTypes"],
        json!(["text/html;profile=mcp-app"]),
        "discover advertises the Apps extension: {discovered}"
    );
    assert!(
        discovered["capabilities"]["resources"].is_object(),
        "resources capability advertised"
    );

    // Seed live state over the wire: a profile (opens a session).
    a.call_text(
        "consent_profile_create",
        json!({"profile_id": "ada", "profile": bimbo_profile()}),
        &caps,
    );

    let frame = a.rpc("resources/list", json!({"_meta": meta(caps.clone())}));
    let resources = frame["result"]["resources"]
        .as_array()
        .expect("resources array");
    assert_eq!(resources.len(), 1, "exactly the board resource");
    let resource = &resources[0];
    assert_eq!(resource["uri"], app::BOARD_URI);
    assert_eq!(resource["mimeType"], app::APP_MIME_TYPE);
    assert_eq!(
        resource["_meta"]["ui"]["csp"]["connectDomains"],
        json!([]),
        "resource _meta.ui carries the no-external-origins CSP"
    );
    assert_eq!(resource["_meta"]["ui"]["permissions"], json!({}));

    let frame = a.rpc(
        "resources/read",
        json!({"uri": app::BOARD_URI, "_meta": meta(caps.clone())}),
    );
    let contents = frame["result"]["contents"]
        .as_array()
        .expect("contents array");
    assert_eq!(contents.len(), 1);
    assert_eq!(contents[0]["mimeType"], app::APP_MIME_TYPE);
    let html = contents[0]["text"].as_str().expect("html text");
    assert!(html.contains("\"bimbo_glamour\""), "board shows pack state");
    assert!(
        html.contains("\"ada\""),
        "board shows the open session's profile"
    );
    assert!(html.contains("id=\"board-data\""), "payload block present");
    assert!(
        !html.contains(PACK_LINE),
        "no affirmation line on the wire board"
    );

    let frame = a.rpc("tools/list", json!({"_meta": meta(caps.clone())}));
    let tools = frame["result"]["tools"].as_array().expect("tools array");
    let canon_tool = tools
        .iter()
        .find(|t| t["name"] == "canon_show")
        .expect("canon_show served");
    assert_eq!(
        canon_tool["_meta"]["ui"]["resourceUri"],
        app::BOARD_URI,
        "the backing tool links its App resource on its definition"
    );

    let canon_a = a.call_text("canon_show", json!({}), &caps);
    drop(a);

    // Session B — the client withholds the extension entirely.
    let mut b = spawn_server(&dir);
    b.discover(json!({}));
    let canon_b = b.call_text("canon_show", json!({}), &json!({}));
    assert_eq!(
        canon_a, canon_b,
        "the canon text is byte-identical with and without the extension"
    );
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------- adversarial half ----------

#[test]
fn unknown_resource_read_is_a_typed_refusal() {
    let dir = fixture_dir("refusal");
    let mut s = spawn_server(&dir);
    s.discover(json!({}));
    let frame = s.rpc(
        "resources/read",
        json!({"uri": "ui://mesmer/nope", "_meta": meta(json!({}))}),
    );
    let error = frame.get("error").expect("error frame");
    assert_eq!(error["code"], -32602, "invalid params: {frame}");
    assert!(
        error["message"]
            .as_str()
            .unwrap_or("")
            .contains("unknown resource"),
        "message names the refusal: {frame}"
    );
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn read_without_uri_is_refused_at_the_guard() {
    let dir = fixture_dir("guard");
    let mut s = spawn_server(&dir);
    s.discover(json!({}));
    let frame = s.rpc("resources/read", json!({"_meta": meta(json!({}))}));
    let error = frame.get("error").expect("error frame");
    assert_eq!(error["code"], -32602, "guard params error: {frame}");
    assert_eq!(error["message"], "resources/read requires a uri");
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Bloch case, over the wire: try to pull pack payload
/// content through the App surface — the read must return state
/// only, with every payload string from the fixture pack absent.
#[test]
fn pack_payload_cannot_be_pulled_through_the_board() {
    let dir = fixture_dir("payload");
    let mut s = spawn_server(&dir);
    s.discover(ui_caps());
    let frame = s.rpc(
        "resources/read",
        json!({"uri": app::BOARD_URI, "_meta": meta(ui_caps())}),
    );
    let html = frame["result"]["contents"][0]["text"]
        .as_str()
        .expect("html text");
    assert!(html.contains("\"bimbo_glamour\""), "pack state present");
    assert!(
        !html.contains(PACK_LINE),
        "affirmation line must not ride the board"
    );
    assert!(
        !html.contains(PACK_CUE),
        "cue phrase must not ride the board"
    );
    assert!(
        !html.contains(PACK_DISCLOSURE),
        "disclosure spec must not ride the board"
    );
    assert!(
        !html.contains("\"lines\":"),
        "no lines array anywhere in the board payload"
    );
    assert!(
        !html.contains("\"disclosure\":"),
        "no disclosure object anywhere in the board payload"
    );
    assert!(
        !html.contains("\"cue_phrase\":"),
        "no cue phrase field anywhere in the board payload"
    );
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}
