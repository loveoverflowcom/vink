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
| Danh mục thao tác | [catalog.toml](../../services/vink-app/contracts/http/v1/catalog.toml) | Khai báo từng `operation_id`, `protobuf_group`, `protobuf_status`, `proto_package`, `request_message`, `response_message`, `max_request_bytes`, `cacheable`. |
| Allowlist 207 op nền | [protobuf-baseline-allowlist.toml](../../services/vink-app/contracts/http/v1/protobuf-baseline-allowlist.toml) | Khoá danh sách thao tác được phép tạm mang `pending_migration` trong PR 01–06. Thao tác mới không có trong file này **bắt buộc** khai báo đầy đủ schema Protobuf hoặc lý do non-business hợp lệ. |
| Baseline wire tags | [wire-baseline.json](../../services/vink-app/contracts/http/v1/proto/wire-baseline.json) | Ảnh chụp descriptor chuẩn để `xtask proto breaking` chặn xoá trường chưa `reserved`, đổi tag, đổi kiểu không tương thích, hoặc tái sử dụng số/tên đã bỏ. |
| Mã sinh Provider | `services/vink-app/src/http/proto/generated/` | `operations.rs` (`OperationMeta`) + module theo từng package `*.rs`. Tuyệt đối không sửa tay. |
| Mã sinh Consumer | `apps/vink-web/src/contract/proto/generated/` | Bản `OperationMeta` và struct `prost` dùng chung cho Web; guard kiểm phải khớp tuyệt đối với bản phía `vink-app`. |
| Guard đồ thị & biên Web | `xtask/src/web_boundary.rs` & `xtask/src/protobuf.rs` | Cấm `vink-web` / `vink-admin` kéo trực tiếp `vink-app` hoặc compiler (`protox`, `prost-build`, `tonic`); chỉ được kéo `prost` runtime ở `vink-web`. |

---

## 3. Quy trình thêm hoặc di chuyển một thao tác sang Protobuf

1. **Khai báo `.proto`:** Thêm message/enum vào `services/vink-app/contracts/http/v1/proto/vink/<surface>/<domain>/v1/<domain>.proto`. Tuân thủ:
   - Dùng `optional` cho trường đầu vào bắt buộc ở tầng nghiệp vụ và các trường tuỳ chọn (`count`, `cursor`) để phân biệt “thiếu trường” với giá trị mặc định.
   - Dùng `oneof` cho tagged union và `reserved <tag>; reserved "<name>";` khi bỏ trường.
   - Đặt `max_request_bytes` và `cacheable` chính xác trong [catalog.toml](../../services/vink-app/contracts/http/v1/catalog.toml).
2. **Cập nhật `catalog.toml` & sinh mã:** Chuyển `protobuf_status = "protobuf_dual"` (hoặc `"protobuf_only"` ở bước phù hợp), điền `proto_package`, `request_message` (nếu có body), `response_message`, rồi chạy `cargo xtask proto generate && cargo xtask proto snapshot-baseline && cargo xtask proto check`.
3. **Cài đặt phía Provider (`vink-app`):**
   - Với GET/HEAD có cache: dùng `http::conditional::respond_negotiated(...)` cùng cặp converter JSON/Protobuf (đặt hậu tố `ETag` theo từng codec và trả `Vary: Accept`; kiểm quyền đọc **trước** `If-None-Match`).
   - Với POST/PUT/PATCH nhận body: giải mã theo `Content-Type` qua `http::wire::decode_request_body::<JsonDto, PbDto>(...)`, kiểm giới hạn byte và trả `415`/`406`/`413`/`422` chuẩn qua `ErrorEnvelope` thương lượng.
4. **Cài đặt phía Consumer (`vink-web`):**
   - Dùng `crate::api::wire::{TypedCall, WireCodec, decode_typed, http::typed_get, http::typed_send}` gắn trực tiếp `OperationMeta` sinh tự động từ catalog (`crates::contract::proto::generated::operations::*`).
   - Bảo đảm không tự ý fallback im lặng từ PUT/POST bị ngắt kết nối sang một lượt gửi JSON mới — giữ nguyên một `command_id` và để cơ chế receipt đối soát.
5. **Bổ sung fixture `.pb`, ca hồi quy và test:**
   - Sinh golden fixture `.pb` tương ứng với JSON fixture tại `services/vink-app/contracts/http/v1/fixtures/*.pb` và bộ ca lỗi/byte hỏng tại `proto-regression/`.
   - Viết test song song phía `vink-app` (contract + `proptest` decoder + PostgreSQL integration) và phía `vink-web` (`api::wire` tests).
   - Chạy `cargo xtask api-reference` và `cargo xtask verify static api`.

---

## 4. Ma trận tương thích & công tắc rollback trước khi gửi

Trong thời gian rollout hai codec song song:

| Client | Server | Hành vi kỳ vọng |
| --- | --- | --- |
| JSON cũ | Dual mới | Không gửi `Accept: application/protobuf` → Server trả `200 application/json` + `Vary: Accept` như cũ. |
| Protobuf mới | Dual mới | Gửi `Accept: application/protobuf, application/json;q=0.5` → Server trả `200 application/protobuf` + `ETag` riêng biệt theo media type & byte. |
| Protobuf mới | JSON cũ (rolling deploy) | Server cũ bỏ qua trọng số Protobuf → trả `200 application/json`. Client đọc đúng `Content-Type` phản hồi và giải mã bằng JSON, **không** báo lỗi sai codec. |
| Bị lỗi / cần rollback tức thời | Dual mới | Đặt thẻ `<meta name="vink-api-codec" content="json">` ở HTML/Cloudflare edge trước khi WASM gửi request (xem `pilot_follow_codec()` trong `apps/vink-web/src/api.rs`) → Web quay về gửi `Accept: application/json` và body `application/json` mà không cần biên dịch lại WASM. |

---

## Tham chiếu nhanh

- [ADR hợp đồng API Protobuf](../architecture/protobuf-api-contracts.md)
- [Thiết kế và kiểm chứng API Vink](api-engineering.md)
- [Danh mục thao tác Protobuf](../api/protobuf-inventory.md)
- Mẫu thí điểm hoàn chỉnh: [follow.proto](../../services/vink-app/contracts/http/v1/proto/vink/product/follow/v1/follow.proto), `services/vink-app/src/http/follow.rs`, `apps/vink-web/src/api/wire.rs`
