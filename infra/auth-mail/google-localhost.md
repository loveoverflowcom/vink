# Đăng nhập Google thật trên localhost

Dùng máy dev riêng, PostgreSQL thử và hộp thư cục bộ. Để chạy tự động với Google giả,
dùng `cargo xtask verify web --scenario password`. Kết quả local không thay cho nghiệm thu
[staging và production](../../docs/domains/accounts/authentication-operations.md#32-google-cho-product-web).

## Chuẩn bị một lần

1. Trong project Google Auth Platform **dev** riêng, tạo client **Web application** ở chế độ
   Testing. Để trống JavaScript origins, chỉ xin `openid email`. Đăng ký đúng một
   [redirect URI](https://developers.google.com/identity/protocols/oauth2/web-server)
   là `https://localhost:8443/api/v1/auth/google/callback`, không thêm dấu `/` cuối.
2. [Provision và migrate DB local](../../services/postgres/README.md#local-lần-đầu).
   Các lệnh dưới dùng hai URL runtime mặc định từ [mẫu local](../../.env.example).
   Nếu dùng DB thử khác, thay đúng hai URL runtime tương ứng. Không nạp cả `.env`
   vì mẫu có `VINK_DEV_PRINCIPAL` và cả quyền migrate.
3. Cần Caddy 2, Squid và chứng chỉ cho `localhost` được trình duyệt tin cậy.
   Từ gốc repo, tạo thư mục mới ngoài Git. Ví dụ dưới dùng mkcert với CA đã được tin cậy.

```bash
(
  set -eu
  umask 077
  dev="$HOME/.vink-google-local"
  mkdir -m 700 "$dev"
  mkdir -m 700 "$dev/outbox" "$dev/run"
  mkcert -cert-file "$dev/tls.pem" -key-file "$dev/tls.key" localhost
)
```

Đặt hai tệp thường `client.id` và `client.secret` trong thư mục này, mỗi tệp một giá trị dev
với quyền `0600`. Với `local-outbox`, Identity đọc **chuỗi secret**, từ chối JSON triển khai.
Nếu khôi phục từ [Secret Manager](https://docs.cloud.google.com/sdk/gcloud/reference/secrets/versions/access),
nạp tên project kho (`DEV_VAULT`), tên hai secret (`ID_NAME`, `SECRET_NAME`) và phiên bản số
tương ứng (`ID_VERSION`, `SECRET_VERSION`) từ hồ sơ dev riêng vào Bash. Dùng thư mục mới
và ghi trực tiếp ra tệp. Không đưa giá trị vào lịch sử lệnh, log hoặc Git.

```bash
(
  set +x
  set -eu
  umask 077
  cd "$HOME/.vink-google-local"
  [[ $ID_VERSION =~ ^[1-9][0-9]*$ && $SECRET_VERSION =~ ^[1-9][0-9]*$ ]] || exit 1
  for file in client.id client.secret; do
    [[ ! -e $file && ! -L $file ]] || exit 1
  done
  gcloud secrets versions access "${ID_VERSION:?}" --project="${DEV_VAULT:?}" \
    --secret="${ID_NAME:?}" --out-file=client.id
  gcloud secrets versions access "${SECRET_VERSION:?}" --project="$DEV_VAULT" \
    --secret="${SECRET_NAME:?}" --out-file=client.secret
  chmod 600 client.id client.secret
)
```

## Khởi chạy

`cargo xtask dev web` buộc origin HTTP trùng địa chỉ bind. Để dùng HTTPS, build rồi chạy
trực tiếp hai binary, không bật `google-fixture`.

```bash
./tools/local-budget run -- cargo xtask build web --release
./tools/local-budget run -- cargo xtask build identity
```

Chạy mỗi khối dưới trong một terminal riêng từ gốc repo. Chỉ dùng trên máy tin cậy vì
mọi tiến trình local đều có thể kết nối cổng loopback.

**1. Proxy CONNECT riêng cho Google.** Dùng lại [ACL](google-squid.conf.example) chỉ cho
`oauth2.googleapis.com:443` và `www.googleapis.com:443`.

```bash
dev="$HOME/.vink-google-local"
sed -e 's/PRIVATE_LISTENER_IP:3128/127.0.0.1:13128/' -e 's|IDENTITY_PEER_CIDR|127.0.0.1/32|' \
  infra/auth-mail/google-squid.conf.example > "$dev/run/squid.conf"
printf '\npid_filename %s\ncache_log /dev/null\n' "$dev/run/squid.pid" >> "$dev/run/squid.conf"
squid -N -f "$dev/run/squid.conf"
```

**2. Identity.** Chỉ tiến trình này nhận cấu hình OAuth và ghi mã email vào `outbox`.

```bash
env -i HOME="$HOME" PATH="$PATH" bash -eu <<'IDENTITY'
dev="$HOME/.vink-google-local"
export VINK_PROFILE=local RUST_LOG=off
export VINK_IDENTITY_SOCKET="$dev/run/id.sock" VINK_IDENTITY_CALLER_UID="$(id -u)"
export VINK_IDENTITY_DATABASE_URL="$(sed -n 's/^VINK_IDENTITY_DATABASE_URL=//p' .env.example)"
export VINK_IDENTITY_AUTHORITY=native VINK_IDENTITY_MAIL_TRANSPORT=local-outbox
export VINK_IDENTITY_LOCAL_OUTBOX="$dev/outbox"
VINK_IDENTITY_GOOGLE_CLIENT_ID="$(cat "$dev/client.id")"
export VINK_IDENTITY_GOOGLE_CLIENT_ID
export VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE="$dev/client.secret"
export VINK_IDENTITY_GOOGLE_REDIRECT_URI=https://localhost:8443/api/v1/auth/google/callback
export VINK_IDENTITY_GOOGLE_PROXY=http://127.0.0.1:13128
exec target/debug/vink-identity serve
IDENTITY
```

**3. App.** Giữ cổng HTTP nội bộ, dùng origin HTTPS cho trình duyệt.

```bash
env -i HOME="$HOME" PATH="$PATH" bash -eu <<'APP'
export VINK_PROFILE=local RUST_LOG=off
export VINK_IDENTITY_SOCKET="$HOME/.vink-google-local/run/id.sock" VINK_IDENTITY_SERVER_UID="$(id -u)"
export DATABASE_URL="$(sed -n 's/^DATABASE_URL=//p' .env.example)"
export VINK_BIND=127.0.0.1:18443 VINK_SITE_ROOT="$PWD/target/site"
export VINK_PUBLIC_ORIGIN=https://localhost:8443
export VINK_AUTH_SIGN_IN=enabled VINK_AUTH_GOOGLE=enabled
exec target/release/vink-app serve
APP
```

**4. HTTPS.** [Caddy](google-localhost.Caddyfile) chỉ nghe loopback và tắt log để giữ kín callback.

```bash
caddy run --adapter caddyfile --config infra/auth-mail/google-localhost.Caddyfile
```

## Kiểm tra

- Mở `https://localhost:8443/me` bằng đúng hồ sơ trình duyệt có phiên Google. Hồ sơ mới hoặc
  ẩn danh có kho cookie riêng nên Google có thể hỏi lại mật khẩu. Không chia sẻ URL callback,
  mã email hay cookie.
- Thử hủy rồi đăng nhập lại. Với email Vink đã có nhưng chưa liên kết, lấy mã trong
  `outbox` và kiểm đúng tài khoản cũ. Với tài khoản mới, đặt bút danh và lưu một bản nháp.
  Chờ báo đã lưu, đăng xuất, vào lại, khởi động lại App và Identity rồi kiểm bút danh và bản nháp.
- Dừng riêng Squid bằng Ctrl+C. Nút Google có thể vẫn hiện. Kiểm lượt Google mới không cấp
  phiên và cả mật khẩu lẫn mã email vẫn đăng nhập được. Dừng các tiến trình còn lại khi xong.
