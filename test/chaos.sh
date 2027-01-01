#!/usr/bin/env bash
set -euo pipefail

# Default backend services (excludes frontend; migrate is a one-shot job)
DEFAULT_SERVICES=(redis database muninn iam huginn inbound outbound)
NET_HELPER_IMAGE="${NET_HELPER_IMAGE:-nicolaka/netshoot:latest}"

usage() {
  cat <<'EOF'
Usage:
  ./chaos.sh status
  ./chaos.sh kill <service> [duration_sec]
  ./chaos.sh restart <service>
  ./chaos.sh pause <service> [duration_sec]
  ./chaos.sh delay <service> <latency_ms> [jitter_ms] [duration_sec]
  ./chaos.sh loss <service> <loss_pct> [duration_sec]
  ./chaos.sh clear-net <service>
  ./chaos.sh suite [rounds]

Services:
  redis database muninn iam huginn inbound outbound

Examples:
  ./chaos.sh kill outbound 10
  ./chaos.sh pause database 12
  ./chaos.sh delay redis 150 30 20
  ./chaos.sh loss outbound 5 20
  ./chaos.sh suite 2
EOF
}

resolve_container() {
  local svc="$1"
  local cid
  cid="$(docker compose ps -q "$svc" 2>/dev/null || true)"
  if [[ -z "$cid" ]]; then
    echo "Error: no running/created container found for service '$svc'" >&2
    exit 1
  fi
  echo "$cid"
}

service_name_for_cid() {
  local cid="$1"
  docker inspect --format '{{index .Config.Labels "com.docker.compose.service"}}' "$cid" 2>/dev/null || echo "$cid"
}

clear_netem() {
  local svc="$1"
  local cid
  cid="$(resolve_container "$svc")"
  if [[ "$(docker inspect -f '{{.State.Running}}' "$cid")" != "true" ]]; then
    return 0
  fi
  docker run --rm --cap-add=NET_ADMIN --net="container:${cid}" "$NET_HELPER_IMAGE" \
    tc qdisc del dev eth0 root >/dev/null 2>&1 || true
  echo "[$(date -u +%H:%M:%S)] Cleared network qdisc on $svc"
}

unpause_if_paused() {
  local cid="$1"
  if [[ "$(docker inspect -f '{{.State.Paused}}' "$cid" 2>/dev/null || echo false)" == "true" ]]; then
    docker unpause "$cid" >/dev/null
    echo "[$(date -u +%H:%M:%S)] Unpaused $(service_name_for_cid "$cid")"
  fi
}

CLEANUP_PIDS=()
TRACKED_NET_SVCS=()
TRACKED_PAUSED_CIDS=()

cleanup() {
  local exit_code=$?
  trap - EXIT INT TERM

  for pid in "${CLEANUP_PIDS[@]:-}"; do
    kill "$pid" >/dev/null 2>&1 || true
  done

  for cid in "${TRACKED_PAUSED_CIDS[@]:-}"; do
    unpause_if_paused "$cid" || true
  done

  for svc in "${TRACKED_NET_SVCS[@]:-}"; do
    clear_netem "$svc" || true
  done

  exit "$exit_code"
}
trap cleanup EXIT INT TERM

wait_healthy_if_any() {
  local svc="$1"
  local cid
  cid="$(resolve_container "$svc")"
  local health
  health="$(docker inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}}' "$cid")"
  if [[ "$health" == "none" ]]; then
    sleep 2
    return 0
  fi

  echo "[$(date -u +%H:%M:%S)] Waiting for $svc healthcheck..."
  for _ in $(seq 1 30); do
    health="$(docker inspect -f '{{.State.Health.Status}}' "$cid" 2>/dev/null || echo "starting")"
    if [[ "$health" == "healthy" ]]; then
      echo "[$(date -u +%H:%M:%S)] $svc is healthy"
      return 0
    fi
    sleep 1
  done
  echo "[$(date -u +%H:%M:%S)] Warning: $svc health status is '$health' after 30s" >&2
}

cmd_status() {
  docker compose ps --filter "name=^(?!.*frontend)" || docker compose ps
}

cmd_kill() {
  local svc="${1:?Service required}"
  local hold_sec="${2:-0}"
  local cid
  cid="$(resolve_container "$svc")"

  echo "[$(date -u +%H:%M:%S)] Killing $svc ($cid)..."
  docker kill "$cid" >/dev/null

  if [[ "$hold_sec" -gt 0 ]]; then
    echo "[$(date -u +%H:%M:%S)] Holding $svc down for ${hold_sec}s..."
    sleep "$hold_sec"
    docker compose up -d --no-deps "$svc" >/dev/null
  fi

  wait_healthy_if_any "$svc"
}

cmd_restart() {
  local svc="${1:?Service required}"
  echo "[$(date -u +%H:%M:%S)] Restarting $svc..."
  docker compose restart "$svc" >/dev/null
  wait_healthy_if_any "$svc"
}

cmd_pause() {
  local svc="${1:?Service required}"
  local dur="${2:-10}"
  local cid
  cid="$(resolve_container "$svc")"

  TRACKED_PAUSED_CIDS+=("$cid")
  echo "[$(date -u +%H:%M:%S)] Pausing $svc for ${dur}s..."
  docker pause "$cid" >/dev/null
  sleep "$dur"
  docker unpause "$cid" >/dev/null
  echo "[$(date -u +%H:%M:%S)] Unpaused $svc"
  wait_healthy_if_any "$svc"
}

cmd_delay() {
  local svc="${1:?Service required}"
  local delay_ms="${2:?Latency in ms required}"
  local jitter_ms="${3:-0}"
  local dur="${4:-15}"
  local cid
  cid="$(resolve_container "$svc")"

  TRACKED_NET_SVCS+=("$svc")
  clear_netem "$svc"

  local netem_args=("delay" "${delay_ms}ms")
  if [[ "$jitter_ms" -gt 0 ]]; then
    netem_args+=("${jitter_ms}ms" "distribution" "normal")
  fi

  echo "[$(date -u +%H:%M:%S)] Injecting ${delay_ms}ms delay (jitter=${jitter_ms}ms) on $svc egress for ${dur}s..."
  docker run --rm --cap-add=NET_ADMIN --net="container:${cid}" "$NET_HELPER_IMAGE" \
    tc qdisc add dev eth0 root netem "${netem_args[@]}"

  sleep "$dur"
  clear_netem "$svc"
}

cmd_loss() {
  local svc="${1:?Service required}"
  local loss_pct="${2:?Packet loss % required}"
  local dur="${3:-15}"
  local cid
  cid="$(resolve_container "$svc")"

  TRACKED_NET_SVCS+=("$svc")
  clear_netem "$svc"

  echo "[$(date -u +%H:%M:%S)] Injecting ${loss_pct}% packet loss on $svc egress for ${dur}s..."
  docker run --rm --cap-add=NET_ADMIN --net="container:${cid}" "$NET_HELPER_IMAGE" \
    tc qdisc add dev eth0 root netem loss "${loss_pct}%"

  sleep "$dur"
  clear_netem "$svc"
}

cmd_suite() {
  local rounds="${1:-1}"
  echo "Starting chaos suite (${rounds} round(s)) against backend services..."

  for r in $(seq 1 "$rounds"); do
    echo "=== Round $r/$rounds ==="

    cmd_kill outbound 5
    sleep 5

    cmd_pause redis 8
    sleep 5

    cmd_delay database 120 25 12
    sleep 5

    cmd_loss muninn 3 12
    sleep 5

    # Pick a random service from DEFAULT_SERVICES for a short pause/restart probe
    local idx=$((RANDOM % ${#DEFAULT_SERVICES[@]}))
    local rand_svc="${DEFAULT_SERVICES[$idx]}"
    cmd_restart "$rand_svc"
    sleep 5
  done

  echo "Chaos suite complete."
}

main() {
  local subcmd="${1:-}"
  case "$subcmd" in
    status) cmd_status ;;
    kill) shift; cmd_kill "$@" ;;
    restart) shift; cmd_restart "$@" ;;
    pause) shift; cmd_pause "$@" ;;
    delay) shift; cmd_delay "$@" ;;
    loss) shift; cmd_loss "$@" ;;
    clear-net) shift; clear_netem "${1:?Service required}" ;;
    suite) shift; cmd_suite "$@" ;;
    ""|-h|--help|help) usage ;;
    *)
      echo "Unknown command: $subcmd" >&2
      usage
      exit 1
      ;;
  esac
}

main "$@"