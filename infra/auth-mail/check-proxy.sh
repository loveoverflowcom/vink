#!/usr/bin/env bash
# Linux, disposable rootless Podman host. Supply a locally built image with Squid, curl,
# Python 3 and OpenSSL. Both networks, including the simulated uplink, are internal.
set -euo pipefail
cd "$(dirname "$0")"
image=${1:?local test image required}
dir=$(mktemp -d)
prefix="vink-probe-${dir##*.}"
trap 'podman pod rm -f "$prefix" >/dev/null 2>&1 || true; podman network rm "$prefix-in" "$prefix-out" >/dev/null 2>&1 || true; rm -rf "$dir"' EXIT
# Verify a real read-only bind and UID mapping without opening a credential from the host.
mkdir -m 700 "$dir/secret"
(umask 077; head -c 32 /dev/urandom > "$dir/secret/client.json")
mount=(-v "$dir/secret:/run/vink-google:ro,Z")
probe=(podman run --rm --pull=never --network none --http-proxy=false)
"${probe[@]}" -i --userns=keep-id "${mount[@]}" "$image" python3 - <<'PYTHON'
import errno, os, stat
path = "/run/vink-google/client.json"
meta = os.stat(path)
assert stat.S_IMODE(meta.st_mode) == 0o600 and meta.st_uid == os.geteuid()
with open(path, "rb") as f:
    assert len(f.read()) == 32
try:
    open(path, "ab").close()
except OSError as exc:
    assert exc.errno == errno.EROFS, exc.errno
else:
    raise SystemExit("mount is writable")
PYTHON
"${probe[@]}" --user 10001:10001 "${mount[@]}" "$image" sh -ec 'test ! -r /run/vink-google/client.json'
echo 'PASS read-only bind, mapped UID, mode 0600 and wrong UID refusal'

podman network create --internal --subnet 10.55.124.0/24 "$prefix-in" >/dev/null
podman network create --internal --subnet 192.0.2.0/24 "$prefix-out" >/dev/null
podman pod create --name "$prefix" --infra=false --share="" >/dev/null
run=(podman run --pull=never --pod "$prefix" --http-proxy=false)
inside="$prefix-in:ip=10.55.124"
outside="$prefix-out:ip=192.0.2"
"${run[@]}" -d --network "$outside.10" --name "$prefix-tls" "$image" sh -ec '
    openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 1 \
        -keyout /tmp/key -out /tmp/cert -subj /CN=qualification \
        -addext "subjectAltName=DNS:oauth2.googleapis.com,DNS:www.googleapis.com,DNS:api.resend.com"
    exec openssl s_server -quiet -www -cert /tmp/cert -key /tmp/key -accept 443' >/dev/null

proxy() {
    local name=$1 template=$2 id=$3 dst=$4
    sed -e "s/PRIVATE_LISTENER_IP/10.55.124.$id/" -e 's|IDENTITY_PEER_CIDR|10.55.124.10/32|' "$template" > "$dir/$name"
    "${run[@]}" -d --network "$inside.$id" --network "$outside.$id" --name "$prefix-$name" \
        --add-host "oauth2.googleapis.com:$dst" --add-host "www.googleapis.com:$dst" \
        --add-host "api.resend.com:$dst" -v "$dir/$name:/etc/squid/squid.conf:ro,Z" "$image" sh -ec '
        squid -k parse && exec squid -N -f /etc/squid/squid.conf' >/dev/null
}
proxy google google-squid.conf.example 2 192.0.2.10
proxy resend squid.conf.example 3 192.0.2.10
proxy private google-squid.conf.example 4 10.55.124.10
podman cp "$prefix-tls:/tmp/cert" "$dir/cert"
"${run[@]}" -d --name "$prefix-identity" --network "$inside.10" \
    -v "$dir/cert:/tmp/cert:ro,Z" "$image" sleep 120 >/dev/null
tunnel() {
    podman exec "$prefix-identity" curl -fsS --max-time 3 --cacert /tmp/cert \
        -x "http://10.55.124.$1:3128" "https://$2/" -o /dev/null
}
for attempt in {1..20}; do
    if tunnel 2 oauth2.googleapis.com 2>/dev/null; then break; fi
    sleep .25
done
tunnel 2 oauth2.googleapis.com
tunnel 2 www.googleapis.com
tunnel 3 api.resend.com
echo 'PASS CONNECT + verified TLS to all three local destinations'
podman exec -i "$prefix-identity" python3 - <<'PY'
import socket
def denied(peer, dest, method="CONNECT"):
    with socket.create_connection(("10.55.124."+peer, 3128), timeout=3) as s:
        s.sendall(f"{method} {dest} HTTP/1.1\r\nHost: {dest}\r\n\r\n".encode())
        status = s.makefile().readline().split()[1]
        assert status == "403", (peer, dest, status)
for target in ("accounts.google.com", "api.resend.com", "other.googleapis.com",
               "www.googleapis.com.invalid", "192.0.2.10", "10.55.124.3", "127.0.0.1", "169.254.169.254"):
    denied("2", target+":443")
denied("2", "oauth2.googleapis.com:80")
denied("2", "https://www.googleapis.com/", "GET")
denied("3", "oauth2.googleapis.com:443")
denied("3", "www.googleapis.com:443")
denied("4", "oauth2.googleapis.com:443")
with socket.socket() as s:
    s.settimeout(2)
    assert s.connect_ex(("192.0.2.10", 443)) != 0, "direct route available"
PY
"${run[@]}" --rm --network "$inside.11" "$image" python3 -c '
import socket
for peer, host in [("2","www.googleapis.com"),("3","api.resend.com")]:
    with socket.create_connection(("10.55.124."+peer,3128),timeout=3) as s:
        s.sendall(f"CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443\r\n\r\n".encode())
        assert s.makefile().readline().split()[1] == "403"'
echo 'PASS peer, method, destination, private resolution, wrong proxy, port and direct-route refusals'
podman stop -t 1 "$prefix-google" >/dev/null
if tunnel 2 oauth2.googleapis.com 2>/dev/null; then exit 1; fi
tunnel 3 api.resend.com
echo 'PASS Resend TLS tunnel with Google listener stopped'
