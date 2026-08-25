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
    page_password: String,
    sessions: Arc<Mutex<HashMap<String, Instant>>>,
    failed_logins: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
    http: Client,
}

#[derive(Deserialize)] struct LoginBody { password: String }
#[derive(Deserialize)] struct GenerateBody { prompt: String, size: Option<String>, n: Option<u8>, watermark: Option<bool> }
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

#[tokio::main]
async fn main() {
    // 从当前工作目录读取 .env；已存在的系统环境变量优先级更高。
    if let Err(err) = dotenvy::dotenv() {
        if !matches!(err, dotenvy::Error::Io(_)) {
            eprintln!("读取 .env 失败: {err}");
        }
    }

    tracing_subscriber::fmt().with_env_filter(env::var("RUST_LOG").unwrap_or_else(|_| "info".into())).init();
    let state = AppState { api_key: env::var("SENSENOVA_API_KEY").expect("SENSENOVA_API_KEY is required"), page_password: env::var("PAGE_PASSWORD").expect("PAGE_PASSWORD is required"), sessions: Default::default(), failed_logins: Default::default(), http: Client::builder().timeout(Duration::from_secs(120)).build().unwrap() };
    let state_clone = state.clone();
     tracing::info!("state:{:?}",state_clone);
    let protected = Router::new().route("/api/generate", post(generate)).route_layer(middleware::from_fn_with_state(state.clone(), require_session));
    let app = Router::new().route("/", get(index)).route("/api/login", post(login)).route("/api/logout", post(logout)).route("/api/session", get(session_status).layer(middleware::from_fn_with_state(state.clone(), require_session))).merge(protected).layer(RequestBodyLimitLayer::new(64 * 1024)).layer(TraceLayer::new_for_http()).with_state(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], env::var("PORT").ok().and_then(|v| v.parse().ok()).unwrap_or(3000)));
    
    tracing::info!(%addr, "image generator listening");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
}
