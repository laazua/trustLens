#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
if [ ! -x target/debug/trustlens ]; then cargo build --workspace >/dev/null; fi
if ! unshare -rn true 2>/dev/null; then echo "SKIP: unshare -rn not available"; exit 77; fi

exec unshare -rn bash -c '
set -euo pipefail
ip link set lo up
ROOT="$1"
BIN="$ROOT/target/debug/trustlens"

RULES=$($BIN takeover-render)
printf "%s" "$RULES" > /tmp/tl-nft.rules
nft -f /tmp/tl-nft.rules
nft list table inet trustlens | grep -F "dport 53 redirect to :1053" >/dev/null
nft list table inet trustlens | grep -F "dport 853 drop" >/dev/null
nft list table inet trustlens | grep -F "meta skuid 1000" >/dev/null
nft list table inet trustlens | grep -F "tcp dport 22 return" >/dev/null
echo "OK: nft rules applied (D1 redirect, DoT block, uid selector, ssh exemption)"

nft delete table inet trustlens
if nft list table inet trustlens 2>/dev/null; then echo "FAIL: table still exists"; exit 1; fi
echo "OK: rollback removed table"

printf "%s" "$RULES" > /tmp/tl-nft.rules
nft -c -f /tmp/tl-nft.rules
echo "OK: nft dry-check"

nft -f /tmp/tl-nft.rules
nft list table inet trustlens >/tmp/tl-status.txt
grep -Fq "trustlens" /tmp/tl-status.txt
echo "OK: status visible"

ip tuntap add dev tl0 mode tun
ip addr add 10.77.0.1/30 dev tl0
ip link set dev tl0 up
ip route add default dev tl0 table 100
ip rule add fwmark 1 table 100
ip route show table 100 | grep -F "default dev tl0" >/dev/null
ip rule show | grep -F "fwmark 0x1" >/dev/null
echo "OK: tun+fwmark route in netns"
ip rule del fwmark 1 table 100 || true
ip route flush table 100 || true
ip link del dev tl0 || true

# helper contract (no host changes)
STATUS=$($BIN helper <<'"'"'JSON'"'"'
{"version":1,"action":"status"}
JSON
)
echo "$STATUS" | grep -Fq "\"result\":\"ok\""
RB=$($BIN helper <<'"'"'JSON'"'"'
{"version":1,"action":"rollback"}
JSON
)
echo "$RB" | grep -Fq "\"result\":\"ok\""
AP=$($BIN helper <<'"'"'JSON'"'"'
{"version":1,"action":"apply","config":{"uids":[1000],"cgroups":[],"fwmarks":[],"exempt_ports":[22],"dns_redirect_port":1053,"block_dot":true}}
JSON
)
echo "$AP" | grep -Fq "\"result\":\"error\""
echo "OK: helper contract (status/rollback no-op, apply refused)"

nft delete table inet trustlens 2>/dev/null || true
echo "PASS: takeover netns test"
' _ "$ROOT"
