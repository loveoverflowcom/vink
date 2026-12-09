# vink-web-auth

Cơ chế phiên headless cho một surface Web của Vink (#733). Product Web và [Vink Admin](../../apps/vink-admin-web/src/session.rs) dùng owner, scope và kênh tab riêng. Server vẫn là nơi duy nhất quyết định danh
tính, năng lực và quyền; gói này không lưu credential trong trình duyệt.

## Ranh giới

- **Có:** owner phiên một-mỗi-surface, generation và fencing lượt kiểm, lane cho thao tác ghi có
  thể đổi cookie/binding, phân loại lỗi `/auth` và lỗi nghiệp vụ liên quan phiên, client
  `/api/v1/auth/*` và tín hiệu tab (feature `browser`).
- **Không:** Leptos (kể cả optional), UI, component, route, copy, `vink-ui`/`vink-patterns`,
  `vink-web`, crate dịch vụ, Web Locks, retry/renew engine, mô hình tài khoản dùng chung.
  `cargo xtask verify static repo` kiểm manifest (quy tắc `ARCH-WEB-AUTH-DEPENDENCIES` trong
  [bất biến hệ thống](../../docs/architecture/system-invariants.toml)) và đồ thị đã resolve của
  core, `browser`/wasm32 và `--all-features --target all`.
- Consumer định nghĩa projection của phiên `active` (`Projection`), lấy từ cùng câu trả lời
  `GET /api/v1/auth/session`. Gói chỉ đọc principal và một khóa fence mờ.

## Export và lý do

| Export | Caller thật | Vì sao ở đây |
| --- | --- | --- |
| `SessionOwner<P>`, `Standing`, `Observation`, `CheckTicket`, `Settlement` | `apps/vink-web/src/session.rs` | Một owner mỗi surface; lượt kiểm cũ không settle; auth facts + projection cùng một ticket |
| `Projection`, `SessionAnswer<P>`, `SessionRead`, `SessionStateKind` | `contract.rs`, `session.rs` | Envelope generic (CHOICE-01 A): decoder chung, dữ liệu mở rộng do consumer sở hữu |
| `AppScope`, `ChannelNamespace`, `AuthConfig` | `session.rs` (`AUTH`) | Bắt buộc truyền tường minh; ticket của scope khác bị loại; không có mặc định chung |
| `AuthLane`, `LaneTicket`, `LaneFinish`, `Millis` | `account/flow.rs` | Lane ghi giữ request tới khi hoàn tất dù form đã unmount; `Retry-After` theo thao tác của consumer |
| `AuthError`, `session_may_have_changed`, `refusal_needs_session_check`, `retry_after_seconds` | `flow.rs`, `forms`, `api.rs` | Phân biệt 401/403/409/429/503/mạng; kết quả ghi bất định phải đối soát, không replay |
| `PasswordCredentials` | `forms.rs`, `contract.rs` | Input login thuộc client auth; không `Debug`/`Clone` |
| `browser::{request, observe, take_preflight}` | `account/browser.rs`, `api.rs` | Same-origin, `no-store`, deadline 30 s, chỉ `/api/v1/auth/`; một GET bình thường, fallback tối đa hai vòng. Product Web sở hữu binding và codec |
| `browser::{TabChannel, on_session_refusal, report_refusal, Deadline}` | `account/browser.rs`, `api.rs` | Tài nguyên có owner/teardown khi drop; tin nhắn tab chỉ báo "đọc lại phiên" |

Bridge Leptos (CHOICE-02 B) nằm ở `apps/vink-web/src/account.rs`: state machine thuần của gói,
Product điều phối I/O và chiếu signal từ cùng owner. Chưa có adapter Leptos dùng chung.

## Kiểm

```sh
cargo test -p vink-web-auth
cargo clippy -p vink-web-auth --target wasm32-unknown-unknown --features browser -- -D warnings
cargo xtask verify static repo
```
