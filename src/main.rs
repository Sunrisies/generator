use axum::{
    body::Body,
    extract::{ConnectInfo, State},
    http::{header, HeaderMap, HeaderValue, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rand::{distributions::Alphanumeric, Rng};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, env, net::SocketAddr, sync::Arc, time::{Duration, Instant}};
use tokio::sync::Mutex;
use tower_http::{limit::RequestBodyLimitLayer, trace::TraceLayer};

const PAGE: &str = include_str!("../static/index.html");
const SESSION_COOKIE: &str = "image_session";
#[derive(Clone,Debug)]
struct AppState {
    api_key: String,
    tts_api_key: String,
    tts_base_url: String,
    page_password: String,
    sessions: Arc<Mutex<HashMap<String, Instant>>>,
    failed_logins: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
    http: Client,
}

#[derive(Deserialize)] struct LoginBody { password: String }
#[derive(Deserialize)] struct GenerateBody { prompt: String, size: Option<String>, n: Option<u8>, watermark: Option<bool> }
#[derive(Deserialize)] struct TtsBody { text: String, style: Option<String>, voice: Option<String> }
#[derive(Serialize)] struct LoginResult { ok: bool }
#[derive(Serialize)] struct ErrorBody { error: String }

fn error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(ErrorBody { error: message.into() })).into_response()
}

async fn require_session(State(state): State<AppState>, req: Request<Body>, next: Next) -> Response {
    let token = req.headers().get(header::COOKIE).and_then(|v| v.to_str().ok())
        .and_then(|cookies| cookies.split(';').find_map(|part| part.trim().strip_prefix(&format!("{SESSION_COOKIE}="))))
        .map(str::to_owned);
    let valid = if let Some(token) = token {
        state.sessions.lock().await.get(&token).is_some_and(|expires| *expires > Instant::now())
    } else { false };
    if valid { next.run(req).await } else { error(StatusCode::UNAUTHORIZED, "请先登录") }
}

async fn session_status() -> impl IntoResponse {
    Json(LoginResult { ok: true })
}

async fn index() -> impl IntoResponse {
    let mut response = PAGE.into_response();
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    response
}

async fn login(State(state): State<AppState>, ConnectInfo(addr): ConnectInfo<SocketAddr>, headers: HeaderMap, Json(body): Json<LoginBody>) -> Response {
    let ip = addr.ip().to_string();
    let now = Instant::now();
    let mut failures = state.failed_logins.lock().await;
    if let Some((count, last)) = failures.get(&ip) {
        if *count >= 8 && now.duration_since(*last) < Duration::from_secs(900) { return error(StatusCode::TOO_MANY_REQUESTS, "尝试次数过多，请 15 分钟后再试"); }
    }
    if body.password.trim().is_empty() || body.password.as_bytes() != state.page_password.as_bytes() {
        let entry = failures.entry(ip).or_insert((0, now)); entry.0 += 1; entry.1 = now;
        return error(StatusCode::UNAUTHORIZED, "密码错误");
    }
    failures.remove(&ip); drop(failures);
    let token: String = rand::thread_rng().sample_iter(&Alphanumeric).take(48).map(char::from).collect();
    state.sessions.lock().await.insert(token.clone(), now + Duration::from_secs(60 * 60 * 24 * 7));
    let secure = headers.get("x-forwarded-proto").and_then(|value| value.to_str().ok()) == Some("https");
    let cookie = format!("{SESSION_COOKIE}={token}; Path=/; Max-Age=604800; HttpOnly; SameSite=Lax{}", if secure { "; Secure" } else { "" });
    let mut response = Json(LoginResult { ok: true }).into_response();
    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_str(&cookie).unwrap()); response
}

async fn logout(State(state): State<AppState>, req: Request<axum::body::Body>) -> Response {
    if let Some(token) = req.headers().get(header::COOKIE).and_then(|v| v.to_str().ok()).and_then(|c| c.split(';').find_map(|p| p.trim().strip_prefix(&format!("{SESSION_COOKIE}=")))) { state.sessions.lock().await.remove(token); }
    let mut response = Json(LoginResult { ok: true }).into_response();
    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_static("image_session=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax")); response
}

async fn generate(State(state): State<AppState>, Json(body): Json<GenerateBody>) -> Response {
    let prompt = body.prompt.trim();
    if prompt.is_empty() || prompt.len() > 4000 { return error(StatusCode::BAD_REQUEST, "提示词不能为空且不能超过 4000 个字符"); }
    let payload = serde_json::json!({ "model": "sensenova-u1.5-lite", "prompt": prompt, "n": body.n.unwrap_or(1).clamp(1, 4), "size": body.size.unwrap_or_else(|| "1024x1024".into()), "output_format": "png", "response_format": "url", "watermark": body.watermark.unwrap_or(false) });
    match state.http.post("https://token.sensenova.cn/v1/images/generations").bearer_auth(&state.api_key).json(&payload).send().await {
        Ok(res) if res.status().is_success() => match res.json::<serde_json::Value>().await { Ok(json) => Json(json).into_response(), Err(_) => error(StatusCode::BAD_GATEWAY, "图片服务返回格式异常") },
        Ok(res) => { let status = res.status(); let detail = res.text().await.unwrap_or_default(); tracing::warn!(%status, %detail, "SenseNova request failed"); error(StatusCode::BAD_GATEWAY, "图片生成服务暂时不可用") }
        Err(err) => { tracing::error!(%err, "SenseNova request error"); error(StatusCode::BAD_GATEWAY, "无法连接图片生成服务") }
    }
}

async fn tts(State(state): State<AppState>, Json(body): Json<TtsBody>) -> Response {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    use futures_util::StreamExt;
    let text = body.text.trim();
    if text.is_empty() || text.len() > 4000 { return error(StatusCode::BAD_REQUEST, "文本不能为空且不能超过 4000 个字符"); }
    let style = body.style.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Natural, warm and clear tone at a comfortable pace.");
    let voice = body.voice.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("冰糖");
    let payload = serde_json::json!({
        "model": "mimo-v2.5-tts",
        "messages": [
            { "role": "user", "content": style },
            { "role": "assistant", "content": text }
        ],
        "audio": { "format": "wav", "voice": voice },
        "stream": true
    });
    let url = format!("{}/chat/completions", state.tts_base_url.trim_end_matches('/'));
    let res = match state.http.post(&url).bearer_auth(&state.tts_api_key).json(&payload).send().await {
        Ok(res) if res.status().is_success() => res,
        Ok(res) => { let status = res.status(); let detail = res.text().await.unwrap_or_default(); tracing::warn!(%status, %detail, "TTS request failed"); return error(StatusCode::BAD_GATEWAY, "语音生成服务暂时不可用"); }
        Err(err) => { tracing::error!(%err, "TTS request error"); return error(StatusCode::BAD_GATEWAY, "无法连接语音生成服务"); }
    };
    // 流式转发：上游每收到一块 PCM 就立刻推给前端，前端据此显示生成进度
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<bytes::Bytes, std::io::Error>>(16);
    tokio::spawn(async move {
        let mut line = String::new();
        let mut stream = res.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = match chunk { Ok(b) => b, Err(err) => { tracing::error!(%err, "TTS stream error"); return; } };
            line.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(pos) = line.find('\n') {
                let l = line[..pos].trim().to_string(); line.drain(..=pos);
                let Some(data) = l.strip_prefix("data:").map(str::trim) else { continue };
                if data == "[DONE]" { continue }
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
                    if let Some(b64) = json.pointer("/choices/0/delta/audio/data").and_then(|v| v.as_str()) {
                        match B64.decode(b64) {
                            Ok(pcm) => if tx.send(Ok(bytes::Bytes::from(pcm))).await.is_err() { return; },
                            Err(err) => { tracing::error!(%err, "TTS base64 decode failed"); return; }
                        }
                    }
                }
            }
        }
    });
    let body = Body::from_stream(futures_util::stream::unfold(rx, |mut rx| async { rx.recv().await.map(|item| (item, rx)) }));
    ([(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}

#[tokio::main]
async fn main() {
    // 从当前工作目录读取 .env；已存在的系统环境变量优先级更高。
    if let Err(err) = dotenvy::dotenv() {
        if !matches!(err, dotenvy::Error::Io(_)) {
            eprintln!("读取 .env 失败: {err}");
        }
    }

    tracing_subscriber::fmt().with_env_filter(env::var("RUST_LOG").unwrap_or_else(|_| "info".into())).init();
    let state = AppState { api_key: env::var("SENSENOVA_API_KEY").expect("SENSENOVA_API_KEY is required"), tts_api_key: env::var("MIMO_API_KEY").expect("MIMO_API_KEY is required"), tts_base_url: env::var("MIMO_BASE_URL").unwrap_or_else(|_| "https://token-plan-cn.xiaomimimo.com/v1".into()), page_password: env::var("PAGE_PASSWORD").expect("PAGE_PASSWORD is required"), sessions: Default::default(), failed_logins: Default::default(), http: Client::builder().timeout(Duration::from_secs(120)).build().unwrap() };
    let state_clone = state.clone();
     tracing::info!("state:{:?}",state_clone);
    let protected = Router::new().route("/api/generate", post(generate)).route("/api/tts", post(tts)).route_layer(middleware::from_fn_with_state(state.clone(), require_session));
    let app = Router::new().route("/", get(index)).route("/api/login", post(login)).route("/api/logout", post(logout)).route("/api/session", get(session_status).layer(middleware::from_fn_with_state(state.clone(), require_session))).merge(protected).layer(RequestBodyLimitLayer::new(64 * 1024)).layer(TraceLayer::new_for_http()).with_state(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], env::var("PORT").ok().and_then(|v| v.parse().ok()).unwrap_or(3000)));
    
    tracing::info!(%addr, "image generator listening");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
}
