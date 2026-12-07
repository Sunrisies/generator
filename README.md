# 晨光 · AI 工坊

Rust (axum) + Vite/Vue 的 AI 工作台：SenseNova 图片生成 + MiMo 文本转语音。API Key 只存在服务端，页面需要访问密码登录。

## 目录结构

- `src/`：Rust 后端（登录会话、`/api/generate`、`/api/tts`、托管前端静态文件）
- `web/`：Vite + Vue 3 前端（组件在 `web/src/components/`，构建产物 `web/dist`）

## 本地运行

```bash
cp .env.example .env
# 编辑 .env，填写 SENSENOVA_API_KEY、MIMO_API_KEY 和 PAGE_PASSWORD
export $(grep -v '^#' .env | xargs)

cd web && npm install && npm run build && cd ..   # 构建前端
cargo run --release                                # 启动后端
```

打开 http://127.0.0.1:13333。

## 前端开发（热更新）

终端 1 启动后端：`cargo run`
终端 2 启动 Vite：`cd web && npm run dev`，打开 http://127.0.0.1:5173（`/api` 自动代理到 13333 端口）。

## 环境变量

- `SENSENOVA_API_KEY`：SenseNova 图片生成密钥
- `MIMO_API_KEY`：MiMo TTS 密钥
- `MIMO_BASE_URL`（可选）：默认 `https://token-plan-cn.xiaomimimo.com/v1`
- `PAGE_PASSWORD`：页面访问密码
- `STATIC_DIR`（可选）：前端静态目录，默认 `web/dist`
- `AUDIT_DB`（可选）：SQLite 数据库路径，默认 `audit.db`；Docker 中为 `/app/data/audit.db`
- `AUDIT_LOG_FILE`（可选）：旧 JSONL 日志迁移源，迁移成功后改名为 `.imported`。数据库日志时间按北京时间记录
- `IMAGE_HOST_ALLOWLIST`（可选）：图片代理允许的域名，逗号分隔。精确匹配写 `example.com`；允许该域所有子域写 `.example.com`（如 `.sensecoreapi-oss.cn` 放行商汤 OSS 图片域名）。默认 `token.sensenova.cn,sensenova.cn,cdn.sensenova.cn,.sensecoreapi-oss.cn`。用于规避浏览器跨域下载限制，同时防止 SSRF
- 运行镜像是 scratch，不能使用 `docker exec ... sh`；使用 `docker logs image-generator` 查看日志
- `PORT`：默认 13333

## 一条命令发布（本地构建，服务器运行 Docker）

本项目已经改为只运行 Rust 容器，不再运行自己的 Caddy。服务器使用一个公共 Caddy 统一监听 80/443，域名 `image.sunrise1024.top` 转发到 `127.0.0.1:3001`。

服务器先准备（审计数据库持久化在 `/opt/image-generator/data`）：

```bash
mkdir -p /opt/image-generator
cat > /opt/image-generator/.env <<'EOF'
SENSENOVA_API_KEY=sk-你的真实密钥
MIMO_API_KEY=sk-你的mimo密钥
ADMIN_PASSWORD=一段管理员密码
AUDIT_DB=/app/data/audit.db
PAGE_PASSWORD=一段足够长的随机密码
RUST_LOG=info
EOF
chmod 600 /opt/image-generator/.env
```

公共 Caddy 所在目录假设为 `/opt/caddy`，且已有一个名为 `caddy` 的 Compose 服务。首次发布前，创建本地配置：

```bash
cp deploy/server.local.env.example deploy/server.local.env
```

修改 `deploy/server.local.env` 中的 SSH、服务器路径和公共 Caddy 路径。然后在本地执行：

```bash
bash deploy/deploy.sh
```

脚本会：本地构建镜像 → 导出 gzip 镜像 → SSH 上传 → 服务器导入 → 重建 `image-generator` 容器 → 更新公共 Caddy 的域名路由 → 校验并 reload Caddy → 检查应用健康状态。

服务器不需要 Rust，只需要 Docker、Docker Compose、curl 和 Python 3。服务器的 `.env` 不会从本地上传，脚本只读取服务器上的 `.env`。最终运行镜像使用 musl + scratch，体积更小；容器内没有 shell，排查请使用 `docker logs`。

目录中创建 `.env`：

```env
SENSENOVA_API_KEY=sk-你的真实密钥
PAGE_PASSWORD=一段足够长的随机密码
PORT=13333
RUST_LOG=info
```

手动部署时执行：

```bash
cd /opt/image-generator
docker compose up -d
```

查看服务：

```bash
docker compose ps
docker compose logs -f image-generator
docker compose logs -f caddy
```

停止和更新：

```bash
docker compose down
docker compose up -d --build
```

`docker-compose.yml` 只运行 Rust 应用，并将容器端口绑定到宿主机 `127.0.0.1:3001`。公网流量由服务器上唯一的公共 Caddy 转发到该端口。

## 传统公网部署（Caddy）

1. 将 `image-generator` 上传到服务器，并安装 Rust、Caddy。
2. 配置 DNS：`image.sunrise1024.top` 的 A/AAAA 记录指向服务器 IP。
3. 设置环境变量（不要提交 `.env`）：

```bash
export SENSENOVA_API_KEY='sk-真实密钥'
export PAGE_PASSWORD='一段足够长的随机密码'
export PORT=13333
```

4. 构建并启动：

```bash
cargo build --release
./target/release/sensenova-image-gateway
```

生产环境建议使用 systemd / Docker 保持进程运行。将 `Caddyfile` 内容放入 `/etc/caddy/Caddyfile`，然后：

```bash
sudo caddy reload --config /etc/caddy/Caddyfile
```

Caddy 会自动申请 HTTPS 证书。Rust 只监听 `127.0.0.1:13333`，外部无法直接访问应用端口。

## 安全说明

- 不要把真实 API Key、`.env` 或密码写进 HTML、Git 仓库、Caddyfile。
- 页面密码登录后使用 HttpOnly、Secure、SameSite Cookie，会话有效期 7 天。
- 登录失败按 IP 限制，连续 8 次失败后冷却 15 分钟。
- 修改密码后需重启 Rust 服务。
