use axum::{
    body::Body,
    extract::{ConnectInfo, Query, State},
    http::{header, HeaderMap, HeaderValue, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rand::{distributions::Alphanumeric, Rng};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    env,
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use tower_http::{
    limit::RequestBodyLimitLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};
const SESSION_COOKIE: &str = "image_session";
#[derive(Clone)]
struct AppState {
    api_key: String,
    tts_api_key: String,
    tts_base_url: String,
    page_password: String,
    admin_password: Option<String>,
    sessions: Arc<Mutex<HashMap<String, Session>>>,
    failed_logins: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
    audit_db: Arc<Mutex<rusqlite::Connection>>,
    http: Client,
}

#[derive(Clone, Copy)]
struct Session {
    expires: Instant,
    admin: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct AuditEntry {
    time: String,
    ip: String,
    module: String,
    #[serde(default)]
    model: String,
    detail: String,
}

#[derive(Deserialize)]
struct LoginBody {
    password: String,
}
#[derive(Deserialize)]
struct GenerateBody {
    prompt: String,
    size: Option<String>,
    n: Option<u8>,
    watermark: Option<bool>,
}
#[derive(Deserialize)]
struct TtsBody {
    text: String,
    style: Option<String>,
    voice: Option<String>,
}
#[derive(Serialize)]
struct LoginResult {
    ok: bool,
    admin: bool,
}
#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

async fn audit_log(state: &AppState, ip: &str, module: &str, model: &str, detail: &str) {
    let entry = AuditEntry {
        time: (chrono::Utc::now() + chrono::Duration::hours(8))
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
        ip: ip.to_string(),
        module: module.to_string(),
        model: model.to_string(),
        detail: detail.chars().take(100).collect(),
    };
    let conn = state.audit_db.lock().await;
    if let Err(err) = conn.execute(
        "INSERT INTO audit_log (time, ip, module, model, detail) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![
            entry.time,
            entry.ip,
            entry.module,
            entry.model,
            entry.detail
        ],
    ) {
        tracing::error!(%err, "audit insert failed");
    }
}

/// 打开（必要时创建）审计数据库，并把旧的 audit.log（JSONL）迁移进来
fn init_audit_db(db_path: &str, legacy_log: &str) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open(db_path).expect("无法打开审计数据库");
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS audit_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            time TEXT NOT NULL,
            ip TEXT NOT NULL,
            module TEXT NOT NULL,
            model TEXT NOT NULL DEFAULT '',
            detail TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_audit_model ON audit_log(model);
        CREATE INDEX IF NOT EXISTS idx_audit_time ON audit_log(time);",
    )
    .expect("创建审计表失败");
    // 旧 JSONL 日志迁移（只执行一次，成功后改名）
    if let Ok(content) = std::fs::read_to_string(legacy_log) {
        let entries: Vec<AuditEntry> = content
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        if !entries.is_empty() {
            let tx = conn.unchecked_transaction().expect("迁移事务失败");
            for e in &entries {
                let _ = tx.execute(
                    "INSERT INTO audit_log (time, ip, module, model, detail) VALUES (?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![e.time, e.ip, e.module, e.model, e.detail],
                );
            }
            let _ = tx.commit();
            tracing::info!(count = entries.len(), "已迁移旧 audit.log 到 SQLite");
        }
        let _ = std::fs::rename(legacy_log, format!("{legacy_log}.imported"));
    }
    conn
}

fn session_token(req: &Request<Body>) -> Option<String> {
    req.headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|cookies| {
            cookies
                .split(';')
                .find_map(|part| part.trim().strip_prefix(&format!("{SESSION_COOKIE}=")))
        })
        .map(str::to_owned)
}

fn error(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(ErrorBody {
            error: message.into(),
        }),
    )
        .into_response()
}

async fn require_session(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let valid = if let Some(token) = session_token(&req) {
        state
            .sessions
            .lock()
            .await
            .get(&token)
            .is_some_and(|s| s.expires > Instant::now())
    } else {
        false
    };
    if valid {
        next.run(req).await
    } else {
        error(StatusCode::UNAUTHORIZED, "请先登录")
    }
}

async fn require_admin(State(state): State<AppState>, req: Request<Body>, next: Next) -> Response {
    let admin = if let Some(token) = session_token(&req) {
        state
            .sessions
            .lock()
            .await
            .get(&token)
            .is_some_and(|s| s.admin && s.expires > Instant::now())
    } else {
        false
    };
    if admin {
        next.run(req).await
    } else {
        error(StatusCode::FORBIDDEN, "需要管理员权限")
    }
}

async fn session_status(State(state): State<AppState>, req: Request<Body>) -> Response {
    let admin = if let Some(token) = session_token(&req) {
        state
            .sessions
            .lock()
            .await
            .get(&token)
            .is_some_and(|s| s.admin)
    } else {
        false
    };
    Json(LoginResult { ok: true, admin }).into_response()
}

#[derive(Deserialize)]
struct LogsQuery {
    model: Option<String>,
    page: Option<u32>,
    size: Option<u32>,
}

async fn admin_logs(State(state): State<AppState>, Query(q): Query<LogsQuery>) -> Response {
    let page = q.page.unwrap_or(1).max(1);
    let size = q.size.unwrap_or(50).clamp(1, 200);
    let model = q.model.filter(|m| !m.is_empty() && m != "__all__");
    let conn = state.audit_db.lock().await;
    let mut where_sql = String::new();
    let mut params: Vec<String> = Vec::new();
    if let Some(m) = &model {
        where_sql.push_str(" WHERE model = ?");
        params.push(m.clone());
    }
    let total: i64 = match conn.query_row(
        &format!("SELECT COUNT(*) FROM audit_log{where_sql}"),
        rusqlite::params_from_iter(params.iter()),
        |r| r.get(0),
    ) {
        Ok(t) => t,
        Err(err) => {
            tracing::error!(%err, "audit count failed");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "日志查询失败");
        }
    };
    let sql = format!("SELECT time, ip, module, model, detail FROM audit_log{where_sql} ORDER BY id DESC LIMIT ? OFFSET ?");
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(err) => {
            tracing::error!(%err, "audit prepare failed");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "日志查询失败");
        }
    };
    let offset = ((page - 1) * size).to_string();
    let limit = size.to_string();
    let rows = stmt.query_map(
        rusqlite::params_from_iter(params.iter().chain([limit, offset].iter())),
        |row| {
            Ok(AuditEntry {
                time: row.get(0)?,
                ip: row.get(1)?,
                module: row.get(2)?,
                model: row.get(3)?,
                detail: row.get(4)?,
            })
        },
    );
    match rows {
        Ok(mapped) => {
            let logs: Vec<AuditEntry> = mapped.filter_map(|r| r.ok()).collect();
            Json(serde_json::json!({ "logs": logs, "total": total, "page": page, "size": size }))
                .into_response()
        }
        Err(err) => {
            tracing::error!(%err, "audit query failed");
            error(StatusCode::INTERNAL_SERVER_ERROR, "日志查询失败")
        }
    }
}

async fn login(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> Response {
    let ip = addr.ip().to_string();
    let now = Instant::now();
    let mut failures = state.failed_logins.lock().await;
    if let Some((count, last)) = failures.get(&ip) {
        if *count >= 8 && now.duration_since(*last) < Duration::from_secs(900) {
            return error(
                StatusCode::TOO_MANY_REQUESTS,
                "尝试次数过多，请 15 分钟后再试",
            );
        }
    }
    let is_admin = state
        .admin_password
        .as_deref()
        .is_some_and(|p| body.password.as_bytes() == p.as_bytes());
    if body.password.trim().is_empty()
        || (!is_admin && body.password.as_bytes() != state.page_password.as_bytes())
    {
        let entry = failures.entry(ip.clone()).or_insert((0, now));
        entry.0 += 1;
        entry.1 = now;
        return error(StatusCode::UNAUTHORIZED, "密码错误");
    }
    failures.remove(&ip);
    drop(failures);
    let token: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(48)
        .map(char::from)
        .collect();
    state.sessions.lock().await.insert(
        token.clone(),
        Session {
            expires: now + Duration::from_secs(60 * 60 * 24 * 7),
            admin: is_admin,
        },
    );
    if is_admin {
        audit_log(&state, &ip, "登录", "-", "管理员登录").await;
    }
    let secure = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        == Some("https");
    let cookie = format!(
        "{SESSION_COOKIE}={token}; Path=/; Max-Age=604800; HttpOnly; SameSite=Lax{}",
        if secure { "; Secure" } else { "" }
    );
    let mut response = Json(LoginResult {
        ok: true,
        admin: is_admin,
    })
    .into_response();
    response
        .headers_mut()
        .insert(header::SET_COOKIE, HeaderValue::from_str(&cookie).unwrap());
    response
}

async fn logout(State(state): State<AppState>, req: Request<axum::body::Body>) -> Response {
    if let Some(token) = req
        .headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|c| {
            c.split(';')
                .find_map(|p| p.trim().strip_prefix(&format!("{SESSION_COOKIE}=")))
        })
    {
        state.sessions.lock().await.remove(token);
    }
    let mut response = Json(LoginResult {
        ok: true,
        admin: false,
    })
    .into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static("image_session=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax"),
    );
    response
}

async fn generate(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<GenerateBody>,
) -> Response {
    let prompt = body.prompt.trim();
    if prompt.is_empty() || prompt.len() > 4000 {
        return error(
            StatusCode::BAD_REQUEST,
            "提示词不能为空且不能超过 4000 个字符",
        );
    }
    audit_log(
        &state,
        &addr.ip().to_string(),
        "影像生成",
        "sensenova-u1.5-lite",
        prompt,
    )
    .await;
    let payload = serde_json::json!({ "model": "sensenova-u1.5-lite", "prompt": prompt, "n": body.n.unwrap_or(1).clamp(1, 4), "size": body.size.unwrap_or_else(|| "1024x1024".into()), "output_format": "png", "response_format": "url", "watermark": body.watermark.unwrap_or(false) });
    match state
        .http
        .post("https://token.sensenova.cn/v1/images/generations")
        .bearer_auth(&state.api_key)
        .json(&payload)
        .send()
        .await
    {
        Ok(res) if res.status().is_success() => match res.json::<serde_json::Value>().await {
            Ok(json) => Json(json).into_response(),
            Err(_) => error(StatusCode::BAD_GATEWAY, "图片服务返回格式异常"),
        },
        Ok(res) => {
            let status = res.status();
            let detail = res.text().await.unwrap_or_default();
            tracing::warn!(%status, %detail, "SenseNova request failed");
            error(StatusCode::BAD_GATEWAY, "图片生成服务暂时不可用")
        }
        Err(err) => {
            tracing::error!(%err, "SenseNova request error");
            error(StatusCode::BAD_GATEWAY, "无法连接图片生成服务")
        }
    }
}

async fn tts(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<TtsBody>,
) -> Response {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    use futures_util::StreamExt;
    let text = body.text.trim();
    if text.is_empty() || text.len() > 4000 {
        return error(
            StatusCode::BAD_REQUEST,
            "文本不能为空且不能超过 4000 个字符",
        );
    }
    audit_log(
        &state,
        &addr.ip().to_string(),
        "语音生成",
        "mimo-v2.5-tts",
        text,
    )
    .await;
    let style = body
        .style
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Natural, warm and clear tone at a comfortable pace.");
    let voice = body
        .voice
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("冰糖");
    let payload = serde_json::json!({
        "model": "mimo-v2.5-tts",
        "messages": [
            { "role": "user", "content": style },
            { "role": "assistant", "content": text }
        ],
        "audio": { "format": "wav", "voice": voice },
        "stream": true
    });
    let url = format!(
        "{}/chat/completions",
        state.tts_base_url.trim_end_matches('/')
    );
    let res = match state
        .http
        .post(&url)
        .bearer_auth(&state.tts_api_key)
        .json(&payload)
        .send()
        .await
    {
        Ok(res) if res.status().is_success() => res,
        Ok(res) => {
            let status = res.status();
            let detail = res.text().await.unwrap_or_default();
            tracing::warn!(%status, %detail, "TTS request failed");
            return error(StatusCode::BAD_GATEWAY, "语音生成服务暂时不可用");
        }
        Err(err) => {
            tracing::error!(%err, "TTS request error");
            return error(StatusCode::BAD_GATEWAY, "无法连接语音生成服务");
        }
    };
    // 流式转发：上游每收到一块 PCM 就立刻推给前端，前端据此显示生成进度
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<bytes::Bytes, std::io::Error>>(16);
    tokio::spawn(async move {
        let mut line = String::new();
        let mut stream = res.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = match chunk {
                Ok(b) => b,
                Err(err) => {
                    tracing::error!(%err, "TTS stream error");
                    return;
                }
            };
            line.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(pos) = line.find('\n') {
                let l = line[..pos].trim().to_string();
                line.drain(..=pos);
                let Some(data) = l.strip_prefix("data:").map(str::trim) else {
                    continue;
                };
                if data == "[DONE]" {
                    continue;
                }
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
                    if let Some(b64) = json
                        .pointer("/choices/0/delta/audio/data")
                        .and_then(|v| v.as_str())
                    {
                        match B64.decode(b64) {
                            Ok(pcm) => {
                                if tx.send(Ok(bytes::Bytes::from(pcm))).await.is_err() {
                                    return;
                                }
                            }
                            Err(err) => {
                                tracing::error!(%err, "TTS base64 decode failed");
                                return;
                            }
                        }
                    }
                }
            }
        }
    });
    let body = Body::from_stream(futures_util::stream::unfold(rx, |mut rx| async {
        rx.recv().await.map(|item| (item, rx))
    }));
    (
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

#[tokio::main]
async fn main() {
    // 从当前工作目录读取 .env；已存在的系统环境变量优先级更高。
    if let Err(err) = dotenvy::dotenv() {
        if !matches!(err, dotenvy::Error::Io(_)) {
            eprintln!("读取 .env 失败: {err}");
        }
    }

    tracing_subscriber::fmt()
        .with_env_filter(env::var("RUST_LOG").unwrap_or_else(|_| "info".into()))
        .init();
    let audit_db_path = env::var("AUDIT_DB").unwrap_or_else(|_| "audit.db".into());
    let legacy_log = env::var("AUDIT_LOG_FILE").unwrap_or_else(|_| "audit.log".into());
    let audit_db = Arc::new(Mutex::new(init_audit_db(&audit_db_path, &legacy_log)));
    let state = AppState {
        api_key: env::var("SENSENOVA_API_KEY").expect("SENSENOVA_API_KEY is required"),
        tts_api_key: env::var("MIMO_API_KEY").expect("MIMO_API_KEY is required"),
        tts_base_url: env::var("MIMO_BASE_URL")
            .unwrap_or_else(|_| "https://token-plan-cn.xiaomimimo.com/v1".into()),
        page_password: env::var("PAGE_PASSWORD").expect("PAGE_PASSWORD is required"),
        admin_password: env::var("ADMIN_PASSWORD")
            .ok()
            .filter(|p| !p.trim().is_empty()),
        sessions: Default::default(),
        failed_logins: Default::default(),
        audit_db,
        http: Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .unwrap(),
    };
    let protected = Router::new()
        .route("/api/generate", post(generate))
        .route("/api/tts", post(tts))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_session,
        ));
    let admin = Router::new()
        .route("/api/admin/logs", get(admin_logs))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_admin));
    // 前端：Vite 构建产物（web/dist 或 STATIC_DIR 指定目录）
    let static_dir = env::var("STATIC_DIR").unwrap_or_else(|_| "web/dist".into());
    let index_html = format!("{static_dir}/index.html");
    let static_service = ServeDir::new(&static_dir).not_found_service(ServeFile::new(&index_html));
    let app = Router::new()
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route(
            "/api/session",
            get(session_status).layer(middleware::from_fn_with_state(
                state.clone(),
                require_session,
            )),
        )
        .merge(protected)
        .merge(admin)
        .fallback_service(static_service)
        .layer(RequestBodyLimitLayer::new(64 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(state);
    let addr = SocketAddr::from((
        [0, 0, 0, 0],
        env::var("PORT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(13333),
    ));

    tracing::info!(%addr, "image generator listening");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .unwrap();
}
