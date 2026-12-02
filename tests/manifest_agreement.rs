//! Manifest agreement: the agent card and server.json are a
//! provisioning pair (D-1605), the same discipline ache's
//! manifest_agreement test carries. Client configs for the
//! estate's agent runtimes are generated from card + server.json
//! pairs (D-1606), so the join keys must agree exactly:
//!
//! - card `name` == server.json `title`
//! - card `version` == server.json `version`
//! - the card's MCP-interface extension `registryName` ==
//!   server.json `name`
//!
//! The card must also stay honest about its binding (Owner
//! ruling 2026-12-01, D10): mesmer is reached over a unix socket
//! via a socket-activated systemd service, and the declared
//! binding is the NTRanch URN
//! `urn:ntranch:mcp-interface:socket-activated:v1` — in both the
//! supported interface and the extension uri. The earlier
//! qompass.ai HTTPS form must never reappear; the planted-
//! regression tests below are the verifier positive controls
//! proving these checks trip on it.

use std::path::PathBuf;

const BINDING: &str = "urn:ntranch:mcp-interface:socket-activated:v1";
const OLD_BINDING: &str = "https://qompass.ai/extensions/mcp-interface/v1";

/// The repo root holding `.well-known/`: this crate's manifest
/// dir, or its nearest ancestor that carries the agent card.
fn repo_root() -> PathBuf {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..4 {
        if dir.join(".well-known/agent-card.json").exists() {
            return dir;
        }
        if !dir.pop() {
            break;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_json(rel: &str) -> serde_json::Value {
    let path = repo_root().join(rel);
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
}

/// Every way the card and server.json disagree on the join
/// keys; empty means they agree.
fn join_key_errors(card: &serde_json::Value, server: &serde_json::Value) -> Vec<String> {
    let mut errors = Vec::new();
    if card["name"] != server["title"] {
        errors.push(format!(
            "card name {} != server title {}",
            card["name"], server["title"]
        ));
    }
    if card["version"] != server["version"] {
        errors.push(format!(
            "card version {} != server version {}",
            card["version"], server["version"]
        ));
    }
    let extension = &card["capabilities"]["extensions"][0];
    if extension["params"]["registryName"] != server["name"] {
        errors.push(format!(
            "extension registryName {} != server name {}",
            extension["params"]["registryName"], server["name"]
        ));
    }
    errors
}

/// Every way the card's declared binding is not the NTRanch
/// socket-activated URN with its invocation facts; empty means
/// the binding is as ruled.
fn binding_errors(card: &serde_json::Value) -> Vec<String> {
    let mut errors = Vec::new();
    let interfaces = match card["supportedInterfaces"].as_array() {
        Some(interfaces) => interfaces,
        None => return vec!["supportedInterfaces is not an array".to_string()],
    };
    if interfaces.len() != 1 {
        errors.push(format!(
            "exactly one declared interface, found {}",
            interfaces.len()
        ));
        return errors;
    }
    if interfaces[0]["protocolBinding"] != BINDING {
        errors.push(format!(
            "interface protocolBinding {} != {BINDING}",
            interfaces[0]["protocolBinding"]
        ));
    }
    if interfaces[0]["protocolVersion"] != "1.0" {
        errors.push(format!(
            "interface protocolVersion {} != 1.0",
            interfaces[0]["protocolVersion"]
        ));
    }
    let extension = &card["capabilities"]["extensions"][0];
    if extension["uri"] != BINDING {
        errors.push(format!("extension uri {} != {BINDING}", extension["uri"]));
    }
    let invocation = &extension["params"]["invocation"];
    if invocation["transport"] != "socket-activated" {
        errors.push(format!(
            "invocation transport {} != socket-activated",
            invocation["transport"]
        ));
    }
    if invocation["protocolEra"] != "2026-07-28" {
        errors.push(format!(
            "invocation protocolEra {} != 2026-07-28",
            invocation["protocolEra"]
        ));
    }
    // The interface url is the unix socket address under the
    // binding's own semantics: unix:// plus the socket path the
    // invocation facts declare (with ~ expanded).
    let socket = invocation["socket"].as_str().unwrap_or_default();
    let url = interfaces[0]["url"].as_str().unwrap_or_default();
    let suffix = socket.strip_prefix("~/").unwrap_or(socket);
    if !url.starts_with("unix://") || suffix.is_empty() || !url.ends_with(suffix) {
        errors.push(format!(
            "interface url {url} does not carry invocation socket {socket} as a unix:// address"
        ));
    }
    if card["capabilities"].get("stateTransitionHistory").is_some() {
        errors.push("stateTransitionHistory was removed in A2A v1.0".to_string());
    }
    errors
}

#[test]
fn card_and_server_json_agree_on_the_join_keys() {
    let card = read_json(".well-known/agent-card.json");
    let server = read_json(".well-known/server.json");
    let errors = join_key_errors(&card, &server);
    assert!(errors.is_empty(), "join keys disagree: {errors:?}");
}

#[test]
fn card_declares_the_ntranch_socket_activated_binding() {
    let card = read_json(".well-known/agent-card.json");
    let errors = binding_errors(&card);
    assert!(errors.is_empty(), "binding is not as ruled: {errors:?}");
    let skills = card["skills"].as_array().expect("skills");
    assert!(!skills.is_empty(), "at least one skill");
    for skill in skills {
        for field in ["id", "name", "description", "tags"] {
            assert!(
                skill.get(field).is_some(),
                "skill missing required field {field}"
            );
        }
    }
}

/// Verifier positive control: plant the retired qompass.ai
/// binding in a copy of the card and require the binding check
/// to reject it — in the interface alone, and in both spots.
#[test]
fn planted_old_binding_is_rejected() {
    let card = read_json(".well-known/agent-card.json");

    let mut by_interface = card.clone();
    by_interface["supportedInterfaces"][0]["protocolBinding"] =
        serde_json::Value::String(OLD_BINDING.to_string());
    assert!(
        !binding_errors(&by_interface).is_empty(),
        "planted qompass.ai interface binding must be rejected"
    );

    let mut by_extension = card.clone();
    by_extension["capabilities"]["extensions"][0]["uri"] =
        serde_json::Value::String(OLD_BINDING.to_string());
    assert!(
        !binding_errors(&by_extension).is_empty(),
        "planted qompass.ai extension uri must be rejected"
    );
}

/// Verifier positive control: drift on any join key must be
/// rejected.
#[test]
fn planted_join_key_drift_is_rejected() {
    let card = read_json(".well-known/agent-card.json");
    let server = read_json(".well-known/server.json");

    let mut drifted_server = server.clone();
    drifted_server["name"] = serde_json::Value::String("io.github.NTRanch/other".to_string());
    assert!(
        !join_key_errors(&card, &drifted_server).is_empty(),
        "planted registry-name drift must be rejected"
    );

    let mut drifted_card = card.clone();
    drifted_card["version"] = serde_json::Value::String("9.9.9".to_string());
    assert!(
        !join_key_errors(&drifted_card, &server).is_empty(),
        "planted version drift must be rejected"
    );
}
