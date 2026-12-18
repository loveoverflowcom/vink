#!/bin/sh
# Public, read-only checks against Caddy and the production Cloudflare proxy.
set -eu

usage() {
  echo "Usage: $0 direct [VPS_IP] | edge [APEX_EDGE_IP WWW_EDGE_IP | --release SHA]" >&2
  exit 2
}

release=
if [ "${1-}" = edge ] && [ "${2-}" = --release ] && [ "$#" = 3 ]; then
  release=$3
  printf '%s\n' "$release" | grep -Eq '^[0-9a-f]{40}$' || exit 2
  set -- edge
fi

case "${1-}:$#" in
  direct:1|direct:2|edge:1|edge:3) ;;
  *) usage ;;
esac

mode=$1
apex=vink.forum
www=www.vink.forum
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM

fail() {
  printf 'FAIL %s %s\n' "${url:-$mode}" "$*" >&2
  exit 1
}

header() {
  awk -v name="$1" '
    index(tolower($0), tolower(name) ":") == 1 {
      sub(/^[^:]+:[[:space:]]*/, "")
      sub(/\r$/, "")
      print
    }
  ' "$tmp/headers"
}

fetch() {
  host=$1 scheme=$2 path=$3 expected_status=$4 expected_type=$5
  shift 5
  url="$scheme://$host$path"
  ip=
  if [ "$mode" = direct ]; then
    ip=$origin_ip
  elif [ "$host" = "$apex" ]; then
    ip=$apex_ip
  else
    ip=$www_ip
  fi

  if [ -n "$ip" ]; then
    port=443
    if [ "$scheme" = http ]; then port=80; fi
    set -- --resolve "$host:$port:$ip" "$@"
  fi
  : > "$tmp/body"
  actual_status=$(curl --noproxy '*' --no-progress-meter --show-error --compressed \
    --connect-timeout 10 --max-time 120 --max-filesize 180000000 \
    --dump-header "$tmp/headers" --output "$tmp/body" --write-out '%{http_code}' "$@" "$url")
  case ",$expected_status," in
    *,"$actual_status",*) ;;
    *) fail "HTTP $actual_status, expected $expected_status" ;;
  esac

  if [ -n "$expected_type" ]; then
    content_type=$(header Content-Type)
    [ "${content_type%%;*}" = "$expected_type" ] || fail "Content-Type ${content_type:-missing}"
  fi
  ray=$(header CF-Ray)
  if [ "$mode" = edge ]; then
    [ -n "$ray" ] || fail 'missing CF-Ray'
    case "$(header CF-Cache-Status)" in
      ''|BYPASS|DYNAMIC) ;;
      HIT|MISS|EXPIRED|REVALIDATED)
        case "$path" in /_v/*/pkg/*|/_h/*) ;; *) fail 'shared cache on dynamic route';; esac ;;
      *) fail "unexpected CF-Cache-Status: $(header CF-Cache-Status)" ;;
    esac
  else
    [ -z "$ray" ] || fail 'expected direct Caddy'
  fi
  printf '%s %s %s\n' "$mode" "$actual_status" "$url"
}

origin_ip=
apex_ip=
www_ip=
if [ "$mode" = direct ]; then
  origin_ip=${2-}
else
  apex_ip=${2-}
  www_ip=${3-}
fi

fetch "$apex" http '/me?edge_smoke=1' 308 ''
[ "$(header Location)" = 'https://vink.forum/me?edge_smoke=1' ] || fail 'HTTP → HTTPS changed path/query'
fetch "$www" https '/me?edge_smoke=1' 301 ''
[ "$(header Location)" = 'https://vink.forum/me?edge_smoke=1' ] || fail 'www → apex changed path/query'

fetch "$apex" https / 200 text/html
if [ -n "$release" ]; then
  grep -Fq "/_v/$release/pkg/vink.js" "$tmp/body" || fail 'SSR release differs'
fi
grep -Fq '<link href="https://vink.forum/" rel="canonical">' "$tmp/body" || fail 'canonical missing'
if grep -iq 'name="robots"[^>]*noindex' "$tmp/body" ||
  printf '%s\n' "$(header X-Robots-Tag)" | grep -iqE 'noindex|(^|[[:space:],:])none([[:space:],]|$)'; then
  fail 'public home is noindex'
fi
for path in /me /desk; do
  fetch "$apex" https "$path" 200 text/html
  grep -iq 'name="robots"[^>]*noindex' "$tmp/body" || fail 'private route is missing noindex'
done

fetch "$apex" https /health/live 200 application/json
fetch "$apex" https /health/ready 200 application/json
python3 - "$tmp/body" <<'PY'
import json
import sys

expected = {"database": "ok", "role": "restricted", "schema": "current"}
with open(sys.argv[1]) as body:
    observed = json.load(body)
checks = observed.get("checks", {})
if observed.get("status") != "ready" or any(checks.get(key) != value for key, value in expected.items()):
    sys.exit(f"FAIL readiness: {observed}")
PY

fetch "$apex" https /api/v1/works 200 application/json --header 'Accept-Encoding: identity'
etag=$(header ETag)
case "$etag" in
  \"*\" ) ;;
  *) fail 'API response is missing a strong ETag' ;;
esac
cache_control='private, no-cache'
if [ "$mode" = edge ]; then
  cache_control='private, no-cache, no-transform'
fi
cp "$tmp/body" "$tmp/public-body"
digest=$(openssl dgst -sha256 -r "$tmp/public-body")
expected_etag=$(printf '"%.32s"' "${digest%% *}")
[ "$etag" = "$expected_etag" ] || fail 'ETag is not the first 128 bits of the body SHA-256'
for encoding in identity gzip br; do
  fetch "$apex" https /api/v1/works 200 application/json --header "Accept-Encoding: $encoding"
  [ -z "$(header Content-Encoding)" ] || fail "public API was re-encoded for $encoding"
  [ "$(header ETag)" = "$etag" ] || fail "strong ETag changed for $encoding"
  [ "$(header Cache-Control)" = "$cache_control" ] || fail "unexpected Cache-Control for $encoding"
  cmp -s "$tmp/public-body" "$tmp/body" || fail "public API body changed for $encoding"

  fetch "$apex" https /api/v1/works 304 '' --header "Accept-Encoding: $encoding" --header "If-None-Match: $etag"
  [ ! -s "$tmp/body" ] || fail '304 has a body'
  [ "$(header ETag)" = "$etag" ] || fail '304 changed ETag'
  [ "$(header Cache-Control)" = "$cache_control" ] || fail '304 changed Cache-Control'
done
if [ "$mode" = edge ]; then
  fetch "$apex" https /api/v1/works 200 application/json --header 'Cookie: vink-edge-smoke=guest'
  [ "$(header Cache-Control)" = 'no-store' ] || fail 'cookie-bearing read is cacheable'
fi

fetch "$apex" https /api/v1/__vink_edge_probe__ 404 application/json
fetch "$apex" https /__vink_edge_probe__ 404 text/html
fetch "$apex" https /tac-pham/00000000-0000-0000-0000-000000000000 404 text/html
fetch "$apex" https /pkg/__vink_edge_probe__.js 404 ''
fetch "$apex" https /robots.txt 200 text/plain
grep -Fxq 'Sitemap: https://vink.forum/sitemap.xml' "$tmp/body" || fail 'canonical sitemap missing'
grep -Fxq 'Allow: /' "$tmp/body" || fail 'public crawling rule missing'
fetch "$apex" https /sitemap.xml 200 application/xml
[ "$(header Cache-Control)" = no-store ] || fail 'sitemap cached'
cp "$tmp/body" "$tmp/index.xml"
fetch "$apex" https /sitemap-works.xml 200 application/xml
[ "$(header Cache-Control)" = no-store ] || fail 'works sitemap cached'
python3 - "$tmp/index.xml" "$tmp/body" <<'PYXML'
import re
import sys
from xml.etree import ElementTree as ET

ns = "{http://www.sitemaps.org/schemas/sitemap/0.9}"
origin = "https://vink.forum/"
index, works = (ET.parse(path).getroot() for path in sys.argv[1:])
allowed = {origin + "sitemap-" + name + ".xml" for name in ("works", "profiles", "tags", "collections")}
sections = {node.text for node in index.iter(ns + "loc")}
if index.tag != ns + "sitemapindex" or origin + "sitemap-works.xml" not in sections or not sections <= allowed:
    sys.exit("unexpected sitemap index")
urls = [node.text or "" for node in works.iter(ns + "loc")]
# Page::Work.href emits a lowercase UUID and an ASCII slug of at most 80 bytes.
work = re.compile(re.escape(origin) + r"w/[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}/(?P<slug>[a-z0-9]+(?:-[a-z0-9]+)*)")
if works.tag != ns + "urlset" or origin not in urls:
    sys.exit("unexpected works sitemap")
for url in urls:
    if url == origin:
        continue
    match = work.fullmatch(url)
    if not match or len(match["slug"]) > 80:
        sys.exit("unexpected works sitemap")
PYXML

# Without brotli support curl cannot decode br; the br variant is then checked by headers only.
curl_br=
if curl --version | grep -qi '^features:.*brotli'; then curl_br=1; fi
for asset in 'vink.js text/javascript' 'vink.css text/css' 'vink_bg.wasm application/wasm' \
  'fonts/be-vietnam-pro-400.woff2 font/woff2' 'fonts/literata-variable.woff2 font/woff2'; do
  # fetch() assigns the global path, so keep the asset name in its own variable.
  name=${asset% *}
  type=${asset##* }
  fetch "$apex" https "${release:+/_v/$release}/pkg/$name" 200 "$type"
  [ -s "$tmp/body" ] || fail 'empty asset body'
  digest=$(openssl dgst -sha256 -r "$tmp/body")
  digest=${digest%% *}
  printf 'asset %s %s\n' "$path" "$digest"
  printf 'encoding %s %s\n' "$path" "$(header Content-Encoding)"
  [ "$mode" = edge ] && [ -n "$release" ] || continue
  # Versioned text and WebAssembly are compressed by the zone; fonts keep exact bytes (#487).
  # br is the packager's Brotli q11 variant, marked no-transform so the zone passes it as is (#491).
  compressed=1 asset_cache='public, max-age=31536000, immutable'
  case "$type" in font/*) compressed= asset_cache="$asset_cache, no-transform" ;; esac
  for encoding in identity gzip br; do
    fetch "$apex" https "/_v/$release/pkg/$name" 200 "$type" --header "Accept-Encoding: $encoding"
    expected= expected_cache=$asset_cache
    if [ -n "$compressed" ] && [ "$encoding" != identity ]; then expected=$encoding; fi
    if [ -n "$compressed" ] && [ "$encoding" = br ]; then expected_cache="$asset_cache, no-transform"; fi
    # The zone may send identity to a gzip-capable client. Keep checking the decoded
    # digest, ETag and Vary below. Brotli and already compressed fonts stay exact.
    if [ -n "$compressed" ] && [ "$encoding" != br ] && [ -z "$(header Content-Encoding)" ]; then
      expected=
      if [ "$(header Cache-Control)" = "$asset_cache, no-transform" ]; then
        expected_cache="$asset_cache, no-transform"
      fi
    fi
    [ "$(header Content-Encoding)" = "$expected" ] ||
      fail "Content-Encoding '$(header Content-Encoding)' for $encoding, expected '$expected'"
    [ "$(header Cache-Control)" = "$expected_cache" ] || fail "unexpected Cache-Control for $encoding"
    if [ -n "$compressed" ]; then
      header Vary | grep -qi 'accept-encoding' || fail "missing Vary: Accept-Encoding for $encoding"
    fi
    asset_etag=$(header ETag)
    [ "${asset_etag#W/}" = "\"$digest\"" ] || fail "ETag is not the SHA-256 of the decoded bytes for $encoding"
    if [ "$encoding" != br ] || [ -n "$curl_br" ]; then
      decoded=$(openssl dgst -sha256 -r "$tmp/body")
      [ "${decoded%% *}" = "$digest" ] || fail "decoded bytes differ for $encoding"
    fi
    fetch "$apex" https "/_v/$release/pkg/$name" 304 '' --header "Accept-Encoding: $encoding" --header "If-None-Match: $asset_etag"
    [ ! -s "$tmp/body" ] || fail '304 has a body'
  done
done

if [ "$mode" = edge ] && [ -n "$release" ]; then
  # Static groups load from /_h/<group digest>/ and survive releases (#491). The release stylesheet
  # names every font in both SSR and standalone SPA; SSR documents also preload two of them.
  fetch "$apex" https / 200 text/html
  grep -Eo '/_h/[0-9a-f]{64}/fonts/[A-Za-z0-9._-]+[.]woff2' "$tmp/body" > "$tmp/fonts" || :
  fetch "$apex" https "/_v/$release/pkg/vink.css" 200 text/css
  grep -Eo '/_h/[0-9a-f]{64}/fonts/[A-Za-z0-9._-]+[.]woff2' "$tmp/body" >> "$tmp/fonts" || :
  content=$(sort -u "$tmp/fonts")
  [ -n "$content" ] || fail 'release stylesheet names no content-addressed font'
  for name in $content; do
    fetch "$apex" https "$name" 200 font/woff2 --header 'Accept-Encoding: br, gzip'
    [ -z "$(header Content-Encoding)" ] || fail 'content-addressed font was re-encoded'
    [ "$(header Cache-Control)" = 'public, max-age=31536000, immutable, no-transform' ] ||
      fail 'unexpected Cache-Control for content-addressed font'
    group=${name#/_h/}
    [ "$(header X-Vink-Asset-Revision)" = "${group%%/*}" ] || fail 'content digest header differs from path'
    digest=$(openssl dgst -sha256 -r "$tmp/body")
    [ "$(header ETag)" = "\"${digest%% *}\"" ] || fail 'content-addressed ETag differs from body'
    printf 'content %s %s\n' "$name" "${digest%% *}"
  done
fi
