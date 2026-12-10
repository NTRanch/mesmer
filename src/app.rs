//! The MCP Apps surface (SEP-1865, `io.modelcontextprotocol/ui`).
//!
//! One read-only App: the canon / theme-pack + session board. The
//! server advertises the Apps extension in its capabilities,
//! declares the board as an ordinary `ui://` resource carrying
//! the Apps MIME type, and links it from `canon_show` via the
//! tool's `_meta.ui.resourceUri`. The HTML is a single
//! self-contained file (no external origins — the resource's
//! `_meta.ui.csp` allows none) rendered from a live board
//! snapshot taken at read time; when a host's bridge answers, the
//! page can refresh itself by calling `canon_show` through the
//! host.
//!
//! BLOCH / disclose-before-deliver discipline: the board renders
//! canon and session STATE only — pack ids, classes, bounds,
//! grant flags, affirmation-set metadata (id, version, voice,
//! tense, line COUNT), consent-profile envelopes, playlist
//! definitions and run state, and open-session counters. Pack
//! PAYLOADS never ride the board: affirmation lines, cue phrases,
//! disclosure specs, and the engagement trigger's cue/prompt text
//! are stripped from the snapshot before rendering (see
//! `tools::board_snapshot`). Lines move only through
//! `theme_pack_deliver` / `composite_deliver`, inside a session,
//! after disclosure — exactly as before this surface existed.
//!
//! Graceful degradation is structural, not a fallback path:
//! `canon_show` keeps returning the complete canon as its
//! ordinary text result whether or not the client declared the
//! extension. The App is an enhancement for hosts that render
//! it, never the only path to the data.

use rmcp::model::{MetaObject, Resource};
use serde_json::{Map, Value, json};

use crate::error::MesmerResult;
use crate::tools::{self, Mesmer};

/// The Apps extension identifier (SEP-1865).
pub const UI_EXTENSION_ID: &str = "io.modelcontextprotocol/ui";

/// The one Apps resource this server serves.
pub const BOARD_URI: &str = "ui://mesmer/canon-session-board";

/// The Apps profile MIME type the board is served as.
pub const APP_MIME_TYPE: &str = "text/html;profile=mcp-app";

/// The settings object advertised for the extension: the MIME
/// types this server can serve as Apps.
pub fn extension_settings() -> Map<String, Value> {
    let mut settings = Map::new();
    settings.insert(
        "mimeTypes".to_string(),
        json!(["text/html;profile=mcp-app"]),
    );
    settings
}

/// The resource-level `_meta` for the board: the Apps `ui`
/// object. The page is fully self-contained, so the CSP allows
/// no external origins of any kind and no host permissions are
/// requested.
pub fn resource_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert(
        "ui".to_string(),
        json!({
            "csp": {
                "connectDomains": [],
                "resourceDomains": [],
                "frameDomains": [],
                "baseUriDomains": [],
            },
            "permissions": {},
        }),
    );
    meta
}

/// The tool-level `_meta` linking a tool to its App resource.
pub fn tool_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert("ui".to_string(), json!({"resourceUri": BOARD_URI}));
    meta
}

/// The board as a listable resource.
pub fn board_resource() -> Resource {
    let mut resource = Resource::new(BOARD_URI, "canon-session-board");
    resource.title = Some("Canon / theme-pack + session board".to_string());
    resource.description = Some(
        "Mesmer's canon taxonomy, theme-pack catalogue, consent profiles, \
         playlists, and open sessions rendered as an MCP App — state only: \
         no pack payloads (affirmation lines, cue phrases, disclosure specs) \
         ever ride this surface; lines move only through the gated deliver \
         tools. The same state is available as ordinary text from the \
         canon_show, theme_pack_show, consent_profile_get, and playlist_show \
         tools."
            .to_string(),
    );
    resource.mime_type = Some(APP_MIME_TYPE.to_string());
    resource.meta = Some(resource_ui_meta());
    resource
}

/// Render the board HTML from a live snapshot taken now. The
/// snapshot is the read's whole cost bound: it reads canon,
/// the store, and the in-memory session/run maps — it opens no
/// session, delivers nothing, and writes nothing.
pub fn render_board(state: &Mesmer) -> MesmerResult<String> {
    let snapshot = tools::board_snapshot(state)?;
    let payload = json!({
        "board": snapshot,
        "generated_by": "mesmer canon-session-board (MCP Apps)",
    });
    Ok(embed_payload(&payload))
}

/// Embed a JSON payload in the page. The payload rides in an
/// `application/json` script block; `<` is escaped so a profile
/// id, pack label, or anchor string can never close the block
/// early.
fn embed_payload(payload: &Value) -> String {
    let raw = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    let safe = raw.replace('<', "\\u003c");
    PAGE.replace("__BOARD_PAYLOAD__", &safe)
}

const PAGE: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Mesmer — canon / theme-pack + session board</title>
<style>
  body { font-family: system-ui, sans-serif; margin: 1rem; color: #1a1a1a; }
  h1 { font-size: 1.15rem; margin: 0 0 .25rem; }
  h2 { font-size: 1rem; margin: 1.1rem 0 .4rem; }
  .sub { color: #555; font-size: .85rem; margin-bottom: .75rem; }
  .chips { display: flex; flex-wrap: wrap; gap: .4rem; margin-bottom: .9rem; }
  .chip { border: 1px solid #bbb; border-radius: 999px; padding: .15rem .6rem; font-size: .8rem; }
  table { border-collapse: collapse; width: 100%; font-size: .85rem; }
  th, td { border-bottom: 1px solid #ddd; text-align: left; padding: .3rem .45rem; vertical-align: top; }
  .empty { color: #146c2e; font-size: .85rem; }
  .note { color: #666; font-size: .78rem; }
</style>
</head>
<body>
<h1>Canon / theme-pack + session board</h1>
<div class="sub" id="sub">Loading board…</div>
<div class="note">State only — pack payloads never ride this surface; lines move only through the gated deliver tools, after disclosure.</div>
<h2>Canon classes</h2>
<div class="chips" id="classes"></div>
<h2>Theme packs</h2>
<table>
  <thead><tr><th>Pack</th><th>Classes</th><th>Max intensity</th><th>Grants</th><th>Affirmation sets</th></tr></thead>
  <tbody id="packs"></tbody>
</table>
<h2>Open sessions</h2>
<div id="sessions"></div>
<h2>Consent profiles</h2>
<div id="profiles"></div>
<h2>Playlists</h2>
<div id="playlists"></div>
<script type="application/json" id="board-data">__BOARD_PAYLOAD__</script>
<script>
"use strict";
function esc(s) {
  return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
    return {"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c];
  });
}
function render(payload) {
  var board = payload.board || {};
  var canon = board.canon || {};
  var packs = board.packs || [];
  var sessions = board.sessions || [];
  document.getElementById("sub").textContent =
    "taxonomy " + (canon.taxonomy_version || "?") + " · " +
    packs.length + " packs · " + sessions.length + " open sessions";
  var chips = document.getElementById("classes");
  chips.innerHTML = "";
  (canon.classes || []).forEach(function (c) {
    var span = document.createElement("span");
    span.className = "chip";
    span.textContent = c.id + " · grade " + c.grade + " · max " + c.max_intensity;
    chips.appendChild(span);
  });
  var tbody = document.getElementById("packs");
  tbody.innerHTML = "";
  packs.forEach(function (p) {
    var sets = (p.affirmation_sets || []).map(function (s) {
      return s.id + " (" + s.line_count + " lines)";
    }).join(", ");
    var tr = document.createElement("tr");
    tr.innerHTML =
      "<td>" + esc(p.id) + '<div class="note">' + esc(p.label || "") + "</div></td>" +
      "<td>" + esc((p.classes || []).join(", ")) + "</td>" +
      "<td>" + esc(p.max_intensity) + "</td>" +
      "<td>" + esc((p.requires_grants || []).join(", ")) + "</td>" +
      "<td>" + esc(sets) + "</td>";
    tbody.appendChild(tr);
  });
  function fill(id, items, text) {
    var box = document.getElementById(id);
    box.innerHTML = "";
    if (!items.length) {
      box.innerHTML = '<div class="empty">None.</div>';
      return;
    }
    var ul = document.createElement("ul");
    items.forEach(function (item) {
      var li = document.createElement("li");
      li.textContent = text(item);
      ul.appendChild(li);
    });
    box.appendChild(ul);
  }
  fill("sessions", sessions, function (s) {
    return s.handle + " · profile " + s.profile_id + " · " +
      s.deliveries + " deliveries · " + s.engagement_responses + " engagement responses";
  });
  fill("profiles", board.profiles || [], function (p) {
    var prof = p.profile || {};
    return (prof.id || "?") + " · ceiling " +
      ((prof.envelope || {}).intensity_ceiling != null ? (prof.envelope || {}).intensity_ceiling : "?");
  });
  fill("playlists", board.playlists || [], function (p) {
    var pl = p.playlist || {};
    return (pl.playlist_id || "?") + " · " + ((pl.entries || []).length) +
      " entries" + (p.run ? " · run at entry " + p.run.position : "");
  });
}
var initial = JSON.parse(document.getElementById("board-data").textContent);
render(initial);
// MCP Apps bridge (SEP-1865): when a host renders this page, it
// answers ui/initialize over postMessage; the app may then ask
// the host to call canon_show and push the fresh result back as
// ui/notifications/tool-result. If no host answers, the embedded
// snapshot above stands — degradation is the default. (The
// board itself re-renders only from a fresh resources/read; the
// bridge refresh re-renders the canon section's source tool.)
(function () {
  if (window.parent === window) return;
  var nextId = 1;
  var pending = {};
  window.addEventListener("message", function (ev) {
    var msg = ev.data;
    if (!msg || msg.jsonrpc !== "2.0") return;
    if (msg.id != null && pending[msg.id]) {
      var done = pending[msg.id];
      delete pending[msg.id];
      done(msg.result);
    } else if (msg.method === "ui/notifications/tool-result") {
      var content = (msg.params && msg.params.content) || [];
      for (var i = 0; i < content.length; i++) {
        if (content[i].type === "text") {
          try {
            var fresh = JSON.parse(content[i].text);
            render({board: Object.assign({}, initial.board, {canon: fresh})});
          } catch (e) { /* keep the embedded snapshot */ }
        }
      }
    }
  });
  function send(method, params) {
    return new Promise(function (resolve) {
      var id = nextId++;
      pending[id] = resolve;
      window.parent.postMessage({jsonrpc: "2.0", id: id, method: method, params: params}, "*");
    });
  }
  send("ui/initialize", {
    protocolVersion: "2026-01-26",
    appInfo: {name: "mesmer-canon-session-board", version: "1"},
    appCapabilities: {}
  }).then(function () {
    return send("tools/call", {name: "canon_show", arguments: {}});
  }).then(function (result) {
    var content = (result && result.content) || [];
    for (var i = 0; i < content.length; i++) {
      if (content[i].type === "text") {
        try {
          var fresh = JSON.parse(content[i].text);
          render({board: Object.assign({}, initial.board, {canon: fresh})});
        } catch (e) { /* keep the embedded snapshot */ }
      }
    }
  }).catch(function () { /* embedded snapshot stands */ });
})();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_cannot_close_the_script_block() {
        let payload = json!({"x": "</script><script>alert(1)</script>"});
        let page = embed_payload(&payload);
        // The only literal closing script tags are the template's own two.
        assert_eq!(page.matches("</script>").count(), 2);
        assert!(page.contains("\\u003c/script>"));
    }

    #[test]
    fn board_resource_carries_the_apps_shape() {
        let resource = board_resource();
        assert_eq!(resource.uri, BOARD_URI);
        assert_eq!(resource.mime_type.as_deref(), Some(APP_MIME_TYPE));
        let meta = resource.meta.expect("resource _meta");
        let ui = meta.get("ui").expect("ui object");
        assert_eq!(ui["csp"]["connectDomains"], json!([]));
        assert_eq!(ui["csp"]["resourceDomains"], json!([]));
        assert_eq!(ui["csp"]["frameDomains"], json!([]));
        assert_eq!(ui["csp"]["baseUriDomains"], json!([]));
        assert_eq!(ui["permissions"], json!({}));
    }

    #[test]
    fn extension_settings_name_the_apps_mime_type() {
        let settings = extension_settings();
        assert_eq!(settings["mimeTypes"], json!([APP_MIME_TYPE]));
    }
}
