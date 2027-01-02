# Hướng dẫn kỹ thuật Protobuf (dịch vụ & Web)

Tài liệu thực hành cho quy trình định nghĩa `.proto`, sinh mã tự động, chạy các rào kiểm tra tĩnh và di chuyển từng thao tác API sang Protobuf theo [ADR hợp đồng API Protobuf](../architecture/protobuf-api-contracts.md).

---

## 1. Lệnh chạy hằng ngày

Trên macOS phát triển, mọi lệnh `cargo` / `xtask` nặng cần đi qua launcher ngân sách tài nguyên ([local-resource-budget.md](local-resource-budget.md)):

```bash
# 1. Sinh lại mã Rust từ .proto + metadata từ catalog.toml
/opt/homebrew/bin/python3 ./tools/local-budget run -- cargo xtask proto generate

# 2. Kiểm tra đầy đủ (idempotency, lint schema, breaking change, đồng bộ Web vs App)
/opt/homebrew/bin/python3 ./tools/local-budget run -- cargo xtask proto check

# 3. Chạy riêng lint hoặc kiểm tra breaking với wire-baseline.json
/opt/homebrew/bin/python3 ./tools/local-budget run -- cargo xtask proto lint
/opt/homebrew/bin/python3 ./tools/local-budget run -- cargo xtask proto breaking

# 4. Cập nhật wire-baseline.json khi chủ đích chốt một additive change mới
/opt/homebrew/bin/python3 ./tools/local-budget run -- cargo xtask proto snapshot-baseline

# 5. Sinh lại 5 trang docs/api/*.md (gồm protobuf-inventory.md)
/opt/homebrew/bin/python3 ./tools/local-budget run -- cargo xtask api-reference

# 6. Chạy kiểm tra tĩnh toàn bộ API & repository
/opt/homebrew/bin/python3 ./tools/local-budget run -- cargo xtask verify static api
/opt/homebrew/bin/python3 ./tools/local-budget run -- cargo xtask verify static docs
/opt/homebrew/bin/python3 ./tools/local-budget run -- cargo xtask verify static repo
```

---

## 2. Cấu trúc sở hữu và các guard tự động

| Thành phần | Đường dẫn | Vai trò |
| --- | --- | --- |
| Danh mục thao tác | [catalog.toml](../../services/vink-app/contracts/http/v1/catalog.toml) | Khai báo từng `operation_id`, `migration_pr`, `wire_status`, `proto_schema`, `proto_request`, `proto_response`, `proto_error`, `proto_fixtures`, `max_request_bytes`, `cacheable`. |
| Allowlist 207 op nền | [protobuf-baseline-allowlist.toml](../../services/vink-app/contracts/http/v1/protobuf-baseline-allowlist.toml) | Khoá danh sách thao tác được phép tạm mang `pending_migration` trong PR 01–06. Thao tác mới không có trong file này **bắt buộc** khai báo đầy đủ schema Protobuf hoặc lý do non-business hợp lệ. |
| Baseline wire tags | [wire-baseline.json](../../services/vink-app/contracts/http/v1/proto/wire-baseline.json) (+ bản riêng ở `vink-identity`, `vink-notifications`) | Ảnh chụp descriptor độc lập theo từng provider để `xtask proto breaking` chặn xoá trường chưa `reserved`, đổi tag, đổi kiểu không tương thích, hoặc tái sử dụng số/tên đã bỏ. |
| Mã sinh Provider & RPC | `services/{vink-app,vink-identity,vink-notifications}/src/**/proto/generated/` | Target scoped cho App Web (`app`, `web`), Identity (`identity`, `app-identity`) và Notifications (`notifications`, `app-relay`, `app-inbox`). Tuyệt đối không sửa tay. |
| Guard đồ thị & biên Web | `xtask/src/web_boundary.rs` & `xtask/src/protobuf.rs` | Cấm `vink-web` / `vink-admin-web` kéo trực tiếp `vink-app`, `vink-identity`, `vink-notifications` hoặc compiler (`protox`, `prost-build`, `tonic`); cô lập `app-relay` vs `app-inbox`. |

---

## 3. Quy trình thêm hoặc di chuyển một thao tác sang Protobuf

1. **Khai báo `.proto`:** Thêm message/enum vào thư mục schema của đúng chủ sở hữu (`services/vink-app/contracts/http/v1/proto/...`, `services/vink-identity/contracts/rpc/v1/proto/...`, hoặc `services/vink-notifications/contracts/rpc/v1/proto/...`). Tuân thủ:
   - Dùng `optional` cho trường đầu vào bắt buộc ở tầng nghiệp vụ và các trường tuỳ chọn (`count`, `cursor`) để phân biệt “thiếu trường” với giá trị mặc định.
   - Dùng `oneof` cho tagged union và `reserved <tag>; reserved "<name>";` khi bỏ trường.
   - Đặt `max_request_bytes` và `cacheable` chính xác trong [catalog.toml](../../services/vink-app/contracts/http/v1/catalog.toml).
   - Body là byte thô (tệp ảnh) thì khai báo `raw_request_types` và bỏ `proto_request`. Hai trường loại trừ nhau, `xtask` kiểm điều này. Không đặt tệp lớn vào trường `bytes`.
   - Phản hồi là byte thô thì khai báo `raw_response_types` và bỏ `proto_response`. Operation này phải `cacheable = false`. Lỗi vẫn dùng `proto_error`.
2. **Cập nhật `catalog.toml` & sinh mã:** Chuyển `wire_status = "protobuf_dual"` (hoặc `"protobuf_default"` ở bước phù hợp), điền `proto_schema`, `proto_request` (nếu có body), `proto_response`, `proto_error`, `proto_fixtures`, rồi chạy `cargo xtask proto generate && cargo xtask proto snapshot-baseline && cargo xtask proto check`.
3. **Cài đặt phía Provider (`vink-app` / `vink-identity` / `vink-notifications`):**
   - Với GET/HEAD có cache: dùng `http::conditional::respond_negotiated(...)` cùng cặp converter JSON/Protobuf (đặt hậu tố `ETag` theo từng codec và trả `Vary: Accept`; kiểm quyền đọc **trước** `If-None-Match`).
   - Với POST/PUT/PATCH hoặc Private RPC Unix socket: giải mã theo `Content-Type` và thương lượng `Accept`, kiểm giới hạn byte và trả `415`/`406`/`413`/`422`/`400` chuẩn qua `ErrorEnvelope`.
4. **Cài đặt phía Consumer (`vink-web` hoặc client RPC trong `vink-app`):**
   - HTTP Web dùng `crate::contract::wire::*`; RPC nội bộ mặc định `protobuf` trên Unix socket (`VINK_IDENTITY_RPC_CODEC=protobuf|json`, `VINK_NOTIFICATIONS_RPC_CODEC=protobuf|json`) và luôn kiểm peer UID (`SO_PEERCRED`) trước khi gửi thông tin xác thực hay payload.
   - Bảo đảm không tự ý fallback im lặng khi ghi/commit không rõ trạng thái — giữ nguyên `operation_id` / `event_id` + `payload_digest` / `command_key` để đối soát idempotent.
5. **Bổ sung fixture `.pb`, ca hồi quy và test:**
   - Sinh golden fixture `.pb` tương ứng với JSON fixture tại thư mục `fixtures/*.pb` của đúng provider và liệt kê đầy đủ trong `proto_fixtures` của `catalog.toml`.
   - Viết test song song phía provider (contract + `proptest` decoder + PostgreSQL integration) và phía consumer.
   - Chạy `cargo xtask api-reference` và `cargo xtask verify static api`.

---

## 4. Ma trận tương thích & công tắc rollback trước khi gửi

Trong thời gian rollout hai codec song song, caller chọn codec trước khi gửi. Product Auth
và preflight `GET /api/v1/auth/session` dùng JSON mặc định trong lúc nghiệm thu #892. Đặt
`<meta name="vink-api-codec" content="protobuf">` trước script bootstrap trong tài liệu để chọn
Protobuf cho cả hai. Đặt `content="json"` trước khi quay lại provider JSON-only.
`vink-web-auth` quản lý deadline, cookie cùng origin và phiên. Binding Product do `vink-web` sử dụng.

| Client | Server | Hành vi kỳ vọng |
| --- | --- | --- |
| JSON cũ | Dual mới | Không gửi `Accept: application/protobuf` → Server trả `200 application/json` + `Vary: Accept` như cũ. |
| Protobuf mới | Dual mới | Gửi `Accept: application/protobuf` (hoặc ưu tiên cao hơn JSON) → Server trả `200 application/protobuf` + `ETag`/`Vary: Accept` riêng theo media type. |
| Protobuf mới | JSON cũ (rolling deploy) | Server HTTP/RPC trả `200 application/json` hoặc từ chối body `application/protobuf` fail-closed nếu endpoint chỉ hiểu JSON → Client đọc đúng `Content-Type` phản hồi, dùng công tắc rollback sang `json` trước khi gửi khi nâng cấp chéo bản, tuyệt đối không diễn giải sai byte lỗi. |
| Bị lỗi / cần rollback tức thời | Dual mới | Web đặt `<meta name="vink-api-codec" content="json">`; Private RPC đặt `VINK_IDENTITY_RPC_CODEC=json` hoặc `VINK_NOTIFICATIONS_RPC_CODEC=json` mà không cần biên dịch lại binary. |

---

## 5. Vòng đời alias Product

| Alias POST | Caller đã đối chiếu | Owner và đường chuẩn |
| --- | --- | --- |
| `/api/v1/auth/password/login` | Web `2f5cacfc` và `a9d6a4f9`. [#824](https://github.com/loveoverflowcom/vink/issues/824) theo dõi HTML, asset giữ lại và tab đã mở. | Product Auth và Web/Edge · `/api/v1/auth/login` |
| `/api/v1/auth/register` | Script [scratch sessions](../../infra/cloudflare/production/scratch-sessions.mjs) và lane App/Identity. Hai revision Web nêu trên gửi `/api/v1/auth/password/register`. | Product Auth và Web/Edge · `/api/v1/auth/password/register` |
| `/api/v1/works/{work_id}/publication/submit` | Các ca PostgreSQL [Publication](../../services/vink-app/tests/postgres/publication.rs) và [Author Delete](../../services/vink-app/tests/postgres/author_delete.rs). Hai revision Web nêu trên gửi `/publication/request-public`. | Product Publication và Web/Edge · `/api/v1/works/{work_id}/publication/request-public` |

Web/Edge đối chiếu receipt của các revision đang phục vụ và predecessor được phép quay lại, cùng
đường dẫn của từng bundle. Cửa sổ giữ alias tính từ lần cuối HTML hoặc asset cũ còn được cấp và
bao gồm HTTP cache, alias asset và tab đã nạp WASM. Owner chốt cửa sổ theo từng receipt. Chỉ xét
gỡ sau khi các caller đã biết chuyển sang đường chuẩn, các artifact còn hỗ trợ hết phụ thuộc
vào URL cũ và số đếm POST theo path mẫu đã ẩn danh xác nhận hết lượt gọi cũ trong cửa sổ
quan sát. Khi thiếu receipt, mốc giữ hoặc số đếm, App tiếp tục phục vụ alias.
[Runbook #824](../../infra/production/cloudflare-edge.md#tương-thích-đăng-nhập-khi-phát-hành-và-rollback-824)

Khi cần khôi phục đường tương thích, chọn App hỗ trợ cả hai URL và giữ cùng guard, Origin,
cookie và hợp đồng ghi. Đọc lại phiên cho Auth. Với Publication, giữ expected version và
`command_key`, đối soát receipt hoặc trạng thái trước khi gửi ý định tiếp theo.

---

## Tham chiếu nhanh

- [ADR hợp đồng API Protobuf](../architecture/protobuf-api-contracts.md)
- [Thiết kế và kiểm chứng API Vink](api-engineering.md)
- [Danh mục thao tác Protobuf](../api/protobuf-inventory.md)
- Mẫu thí điểm hoàn chỉnh: [follow.proto](../../services/vink-app/contracts/http/v1/proto/vink/product/follow/v1/follow.proto), `services/vink-app/src/http/follow.rs`, `apps/vink-web/src/contract/wire.rs`
