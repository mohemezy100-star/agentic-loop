//! One embedded HTML/CSS/JS application, served from the binary.
//!
//! No external CDN, fonts, or images: the dashboard works without
//! internet assets. Responsive layout, keyboard accessible (real
//! buttons/inputs, visible focus, skip link, aria-live status).

use crate::server::Response;

// ============================ SETTINGS ============================
pub const TITLE: &str = "agentic-loop";
// ==================================================================

pub fn index() -> Response {
    let mut response = Response::text(200, INDEX_HTML);
    response.content_type = "text/html; charset=utf-8".into();
    response
}

pub const INDEX_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>agentic-loop</title>
<style>
:root{color-scheme:light dark;--bg:#0f1115;--card:#1a1e27;--text:#e8eaf0;--muted:#9aa3b2;--accent:#6ea8fe;--border:#2a3040}
*{box-sizing:border-box}
body{margin:0;font-family:system-ui,-apple-system,"Segoe UI",sans-serif;background:var(--bg);color:var(--text);line-height:1.5}
.skip{position:absolute;left:-999px}.skip:focus{left:1rem;top:1rem;background:var(--accent);color:#000;padding:.5rem 1rem;border-radius:.5rem}
header{display:flex;flex-wrap:wrap;gap:1rem;align-items:center;justify-content:space-between;padding:1rem clamp(1rem,4vw,2.5rem);border-bottom:1px solid var(--border)}
h1{font-size:1.25rem;margin:0}
main{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,20rem),1fr));gap:1rem;padding:1rem clamp(1rem,4vw,2.5rem);max-width:80rem;margin:auto}
section{background:var(--card);border:1px solid var(--border);border-radius:.75rem;padding:1rem}
h2{font-size:1rem;margin:.1rem 0 .75rem}
label{display:block;font-size:.875rem;color:var(--muted);margin:.5rem 0 .25rem}
input,button{font:inherit;border-radius:.5rem;border:1px solid var(--border);padding:.55rem .8rem;width:100%}
input{background:transparent;color:var(--text)}
button{background:var(--accent);color:#08111f;font-weight:600;cursor:pointer;margin-top:.75rem;width:auto}
button:hover{filter:brightness(1.1)}
:focus-visible{outline:3px solid var(--accent);outline-offset:2px}
ul{margin:.25rem 0;padding-left:1.2rem}
.muted{color:var(--muted);font-size:.875rem}
#status{min-height:1.5em}
@media (max-width:40rem){button{width:100%}}
</style>
</head>
<body>
<a class="skip" href="#main">Skip to main content</a>
<header>
  <h1>agentic-loop</h1>
  <p class="muted" id="health" role="status">checking health…</p>
</header>
<main id="main">
  <section aria-labelledby="login-h">
    <h2 id="login-h">Login</h2>
    <form id="login-form">
      <label for="user">User</label>
      <input id="user" name="user" autocomplete="username" required>
      <label for="password">Password</label>
      <input id="password" name="password" type="password" autocomplete="current-password" required>
      <button type="submit">Log in</button>
    </form>
  </section>
  <section aria-labelledby="run-h">
    <h2 id="run-h">New run</h2>
    <form id="run-form">
      <label for="goal">Goal</label>
      <input id="goal" name="goal" placeholder="Build the feature…" required>
      <button type="submit">Start run</button>
    </form>
    <p id="status" role="status" aria-live="polite"></p>
  </section>
  <section aria-labelledby="chat-h">
    <h2 id="chat-h">Chat</h2>
    <div id="chat-log" aria-live="polite"></div>
    <form id="chat-form">
      <label for="chat-input">Message</label>
      <input id="chat-input" name="message" autocomplete="off" required>
      <button type="submit">Send</button>
    </form>
  </section>
  <section aria-labelledby="tasks-h">
    <h2 id="tasks-h">Tasks</h2>
    <ul id="tasks"><li class="muted">loading…</li></ul>
    <label for="run-id">Run ID</label>
    <input id="run-id" name="run-id" placeholder="run-1">
    <button id="run-cancel" type="button">Cancel run</button>
    <button id="run-resume" type="button">Resume run</button>
    <button id="refresh" type="button">Refresh</button>
  </section>
  <section aria-labelledby="approvals-h">
    <h2 id="approvals-h">Approvals</h2>
    <ul id="approvals"><li class="muted">loading…</li></ul>
  </section>
  <section aria-labelledby="providers-h">
    <h2 id="providers-h">Providers</h2>
    <ul id="providers"><li class="muted">loading…</li></ul>
  </section>
  <section aria-labelledby="metrics-h">
    <h2 id="metrics-h">Dashboard</h2>
    <ul id="metrics"><li class="muted">loading…</li></ul>
  </section>
  <section aria-labelledby="explorer-h">
    <h2 id="explorer-h">Project explorer</h2>
    <ul id="explorer"><li class="muted">loading…</li></ul>
    <button id="show-diff" type="button">Show diff</button>
    <pre id="viewer" aria-live="polite"></pre>
  </section>
  <section aria-labelledby="provider-h">
    <h2 id="provider-h">Provider settings</h2>
    <form id="provider-form">
      <label for="provider">Provider</label>
      <select id="provider" name="provider">
        <option value="deepseek">deepseek</option>
        <option value="anthropic">anthropic</option>
        <option value="ollama">ollama</option>
        <option value="mock">mock (explicit, labeled)</option>
      </select>
      <label for="base-url">Base URL</label>
      <input id="base-url" name="base_url" required>
      <label for="model">Model</label>
      <input id="model" name="model" required>
      <label for="temperature">Temperature</label>
      <input id="temperature" name="temperature" type="number" min="0" max="2" step="0.1">
      <label for="budget">Budget (micro-$)</label>
      <input id="budget" name="budget_micros" type="number" min="0">
      <p class="muted" id="key-status">key: unknown</p>
      <button type="submit">Save settings</button>
    </form>
  </section>
  <section aria-labelledby="events-h">
    <h2 id="events-h">Run events</h2>
    <p id="stream-status" class="muted">offline</p>
    <ul id="events"><li class="muted">waiting…</li></ul>
  </section>
  <section aria-labelledby="files-h">
    <h2 id="files-h">Workspace files</h2>
    <ul id="files"><li class="muted">loading…</li></ul>
  </section>
</main>
<script>
"use strict";
const $ = (id) => document.getElementById(id);
let csrfToken = sessionStorage.getItem("agentic_csrf") || "";
async function api(path, options) {
  const headers = {"Content-Type": "application/json", "X-Agentic-Request": "1"};
  if (csrfToken) headers["X-Agentic-CSRF"] = csrfToken;
  const res = await fetch(path, Object.assign({headers}, options || {}));
  const data = await res.json().catch(() => ({}));
  if (data.csrf_token) { csrfToken = data.csrf_token; sessionStorage.setItem("agentic_csrf", csrfToken); }
  if (!res.ok) throw new Error((data.error && data.error.message) || ("HTTP " + res.status));
  return data;
}
function fill(id, items, render) {
  const list = $(id);
  list.replaceChildren();
  if (!items.length) {
    const li = document.createElement("li");
    li.className = "muted"; li.textContent = "none yet";
    list.append(li); return;
  }
  for (const item of items) {
    const li = document.createElement("li");
    li.textContent = render(item);
    list.append(li);
  }
}
async function refresh() {
  try {
    const health = await api("/api/health");
    $("health").textContent = "health: " + health.status + " · v" + health.version;
    const tasks = await api("/api/tasks");
    fill("tasks", tasks.tasks || [], (t) => t.id + " — " + t.status + " — " + t.goal);
    const approvals = await api("/api/approvals");
    fill("approvals", approvals.approvals || [], (a) => a.id + " — " + a.action + " — " + a.decision);
    const providers = await api("/api/providers");
    fill("providers", providers.providers || [], (p) => p.name + (p.configured ? " (configured)" : " (no key)"));
    const m = await api("/api/metrics");
    fill("metrics", [
      "runs: " + m.runs,
      "steps verified: " + m.steps_verified,
      "provider: " + (m.provider || "-"),
      "model: " + (m.model || "-"),
      "tokens raw/sent: " + m.raw_tokens + " / " + m.sent_tokens,
      "cost (micro-$): " + m.cost_micros,
      "compression saved: " + m.compression_saved_percent + "%",
      "errors: " + m.errors
    ], (line) => line);
    const files = await api("/api/files");
    fill("files", files.files || [], (f) => f);
  } catch (err) {
    $("status").textContent = String(err.message || err);
  }
}
$("login-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  try {
    await api("/api/login", {method: "POST", body: JSON.stringify({user: $("user").value, password: $("password").value})});
    $("status").textContent = "logged in";
    await refresh();
  } catch (err) { $("status").textContent = String(err.message || err); }
});
$("run-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  try {
    const run = await api("/api/runs", {method: "POST", body: JSON.stringify({goal: $("goal").value})});
    $("status").textContent = "run " + run.id + " — " + run.status;
    $("goal").value = "";
    await refresh();
  } catch (err) { $("status").textContent = String(err.message || err); }
});
function addChat(role, text) {
  // textContent only: model HTML (e.g. a script tag) renders as
  // harmless text, never as markup. Never inject markup here.
  const line = document.createElement("p");
  const who = document.createElement("strong");
  who.textContent = role + ": ";
  line.append(who, document.createTextNode(text));
  $("chat-log").append(line);
}
$("chat-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const message = $("chat-input").value;
  addChat("you", message);
  $("chat-input").value = "";
  try {
    const reply = await api("/api/chat", {method: "POST", body: JSON.stringify({message})});
    addChat("agent (" + (reply.provider || "?") + "/" + (reply.source || "?") + ")", reply.reply || "");
  } catch (err) { addChat("error", String(err.message || err)); }
});
async function runControl(action) {
  const id = $("run-id").value.trim();
  if (!id) { $("status").textContent = "enter a run ID first"; return; }
  try {
    const run = await api("/api/runs/" + encodeURIComponent(id) + "/" + action, {method: "POST", body: "{}"});
    $("status").textContent = "run " + run.id + " — " + run.status;
    await refresh();
  } catch (err) { $("status").textContent = String(err.message || err); }
}
$("run-cancel").addEventListener("click", () => runControl("cancel"));
$("run-resume").addEventListener("click", () => runControl("resume"));
async function loadExplorer(dir) {
  const data = await api("/api/explorer" + (dir ? "?path=" + encodeURIComponent(dir) : ""));
  const list = $("explorer");
  list.replaceChildren();
  for (const entry of data.entries || []) {
    const li = document.createElement("li");
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = entry.name + (entry.dir ? "/" : "");
    button.addEventListener("click", async () => {
      if (entry.dir) { await loadExplorer(entry.path); return; }
      const file = await api("/api/file?path=" + encodeURIComponent(entry.path));
      $("viewer").textContent = file.content; // numbered lines, text only
    });
    li.append(button);
    list.append(li);
  }
}
$("show-diff").addEventListener("click", async () => {
  const data = await api("/api/diff");
  $("viewer").textContent = data.diff;
});
async function loadProvider() {
  const s = await api("/api/provider-settings");
  $("provider").value = s.provider;
  $("base-url").value = s.base_url;
  $("model").value = s.model;
  $("temperature").value = s.temperature;
  $("budget").value = s.budget_micros;
  $("key-status").textContent = "key (" + s.key_env + "): " + s.key_status;
}
$("provider-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const s = await api("/api/provider-settings", {method: "POST", body: JSON.stringify({
    provider: $("provider").value,
    base_url: $("base-url").value,
    model: $("model").value,
    temperature: Number($("temperature").value),
    budget_micros: Number($("budget").value)
  })});
  $("key-status").textContent = "key (" + s.key_env + "): " + s.key_status;
  $("status").textContent = "provider settings saved";
});
let lastEventId = 0;
const seenSeq = new Set();
let stream = null;
let pollTimer = null;
function renderEvent(seq, text) {
  if (seenSeq.has(seq)) return; // deduplicate by sequence
  seenSeq.add(seq);
  lastEventId = Math.max(lastEventId, seq);
  const li = document.createElement("li");
  li.textContent = "#" + seq + " " + text;
  $("events").append(li);
}
async function pollEvents() {
  try {
    const res = await fetch("/api/events?run=run-1&after=" + lastEventId);
    const body = await res.text();
    for (const block of body.split("\n\n")) {
      const idLine = block.split("\n").find((l) => l.startsWith("id: "));
      const dataLine = block.split("\n").find((l) => l.startsWith("data: "));
      if (!idLine || !dataLine) continue;
      renderEvent(Number(idLine.slice(4)), dataLine.slice(6));
    }
  } catch (err) { /* polling fallback retries */ }
}
function startPolling() {
  if (pollTimer) return;
  $("stream-status").textContent = "offline (polling)";
  pollTimer = setInterval(pollEvents, 1000);
  pollEvents();
}
function startStream() {
  if (!window.EventSource) { startPolling(); return; }
  stream = new EventSource("/api/stream");
  stream.onopen = () => { $("stream-status").textContent = "live"; };
  stream.onerror = () => {
    $("stream-status").textContent = "reconnecting";
    if (stream.readyState === EventSource.CLOSED) startPolling();
  };
  for (const name of ["snapshot", "resync", "task", "tool", "provider", "approval", "metrics", "progress", "error", "message"]) {
    stream.addEventListener(name, (event) => {
      try {
        const parsed = JSON.parse(event.data);
        if (name === "resync") { seenSeq.clear(); refresh(); }
        renderEvent(parsed.seq, parsed.kind + " " + parsed.data);
        if (["task", "approval", "metrics", "provider"].includes(name)) refresh();
      } catch (err) { /* ignore malformed frame */ }
    });
  }
}
window.addEventListener("pagehide", () => { if (stream) stream.close(); });
startStream();
loadProvider();
loadExplorer("");
$("refresh").addEventListener("click", refresh);
refresh();
// Refresh at most once per second; no chart library.
setInterval(refresh, 1000);
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_loads_offline_from_binary() {
        assert!(INDEX_HTML.contains("<title>agentic-loop</title>"));
        assert!(!INDEX_HTML.contains("http://"));
        assert!(!INDEX_HTML.contains("https://"));
        assert!(!INDEX_HTML.contains("cdn"));
        let response = index();
        assert_eq!(response.status, 200);
        assert!(response.content_type.starts_with("text/html"));
    }

    #[test]
    fn responsive_and_keyboard_accessible() {
        assert!(INDEX_HTML.contains("width=device-width"));
        assert!(INDEX_HTML.contains(":focus-visible"));
        assert!(INDEX_HTML.contains("aria-live"));
        assert!(INDEX_HTML.contains("Skip to main content"));
        assert!(INDEX_HTML.contains("/api/runs"));
        // Model HTML is escaped: rendering is textContent-only.
        assert!(INDEX_HTML.contains("createTextNode"));
        assert!(!INDEX_HTML.contains("innerHTML"));
        assert!(INDEX_HTML.contains("/api/chat"));
    }
}
