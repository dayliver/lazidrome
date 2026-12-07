#!/usr/bin/env bash
# deploy.sh · restart-backend.sh 공용: 저장소 .nvmrc의 Node와 pm2 위치를 정한다.
# source 해서 쓴다. 정하는 변수: NODE_VERSION, NODE_BIN_DIR, NODE_BIN, PM2, PM2_APP, DEPLOY_DIR, BACKEND_DIR

ROOT="${ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
DEPLOY_DIR="${LAZI_DEPLOY_DIR:-/srv/lazidrome}"
BACKEND_DIR="${DEPLOY_DIR}/backend"
PM2_APP="${LAZI_PM2_APP:-lazidrome-backend}"
NVM_DIR="${NVM_DIR:-$HOME/.nvm}"

NODE_VERSION="$(tr -d ' \n\r' < "${ROOT}/.nvmrc")"
NODE_BIN_DIR="${LAZI_NODE_BIN_DIR:-${NVM_DIR}/versions/node/v${NODE_VERSION#v}/bin}"
NODE_BIN="${NODE_BIN_DIR}/node"
if [ ! -x "$NODE_BIN" ]; then
  echo "✘ .nvmrc의 Node ${NODE_VERSION}이 없습니다: ${NODE_BIN}"
  echo "  nvm install ${NODE_VERSION}"
  exit 1
fi
# npm·node-gyp도 같은 Node를 쓰게 한다(네이티브 모듈 ABI를 맞추기 위해).
export PATH="${NODE_BIN_DIR}:${PATH}"

# pm2는 어느 Node 아래 설치돼 있어도 된다. 앱을 돌리는 Node는 --interpreter로 정한다.
PM2="${LAZI_PM2:-$(command -v pm2 || true)}"
if [ -z "$PM2" ]; then
  for cand in "${NVM_DIR}"/versions/node/*/bin/pm2; do
    [ -x "$cand" ] && PM2="$cand"
  done
fi
if [ -z "$PM2" ] || [ ! -x "$PM2" ]; then
  echo "✘ pm2를 찾지 못했습니다 (LAZI_PM2로 지정)"
  exit 1
fi

# 지금 pm2 앱이 쓰는 interpreter (앱이 없으면 빈 문자열)
pm2_current_interpreter() {
  "$PM2" jlist 2>/dev/null | "$NODE_BIN" -e '
    let s = ""; process.stdin.on("data", (d) => (s += d)).on("end", () => {
      try {
        const app = JSON.parse(s).find((p) => p.name === process.argv[1]);
        process.stdout.write(app?.pm2_env?.exec_interpreter || "");
      } catch { /* pm2 출력이 JSON이 아니면 비워 둔다 */ }
    });' "$PM2_APP"
}

# 앱을 주어진 node로 (재)기동한다. interpreter가 같으면 restart, 다르면 delete 후 start.
pm2_start_with() {
  local node_bin="$1"
  local current
  current="$(pm2_current_interpreter)"
  if [ -n "$current" ] && [ "$current" = "$node_bin" ]; then
    "$PM2" restart "$PM2_APP" --update-env >/dev/null
  else
    [ -n "$current" ] && "$PM2" delete "$PM2_APP" >/dev/null
    "$PM2" start "${BACKEND_DIR}/src/index.js" --name "$PM2_APP" \
      --cwd "$BACKEND_DIR" --interpreter "$node_bin" >/dev/null
  fi
  "$PM2" save >/dev/null 2>&1 || true
}

# url이 200을 줄 때까지 최대 timeout초 기다린다.
wait_for_api() {
  local url="$1" timeout="${2:-30}" i
  for ((i = 0; i < timeout; i++)); do
    if curl -sf "$url" >/dev/null 2>&1; then return 0; fi
    sleep 1
  done
  return 1
}
