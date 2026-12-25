#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
cargo build --quiet
BIN="$ROOT/target/debug/trustlens"

if ! unshare -rn true 2>/dev/null; then echo "SKIP: unshare -rn not available"; exit 0; fi

unshare -rn bash -c '
set -euo pipefail
ip link set lo up
BIN="$1"
CFG='"'"'{"version":1,"action":"apply","config":{"uids":[1000],"cgroups":[],"fwmarks":[],"exempt_ports":[22],"dns_redirect_port":1053,"block_dot":true,"tun_name":"tl0","tun_addr":"10.77.0.1/30","tun_mtu":1500,"route_table":100,"fwmark":1,"subject":"takeover-subject"}}'"'"'

# apply refused without explicit auth
OUT=$(printf "%s" "$CFG" | "$BIN" helper)
echo "$OUT" | grep -q "\"result\":\"error\""
echo "$OUT" | grep -q "explicit authorized execution required"

# authorized apply in isolated netns
OUT=$(printf "%s" "$CFG" | TRUSTLENS_TAKEOVER_EXEC=authorized "$BIN" helper)
echo "$OUT" | grep -q "\"result\":\"ok\""
ip link show tl0 >/dev/null
ip route show table 100 | grep -q "dev tl0"
nft list table inet trustlens | grep -q "dport 53 redirect"
echo "OK: apply created tun/route/nft"

# status
OUT=$(printf "%s" '"'"'{"version":1,"action":"status"}'"'"' | TRUSTLENS_TAKEOVER_EXEC=authorized "$BIN" helper)
echo "$OUT" | grep -q "\"result\":\"ok\""

# rollback
OUT=$(printf "%s" '"'"'{"version":1,"action":"rollback"}'"'"' | TRUSTLENS_TAKEOVER_EXEC=authorized "$BIN" helper)
echo "$OUT" | grep -q "\"result\":\"ok\""
if nft list table inet trustlens >/dev/null 2>&1; then echo "FAIL: nft still exists"; exit 1; fi
if ip link show tl0 >/dev/null 2>&1; then echo "FAIL: tun still exists"; exit 1; fi
echo "OK: rollback cleaned up"

# fault injection: bad tun name causes failure, and no partial state remains
BAD='"'"'{"version":1,"action":"apply","config":{"uids":[1000],"cgroups":[],"fwmarks":[],"exempt_ports":[],"dns_redirect_port":1053,"block_dot":true,"tun_name":"bad/name","tun_addr":"10.77.0.1/30","tun_mtu":1500,"route_table":100,"fwmark":1,"subject":"takeover-subject"}}'"'"'
OUT=$(printf "%s" "$BAD" | TRUSTLENS_TAKEOVER_EXEC=authorized "$BIN" helper)
echo "$OUT" | grep -q "\"result\":\"error\""
if nft list table inet trustlens >/dev/null 2>&1; then echo "FAIL: partial nft left"; exit 1; fi
echo "OK: fault injection rolled back"

echo "PASS: takeover apply/rollback netns"
' _ "$BIN"
