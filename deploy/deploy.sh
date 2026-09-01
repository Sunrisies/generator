#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEPLOY_DIR="$ROOT_DIR/deploy"
CONFIG_FILE="$DEPLOY_DIR/server.local.env"
IMAGE_NAME="sensenova-image-generator"
CONTAINER_NAME="image-generator"
IMAGE_TAG="$(date +%Y%m%d%H%M%S)"
ARCHIVE="$DEPLOY_DIR/${IMAGE_NAME}-${IMAGE_TAG}.tar.gz"

# 检查配置文件
[[ -f "$CONFIG_FILE" ]] || { printf '缺少 %s，请先复制 server.local.env.example 并配置。\n' "$CONFIG_FILE" >&2; exit 1; }
# shellcheck disable=SC1090
source "$CONFIG_FILE"

# 必要环境变量（已去除 DOMAIN，不再需要）
for name in DEPLOY_HOST DEPLOY_USER DEPLOY_PATH UPSTREAM; do
  [[ -n "${!name:-}" ]] || { printf '%s 在 %s 中未定义。\n' "$name" "$CONFIG_FILE" >&2; exit 1; }
done

# UPSTREAM 格式：主机端口:容器端口，例如 13333:13333
HOST_PORT="${UPSTREAM%%:*}"
CONTAINER_PORT="${UPSTREAM#*:}"
[[ "$UPSTREAM" == *:* && -n "$HOST_PORT" && -n "$CONTAINER_PORT" && "$HOST_PORT" =~ ^[0-9]+$ && "$CONTAINER_PORT" =~ ^[0-9]+$ ]] || {
  printf 'UPSTREAM 格式错误，应为 主机端口:容器端口，例如 13333:13333。\n' >&2
  exit 1
}

REMOTE="$DEPLOY_USER@$DEPLOY_HOST"
REMOTE_ARCHIVE="$DEPLOY_PATH/${IMAGE_NAME}-${IMAGE_TAG}.tar.gz"

cleanup(){ rm -f "$ARCHIVE"; }
trap cleanup EXIT

remote(){ ssh "$REMOTE" "$@"; }

echo '[1/6] 检查本地工具及远程服务器依赖...'
command -v docker >/dev/null || { echo '本地需要安装 Docker。' >&2; exit 1; }
command -v ssh >/dev/null || { echo '本地需要安装 ssh 命令。' >&2; exit 1; }
command -v scp >/dev/null || { echo '本地需要安装 scp 命令。' >&2; exit 1; }
remote "command -v docker >/dev/null && mkdir -p '$DEPLOY_PATH/data'"

echo '[2/6] 本地构建镜像...'
docker build -t "$IMAGE_NAME:$IMAGE_TAG" -t "$IMAGE_NAME:latest" "$ROOT_DIR"

echo '[3/6] 导出镜像...'
docker save "$IMAGE_NAME:$IMAGE_TAG" | gzip -9 > "$ARCHIVE"

echo '[4/6] 上传镜像到服务器...'
scp "$ARCHIVE" "$REMOTE:$REMOTE_ARCHIVE"

echo '[5/6] 远程加载镜像并重新创建容器...'
remote "set -e; docker load -i '$REMOTE_ARCHIVE'; docker rm -f '$CONTAINER_NAME' >/dev/null 2>&1 || true; docker run -d --name '$CONTAINER_NAME' --restart unless-stopped --env-file '$DEPLOY_PATH/.env' --network webnet -v '$DEPLOY_PATH/data:/app/data' -e PORT='$CONTAINER_PORT' -e AUDIT_DB=/app/data/audit.db -p '$UPSTREAM' '$IMAGE_NAME:$IMAGE_TAG'; rm -f '$REMOTE_ARCHIVE'"

echo '[6/6] 验证容器健康状态...'
remote "for i in \$(seq 1 20); do status=\$(curl -sS -o /dev/null -w '%{http_code}' --max-time 5 'http://127.0.0.1:$HOST_PORT/' || true); if [ \"\$status\" = '200' ]; then exit 0; fi; sleep 2; done; docker ps -a --filter name=image-generator; docker logs --tail=100 image-generator; exit 1"

echo "部署完成: $IMAGE_NAME:$IMAGE_TAG"
