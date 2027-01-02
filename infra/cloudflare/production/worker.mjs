// Filled from the exact image-exported inventory. Pages owns the files alongside this module.
const releases = /*VINK_ASSETS*/ {};
const publicHost = "vink.forum";
const origin = "https://origin-prod.vink.forum";
// The zone may compress these for transfer: decoded bytes still match the inventory SHA-256.
// Fonts and images are already compressed and keep no-transform, so their bytes stay exact.
const encodable = new Set(["text/javascript", "text/css", "application/wasm", "image/svg+xml",
  "application/manifest+json", "application/json", "text/plain"]);
// Product request scopes are checked against the session resolved by App.
const productScopes = new Set(["x-vink-expected-principal", "x-vink-feed-return-scope", "x-vink-notification-scope"]);
// /_v/<sha>/pkg/ holds release-bound outputs, /_h/<group digest>/ unchanged static groups (#491)
// and /_z/<sha256>.br the packager's Brotli q11 variants. Only inventory paths are served.
const assetSpace = /^\/(?:pkg|_v|_h|_z)(?:\/|$)/;
const serviceWorkerPath = "/vink-service-worker.js";
const acceptsBrotli = header => (header || "").split(",").some(range => {
  const [coding, ...params] = range.toLowerCase().split(";").map(part => part.trim());
  return coding === "br" && !params.some(param => /^q\s*=\s*0(?:\.0*)?$/.test(param));
});
const textError = (status, message) => new Response(message, {
  status, headers: { "cache-control": "no-store", "content-type": "text/plain; charset=utf-8",
    "x-robots-tag": "noindex", "x-content-type-options": "nosniff" },
});

const PRIVATE_ROBOTS = "noindex, nofollow";
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const HANDLE_RE = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
// Match Rust's positive i64 without rounding a decision version through JS Number.
function decisionVersion(raw) {
  if (!/^\+?\d+$/.test(raw)) return null;
  const digits = raw.replace(/^\+?0*/, "");
  if (!digits || digits.length > 19 || (digits.length === 19 && digits > "9223372036854775807")) return null;
  return digits;
}
const RESERVED_HANDLES = new Set(["admin", "api", "vink", "support", "moderator", "toi", "ban-viet", "kiem-duyet"]);
const encodeSegment = value =>
  encodeURIComponent(value).replace(/[!'()*]/g, ch => "%" + ch.charCodeAt(0).toString(16).toUpperCase());

function decodeSafeSegment(raw) {
  if (!raw || raw === "." || raw === "..") return null;
  for (let i = 0; i < raw.length; i++) {
    const code = raw.charCodeAt(i);
    if (code <= 0x1f || code === 0x7f || raw[i] === "/" || raw[i] === "\\" || raw[i] === "?" || raw[i] === "#" || raw[i] === " ") {
      return null;
    }
    if (raw[i] === "%") {
      if (i + 2 >= raw.length || !/^[0-9a-fA-F]{2}$/.test(raw.slice(i + 1, i + 3))) return null;
      const decoded = parseInt(raw.slice(i + 1, i + 3), 16);
      if (decoded <= 0x1f || decoded === 0x7f || decoded === 0x2f || decoded === 0x5c || decoded === 0x3f || decoded === 0x23) {
        return null;
      }
      i += 2;
    }
  }
  let decoded;
  try { decoded = decodeURIComponent(raw); } catch { return null; }
  if (!decoded || decoded === "." || decoded === "..") return null;
  for (let i = 0; i < decoded.length; i++) {
    const code = decoded.charCodeAt(i);
    if (code <= 0x1f || code === 0x7f || decoded[i] === "/" || decoded[i] === "\\" || decoded[i] === "?" || decoded[i] === "#") {
      return null;
    }
  }
  return decoded;
}

function validCanonicalHandle(handle) {
  return handle.length >= 1 && handle.length <= 40 && !RESERVED_HANDLES.has(handle) && HANDLE_RE.test(handle);
}

function singleParam(params, name) {
  const all = params.getAll(name);
  return all.length === 1 ? all[0] : null;
}

function parseValidDeskQuery(params) {
  const reviewVals = params.getAll("review");
  const revVals = params.getAll("revision");
  const decVals = params.getAll("decision");
  if (reviewVals.length !== 1 || revVals.length > 1 || decVals.length > 1) return null;
  if (!UUID_RE.test(reviewVals[0])) return null;
  const out = new URLSearchParams();
  out.append("review", reviewVals[0].toLowerCase());
  if (revVals.length === 0 && decVals.length === 0) return out.toString();
  if (revVals.length === 1 && decVals.length === 1 && UUID_RE.test(revVals[0]) && decisionVersion(decVals[0])) {
    out.append("revision", revVals[0].toLowerCase());
    out.append("decision", decisionVersion(decVals[0]));
    return out.toString();
  }
  return null;
}

function parseValidDecisionPair(params) {
  const revVals = params.getAll("revision");
  const decVals = params.getAll("decision");
  if (revVals.length !== 1 || decVals.length !== 1) return null;
  if (!UUID_RE.test(revVals[0]) || !decisionVersion(decVals[0])) return null;
  return [revVals[0].toLowerCase(), decisionVersion(decVals[0])];
}

function safeInternalNext(raw) {
  if (!raw || !raw.startsWith("/") || raw.startsWith("//") || raw.includes("\\") || raw.includes("#")) return null;
  for (let i = 0; i < raw.length; i++) {
    const code = raw.charCodeAt(i);
    if (code <= 0x1f || code === 0x7f) return null;
  }
  const lower = raw.toLowerCase();
  if (lower.includes("%2f") || lower.includes("%5c") || lower.includes("%2e")) return null;
  if (raw === "/?mode=following" || raw === "/desk/new") return raw;
  if (raw.startsWith("/desk/new?sketch=")) {
    const id = raw.slice("/desk/new?sketch=".length);
    return UUID_RE.test(id) ? `/desk/new?sketch=${id.toLowerCase()}` : null;
  }
  if (raw === "/desk" || raw === "/ban-viet") return "/desk";
  if (raw.startsWith("/desk?") || raw.startsWith("/ban-viet?")) {
    const q = raw.slice(raw.indexOf("?") + 1);
    const normalized = parseValidDeskQuery(new URLSearchParams(q));
    return normalized ? `/desk?${normalized}` : null;
  }
  const submitted = /^\/(?:desk|ban-viet)\/([^/]+)\/(?:revisions|ban)\/([^/]+)$/.exec(raw);
  if (submitted && UUID_RE.test(submitted[1]) && UUID_RE.test(submitted[2])) {
    return `/desk/${submitted[1].toLowerCase()}/revisions/${submitted[2].toLowerCase()}`;
  }
  if (raw.startsWith("/@") && !raw.includes("?") && !raw.includes("%")) {
    const rest = raw.slice(2);
    const slash = rest.indexOf("/");
    if (slash === -1) return validCanonicalHandle(rest) ? `/@${rest}` : null;
    const handle = rest.slice(0, slash);
    const suffix = rest.slice(slash + 1);
    if (["followers","following","nguoi-theo-doi","dang-theo-doi"].includes(suffix) && validCanonicalHandle(handle)) {
      return `/@${handle}/${suffix}`;
    }
  }
  return null;
}

export function resolveStaticRedirect(rawPath, rawSearch = "") {
  if (!rawPath || !rawPath.startsWith("/") || rawPath.includes("//") || rawPath.includes("\\")) return null;
  for (let i = 0; i < rawPath.length; i++) {
    const code = rawPath.charCodeAt(i);
    if (code <= 0x1f || code === 0x7f || rawPath[i] === "?" || rawPath[i] === "#") return null;
  }
  const trailingSlash = rawPath.length > 1 && rawPath.endsWith("/");
  const trimmed = trailingSlash ? rawPath.slice(0, -1) : rawPath;
  const parts = trimmed.split("/").slice(1);
  if (parts.some(part => !part)) return null;
  const params = new URLSearchParams(rawSearch.startsWith("?") ? rawSearch.slice(1) : rawSearch);

  const meWithNext = () => {
    const next = singleParam(params, "next");
    const safe = next ? safeInternalNext(next) : null;
    if (!safe) return "/me";
    const out = new URLSearchParams();
    out.append("next", safe);
    return `/me?${out.toString()}`;
  };
  const deskWithQuery = () => {
    const normalized = parseValidDeskQuery(params);
    return normalized ? `/desk?${normalized}` : "/desk";
  };

  const [s0, s1, s2, s3, s4] = parts;
  if (parts.length === 1) {
    if (s0 === "toi") {
      const mode = singleParam(params, "quan-ly");
      if (mode === "tai-khoan") return "/settings/account";
      if (mode === "xoa") return "/settings/account/delete";
      if (mode === "cai-dat") return "/settings";
      if (mode === "da-luu") return "/me/saved";
      return meWithNext();
    }
    if (s0 === "ban-viet") return deskWithQuery();
    if (s0 === "thong-bao") return "/notifications";
    if (trailingSlash) {
      if (s0 === "me") return meWithNext();
      if (s0 === "settings") return "/settings";
      if (s0 === "privacy" || s0 === "terms") return `/${s0}`;
      if (s0 === "desk") return deskWithQuery();
      if (s0 === "notifications" || s0 === "moderation") return `/${s0}`;
    }
    return null;
  }
  if (parts.length === 2) {
    if (s0 === "toi" && s1 === "quyen-rieng-tu") return "/settings/privacy";
    if (s0 === "toi" && s1 === "chinh-ho-so") return "/me/edit";
    if (s0 === "toi" && s1 === "dia-chi") return "/me/edit#dia-chi-tac-gia";
    if (s0 === "ban-viet" && s1 === "bo-suu-tap") return "/desk/collections";
    if (s0 === "ban-viet") {
      const id = decodeSafeSegment(s1);
      return id ? `/desk/${encodeSegment(id)}` : null;
    }
    if (trailingSlash) {
      if (s0 === "me" && (s1 === "saved" || s1 === "edit")) return `/me/${s1}`;
      if (s0 === "settings" && (s1 === "account" || s1 === "privacy")) return `/settings/${s1}`;
      if (s0 === "desk" && s1 === "collections") return "/desk/collections";
      if (s0 === "desk") {
        const id = decodeSafeSegment(s1);
        return id ? `/desk/${encodeSegment(id)}` : null;
      }
    }
    return null;
  }
  if (parts.length === 3) {
    if (s0 === "ban-viet" && s2 === "kiem-duyet") {
      const id = decodeSafeSegment(s1);
      if (!id) return null;
      const out = new URLSearchParams();
      out.append("review", UUID_RE.test(id) ? id.toLowerCase() : id);
      const pair = parseValidDecisionPair(params);
      if (pair) {
        out.append("revision", pair[0]);
        out.append("decision", pair[1]);
      }
      return `/desk?${out.toString()}`;
    }
    if (trailingSlash && s0 === "settings" && s1 === "account" && s2 === "delete") {
      return "/settings/account/delete";
    }
    if (trailingSlash && s0 === "moderation" && s1 === "cases") {
      const id = decodeSafeSegment(s2);
      return id ? `/moderation/cases/${encodeSegment(id)}` : null;
    }
    return null;
  }
  if (parts.length === 4) {
    if (s0 === "ban-viet" && s2 === "ban") {
      const id = decodeSafeSegment(s1), rev = decodeSafeSegment(s3);
      return id && rev ? `/desk/${encodeSegment(id)}/revisions/${encodeSegment(rev)}` : null;
    }
    if (s0 === "thong-bao" && s1 === "nhan-xet") {
      const id = decodeSafeSegment(s2), ver = decodeSafeSegment(s3);
      return id && ver ? `/notifications/comments/${encodeSegment(id)}/${encodeSegment(ver)}` : null;
    }
    if (s0 === "tac-pham" && s2 === "tham") {
      const id = decodeSafeSegment(s1), rev = decodeSafeSegment(s3);
      return id && rev ? `/notifications/works/${encodeSegment(id)}/endorsers/${encodeSegment(rev)}` : null;
    }
    if (trailingSlash && s0 === "desk" && s2 === "revisions") {
      const id = decodeSafeSegment(s1), rev = decodeSafeSegment(s3);
      return id && rev ? `/desk/${encodeSegment(id)}/revisions/${encodeSegment(rev)}` : null;
    }
    if (trailingSlash && s0 === "notifications" && s1 === "comments") {
      const id = decodeSafeSegment(s2), ver = decodeSafeSegment(s3);
      return id && ver ? `/notifications/comments/${encodeSegment(id)}/${encodeSegment(ver)}` : null;
    }
    return null;
  }
  if (parts.length === 5 && trailingSlash && s0 === "notifications" && s1 === "works" && s3 === "endorsers") {
    const id = decodeSafeSegment(s2), rev = decodeSafeSegment(s4);
    return id && rev ? `/notifications/works/${encodeSegment(id)}/endorsers/${encodeSegment(rev)}` : null;
  }
  return null;
}

export function staticRedirect(url) {
  return resolveStaticRedirect(url.pathname, url.search);
}

const savedAlias = path => /^\/@[^/]+\/da-luu\/?$/.test(path);

// Keep the shell for owner verification. Only the verified browser may replace the URL.
export function privateShell(path, html) {
  if (html !== null && !html.includes("</head>")) throw Error("Missing document head");
  return {
    status: savedAlias(path) ? 404 : 200,
    body: html === null ? null : html.replace("</head>",
      '<meta data-vink-document name="robots" content="noindex, nofollow"></head>'),
  };
}

export function privateDocument(url) {
  return /^\/(?:me|settings|desk|moderation|notifications|ban-viet|toi|thong-bao)(?:\/|$)/.test(url.pathname) ||
    savedAlias(url.pathname) ||
    /^\/tac-pham\/[^/]+\/tham\/[^/]+\/?$/.test(url.pathname) ||
    (url.pathname === "/" && url.searchParams.getAll("mode").includes("following"));
}

// Crawler documents come from App in both the standalone and SSR topologies.
export function spaRoute(path, method, accept) {
  if (/^\/(?:robots\.txt|sitemap(?:-(?:works|profiles|tags|collections|sketches))?\.xml)$/.test(path)) {
    return method === "GET" || method === "HEAD" ? "discovery" : "method";
  }
  if (/^\/api\/v1(?:\/|$)/.test(path) || /^\/health\/(live|ready)$/.test(path)) return "api";
  if (/^\/(api|health|pkg|_v|_h|_z)(?:\/|$)/.test(path) || /\.[^/]+\/?$/.test(path)) return "missing";
  if (method !== "GET" && method !== "HEAD") return "method";
  const acceptsHtml = accept?.split(",").some(range => {
    const [type, ...params] = range.toLowerCase().split(";").map(part => part.trim());
    const quality = params.find(param => /^q\s*=/.test(param));
    return type === "text/html" && (!quality || Number(quality.split("=")[1]) > 0);
  });
  return acceptsHtml ? "document" : "missing";
}

// Standalone and the loopback host share the same credential-free document probe.
// Do not intercept the older private endorsers destination or the saved-profile exception.
export function dynamicDocument(path) {
  if (path === "/sketches") return true;
  return /^\/(?:w|tags|collections|sketches|the|bo-suu-tap)\//.test(path) ||
    /^\/tac-pham\/[^/]+\/*$/.test(path) ||
    /^\/@[^/]+(?:\/(?:followers|following|nguoi-theo-doi|dang-theo-doi))?\/*$/.test(path);
}

function publicPath(path) {
  const parts = path.split('/');
  if (parts[0] !== '') return false;
  if (parts[1]?.startsWith('@')) {
    return validCanonicalHandle(parts[1].slice(1)) &&
      (parts.length === 2 || (parts.length === 3 && ['followers', 'following'].includes(parts[2])));
  }
  if (parts[1] === 'sketches') {
    if (parts.length === 2) return true;
    return parts.length === 4 && UUID_RE.test(parts[2]) && parts[3].length <= 160 &&
      /^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(parts[3]);
  }
  return parts.length === 4 && ['w', 'collections', 'tags'].includes(parts[1]) &&
    UUID_RE.test(parts[2]) && parts[3].length <= 80 && HANDLE_RE.test(parts[3]);
}

export async function publicDocument(request, probe, shell, site, normalizeHost = false) {
  const url = new URL(request.url);
  const fail = () => textError(503, "Document unavailable");
  const headers = new Headers({
    "cache-control": "no-store", "x-content-type-options": "nosniff",
    "x-robots-tag": PRIVATE_ROBOTS, "referrer-policy": "strict-origin-when-cross-origin",
    "content-security-policy": "worker-src 'self'",
  });
  if (!["GET","HEAD"].includes(request.method)) return textError(405, "Read-only document");
  try {
    const facts = await probe();
    const { status } = facts;
    if (status === 301) {
      const target = facts.headers.get("location") || "";
      if (!publicPath(target.split("?")[0]) || /[#\\\r\n]/.test(target) || target === url.pathname + url.search) return fail();
      headers.set("location", normalizeHost ? site + target : target);
      return new Response(null, {status, headers});
    }
    if (![200,403,404,410].includes(status)) return fail();
    const path = facts.headers.get("x-vink-public-path");
    if (path && (!publicPath(path) || path !== url.pathname || status !== 200)) return fail();
    if (normalizeHost && path) {
      headers.set("location", site + path + url.search);
      return new Response(null, {status:301, headers});
    }
    const filtered = path === "/sketches" && url.searchParams.has("tag");
    if (path && !filtered) headers.delete("x-robots-tag");
    const key = facts.headers.get("x-vink-tag-key");
    if (key && url.pathname.startsWith("/tags/") && status === 200) headers.set("x-vink-tag-key", key);
    headers.set("content-type","text/html; charset=utf-8");
    if (request.method === "HEAD") return new Response(null, {status, headers});
    let html = await shell();
    if (!html.includes("</head>")) return fail();
    if (path === "/sketches") {
      html = html.replace(/<title>.*?<\/title>/i, "").replace("</head>",
        '<title>Nét — Vink</title><meta data-vink-document name="description" content="Chuyện văn chương do Vink biên tập">' +
        (filtered ? '<meta data-vink-document name="robots" content="noindex">' : '') + '</head>');
    }
    const head = path ?
      '<link data-vink-document rel="canonical" href="' + site + path + '">' +
      '<meta data-vink-document property="og:url" content="' + site + path + '">' :
      '<meta data-vink-document name="robots" content="noindex, nofollow">';
    return new Response(html.replace("</head>", head + "</head>"), {status, headers});
  } catch { return fail(); }
}

export function handler(inventory, originFetch = fetch, assetFetch = fetch) {
  const known = new Set(Object.keys(inventory).filter(p => p.startsWith("/_v/")).map(p => p.split("/")[2]));
  const route = async (request, env, url) => {
    if (request.headers.has("X-Vink-Edge-Hop") || url.origin === origin) {
      return textError(508, "Origin routing loop");
    }
    const normalizeHost = url.hostname === "www.vink.forum" || (url.hostname === publicHost && url.protocol === "http:");
    // Scheme/host normalization is for document reads. Never replay a write or an API
    // request on another authority. The canonical API continues through the normal proxy.
    if (normalizeHost && !["GET", "HEAD"].includes(request.method)) return textError(405, "Read-only host");
    if (normalizeHost && /^\/api(?:\/|$)/.test(url.pathname)) return textError(404, "Use the canonical API host");
    if ((normalizeHost || url.hostname === publicHost) && dynamicDocument(url.pathname)) {
      if (!["GET","HEAD"].includes(request.method)) return textError(405, "Read-only document");
      if (Object.hasOwn(inventory, "/") || normalizeHost) {
        const ip = request.headers.get("CF-Connecting-IP");
        if (!env.ORIGIN_KEY || !ip) return textError(503, "Origin ingress unavailable");
        const probe = () => originFetch(new Request(origin + url.pathname + url.search, {
          method:"HEAD", redirect:"manual", headers:{
            "X-Vink-Edge-Hop":"1", "X-Vink-Origin-Key":env.ORIGIN_KEY, "X-Vink-Client-IP":ip, "X-Vink-Document":"1"
          }
        }), {cache:"no-store"});
        const shell = async () => {
          const page = await env.ASSETS.fetch(new Request("https://" + publicHost + "/"));
          if (page.status !== 200 || !page.headers.get("content-type")?.startsWith("text/html")) throw Error();
          return page.text();
        };
        return publicDocument(request, probe, shell, "https://" + publicHost, normalizeHost);
      }
    }
    if (url.hostname === "www.vink.forum" || (url.hostname === publicHost && url.protocol === "http:")) {
      const canonical = ["GET", "HEAD"].includes(request.method) ? staticRedirect(url) : null;
      const status = !canonical && url.protocol === "http:" ? 308 : 301;
      const target = canonical ? new URL(canonical, `https://${publicHost}`) : new URL(url.href);
      target.protocol = "https:";
      target.host = publicHost;
      const headers = { location: target.href, "x-content-type-options": "nosniff" };
      if (canonical || privateDocument(url)) {
        headers["cache-control"] = "no-store";
        headers["x-robots-tag"] = PRIVATE_ROBOTS;
      }
      return new Response(null, { status, headers });
    }
    const preview = url.hostname !== publicHost;
    const serviceWorker = url.pathname === serviceWorkerPath;
    if (serviceWorker || url.pathname.startsWith(serviceWorkerPath + "/")) {
      if (!serviceWorker || url.origin !== `https://${publicHost}` || !Object.hasOwn(inventory, serviceWorkerPath)) {
        return textError(404, "Asset not found");
      }
    }
    if (serviceWorker || assetSpace.test(url.pathname)) {
      if (!["GET", "HEAD"].includes(request.method)) return textError(405, "Read-only assets");
      const entry = Object.hasOwn(inventory, url.pathname) && inventory[url.pathname];
      if (!entry) {
        const match = /^\/_v\/([a-f0-9]{40})\/pkg\/([a-zA-Z0-9._/-]+)$/.exec(url.pathname);
        // During Pages propagation an older edge may see HTML from the newer origin.
        // The pre-staged release alias serves inventory bytes only, never production SSR.
        if (preview || !match || known.has(match[1])) return textError(404, "Asset not found");
        try {
          const pinned = new URL(url.pathname, `https://r-${match[1].slice(0, 26)}.vink-production.pages.dev`);
          const headers = new Headers();
          if (request.headers.has("If-None-Match")) headers.set("If-None-Match", request.headers.get("If-None-Match"));
          const found = await assetFetch(new Request(pinned, { method: request.method, headers, redirect: "manual" }));
          if (found.status === 404) return textError(404, "Asset not found");
          if (![200, 304].includes(found.status) || found.headers.get("X-Vink-Asset-Revision") !== match[1]) {
            return textError(502, "Release storage unavailable");
          }
          const result = new Response(found.body, found);
          result.headers.delete("X-Robots-Tag");
          result.headers.delete("Set-Cookie");
          result.headers.set("X-Vink-Asset-Route", "fallback/r26");
          return result;
        } catch { return textError(502, "Release storage unavailable"); }
      }
      try {
        // Pages receives neither credentials nor actor-specific headers.
        const target = new URL(request.url);
        target.search = "";
        if (entry.path) target.pathname = entry.path;
        // A verified Brotli q11 variant replaces zone compression for clients that accept br.
        const brotli = Boolean(entry.br) && acceptsBrotli(request.headers.get("accept-encoding"));
        if (brotli) target.pathname = `/_z/${entry.sha256}.br`;
        const response = await env.ASSETS.fetch(new Request(target, { method: request.method }));
        if (response.status !== 200 || response.headers.get("content-type")?.includes("text/html")) {
          return textError(502, "Published asset unavailable");
        }
        const encoded = encodable.has(entry.type);
        const tag = '"' + entry.sha256 + '"';
        const headers = new Headers({ "Content-Type": entry.type, ETag: brotli ? "W/" + tag : tag,
          "Cache-Control": serviceWorker ? "no-cache, no-transform"
            : entry.path ? "no-cache" + (brotli ? ", no-transform" : "")
            : "public, max-age=31536000, immutable" + (encoded && !brotli ? "" : ", no-transform"),
          "X-Vink-Asset-Revision": serviceWorker ? entry.revision : (entry.path || url.pathname).split("/")[2],
          "X-Vink-Asset-Route": "inventory/r26",
          "X-Content-Type-Options": "nosniff" });
        if (serviceWorker) {
          headers.set("CDN-Cache-Control", "no-store");
          headers.set("Service-Worker-Allowed", "/");
          headers.set("Content-Security-Policy", "default-src 'none'");
        }
        if (encoded) headers.set("Vary", "Accept-Encoding");
        if (preview) headers.set("X-Robots-Tag", "noindex, nofollow");
        // A compressed edge response carries W/"sha256"; If-None-Match uses weak comparison.
        const conditions = (request.headers.get("if-none-match") || "").split(",").map(x => x.trim().replace(/^W\//, ""));
        const unchanged = conditions.includes("*") || conditions.includes(tag);
        if (unchanged || request.method === "HEAD") await response.body?.cancel();
        if (brotli && !unchanged) headers.set("Content-Encoding", "br");
        // "manual": the body already is the Brotli stream, so the runtime must not encode it again.
        return new Response(unchanged || request.method === "HEAD" ? null : response.body, {
          status: unchanged ? 304 : 200, headers, ...(brotli && { encodeBody: "manual" }),
        });
      } catch { return textError(502, "Asset storage unavailable"); }
    }
    // Provider and preview URLs may qualify public bytes, never read production sessions.
    if (preview) return textError(404, "Use the canonical site");
    if (["GET", "HEAD"].includes(request.method)) {
      const redirect = staticRedirect(url);
      if (redirect) {
        return new Response(null, {
          status: 301,
          headers: {
            location: redirect,
            "cache-control": "no-store",
            "x-robots-tag": PRIVATE_ROBOTS,
            "x-content-type-options": "nosniff",
          },
        });
      }
    }
    // Only the standalone packager emits a root document in the inventory.
    if (Object.hasOwn(inventory, "/")) {
      const route = spaRoute(url.pathname, request.method, request.headers.get("accept"));
      if (route === "method") return textError(405, "Read-only document");
      if (route === "missing") return textError(404, "Not found");
      if (route === "document") {
        try {
          const page = await env.ASSETS.fetch(new Request(new URL("/", url), { method: request.method }));
          if (page.status !== 200 || !page.headers.get("content-type")?.startsWith("text/html")) {
            return textError(502, "Published document unavailable");
          }
          const head = request.method === "HEAD";
          const privatePage = privateDocument(url);
          const {status, body} = privatePage
            ? privateShell(url.pathname, head ? null : await page.text())
            : {status: 200, body: head ? null : page.body};
          return new Response(body, { status, headers: {
            "content-type": "text/html; charset=utf-8", "cache-control": "no-store",
            "content-security-policy": "worker-src 'self'",
            ...(privatePage && { "x-robots-tag": PRIVATE_ROBOTS }),
            "x-content-type-options": "nosniff", "referrer-policy": "strict-origin-when-cross-origin",
          } });
        } catch { return textError(502, "Document storage unavailable"); }
      }
    }
    if (!env.ORIGIN_KEY || !request.headers.get("CF-Connecting-IP")) return textError(503, "Origin ingress unavailable");
    const headers = new Headers(request.headers);
    for (const name of [...headers.keys()]) {
      if (
        !productScopes.has(name.toLowerCase()) &&
        /^(host$|forwarded$|x-forwarded-|x-real-ip$|x-vink-|cf-)/i.test(name)
      ) {
        headers.delete(name);
      }
    }
    headers.set("X-Vink-Edge-Hop", "1");
    headers.set("X-Vink-Origin-Key", env.ORIGIN_KEY);
    headers.set("X-Vink-Client-IP", request.headers.get("CF-Connecting-IP"));
    const target = new URL(origin);
    target.pathname = url.pathname;
    target.search = url.search;
    try {
      const upstream = await originFetch(new Request(target, { method: request.method,
        body: request.body, duplex: "half", headers, redirect: "manual" }), { cache: "no-store" });
      const result = new Response(upstream.body, upstream);
      if (privateDocument(url)) result.headers.set("x-robots-tag", PRIVATE_ROBOTS);
      // READ-01 endpoints alone may retain an App-supplied private revalidation contract.
      const publicRead = /^\/api\/v1\/works(?:\/[0-9a-f-]+\/(?:reader|publication))?$/.test(url.pathname);
      if (!publicRead || !["GET", "HEAD"].includes(request.method) || headers.has("cookie") ||
          headers.has("authorization") || result.headers.has("set-cookie") ||
          result.headers.get("cache-control") !== "private, no-cache") {
        result.headers.set("cache-control", "no-store");
      } else {
        // Prevent Pages from re-encoding the response and weakening its body-hash ETag.
        result.headers.set("cache-control", "private, no-cache, no-transform");
      }
      return result;
    } catch { return textError(dynamicDocument(url.pathname) ? 503 : 502, "Origin unavailable"); }
  };
  return async (request, env) => {
    const url = new URL(request.url);
    const response = await route(request, env, url);
    // Ingress and proxy failures can return before the App sets its OAuth headers.
    if (url.pathname === "/api/v1/auth/google" || url.pathname.startsWith("/api/v1/auth/google/")) {
      response.headers.set("cache-control", "no-store");
      response.headers.set("referrer-policy", "no-referrer");
    }
    return response;
  };
}
const serve = handler(releases);
export default { fetch: serve };
