#!/usr/bin/env python3
import os, socket, struct, subprocess, sys, tempfile, threading, time, shutil

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "../.."))
TL_BIN = os.path.join(ROOT, "target/debug/trustlens")

def skip(msg):
    print(f"SKIP: {msg}")
    sys.exit(77)

def fail(msg):
    print(f"FAIL: {msg}")
    sys.exit(1)

def ok(msg):
    print(f"OK: {msg}")

def probe():
    if shutil.which("unshare") is None:
        skip("unshare not found")
    r = subprocess.run(["unshare", "-rn", "bash", "-c", "ip link set lo up && echo OK"], capture_output=True, text=True)
    if r.returncode != 0 or "OK" not in r.stdout:
        skip(f"user/net ns not available: {r.stderr.strip()}")

class Counter:
    def __init__(self):
        self.n = 0
        self.lock = threading.Lock()
    def inc(self):
        with self.lock: self.n += 1
    def get(self):
        with self.lock: return self.n

def start_mock_target(host, port, counter):
    srv = socket.socket(); srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind((host, port)); srv.listen(50); srv.settimeout(1)
    stop = threading.Event()
    def loop():
        while not stop.is_set():
            try:
                c,_ = srv.accept()
            except socket.timeout:
                continue
            counter.inc()
            try:
                d = c.recv(1024)
                if d: c.sendall(d)
            except Exception:
                pass
            c.close()
    t = threading.Thread(target=loop, daemon=True); t.start()
    return srv, stop

def start_mock_dns(host, port, ip_answer="127.0.0.1"):
    srv = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    srv.bind((host, port)); srv.settimeout(1)
    stop = threading.Event()
    def loop():
        while not stop.is_set():
            try:
                data, peer = srv.recvfrom(4096)
            except socket.timeout:
                continue
            if len(data) < 12: continue
            # minimal response: copy id, set QR+RD+RA, echo question, one A answer
            tid = data[:2]
            qdcount = data[4:6]
            resp = tid + b"\x81\x80" + qdcount + b"\x00\x01\x00\x00\x00\x00" + data[12:]
            # append answer for any A/IN
            # find end of question
            i = 12
            while i < len(data) and data[i] != 0:
                l = data[i]
                if l & 0xC0: i += 2; break
                i += 1 + l
            else:
                i += 1
            i += 4 # type+class
            resp = tid + b"\x81\x80" + qdcount + b"\x00\x01\x00\x00\x00\x00" + data[12:i]
            resp += b"\xc0\x0c" + struct.pack("!HHIH",1,1,60,4) + socket.inet_aton(ip_answer)
            srv.sendto(resp, peer)
    t = threading.Thread(target=loop, daemon=True); t.start()
    return srv, stop

def start_mock_socks5_upstream(host, port, target_host, target_port, counter, seen_atyps=None):
    srv = socket.socket(); srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind((host, port)); srv.listen(50); srv.settimeout(1)
    stop = threading.Event()
    def handle(c):
        try:
            c.recv(3); c.sendall(b"\x05\x00")
            head = recvn(c,4)
            atyp = head[3]
            if seen_atyps is not None:
                seen_atyps.append(atyp)
            if atyp == 1: recvn(c,6)
            elif atyp == 3:
                ln = recvn(c,1)[0]; recvn(c,ln+2)
            elif atyp == 4: recvn(c,18)
            c.sendall(b"\x05\x00\x00\x01" + socket.inet_aton("127.0.0.1") + struct.pack("!H",0))
            counter.inc()
            t = socket.create_connection((target_host, target_port), 2)
            def pipe(a,b):
                try:
                    while True:
                        d=a.recv(4096)
                        if not d: break
                        b.sendall(d)
                except Exception:
                    pass
                try: b.shutdown(socket.SHUT_RDWR)
                except Exception: pass
            threading.Thread(target=pipe,args=(c,t),daemon=True).start()
            pipe(t,c)
            t.close()
        except Exception:
            pass
        finally:
            c.close()
    def loop():
        while not stop.is_set():
            try:
                c,_ = srv.accept()
            except socket.timeout:
                continue
            threading.Thread(target=handle, args=(c,), daemon=True).start()
    t = threading.Thread(target=loop, daemon=True); t.start()
    return srv, stop

def recvn(s,n):
    b=b""
    while len(b)<n:
        d=s.recv(n-len(b))
        if not d: raise EOFError()
        b+=d
    return b

def socks5_connect(proxy_host, proxy_port, user, pwd, host, port):
    s = socket.create_connection((proxy_host, proxy_port), 2)
    s.settimeout(2)
    s.sendall(b"\x05\x01\x02")
    if recvn(s,2) != b"\x05\x02": raise RuntimeError("method")
    payload = bytes([1, len(user)]) + user.encode() + bytes([len(pwd)]) + pwd.encode()
    s.sendall(payload)
    if recvn(s,2)[1] != 0: s.close(); return None, 0xFF
    req = b"\x05\x01\x00\x03" + bytes([len(host)]) + host.encode() + struct.pack("!H", port)
    s.sendall(req)
    resp = recvn(s,10)
    return s, resp[1]

def wait_port(host, port, timeout=5):
    end=time.time()+timeout
    while time.time()<end:
        try:
            s=socket.create_connection((host,port),0.2); s.close(); return True
        except Exception:
            time.sleep(0.1)
    return False

def in_netns():
    # if we can see only lo, likely isolated; but easier: env flag
    return os.environ.get("TL_SANDBOX_INSIDE") == "1"

def ensure_netns():
    if in_netns():
        return
    probe()
    # re-exec inside user+net namespace
    env = os.environ.copy()
    env["TL_SANDBOX_INSIDE"] = "1"
    cmd = ["unshare", "-rn", "bash", "-c", "ip link set lo up; exec python3 " + os.path.abspath(__file__)]
    r = subprocess.run(cmd, env=env)
    sys.exit(r.returncode)

def main():
    ensure_netns()
    # now inside netns (or skipped)
    if shutil.which("ip") is None:
        # lo should already be up by wrapper; continue
        pass
    if not os.path.exists(TL_BIN):
        fail(f"trustlens binary not found: {TL_BIN} (run cargo build first)")

    # mock services
    target_counter = Counter(); target_srv, target_stop = start_mock_target("127.0.0.1", 18080, target_counter)
    dns_srv, dns_stop = start_mock_dns("127.0.0.1", 19053, "127.0.0.1")
    seen_atyps = []
    up_counter = Counter(); up_srv, up_stop = start_mock_socks5_upstream("127.0.0.1", 19000, "127.0.0.1", 18080, up_counter, seen_atyps)

    # trustlens config
    cfg = f"""
[listen]
addr = "127.0.0.1:11080"
[auth]
[[auth.users]]
username = "u"
password = "p"
[upstream]
socks5_addr = "127.0.0.1:19000"
[dns]
listen_addr = "127.0.0.1:11053"
upstream = "127.0.0.1:19053"
[policy]
allow_targets = ["example.com:443", "example.org:443"]
[limits]
connect_timeout_ms = 1000
dns_timeout_ms = 1000
handshake_timeout_ms = 2000
idle_timeout_ms = 3000
"""
    fd, cfg_path = tempfile.mkstemp(prefix="tl-sandbox-", suffix=".toml")
    os.write(fd, cfg.encode()); os.close(fd)
    log = open("/tmp/trustlens-sandbox-test.log","w")
    proc = subprocess.Popen([TL_BIN, cfg_path], stdout=log, stderr=subprocess.STDOUT)
    try:
        if not wait_port("127.0.0.1", 11080, 5):
            fail("trustlens did not start")
        ok("trustlens started in sandboxed process")

        # 正向：经代理成功，命中上游
        s, rep = socks5_connect("127.0.0.1",11080,"u","p","example.com",443)
        if rep != 0x00: fail(f"expected success rep=0, got {rep}")
        s.sendall(b"ping"); data = recvn(s,4); s.close()
        if data != b"ping": fail("relay data mismatch")
        time.sleep(0.2)
        if up_counter.get() < 1: fail("upstream counter not incremented")
        if target_counter.get() < 1: fail("target counter not incremented")
        if not seen_atyps or seen_atyps[-1] != 0x01:
            fail(f"R1 violated: upstream saw atyp={seen_atyps[-1] if seen_atyps else None}, expected 0x01 (IPv4, no domain re-resolve)")
        ok("allowed target reached via controlled upstream (R1: upstream got IP, no domain)")

        # 负向：DNS 不可用时阻断，target 不增加（使用未缓存域名）
        dns_stop.set(); dns_srv.close(); time.sleep(0.1)
        before = target_counter.get()
        s, rep = socks5_connect("127.0.0.1",11080,"u","p","example.org",443)
        if rep == 0x00: fail("should fail when DNS unavailable")
        time.sleep(0.2)
        if target_counter.get() != before: fail("target hit increased despite DNS failure (possible leak)")
        ok("DNS failure blocked without target leak")

        # 负向：上游不可用时阻断
        # restart dns
        dns_srv2, dns_stop2 = start_mock_dns("127.0.0.1", 19053, "127.0.0.1")
        up_stop.set(); up_srv.close(); time.sleep(0.1)
        before = target_counter.get()
        s, rep = socks5_connect("127.0.0.1",11080,"u","p","example.com",443)
        if rep == 0x00: fail("should fail when upstream unavailable")
        time.sleep(0.2)
        if target_counter.get() != before: fail("target hit increased despite upstream failure (possible leak)")
        ok("upstream failure blocked without target leak")

        # 旁路对照：直接连 mock target 是可达的（证明 target 活着），但代理不会直连它
        d = socket.create_connection(("127.0.0.1",18080),1); d.close()
        ok("control: direct path to mock target exists (ensures non-leak assertion is meaningful)")

        # 沙箱对照：netns 内无外部路由，非 loopback 目标不可达（证明不是“能直连但没测到”）
        try:
            s2 = socket.create_connection(("203.0.113.1", 80), 0.5)
            s2.close()
            fail("unexpectedly reachable external address inside netns")
        except Exception:
            ok("control: external address unreachable inside netns (no route)")

        print("PASS: sandbox leak tests")
        return 0
    finally:
        proc.terminate()
        try: proc.wait(timeout=2)
        except Exception: proc.kill()
        log.close()
        os.unlink(cfg_path)

if __name__ == "__main__":
    sys.exit(main())
