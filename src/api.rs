//! JSON API routing: health, runs, tasks, files, providers,
//! settings, approvals.
//!
//! Strict JSON in, one consistent error envelope out:
//! `{"error":{"code":"...","message":"..."}}` — messages are
//! redacted and never expose stack traces or internals.
//! `POST /api/runs` returns 201 with the run ID and status.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::auth::{session_cookie, token_from_cookie, Auth};
use crate::budget::{estimate_cost_micros, estimate_tokens};
use crate::config::SETTINGS;
use crate::json::{parse, stringify, Value};
use crate::policy::{classify, Decision};
use crate::redact::redact;
use crate::server::{Handler, Request, Response};
use crate::tasks::{Task, Tasks};

// ============================ SETTINGS ============================
pub const MAX_FILES_LISTED: usize = 200;
const PROVIDERS: [&str; 4] = ["deepseek", "anthropic", "ollama", "mock"];
// ==================================================================

#[derive(Clone)]
struct Approval {
    id: String,
    action: String,
    detail: String,
    decision: String,
}

#[derive(Default)]
pub struct Metrics {
    pub provider: String,
    pub model: String,
    pub raw_tokens: u64,
    pub sent_tokens: u64,
    pub errors: u64,
}

impl Metrics {
    pub fn compression_saved_percent(&self) -> u64 {
        if self.raw_tokens == 0 {
            return 0;
        }
        100 - (self.sent_tokens.min(self.raw_tokens) * 100 / self.raw_tokens)
    }
}

#[derive(Clone)]
pub struct ProviderSettings {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub temperature: f64,
    pub budget_micros: u64,
    pub key_env: String,
}

impl Default for ProviderSettings {
    fn default() -> Self {
        ProviderSettings {
            provider: "deepseek".into(),
            base_url: "https://api.deepseek.com".into(),
            model: "deepseek-chat".into(),
            temperature: 0.2,
            budget_micros: 5_000_000,
            key_env: "DEEPSEEK_API_KEY".into(),
        }
    }
}

/// Masked key status: only the last 4 characters, never the key.
pub fn masked_key(key_env: &str) -> String {
    match std::env::var(key_env) {
        Ok(value) if value.chars().count() > 4 => {
            let last4: String = value.chars().skip(value.chars().count() - 4).collect();
            format!("set ****{last4}")
        }
        Ok(_) => "set ****".into(),
        Err(_) => "not set".into(),
    }
}

pub struct Api {
    tasks: Tasks,
    workspace: PathBuf,
    approvals: Mutex<Vec<Approval>>,
    auth: Mutex<Option<Auth>>,
    counter: AtomicUsize,
    metrics: Mutex<Metrics>,
    provider: Mutex<ProviderSettings>,
    events: Mutex<crate::events::EventLog>,
    persist: Option<crate::persist::Store>,
    hub: Mutex<crate::events::Hub>,
}

impl Api {
    pub fn new(tasks_file: &Path, workspace: &Path) -> Api {
        // Persistence (step 84): restore settings + events. Corrupt
        // data fails closed: saving is disabled, file preserved.
        let store = crate::persist::Store::open(workspace, crate::persist::DATA_DIR).ok();
        let loaded = store.as_ref().and_then(|store| store.load().ok());
        let persist = if loaded.is_some() { store } else { None };
        let mut provider = ProviderSettings::default();
        let mut events = crate::events::EventLog::new();
        if let Some(snapshot) = &loaded {
            provider = ProviderSettings {
                provider: snapshot.settings.provider.clone(),
                base_url: snapshot.settings.base_url.clone(),
                model: snapshot.settings.model.clone(),
                temperature: snapshot.settings.temperature,
                budget_micros: snapshot.settings.budget_micros,
                key_env: snapshot.settings.key_env.clone(),
            };
            events.restore(&snapshot.events);
        }
        Api {
            tasks: Tasks::new(tasks_file),
            workspace: workspace.to_path_buf(),
            approvals: Mutex::new(Vec::new()),
            auth: Mutex::new(None),
            counter: AtomicUsize::new(1),
            metrics: Mutex::new(Metrics::default()),
            provider: Mutex::new(provider),
            events: Mutex::new(events),
            persist,
            hub: Mutex::new(crate::events::Hub::default()),
        }
    }

    /// Persist memory/tasks/events/non-secret settings. No secrets,
    /// no sessions. Disabled when stored data was corrupt.
    fn persist_snapshot(&self) {
        let Some(store) = &self.persist else { return };
        let settings = self.provider.lock().unwrap_or_else(|e| e.into_inner());
        let snapshot = crate::persist::Snapshot {
            memory: crate::memory::Memory::new(&self.workspace.join(crate::memory::DEFAULT_FILE))
                .load()
                .unwrap_or_default(),
            tasks: self.tasks.load().unwrap_or_default(),
            events: self.events.lock().unwrap_or_else(|e| e.into_inner()).all(),
            settings: crate::persist::Settings {
                provider: settings.provider.clone(),
                base_url: settings.base_url.clone(),
                model: settings.model.clone(),
                temperature: settings.temperature,
                budget_micros: settings.budget_micros,
                key_env: settings.key_env.clone(),
            },
        };
        drop(settings);
        let _ = store.save(&snapshot);
    }

    /// Require login for every route except health and login.
    pub fn with_auth(mut self, user: &str, password: &str) -> Api {
        self.auth = Mutex::new(Some(Auth::new(user, password)));
        self
    }

    pub fn try_with_auth(mut self, user: &str, password: &str) -> crate::error::Result<Api> {
        self.auth = Mutex::new(Some(Auth::try_new(user, password)?));
        Ok(self)
    }

    pub fn with_auth_hash(mut self, user: &str, encoded: &str) -> crate::error::Result<Api> {
        self.auth = Mutex::new(Some(Auth::from_hash(user, encoded)?));
        Ok(self)
    }

    pub fn auth_configured(&self) -> bool {
        self.auth
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    pub fn handler(self) -> Handler {
        let api = Arc::new(self);
        Arc::new(move |request| api.route(request))
    }

    pub fn route(&self, request: &Request) -> Response {
        let path = request.path.split('?').next().unwrap_or("").to_string();
        let mut response = self.route_inner(request, &path);
        if crate::http_headers::apply(request, &path, &mut response) {
            response.status = 304;
            response.body.clear();
        }
        response
    }

    fn route_inner(&self, request: &Request, path: &str) -> Response {
        if let Some(rejected) = self.dashboard_boundary(request, path) {
            return rejected;
        }
        if path == "/api/login" && request.method == "POST" {
            return self.login(request);
        }
        if path == "/api/logout" && request.method == "POST" {
            return self.logout(request);
        }
        if path == "/" && request.method == "GET" {
            return crate::frontend::index();
        }
        if path != "/api/health" && path != "/health" && !self.authorized(request) {
            return error(401, "unauthorized", "login required");
        }
        match (request.method.as_str(), path) {
            ("GET", "/api/health") | ("GET", "/health") => ok(obj(vec![
                ("status", text("ok")),
                ("version", text(env!("CARGO_PKG_VERSION"))),
            ])),
            ("POST", "/api/runs") => self.create_run(request),
            ("POST", "/api/chat") => self.chat(request),
            ("GET", "/api/runs") | ("GET", "/api/tasks") => self.list_tasks(),
            ("GET", "/api/files") => self.list_files(),
            ("GET", "/api/providers") => ok(obj(vec![(
                "providers",
                Value::Array(
                    PROVIDERS
                        .iter()
                        .map(|name| {
                            obj(vec![
                                ("name", text(name)),
                                ("configured", Value::Bool(provider_configured(name))),
                            ])
                        })
                        .collect(),
                ),
            )])),
            ("GET", "/api/metrics") => self.metrics(),
            ("GET", "/api/explorer") => self.explorer(request),
            ("GET", "/api/file") => self.file(request),
            ("GET", "/api/diff") => self.diff(),
            ("GET", "/api/provider-settings") => self.provider_settings(),
            ("POST", "/api/provider-settings") => self.update_provider_settings(request),
            ("GET", "/api/events") => self.events(request),
            ("GET", "/api/stream") => self.stream(request),
            ("GET", "/api/settings") => ok(obj(vec![
                ("workspace", text(SETTINGS.workspace)),
                ("state_token_budget", num(SETTINGS.state_token_budget)),
                ("ui_port", num(SETTINGS.ui_port as usize)),
                (
                    "command_timeout_secs",
                    num(SETTINGS.command_timeout_secs as usize),
                ),
            ])),
            ("GET", "/api/approvals") => self.list_approvals(),
            ("POST", "/api/approvals") => self.request_approval(request),
            _ => self.run_control(request.method.as_str(), path),
        }
    }

    fn run_control(&self, method: &str, path: &str) -> Response {
        let parts: Vec<&str> = path.split('/').collect();
        if method != "POST" || parts.len() != 5 || parts[1] != "api" || parts[2] != "runs" {
            return error(404, "not_found", "route not found");
        }
        let result = match parts[4] {
            "cancel" => self.tasks.cancel(parts[3]),
            "resume" => self.tasks.resume(parts[3]),
            _ => return error(404, "not_found", "route not found"),
        };
        match result {
            Ok(task) => ok(task_json(&task)),
            Err(_) => error(404, "not_found", "run not found or not resumable"),
        }
    }

    /// Dashboard boundary: loopback Host only (DNS-rebinding
    /// defense), no cross-site mutations, custom header required,
    /// per-session CSRF when auth is configured. No CORS emitted.
    fn dashboard_boundary(&self, request: &Request, path: &str) -> Option<Response> {
        if let Some(host) = request.header("host") {
            let name = host
                .strip_prefix('[')
                .and_then(|h| h.split(']').next())
                .unwrap_or_else(|| host.split(':').next().unwrap_or(""));
            if !matches!(
                name.to_ascii_lowercase().as_str(),
                "127.0.0.1" | "localhost" | "::1"
            ) {
                return Some(error(403, "denied", "host not allowed"));
            }
        }
        let mutating = matches!(request.method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE");
        if !mutating {
            // Read-only stream: same-origin when headers present,
            // never tokens in the query string. No custom header
            // (EventSource cannot send one); mutations unchanged.
            if path == "/api/stream" {
                if request.path.contains("token=") {
                    return Some(error(403, "denied", "query tokens not accepted"));
                }
                if let Some(origin) = request.header("origin") {
                    let ok = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
                        .iter()
                        .any(|prefix| {
                            origin == *prefix
                                || origin
                                    .strip_prefix(prefix)
                                    .map(|rest| rest.starts_with(':'))
                                    .unwrap_or(false)
                        });
                    if !ok {
                        return Some(error(403, "denied", "cross-site origin rejected"));
                    }
                }
                if request
                    .header("sec-fetch-site")
                    .map(|site| site.eq_ignore_ascii_case("cross-site"))
                    .unwrap_or(false)
                {
                    return Some(error(403, "denied", "cross-site request rejected"));
                }
            }
            return None; // GET never changes state
        }
        if let Some(origin) = request.header("origin") {
            let ok = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
                .iter()
                .any(|prefix| {
                    origin == *prefix
                        || origin
                            .strip_prefix(prefix)
                            .map(|rest| rest.starts_with(':'))
                            .unwrap_or(false)
                });
            if !ok {
                return Some(error(403, "denied", "cross-site origin rejected"));
            }
        }
        if let Some(site) = request.header("sec-fetch-site") {
            if site.eq_ignore_ascii_case("cross-site") {
                return Some(error(403, "denied", "cross-site request rejected"));
            }
        }
        if request.header("x-agentic-request") != Some("1") {
            return Some(error(403, "denied", "missing X-Agentic-Request header"));
        }
        if path != "/api/login" && self.auth_configured() && self.authorized(request) {
            let csrf_ok = request
                .header("cookie")
                .and_then(token_from_cookie)
                .map(|token| {
                    let csrf = request.header("x-agentic-csrf").unwrap_or("");
                    let mut auth = self.auth.lock().unwrap_or_else(|e| e.into_inner());
                    match &mut *auth {
                        Some(auth) => auth.csrf_valid(token, csrf),
                        None => true,
                    }
                })
                .unwrap_or(false);
            if !csrf_ok {
                return Some(error(403, "denied", "missing or invalid CSRF token"));
            }
        }
        None
    }

    fn logout(&self, request: &Request) -> Response {
        self.hub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .close_all();
        if let Some(token) = request.header("cookie").and_then(token_from_cookie) {
            let mut auth = self.auth.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(auth) = &mut *auth {
                auth.logout(token);
            }
        }
        let mut response = ok(obj(vec![("status", text("logged_out"))]));
        response.headers.push((
            "Set-Cookie".into(),
            "agentic_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0".into(),
        ));
        response
    }

    fn authorized(&self, request: &Request) -> bool {
        let mut auth = self.auth.lock().unwrap_or_else(|e| e.into_inner());
        match &mut *auth {
            None => true, // no credentials configured: local open mode
            Some(auth) => request
                .header("cookie")
                .and_then(token_from_cookie)
                .map(|token| auth.valid_session(token))
                .unwrap_or(false),
        }
    }

    fn login(&self, request: &Request) -> Response {
        let body = match strict_json(request) {
            Ok(body) => body,
            Err(response) => return response,
        };
        let user = body.get("user").and_then(Value::as_str).unwrap_or("");
        let password = body.get("password").and_then(Value::as_str).unwrap_or("");
        let mut auth = self.auth.lock().unwrap_or_else(|e| e.into_inner());
        match &mut *auth {
            None => error(400, "invalid", "auth is not configured"),
            Some(auth) => match auth.login_at(
                user,
                password,
                "127.0.0.1",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
            ) {
                Some((token, csrf)) => {
                    let mut response = ok(obj(vec![
                        ("status", text("logged_in")),
                        ("csrf_token", text(&csrf)),
                    ]));
                    response
                        .headers
                        .push(("Set-Cookie".into(), session_cookie(&token)));
                    response
                }
                None => error(401, "unauthorized", "invalid credentials"),
            },
        }
    }

    fn chat(&self, request: &Request) -> Response {
        let body = match strict_json(request) {
            Ok(body) => body,
            Err(response) => return response,
        };
        let message = body.get("message").and_then(Value::as_str).unwrap_or("");
        if message.trim().is_empty() || message.chars().count() > 4000 {
            return error(400, "invalid", "message is required (max 4000 chars)");
        }
        let settings = self
            .provider
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        match live_chat(&settings, message) {
            Ok((provider, model, reply, usage)) => {
                let raw = estimate_tokens(message);
                let sent = estimate_tokens(&crate::compress::compress(message, 512).text);
                let mut metrics = self.metrics.lock().unwrap_or_else(|e| e.into_inner());
                metrics.provider = provider.clone();
                metrics.model = model.clone();
                metrics.raw_tokens += raw;
                metrics.sent_tokens += sent;
                let _ = usage;
                ok(obj(vec![
                    ("reply", text(&reply)),
                    ("provider", text(&provider)),
                    ("model", text(&model)),
                    (
                        "source",
                        text(if provider == "mock" { "mock" } else { "live" }),
                    ),
                ]))
            }
            Err(e) => {
                let mut metrics = self.metrics.lock().unwrap_or_else(|e| e.into_inner());
                metrics.errors += 1;
                metrics.provider = settings.provider.clone();
                metrics.model = settings.model.clone();
                drop(metrics);
                provider_error(&e)
            }
        }
    }

    fn explorer(&self, request: &Request) -> Response {
        let dir = query_param(request, "path").unwrap_or_default();
        let base = if dir.is_empty() {
            match self.workspace.canonicalize() {
                Ok(path) => path,
                Err(_) => return error(500, "io", "workspace unavailable"),
            }
        } else {
            match crate::tools::read::resolve(&self.workspace, &dir) {
                Ok(path) => path,
                Err(_) => return error(403, "denied", "path escapes workspace"),
            }
        };
        let mut entries: Vec<Value> = Vec::new();
        if let Ok(read) = std::fs::read_dir(&base) {
            let mut names: Vec<(String, bool)> = read
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name == ".git" || name == "target" {
                        return None;
                    }
                    let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    Some((name, is_dir))
                })
                .collect();
            names.sort();
            names.truncate(500); // maximum 500 files listed
            for (name, is_dir) in names {
                let path = if dir.is_empty() {
                    name.clone()
                } else {
                    format!("{dir}/{name}")
                };
                entries.push(obj(vec![
                    ("name", text(&name)),
                    ("path", text(&path)),
                    ("dir", Value::Bool(is_dir)),
                ]));
            }
        }
        ok(obj(vec![("entries", Value::Array(entries))]))
    }

    fn file(&self, request: &Request) -> Response {
        let path = query_param(request, "path").unwrap_or_default();
        match crate::tools::read::read_range(&self.workspace, &path, 1, 500) {
            Ok(content) => ok(obj(vec![
                ("path", text(&path)),
                ("content", text(&content)),
            ])),
            Err(_) => error(403, "denied", "path escapes workspace or unreadable"),
        }
    }

    fn diff(&self) -> Response {
        match crate::tools::git::diff() {
            Ok(diff) => ok(obj(vec![("diff", text(&diff))])),
            Err(_) => ok(obj(vec![("diff", text("no diff available"))])),
        }
    }

    fn provider_settings(&self) -> Response {
        let settings = self.provider.lock().unwrap_or_else(|e| e.into_inner());
        ok(obj(vec![
            ("provider", text(&settings.provider)),
            ("base_url", text(&settings.base_url)),
            ("model", text(&settings.model)),
            ("temperature", Value::Number(settings.temperature)),
            ("budget_micros", num(settings.budget_micros as usize)),
            ("key_env", text(&settings.key_env)),
            ("key_status", text(&masked_key(&settings.key_env))),
        ]))
    }

    fn update_provider_settings(&self, request: &Request) -> Response {
        let body = match strict_json(request) {
            Ok(body) => body,
            Err(response) => return response,
        };
        // Keys are never accepted or returned here: env only.
        if body.get("api_key").is_some() || body.get("key").is_some() {
            return error(400, "invalid", "keys come from the environment only");
        }
        let mut settings = self.provider.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(value) = body.get("provider").and_then(Value::as_str) {
            if !PROVIDERS.contains(&value) {
                return error(400, "invalid", "unknown provider");
            }
            settings.provider = value.to_string();
        }
        if let Some(value) = body.get("base_url").and_then(Value::as_str) {
            let loopback_http =
                value.starts_with("http://") && crate::providers::ollama::is_loopback_url(value);
            if loopback_http {
                if value.contains(['?', '#']) || value.contains('@') {
                    return error(
                        400,
                        "invalid",
                        "base_url query/fragment/credentials rejected",
                    );
                }
            } else {
                // HTTPS, no credentials/query/fragment (SSRF parse).
                match crate::ssrf::parse_https(value) {
                    Ok(parsed) => {
                        let canonical = matches!(
                            parsed.host.as_str(),
                            "api.deepseek.com" | "api.anthropic.com"
                        );
                        if !canonical
                            && std::env::var("AGENTIC_ALLOW_CUSTOM_PROVIDER_URL").as_deref()
                                != Ok("1")
                        {
                            return error(
                                403,
                                "denied",
                                "custom provider host requires AGENTIC_ALLOW_CUSTOM_PROVIDER_URL=1",
                            );
                        }
                    }
                    Err(_) => {
                        return error(
                            400,
                            "invalid",
                            "base_url must be https without credentials, query, or fragment",
                        )
                    }
                }
            }
            settings.base_url = value.to_string();
        }
        if let Some(value) = body.get("model").and_then(Value::as_str) {
            settings.model = value.to_string();
        }
        if let Some(Value::Number(value)) = body.get("temperature") {
            if !(0.0..=2.0).contains(value) {
                return error(400, "invalid", "temperature must be 0..=2");
            }
            settings.temperature = *value;
        }
        if let Some(Value::Number(value)) = body.get("budget_micros") {
            settings.budget_micros = value.max(0.0) as u64;
        }
        if let Some(value) = body.get("key_env").and_then(Value::as_str) {
            settings.key_env = value.to_string();
        }
        drop(settings);
        self.persist_snapshot();
        self.provider_settings()
    }

    fn events(&self, request: &Request) -> Response {
        let run = query_param(request, "run").unwrap_or_else(|| "run-1".into());
        let after: u64 = query_param(request, "after")
            .and_then(|value| value.parse().ok())
            .or_else(|| {
                request
                    .header("last-event-id")
                    .and_then(|value| value.parse().ok())
            })
            .unwrap_or(0);
        let log = self.events.lock().unwrap_or_else(|e| e.into_inner());
        let mut response = Response::text(200, &log.replay_sse(&run, after));
        response.content_type = "text/event-stream".into();
        response
            .headers
            .push(("Cache-Control".into(), "no-cache".into()));
        response
    }

    /// GET /api/stream: snapshot then live deltas, Last-Event-ID
    /// resume from retention, explicit resync on gap/invalid.
    fn stream(&self, request: &Request) -> Response {
        let receiver = {
            let mut hub = self.hub.lock().unwrap_or_else(|e| e.into_inner());
            match hub.subscribe() {
                Some(receiver) => receiver,
                None => return error(503, "busy", "too many stream clients"),
            }
        };
        let log = self.events.lock().unwrap_or_else(|e| e.into_inner());
        let last = log.last_seq();
        let mut body = format!("retry: {}\n\n", crate::events::RETRY_MS);
        match request.header("last-event-id") {
            None => body.push_str(&crate::events::snapshot_frame(last, false)),
            Some(raw) => match raw.parse::<u64>() {
                Ok(seq) => match log.replay_after(seq) {
                    Some(events) => {
                        for event in events {
                            body.push_str(&event.to_sse());
                        }
                    }
                    None => body.push_str(&crate::events::snapshot_frame(last, true)),
                },
                Err(_) => body.push_str(&crate::events::snapshot_frame(last, true)),
            },
        }
        drop(log);
        let mut response = Response::text(200, &body);
        response.content_type = "text/event-stream; charset=utf-8".into();
        response
            .headers
            .push(("Cache-Control".into(), "no-store".into()));
        response.stream = Some(receiver);
        response
    }

    pub fn stream_clients(&self) -> usize {
        self.hub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .client_count()
    }

    pub fn record_event(&self, run_id: &str, kind: &str, data: &str) {
        let event = {
            let mut log = self.events.lock().unwrap_or_else(|e| e.into_inner());
            log.record(run_id, kind, data)
        };
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        self.hub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .publish(&event, now_ms);
        self.persist_snapshot();
    }

    fn metrics(&self) -> Response {
        let tasks = self.tasks.load().unwrap_or_default();
        let steps: usize = tasks.iter().map(|task| task.verified_steps).sum();
        let metrics = self.metrics.lock().unwrap_or_else(|e| e.into_inner());
        ok(obj(vec![
            ("runs", num(tasks.len())),
            ("steps_verified", num(steps)),
            ("provider", text(&metrics.provider)),
            ("model", text(&metrics.model)),
            ("raw_tokens", num(metrics.raw_tokens as usize)),
            ("sent_tokens", num(metrics.sent_tokens as usize)),
            (
                "cost_micros",
                num(estimate_cost_micros(metrics.sent_tokens, 0) as usize),
            ),
            (
                "compression_saved_percent",
                num(metrics.compression_saved_percent() as usize),
            ),
            ("errors", num(metrics.errors as usize)),
        ]))
    }

    fn create_run(&self, request: &Request) -> Response {
        let body = match strict_json(request) {
            Ok(body) => body,
            Err(response) => return response,
        };
        let goal = match body.get("goal").and_then(Value::as_str) {
            Some(goal) if !goal.trim().is_empty() => goal.to_string(),
            _ => return error(400, "invalid", "goal is required"),
        };
        let id = format!("run-{}", self.counter.fetch_add(1, Ordering::SeqCst));
        self.record_event(&id, "run_created", &goal);
        match self.tasks.create(&id, &goal, 1) {
            Ok(task) => Response::json(
                201,
                render(obj(vec![
                    ("id", text(&task.id)),
                    ("status", text(task.status.as_str())),
                    ("goal", text(&task.goal)),
                ])),
            ),
            Err(e) => error(400, "invalid", &format!("{e}")),
        }
    }

    fn list_tasks(&self) -> Response {
        match self.tasks.load() {
            Ok(tasks) => ok(obj(vec![(
                "tasks",
                Value::Array(tasks.iter().map(task_json).collect()),
            )])),
            Err(e) => error(500, "internal", &format!("{e}")),
        }
    }

    fn list_files(&self) -> Response {
        let mut names: Vec<String> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&self.workspace) {
            for entry in entries.flatten() {
                if names.len() >= MAX_FILES_LISTED {
                    break;
                }
                names.push(entry.file_name().to_string_lossy().to_string());
            }
        }
        names.sort();
        ok(obj(vec![(
            "files",
            Value::Array(names.iter().map(|n| text(n)).collect()),
        )]))
    }

    fn list_approvals(&self) -> Response {
        let approvals = self.approvals.lock().unwrap_or_else(|e| e.into_inner());
        ok(obj(vec![(
            "approvals",
            Value::Array(
                approvals
                    .iter()
                    .map(|a| {
                        obj(vec![
                            ("id", text(&a.id)),
                            ("action", text(&a.action)),
                            ("detail", text(&a.detail)),
                            ("decision", text(&a.decision)),
                        ])
                    })
                    .collect(),
            ),
        )]))
    }

    fn request_approval(&self, request: &Request) -> Response {
        let body = match strict_json(request) {
            Ok(body) => body,
            Err(response) => return response,
        };
        let action = body.get("action").and_then(Value::as_str).unwrap_or("");
        let detail = body.get("detail").and_then(Value::as_str).unwrap_or("");
        if action.is_empty() {
            return error(400, "invalid", "action is required");
        }
        let decision = classify(action, detail);
        let id = format!("approval-{}", self.counter.fetch_add(1, Ordering::SeqCst));
        if decision == Decision::Approve {
            let mut approvals = self.approvals.lock().unwrap_or_else(|e| e.into_inner());
            approvals.push(Approval {
                id: id.clone(),
                action: action.to_string(),
                detail: redact(detail),
                decision: "pending".into(),
            });
        }
        ok(obj(vec![
            ("id", text(&id)),
            ("decision", text(decision.as_str())),
        ]))
    }
}

/// Route chat to the explicitly selected provider and call it live.
/// No echo fallback: every failure is an explicit error.
/// Canonical host an env key is bound to, per provider.
pub fn canonical_host(provider: &str) -> Option<&'static str> {
    match provider {
        "deepseek" => Some("api.deepseek.com"),
        "anthropic" => Some("api.anthropic.com"),
        _ => None,
    }
}

/// Env key name to actually use: stripped (empty) for custom hosts
/// unless both opt-ins are set. The key never reaches a changed
/// host by default.
pub fn effective_key_env(settings: &ProviderSettings) -> String {
    let host = crate::ssrf::parse_https(&settings.base_url)
        .map(|parsed| parsed.host)
        .unwrap_or_default();
    if Some(host.as_str()) == canonical_host(&settings.provider) {
        return settings.key_env.clone();
    }
    // Literal loopback is the local trust boundary (Ollama/fake
    // transport tests); remote changed hosts get no key by default.
    if crate::providers::ollama::is_loopback_url(&settings.base_url) {
        return settings.key_env.clone();
    }
    let custom_allowed = std::env::var("AGENTIC_ALLOW_CUSTOM_PROVIDER_URL").as_deref() == Ok("1");
    let key_allowed = std::env::var("AGENTIC_ALLOW_KEY_TO_CUSTOM_HOST").as_deref() == Ok("1");
    if custom_allowed && key_allowed {
        settings.key_env.clone()
    } else {
        String::new() // stripped: provider fails missing-key, sends nothing
    }
}

fn live_chat(
    settings: &ProviderSettings,
    message: &str,
) -> crate::error::Result<(String, String, String, crate::provider::Usage)> {
    use crate::provider::{ChatRequest, Provider};
    use crate::providers::{
        anthropic::Anthropic,
        mock::{Mock, Script},
        ollama::Ollama,
        openai_compat::OpenAiCompat,
    };
    use crate::types::{Message, Role};

    // Router sees only the selected provider as available, so the
    // selection is explicit (mock included) and never substituted.
    let mut candidates = crate::router::default_candidates();
    candidates.push(crate::router::Candidate {
        name: "mock".into(),
        cost_micros_per_1k: 0,
        latency_ms: 0,
        context_tokens: 32_000,
        strength: 1,
        failures: 0,
        available: false,
    });
    for candidate in &mut candidates {
        candidate.available = candidate.name == settings.provider;
    }
    let route = crate::router::route(
        crate::router::Task::Chat,
        &candidates,
        estimate_tokens(message),
        0,
    )?;
    let request = ChatRequest::new(vec![Message::new(Role::User, message)?]);
    let mut provider: Box<dyn Provider> = match route.model.as_str() {
        "deepseek" => Box::new(OpenAiCompat::new(
            "deepseek",
            &settings.base_url,
            &settings.model,
            &effective_key_env(settings),
        )),
        "anthropic" => Box::new(Anthropic::with_key_env(
            &settings.base_url,
            &settings.model,
            &effective_key_env(settings),
        )),
        "ollama" => Box::new(Ollama::new(&settings.base_url, &settings.model)?),
        "mock" => Box::new(Mock::new(vec![Script::Final(
            "mock reply: no live model was called".into(),
        )])),
        _ => {
            return Err(crate::error::Error::Blocked(format!(
                "no provider configured: {}",
                settings.provider
            )))
        }
    };
    let mut breaker = crate::retry::Breaker::new();
    let response = crate::retry::run(
        &mut breaker,
        81,
        || provider.chat(&request),
        std::thread::sleep,
    )?;
    Ok((
        route.model,
        settings.model.clone(),
        response.message.content().to_string(),
        response.usage,
    ))
}

fn provider_error(err: &crate::error::Error) -> Response {
    use crate::error::Error;
    let (status, code) = match err {
        Error::Auth(_) | Error::MissingKey(_) | Error::EmptyKey(_) => (502, "provider_auth"),
        Error::Timeout(_) => (504, "provider_timeout"),
        Error::Invalid(_) => (502, "provider_invalid"),
        Error::Blocked(_) | Error::Denied(_) => (503, "provider_unavailable"),
        _ => (502, "provider_error"),
    };
    error(status, code, &format!("{err}"))
}

fn provider_configured(name: &str) -> bool {
    // Presence only; secret values are never read into a response.
    match name {
        "deepseek" => std::env::var_os("DEEPSEEK_API_KEY").is_some(),
        "anthropic" => std::env::var_os("ANTHROPIC_API_KEY").is_some(),
        _ => true, // ollama and mock need no key
    }
}

fn strict_json(request: &Request) -> Result<Value, Response> {
    parse(&request.body).map_err(|_| error(400, "invalid_json", "body is not strict JSON"))
}

fn task_json(task: &Task) -> Value {
    obj(vec![
        ("id", text(&task.id)),
        ("goal", text(&task.goal)),
        ("status", text(task.status.as_str())),
        ("verified_steps", num(task.verified_steps)),
        ("total_steps", num(task.total_steps)),
    ])
}

fn query_param(request: &Request, name: &str) -> Option<String> {
    let query = request.path.split('?').nth(1)?;
    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            if key == name {
                return Some(percent_decode(value));
            }
        }
    }
    None
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn obj(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn text(value: &str) -> Value {
    Value::String(value.to_string())
}

fn num(value: usize) -> Value {
    Value::Number(value as f64)
}

fn render(value: Value) -> String {
    stringify(&value).unwrap_or_else(|_| "{}".into())
}

fn ok(value: Value) -> Response {
    Response::json(200, render(value))
}

/// The one error envelope. Redacted, no stack traces, ever.
fn error(status: u16, code: &str, message: &str) -> Response {
    Response::json(
        status,
        render(obj(vec![(
            "error",
            obj(vec![
                ("code", text(code)),
                ("message", text(&redact(message))),
            ]),
        )])),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_match_recorded_run_data() {
        let metrics = Metrics {
            raw_tokens: 10_000,
            sent_tokens: 3_200,
            ..Metrics::default()
        };
        assert_eq!(metrics.compression_saved_percent(), 68);
    }

    #[test]
    fn explorer_blocks_traversal() {
        let api = api("explorer");
        for path in [
            "/api/file?path=../secret.txt",
            "/api/file?path=%2e%2e%2fsecret.txt",
            "/api/file?path=/etc/passwd",
            "/api/explorer?path=..",
        ] {
            let response = api.route(&request("GET", path, ""));
            assert_eq!(response.status, 403, "{path}");
        }
        let ok = api.route(&request("GET", "/api/explorer", ""));
        assert_eq!(ok.status, 200);
    }

    #[test]
    fn settings_never_return_full_secret() {
        std::env::set_var("AGENTIC_TEST_KEY", "sk-testsecret1234wxyz");
        assert_eq!(masked_key("AGENTIC_TEST_KEY"), "set ****wxyz");
        let api = api("settings");
        let update = api.route(&request(
            "POST",
            "/api/provider-settings",
            r#"{"key_env":"AGENTIC_TEST_KEY","model":"m1","temperature":0.5}"#,
        ));
        assert_eq!(update.status, 200);
        assert!(update.body.contains("****wxyz"));
        assert!(!update.body.contains("sk-testsecret1234wxyz"));
        let get = api.route(&request("GET", "/api/provider-settings", ""));
        assert!(!get.body.contains("sk-testsecret"));
        std::env::remove_var("AGENTIC_TEST_KEY");
    }

    fn api(tag: &str) -> Api {
        let dir = std::env::temp_dir().join(format!("agentic-api-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        Api::new(&dir.join("tasks.json"), &dir)
    }

    fn request(method: &str, path: &str, body: &str) -> Request {
        Request {
            method: method.into(),
            path: path.into(),
            headers: vec![
                ("Host".into(), "127.0.0.1:8787".into()),
                ("X-Agentic-Request".into(), "1".into()),
            ],
            body: body.into(),
        }
    }

    #[test]
    fn post_runs_returns_201_with_id_and_status() {
        let api = api("runs");
        let response = api.route(&request("POST", "/api/runs", "{\"goal\":\"ship it\"}"));
        assert_eq!(response.status, 201);
        assert!(response.body.contains("\"id\":\"run-1\""));
        assert!(response.body.contains("\"status\":\"pending\""));
        let health = api.route(&request("GET", "/api/health", ""));
        assert_eq!(health.status, 200);
        for path in [
            "/api/tasks",
            "/api/files",
            "/api/providers",
            "/api/settings",
            "/api/approvals",
        ] {
            assert_eq!(api.route(&request("GET", path, "")).status, 200, "{path}");
        }
    }

    #[test]
    fn errors_use_envelope_without_stack_traces() {
        let api = api("errors");
        let bad = api.route(&request("POST", "/api/runs", "{not json"));
        assert_eq!(bad.status, 400);
        assert!(bad.body.contains("\"error\""));
        assert!(!bad.body.contains("panicked") && !bad.body.contains("src/"));
        let missing = api.route(&request("GET", "/api/nope", ""));
        assert_eq!(missing.status, 404);
        assert!(missing.body.contains("not_found"));
        let denied = api.route(&request(
            "POST",
            "/api/approvals",
            "{\"action\":\"read_file\",\"detail\":\".env\"}",
        ));
        assert!(denied.body.contains("\"decision\":\"deny\""));
    }
}
