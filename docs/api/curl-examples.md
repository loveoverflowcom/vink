# Kịch bản gọi API Vink bằng `curl` trên stack scratch

Tài liệu này mô tả 8 hành trình caller chạy trực tiếp bằng `curl` và `cargo xtask` trên môi trường **loopback + scratch DB** mà không cần trình duyệt, không cài công cụ ngoài (Hurl/Bruno/Postman) và không mở cổng TCP cho dịch vụ RPC nội bộ.

> [!IMPORTANT]
> Chỉ chạy trên loopback và cơ sở dữ liệu scratch. Không dán mật khẩu, cookie phiên, challenge handle hoặc mã OTP vào nhật ký hay bản báo cáo.

## Chuẩn bị stack scratch và biến môi trường

Khởi động API-only (`vink-app serve-api`) cùng `vink-identity` native + local mail outbox và cửa Staff trên loopback:

```bash
# Cách 1 (khuyến nghị): tự tạo và dọn DB scratch tạm thời từ VINK_TEST_DATABASE_URL loopback
export VINK_TEST_DATABASE_URL="postgres://<user>@127.0.0.1:5432/postgres"
cargo xtask dev api --auth identity --staff --scratch --seed

# Cách 2: dùng DB scratch đã provision sẵn (tên DB phải thuộc namespace scratch, vd vink_scratch_*)
# DATABASE_URL / VINK_IDENTITY_DATABASE_URL không phải scratch hoặc ngoài loopback sẽ fail closed.
cargo xtask dev api --auth identity --staff --migrate --seed
```

Ở terminal thứ hai, thiết lập các biến chung (không bật `set -x` để tránh lộ cookie/mật khẩu/OTP ra log):

```bash
export VINK_BASE="${VINK_BASE:-http://127.0.0.1:3000}"
export VINK_STAFF_ORIGIN="${VINK_STAFF_ORIGIN:-http://localhost:3000}"
export VINK_IDENTITY_SOCKET="${VINK_IDENTITY_SOCKET:-target/identity/identity.sock}"
export VINK_IDENTITY_LOCAL_OUTBOX="${VINK_IDENTITY_LOCAL_OUTBOX:-target/identity/outbox}"

# Mật khẩu chỉ dùng cho tài khoản scratch trong phiên hiện tại (10–128 ký tự, không thuộc danh sách phổ biến; O-12@r5).
read -r -s -p "VINK_TEST_PASSWORD (scratch only): " VINK_TEST_PASSWORD; echo

TMP_DIR="$(mktemp -d)"
chmod 700 "$TMP_DIR"
trap 'rm -rf "$TMP_DIR"' EXIT

# Trích giá trị cookie từ file header -D (Vink luôn đặt Secure; HttpOnly trên __Host-*,
# nên trên http://127.0.0.1 cần gửi qua -H "Cookie: ..." thay vì -b cookiejar).
cookie_value() {
  awk -v name="$1" 'BEGIN{IGNORECASE=1} /^set-cookie:/ {
    sub(/^set-cookie:[ \t]*/, "");
    split($0, parts, ";");
    idx = index(parts[1], "=");
    if (idx > 0 && substr(parts[1], 1, idx - 1) == name) {
      val = substr(parts[1], idx + 1);
      sub(/\r$/, "", val);
      print val;
      exit;
    }
  }' "$2"
}

# Helper tạo JSON an toàn từ biến shell (không in mật khẩu/OTP ra stdout).
json_body() {
  python3 -c 'import json, sys; print(json.dumps(dict(zip(sys.argv[1::2], sys.argv[2::2]))))' "$@"
}
```

Khi dùng `--scratch`, lệnh `dev api` ghi một tệp `scratch-operator.env` (`chmod 0600`, chỉ chứa role runtime hạn chế và tự xóa khi dừng) trong `target/dev-runs/<run-id>/` để terminal thứ hai chạy lệnh vận hành như `vink-app admin add` hoặc `vink-app moderator appoint` mà không in credential ra màn hình.

Để kiểm tra trạng thái OTP trong local outbox mà **không lộ mã**:

```bash
cargo xtask api-otp --outbox "$VINK_IDENTITY_LOCAL_OUTBOX" --header-file "$TMP_DIR/challenge.hdr" --wait 10
# Kết quả đã redact: challenge_id=<32-hex> purpose=staff_sign_in expires_at=... otp=<redacted>
```

---

## 1. Guest — đọc công khai và kiểm soát âm đường riêng tư

```bash
# Kiểm tra sẵn sàng dịch vụ
curl -sS "$VINK_BASE/health/ready"

# Danh sách tác phẩm công khai (có tác phẩm mẫu khi chạy kèm --seed)
curl -sS "$VINK_BASE/api/v1/works"

export WORK_ID="33333333-3333-4333-8333-333333333333"
curl -sS "$VINK_BASE/api/v1/works/$WORK_ID/publication"
curl -sS "$VINK_BASE/api/v1/works/$WORK_ID/discussion/public"

# Kiểm soát âm: khách không đọc được bản nháp (401 unauthenticated)
curl -sS -i "$VINK_BASE/api/v1/drafts"

# Kiểm soát âm trên cửa Staff: session trả 200 anonymous; nghiệp vụ trả 401 unauthenticated
curl -sS -H "Origin: $VINK_STAFF_ORIGIN" "$VINK_BASE/api/v1/staff/auth/session"
curl -sS -i -H "Origin: $VINK_STAFF_ORIGIN" "$VINK_BASE/api/v1/staff/moderation/automation"
```

---

## 2. Member — đăng ký/đăng nhập Product, lập principal và đăng xuất

```bash
export MEMBER_EMAIL="thanh.vien@vi-du.vn"
export MEMBER_USER="thanh_vien_curl"

# Bước 1: gửi yêu cầu mã đăng ký (202 + cookie __Host-vink_register)
curl -sS -D "$TMP_DIR/member-reg.hdr" -o "$TMP_DIR/member-reg.json" \
  -X POST "$VINK_BASE/api/v1/auth/password/register/challenges" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -d "$(json_body email "$MEMBER_EMAIL")"
chmod 600 "$TMP_DIR/member-reg.hdr"

# Xem log trạng thái đã redact (không in mã OTP)
cargo xtask api-otp --outbox "$VINK_IDENTITY_LOCAL_OUTBOX" \
  --header-file "$TMP_DIR/member-reg.hdr" --cookie-name __Host-vink_register --wait 10

# Bước 2: đọc OTP vào biến shell (--raw) và hoàn tất đăng ký (200 needs_principal)
REG_COOKIE="$(cookie_value __Host-vink_register "$TMP_DIR/member-reg.hdr")"
REG_OTP="$(cargo xtask api-otp --outbox "$VINK_IDENTITY_LOCAL_OUTBOX" \
  --header-file "$TMP_DIR/member-reg.hdr" --cookie-name __Host-vink_register --wait 10 --raw)"

curl -sS -D "$TMP_DIR/member-auth.hdr" -o "$TMP_DIR/member-auth.json" \
  -X POST "$VINK_BASE/api/v1/auth/password/register" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_register=$REG_COOKIE" \
  -d "$(json_body email "$MEMBER_EMAIL" code "$REG_OTP" password "$VINK_TEST_PASSWORD")"
chmod 600 "$TMP_DIR/member-auth.hdr"
unset REG_COOKIE REG_OTP

MEMBER_SESSION="$(cookie_value __Host-vink_session "$TMP_DIR/member-auth.hdr")"

# Bước 3: lập principal Vink (201 created)
curl -sS -X POST "$VINK_BASE/api/v1/auth/principal" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$MEMBER_SESSION" \
  -d '{"pen_name":"Thành Viên Thử"}' | tee "$TMP_DIR/member-principal.json"

# Đọc phiên và tài khoản hiện hành
curl -sS -H "Cookie: __Host-vink_session=$MEMBER_SESSION" "$VINK_BASE/api/v1/auth/session"
curl -sS -H "Cookie: __Host-vink_session=$MEMBER_SESSION" "$VINK_BASE/api/v1/auth/session/account"

# Đăng xuất phiên hiện tại (204) và kiểm soát âm (401)
curl -sS -i -X DELETE "$VINK_BASE/api/v1/auth/session" \
  -H "Origin: $VINK_BASE" \
  -H "Cookie: __Host-vink_session=$MEMBER_SESSION"
curl -sS -i -H "Cookie: __Host-vink_session=$MEMBER_SESSION" "$VINK_BASE/api/v1/drafts"

# Đăng nhập lại bằng email + mật khẩu (200 active)
curl -sS -D "$TMP_DIR/member-login.hdr" -o "$TMP_DIR/member-login.json" \
  -X POST "$VINK_BASE/api/v1/auth/login" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -d "$(json_body email "$MEMBER_EMAIL" password "$VINK_TEST_PASSWORD")"
chmod 600 "$TMP_DIR/member-login.hdr"
MEMBER_SESSION="$(cookie_value __Host-vink_session "$TMP_DIR/member-login.hdr")"

# Helper khởi tạo nhanh các tài khoản scratch tách vai trò cho các mục 3–7
register_scratch_actor() {
  local email="$1" user="$2" pen_name="$3" tag="$4"
  curl -sS -D "$TMP_DIR/$tag-reg.hdr" -o /dev/null \
    -X POST "$VINK_BASE/api/v1/auth/password/register/challenges" \
    -H "Origin: $VINK_BASE" -H "Content-Type: application/json" \
    -d "$(json_body email "$email")"
  chmod 600 "$TMP_DIR/$tag-reg.hdr"
  local reg_cookie otp session pid
  reg_cookie="$(cookie_value __Host-vink_register "$TMP_DIR/$tag-reg.hdr")"
  otp="$(cargo xtask api-otp --outbox "$VINK_IDENTITY_LOCAL_OUTBOX" \
    --header-file "$TMP_DIR/$tag-reg.hdr" --cookie-name __Host-vink_register --wait 10 --raw)"
  curl -sS -D "$TMP_DIR/$tag-auth.hdr" -o /dev/null \
    -X POST "$VINK_BASE/api/v1/auth/password/register" \
    -H "Origin: $VINK_BASE" -H "Content-Type: application/json" \
    -H "Cookie: __Host-vink_register=$reg_cookie" \
    -d "$(json_body email "$email" code "$otp" username "$user" password "$VINK_TEST_PASSWORD")"
  chmod 600 "$TMP_DIR/$tag-auth.hdr"
  session="$(cookie_value __Host-vink_session "$TMP_DIR/$tag-auth.hdr")"
  curl -sS -X POST "$VINK_BASE/api/v1/auth/principal" \
    -H "Origin: $VINK_BASE" -H "Content-Type: application/json" \
    -H "Cookie: __Host-vink_session=$session" \
    -d "$(json_body pen_name "$pen_name")" > "$TMP_DIR/$tag-principal.json"
  pid="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["principal_id"])' "$TMP_DIR/$tag-principal.json")"
  printf '%s %s\n' "$session" "$pid"
}

export AUTHOR_USER="tac_gia_curl" MOD_USER="kiem_duyet_curl" ADMIN_USER="quan_tri_curl"
read -r AUTHOR_SESSION _ < <(register_scratch_actor "tac.gia@vi-du.vn" "$AUTHOR_USER" "Tác Giả Thử" "author")
read -r MOD_SESSION MOD_PRINCIPAL_ID < <(register_scratch_actor "kiem.duyet@vi-du.vn" "$MOD_USER" "Kiểm Duyệt Thử" "mod")
read -r _ ADMIN_PRINCIPAL_ID < <(register_scratch_actor "quan.tri@vi-du.vn" "$ADMIN_USER" "Quản Trị Thử" "admin")
export RECIPIENT_ID="$MOD_PRINCIPAL_ID"
```

---

## 3. Author — tạo nháp, lưu văn bản CAS, chụp snapshot và xin công khai

Sử dụng `AUTHOR_SESSION` vừa khởi tạo ở cuối mục 2:

```bash
# Tạo bản nháp mới (201)
curl -sS -X POST "$VINK_BASE/api/v1/drafts" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  -d '{"format":"default"}' > "$TMP_DIR/draft.json"

AUTHOR_WORK_ID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["work_id"])' "$TMP_DIR/draft.json")"
DRAFT_VER="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$TMP_DIR/draft.json")"

# Lưu nội dung tiếng Việt có dấu với CAS expected_version (200)
curl -sS -X PUT "$VINK_BASE/api/v1/drafts/$AUTHOR_WORK_ID" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  -d "{\"expected_version\":$DRAFT_VER,\"title\":\"Chiều qua bến cũ\",\"document\":{\"format\":\"default\",\"source\":\"Nắng nghiêng qua mái ngói,\ncon đò neo lặng bên sông.\"}}" \
  > "$TMP_DIR/draft-saved.json"

SAVED_VER="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$TMP_DIR/draft-saved.json")"

# Lấy version metadata hiện tại của thẻ bản nháp
curl -sS -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  "$VINK_BASE/api/v1/drafts/$AUTHOR_WORK_ID/tags" > "$TMP_DIR/draft-tags.json"
META_VER="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$TMP_DIR/draft-tags.json")"

# Chụp snapshot bất biến (201)
SNAP_KEY="$(python3 -c 'import uuid; print(uuid.uuid4())')"
curl -sS -X POST "$VINK_BASE/api/v1/works/$AUTHOR_WORK_ID/snapshots" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  -d "{\"command_key\":\"$SNAP_KEY\",\"expected_draft_version\":$SAVED_VER,\"expected_metadata_version\":$META_VER}" \
  > "$TMP_DIR/snapshot.json"
REV_ID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["revision_id"])' "$TMP_DIR/snapshot.json")"

# Đọc trạng thái xuất bản để lấy generation hiện tại, rồi gửi yêu cầu công khai
curl -sS -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  "$VINK_BASE/api/v1/works/$AUTHOR_WORK_ID/publication/state" > "$TMP_DIR/pub-state.json"
PUB_GEN="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["generation"])' "$TMP_DIR/pub-state.json")"

REQ_KEY="$(python3 -c 'import uuid; print(uuid.uuid4())')"
curl -sS -X POST "$VINK_BASE/api/v1/works/$AUTHOR_WORK_ID/publication/request-public" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  -d "{\"command_key\":\"$REQ_KEY\",\"revision_id\":\"$REV_ID\",\"expected_generation\":$PUB_GEN}"

# Đọc lại trạng thái xuất bản & kết quả duyệt của tác giả
curl -sS -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  "$VINK_BASE/api/v1/works/$AUTHOR_WORK_ID/publication/state"
curl -sS -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  "$VINK_BASE/api/v1/works/$AUTHOR_WORK_ID/publication/review"
```

---

## 4. Staff 2FA + reauth 5 phút — đăng nhập hai yếu tố, tách phiên và thao tác nhạy cảm

Cấp ghế Admin trên DB scratch trước khi đăng nhập Staff (thay `<operator-env>` bằng đường dẫn `scratch-operator.env` in ra lúc khởi động `--scratch`, hoặc dùng `DATABASE_URL` scratch của bạn):

```bash
(set -a; . "<operator-env>"; set +a; target/debug/vink-app admin add "$ADMIN_PRINCIPAL_ID" "local curl scratch")
```

Đăng nhập Staff hai yếu tố (mật khẩu → OTP qua local outbox):

```bash
# Bước 1: mật khẩu trên cửa Staff (202 + cookie __Host-vink_staff_sign_in; chưa cấp phiên)
curl -sS -D "$TMP_DIR/staff-step1.hdr" -o "$TMP_DIR/staff-step1.json" \
  -X POST "$VINK_BASE/api/v1/staff/auth/login" \
  -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Content-Type: application/json" \
  -d "$(json_body email "quan.tri@vi-du.vn" password "$VINK_TEST_PASSWORD")"
chmod 600 "$TMP_DIR/staff-step1.hdr"

# Log trạng thái OTP đã redact
cargo xtask api-otp --outbox "$VINK_IDENTITY_LOCAL_OUTBOX" \
  --header-file "$TMP_DIR/staff-step1.hdr" --cookie-name __Host-vink_staff_sign_in --wait 10

# Bước 2: hoàn tất yếu tố thứ hai (200 active, trả recent_until và __Host-vink_staff_session)
STAFF_CHALLENGE="$(cookie_value __Host-vink_staff_sign_in "$TMP_DIR/staff-step1.hdr")"
STAFF_OTP="$(cargo xtask api-otp --outbox "$VINK_IDENTITY_LOCAL_OUTBOX" \
  --header-file "$TMP_DIR/staff-step1.hdr" --cookie-name __Host-vink_staff_sign_in --wait 10 --raw)"

curl -sS -D "$TMP_DIR/staff-step2.hdr" -o "$TMP_DIR/staff-step2.json" \
  -X POST "$VINK_BASE/api/v1/staff/auth/sign-in/complete" \
  -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_staff_sign_in=$STAFF_CHALLENGE" \
  -d "$(json_body code "$STAFF_OTP")"
chmod 600 "$TMP_DIR/staff-step2.hdr"
unset STAFF_CHALLENGE STAFF_OTP

STAFF_SESSION="$(cookie_value __Host-vink_staff_session "$TMP_DIR/staff-step2.hdr")"

# Đọc phiên Staff và trạng thái tự động kiểm duyệt
curl -sS -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION" \
  "$VINK_BASE/api/v1/staff/auth/session"
curl -sS -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION" \
  "$VINK_BASE/api/v1/staff/moderation/automation" > "$TMP_DIR/automation.json"

# Kiểm soát âm tách bề mặt: cookie Staff không gọi được Product; Origin Product bị từ chối ở Staff
curl -sS -i -H "Cookie: __Host-vink_session=$STAFF_SESSION" "$VINK_BASE/api/v1/drafts"
curl -sS -i -H "Origin: $VINK_BASE" -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION" \
  "$VINK_BASE/api/v1/staff/moderation/automation"

# Để xác thực lại khi nhận reauthentication_required, gọi hàm này đúng một lần.
# Giữ nguyên cookie phiên khi sai mật khẩu hoặc mã.
staff_reauthenticate() {
  local challenge otp next
  curl -fsS -D "$TMP_DIR/reauth.hdr" -o /dev/null \
    -X POST "$VINK_BASE/api/v1/staff/auth/reauthentication" \
    -H "Origin: $VINK_STAFF_ORIGIN" -H "Content-Type: application/json" \
    -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION" \
    -d "$(json_body password "$VINK_TEST_PASSWORD")" || return 1
  challenge="$(cookie_value __Host-vink_staff_sign_in "$TMP_DIR/reauth.hdr")" || return 1
  otp="$(cargo xtask api-otp --outbox "$VINK_IDENTITY_LOCAL_OUTBOX" \
    --header-file "$TMP_DIR/reauth.hdr" --cookie-name __Host-vink_staff_sign_in --wait 10 --raw)" || return 1
  curl -fsS -D "$TMP_DIR/renewed.hdr" -o /dev/null \
    -X POST "$VINK_BASE/api/v1/staff/auth/sign-in/complete" \
    -H "Origin: $VINK_STAFF_ORIGIN" -H "Content-Type: application/json" \
    -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION; __Host-vink_staff_sign_in=$challenge" \
    -d "$(json_body code "$otp")" || return 1
  next="$(cookie_value __Host-vink_staff_session "$TMP_DIR/renewed.hdr")" || return 1
  [ -n "$next" ] || return 1
  STAFF_SESSION="$next"
}

# Kiểm soát reauth 5 phút (SensitiveOperation):
# Sau mốc recent_until (hoặc khi mô phỏng quá hạn trên DB scratch Identity),
# POST /api/v1/staff/moderation/grants trả 403 reauthentication_required,
# còn dừng khẩn cấp (MOD-14) vẫn trả 200 paused (đồng thời chuyển chế độ duyệt tay cho mục 6):
AUTO_VER="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$TMP_DIR/automation.json")"
curl -sS -X POST "$VINK_BASE/api/v1/staff/moderation/automation/mode" \
  -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION" \
  -d "{\"mode\":\"paused\",\"expected_version\":$AUTO_VER,\"reason\":\"kiểm thử dừng khẩn cấp MOD-14\"}"
```

---

## 5. Moderator + revoke — cấp quyền kiểm duyệt Product, đọc hàng chờ và thu hồi quyền

Moderator hành động bằng **phiên Product** (`__Host-vink_session`) sau khi được Admin cấp grant (dùng `$STAFF_SESSION` vừa mở ở mục 4). Moderator chỉ có grant không đăng nhập được cửa Staff.

```bash
# Kiểm soát âm trước khi cấp grant: không được đọc hàng chờ tác phẩm (403 not_authorized)
curl -sS -i -H "Cookie: __Host-vink_session=$MOD_SESSION" \
  "$VINK_BASE/api/v1/moderation/works/queue"

# Admin bổ nhiệm Moderator cho cả Works và Comments trên toàn Vink (cần phiên Staff vừa xác thực trong 5 phút)
curl -fsS -X POST "$VINK_BASE/api/v1/staff/members/$MOD_PRINCIPAL_ID/moderator" \
  -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION" \
  -d '{"reason":"Bổ nhiệm Moderator cho diễn tập scratch"}' \
  > "$TMP_DIR/grant.json"

# Sau khi có grant: Moderator đọc được hàng chờ kiểm duyệt trên Product (200)
curl -sS -H "Cookie: __Host-vink_session=$MOD_SESSION" \
  "$VINK_BASE/api/v1/moderation/works/queue"

# Kiểm soát âm: Moderator chỉ có grant không qua được yếu tố thứ hai của cửa Staff (bước 1 trả 202 chống lộ ghế; bước 2 trả 403 staff_ineligible)
curl -sS -D "$TMP_DIR/mod-staff1.hdr" -o /dev/null \
  -X POST "$VINK_BASE/api/v1/staff/auth/login" \
  -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Content-Type: application/json" \
  -d "$(json_body username "$MOD_USER" password "$VINK_TEST_PASSWORD")"
chmod 600 "$TMP_DIR/mod-staff1.hdr"
MOD_STAFF_CH="$(cookie_value __Host-vink_staff_sign_in "$TMP_DIR/mod-staff1.hdr")"
MOD_STAFF_OTP="$(cargo xtask api-otp --outbox "$VINK_IDENTITY_LOCAL_OUTBOX" \
  --header-file "$TMP_DIR/mod-staff1.hdr" --cookie-name __Host-vink_staff_sign_in --wait 10 --raw)"
curl -sS -i -X POST "$VINK_BASE/api/v1/staff/auth/sign-in/complete" \
  -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_staff_sign_in=$MOD_STAFF_CH" \
  -d "$(json_body code "$MOD_STAFF_OTP")"
unset MOD_STAFF_CH MOD_STAFF_OTP

# Admin thu hồi bổ nhiệm (204)
curl -fsS -i -X DELETE "$VINK_BASE/api/v1/staff/members/$MOD_PRINCIPAL_ID/moderator" \
  -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION" \
  -d '{"reason":"Hoàn tất diễn tập scratch"}'

# Sau khi thu hồi: quyền mất ngay lập tức ở lần gọi kế tiếp (403 not_authorized)
curl -sS -i -H "Cookie: __Host-vink_session=$MOD_SESSION" \
  "$VINK_BASE/api/v1/moderation/works/queue"
```

---

## 6. Works / Comments / Appeals — luồng duyệt tác phẩm, bình luận và phản đối

AI thật mặc định tắt ([cách bật](../domains/moderation/implementation.md#32-openai-omni-moderation)). Vì mục 4 đã chuyển kiểm duyệt sang `paused` (`MOD-14`), yêu cầu công khai mới gửi sẽ lập tức mở ca `human_review` trên hàng chờ mà không cần `vink-worker` (khi muốn thử evaluator mock cục bộ, chạy riêng `cargo xtask dev worker` với `VINK_EVALUATOR=manual`). Lưu ý: quyết định do **Admin** kết luận là chung thẩm (`409 final_decision`), còn quyết định do **Moderator** kết luận thì tác giả có thể nộp phản đối để Admin xem lại.

```bash
# Author tạo và gửi một tác phẩm mới sau khi automation đã paused để mở ca kiểm duyệt tay
curl -sS -X POST "$VINK_BASE/api/v1/drafts" \
  -H "Origin: $VINK_BASE" -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  -d '{"format":"default"}' > "$TMP_DIR/qdraft.json"
QUEUE_WORK_ID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["work_id"])' "$TMP_DIR/qdraft.json")"
Q_VER="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$TMP_DIR/qdraft.json")"
curl -sS -X PUT "$VINK_BASE/api/v1/drafts/$QUEUE_WORK_ID" \
  -H "Origin: $VINK_BASE" -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  -d "{\"expected_version\":$Q_VER,\"title\":\"Sông vắng chiều nay\",\"document\":{\"format\":\"default\",\"source\":\"Một dòng trăng rọi xuống mái thuyền yên ả.\"}}" \
  > "$TMP_DIR/qsaved.json"
Q_VER="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$TMP_DIR/qsaved.json")"
curl -sS -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  "$VINK_BASE/api/v1/drafts/$QUEUE_WORK_ID/tags" > "$TMP_DIR/qtags.json"
Q_META_VER="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$TMP_DIR/qtags.json")"
curl -sS -X POST "$VINK_BASE/api/v1/works/$QUEUE_WORK_ID/snapshots" \
  -H "Origin: $VINK_BASE" -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  -d "{\"command_key\":\"$(python3 -c 'import uuid; print(uuid.uuid4())')\",\"expected_draft_version\":$Q_VER,\"expected_metadata_version\":$Q_META_VER}" \
  > "$TMP_DIR/qsnap.json"
QUEUE_REV_ID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["revision_id"])' "$TMP_DIR/qsnap.json")"
curl -sS -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  "$VINK_BASE/api/v1/works/$QUEUE_WORK_ID/publication/state" > "$TMP_DIR/qstate.json"
Q_GEN="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["generation"])' "$TMP_DIR/qstate.json")"
curl -sS -X POST "$VINK_BASE/api/v1/works/$QUEUE_WORK_ID/publication/request-public" \
  -H "Origin: $VINK_BASE" -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  -d "{\"command_key\":\"$(python3 -c 'import uuid; print(uuid.uuid4())')\",\"revision_id\":\"$QUEUE_REV_ID\",\"expected_generation\":$Q_GEN}" \
  > /dev/null

# Moderator (bổ nhiệm lại trên toàn Vink sau khi thu hồi ở mục 5) đọc hàng chờ để lấy case_id
curl -fsS -X POST "$VINK_BASE/api/v1/staff/members/$MOD_PRINCIPAL_ID/moderator" \
  -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION" \
  -d '{"reason":"Bổ nhiệm Moderator cho diễn tập scratch"}' \
  > "$TMP_DIR/mod-works-grant.json"

curl -sS -H "Cookie: __Host-vink_session=$MOD_SESSION" \
  "$VINK_BASE/api/v1/moderation/works/queue" > "$TMP_DIR/works-queue.json"
CASE_ID="$(python3 -c 'import json,sys; rows=json.load(open(sys.argv[1])); c=next(x for x in rows if x["work_id"]==sys.argv[2]); print(c["id"])' "$TMP_DIR/works-queue.json" "$QUEUE_WORK_ID")"
CASE_VER="$(python3 -c 'import json,sys; rows=json.load(open(sys.argv[1])); c=next(x for x in rows if x["work_id"]==sys.argv[2]); print(c["version"])' "$TMP_DIR/works-queue.json" "$QUEUE_WORK_ID")"

# Moderator nhận ca (claim) và kết luận từ chối (approved hoặc rejected) trên bề mặt Product
curl -sS -X POST "$VINK_BASE/api/v1/moderation/works/cases/$CASE_ID/claim" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$MOD_SESSION" \
  -d "{\"expected_version\":$CASE_VER}" > "$TMP_DIR/case-claimed.json"
CASE_VER="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$TMP_DIR/case-claimed.json")"

curl -sS -X POST "$VINK_BASE/api/v1/moderation/works/cases/$CASE_ID/conclude" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$MOD_SESSION" \
  -d "{\"expected_version\":$CASE_VER,\"verdict\":\"rejected\",\"reason\":\"Cần bổ sung ngữ cảnh trước khi công khai.\"}"

# Tác giả xem kết quả duyệt để lấy decision_version hiện hành và nộp phản đối (appeals)
curl -sS -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  "$VINK_BASE/api/v1/works/$QUEUE_WORK_ID/publication/review" > "$TMP_DIR/review.json"
DECISION_VER="$(python3 -c 'import json,sys; ds=json.load(open(sys.argv[1]))["decisions"]; print(next(d["decision_version"] for d in ds if d["is_current"]))' "$TMP_DIR/review.json")"

curl -sS -X POST "$VINK_BASE/api/v1/works/$QUEUE_WORK_ID/revisions/$QUEUE_REV_ID/appeals" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$AUTHOR_SESSION" \
  -d "{\"expected_decision_version\":$DECISION_VER,\"author_reason\":\"Đoạn trích thuộc bối cảnh hư cấu, xin xem lại.\"}" \
  > "$TMP_DIR/appeal.json"
APPEAL_ID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["appeal"]["id"])' "$TMP_DIR/appeal.json")"

# Admin đọc hàng chờ phản đối và kết luận (uphold | reverse; yêu cầu reauth 5 phút)
curl -sS -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION" \
  "$VINK_BASE/api/v1/staff/moderation/appeals/$APPEAL_ID"
curl -sS -X POST "$VINK_BASE/api/v1/staff/moderation/appeals/$APPEAL_ID/conclude" \
  -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION" \
  -d "{\"expected_decision_version\":$DECISION_VER,\"verdict\":\"reverse\",\"reason\":\"Nội dung hợp lệ sau khi đối chiếu.\"}"

# Bình luận trên tác phẩm công khai (Member gửi → Staff/Moderator duyệt)
COMMENT_KEY="$(python3 -c 'import uuid; print(uuid.uuid4())')"
curl -sS -X POST "$VINK_BASE/api/v1/works/$WORK_ID/discussion/comments" \
  -H "Origin: $VINK_BASE" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_session=$MEMBER_SESSION" \
  -d "{\"target_id\":null,\"body_format\":\"plain\",\"body\":\"Câu mở đầu đọc rất lắng.\",\"command_key\":\"$COMMENT_KEY\"}" \
  > "$TMP_DIR/comment.json"
COMMENT_ID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["comment_id"])' "$TMP_DIR/comment.json")"

curl -sS -X POST "$VINK_BASE/api/v1/staff/moderation/comments/$COMMENT_ID/decisions" \
  -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Content-Type: application/json" \
  -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION" \
  -d '{"expected_version":1,"action":"approve","reason":null}'

# Đăng xuất riêng phiên Staff (204); phiên Product cùng tài khoản không bị ảnh hưởng
curl -sS -i -X DELETE "$VINK_BASE/api/v1/staff/auth/session" \
  -H "Origin: $VINK_STAFF_ORIGIN" \
  -H "Cookie: __Host-vink_staff_session=$STAFF_SESSION"
```

---

## 7. Private RPC — Unix socket + xác thực peer-UID (không mở TCP)

`vink-identity` và `vink-notifications` chỉ lắng nghe trên Unix domain socket và xác thực người gọi theo OS peer UID (`SO_PEERCRED` / `getpeereid`); các header giả mạo như `X-User-Id` hay `Authorization` không cấp quyền.

```bash
# Identity RPC qua Unix socket (chạy cùng UID với VINK_IDENTITY_CALLER_UID)
curl -sS --unix-socket "$VINK_IDENTITY_SOCKET" http://identity/health/ready
curl -sS --unix-socket "$VINK_IDENTITY_SOCKET" http://identity/identity/v1/capabilities

# Kiểm soát âm: credential sai trả 200 rejected; header giả mạo không đổi kết quả
curl -sS --unix-socket "$VINK_IDENTITY_SOCKET" \
  -X POST http://identity/identity/v1/verify-credential \
  -H "Content-Type: application/json" \
  -H "X-User-Id: 11111111-1111-4111-8111-111111111111" \
  -d '{"credential":"invalid-scratch-probe"}'

# Notifications RPC (khi chạy vink-notifications serve với hai socket riêng ingest/inbox):
# export VINK_NOTIFICATIONS_INGEST_SOCKET="target/notifications/ingest.sock"
# export VINK_NOTIFICATIONS_INBOX_SOCKET="target/notifications/inbox.sock"
curl -sS --unix-socket "$VINK_NOTIFICATIONS_INGEST_SOCKET" http://notifications/health/ready
curl -sS --unix-socket "$VINK_NOTIFICATIONS_INGEST_SOCKET" \
  -X POST http://notifications/v1/ingest \
  -H "Content-Type: application/json" \
  -d '{"events":[]}'
curl -sS --unix-socket "$VINK_NOTIFICATIONS_INBOX_SOCKET" \
  "http://notifications/v1/inboxes/$RECIPIENT_ID/count"

# Kiểm soát âm phân tách phạm vi: gọi route inbox trên ingest socket trả 404;
# tiến trình khác UID cấu hình bị từ chối với 401 caller_unauthenticated.
curl -sS -i --unix-socket "$VINK_NOTIFICATIONS_INGEST_SOCKET" \
  "http://notifications/v1/inboxes/$RECIPIENT_ID/count"
```

---

## 8. Bật, đăng nhập và tắt xác thực hai bước

**Tự tạo và dọn stack.** Từ gốc repo với `VINK_TEST_DATABASE_URL` trỏ tới PostgreSQL
loopback riêng, có quyền tạo role và DB scratch, chạy lệnh sau. Cần Python 3, curl và psql.

```bash
python3.13 ./tools/local-budget run --low-disk -- cargo xtask verify api live --scenario two-factor
```

**Thử tay.** Trên cặp binary scratch riêng đã cấu hình khóa Identity theo
[hướng dẫn vận hành](../domains/accounts/authentication-operations.md), bật
`VINK_AUTH_TWO_FACTOR=enabled` và đăng nhập bằng mật khẩu trên App scratch.
Đặt `VINK_BASE=http://127.0.0.1:<cổng App>` trong môi trường. Dùng một tài khoản thử
đã có bút danh và chưa bật TOTP. Chạy từ gốc repo, nhập email và mật khẩu tại terminal riêng.
Mọi lệnh HTTP dưới đây gọi [hàm http](../../xtask/src/identity/two_factor.py)
qua `curl -q --noproxy '*' -si --max-time 12 -K -`. Hàm truyền Origin, cookie và JSON
qua stdin, giữ header và dữ liệu trong bộ nhớ. Không dùng trace. Không ghi lại khóa hay mã.

```bash
python3.13 -B - <<'PY'
import getpass, os, re
from xtask.src.identity import two_factor as t
t.origin = os.environ["VINK_BASE"]
if not re.fullmatch(r"http://127[.]0[.]0[.]1:[0-9]+", t.origin):
    raise SystemExit("Chỉ dùng loopback")
mail = getpass.getpass("Email scratch: ")
password = getpass.getpass("Mật khẩu scratch: ")
jar = {}
account = dict(email=mail, password=password)
t.http(jar, t.AUTH + "/login", 200, account)
status = t.http(jar, t.FACTOR, 200, method="GET")
t.require(status["enabled_at"] is None and status["setup_available"], "Cần tài khoản chưa bật")
key = t.http(jar, t.FACTOR + "/setup", 200, dict(password=password))["key"]
codes = t.http(jar, t.FACTOR + "/setup/confirm", 200, dict(code=t.totp(key)))["recovery_codes"]
t.require(len(set(codes)) == 10, "Thiếu mã")
t.http(jar, t.AUTH + "/session", 204, method="DELETE")
t.pending(jar, t.http(jar, t.AUTH + "/login", 202, account))
t.complete(jar, t.backup(codes[0]))
t.http(jar, t.FACTOR + "/disable", 204, dict(password=password, factor=t.backup(codes[1])))
t.require(t.http(jar, t.FACTOR, 200, method="GET")["enabled_at"] is None, "Chưa tắt")
t.http(jar, t.AUTH + "/session", 204, method="DELETE")
print("PASS curl setup → logout → login → recovery code → disable")
PY
```

Kỳ vọng 200 lúc bật, 202 khi mật khẩu đúng, 200 sau mã dự phòng, 204 khi tắt.
Nếu gián đoạn, hủy tài khoản và DB scratch theo vòng đời của stack.

---

## 9. Khôi phục xác thực hai bước trên scratch

Dùng `curl` qua stdin theo [kịch bản hai binary](../../xtask/src/identity/two_factor.py)
để giữ bí mật khỏi argv. Đặt `VINK_TEST_DATABASE_URL` trỏ tới cluster thử riêng rồi chạy
`python3.13 ./tools/local-budget run --low-disk -- cargo xtask verify api live --scenario two-factor`.

Sau đăng nhập bước một, dùng cùng lọ cookie và Origin Product với gốc
`/api/v1/auth/two-factor/recovery`. Chỉ kịch bản tự động được dời mốc trong DB scratch.

| Thao tác | Body JSON | Kết quả |
| --- | --- | --- |
| POST `/challenges` | Trống | 202, nhận cookie mã email |
| POST `/requests` | `{"code":"123456"}` | 200, trả mốc sẵn sàng và hết hạn |
| GET gốc | Trống | 200, `active` hoặc `absent`, dùng phiên hoặc lượt chờ |
| POST `/cancel` | `{}` khi có phiên, hoặc `{"cancel_key":"<fragment>"}` | 204, không hủy bằng GET |
| POST `/complete` | `{"code":"123456"}` sau bước một mới và mã mới | 204, đăng nhập lại |

## Đối chiếu nhanh với kiểm chứng tự động

- Xem kế hoạch kiểm API không chạm DB/WASM/Chrome: `cargo xtask verify api --plan` (hoặc `--plan --json`)
- Chạy hợp đồng thuần (provider + consumer): `cargo xtask verify api contract [--domain <d>]`
- Chạy kiểm PostgreSQL theo miền: `cargo xtask verify api pg --domain <d>`
- Chạy kiểm live hai/nhiều binary trên scratch DB: `cargo xtask verify api live --scenario <staff-session|password-cutover|google-sign-in|two-factor|identity-rpc|notifications-gateway|notifications-web-push|all>`

Tham khảo thêm: [Quy trình kiểm chứng theo phạm vi](../engineering/scoped-workflows.md) · [Thiết kế và kiểm chứng API](../engineering/api-engineering.md) · [Tra cứu API](README.md)
