# vink-http-negotiation

Bộ phân tích thuần cho tiêu đề HTTP `Accept` (RFC 9110 §12.5.1) và `Content-Type` dùng chung giữa
các dịch vụ hỗ trợ song song `application/json` và `application/protobuf` ([#1496](https://github.com/loveoverflowcom/vink/issues/1496)).

Crate không có bất kỳ phụ thuộc normal nào (chỉ dùng `std`). Chiều phụ thuộc đi xuống từ từng dịch
vụ (`vink-app` sau feature `api`, `vink-identity`, `vink-notifications`) → `vink-http-negotiation`;
`cargo xtask verify static repo` từ chối mọi phụ thuộc normal mới trên đồ thị đã resolve của crate
và chặn cạnh ngược vào `vink-app-core`, `vink-worker` hoặc các bundle Web WASM.

## Consumer hiện tại

| Package | Chính sách riêng giữ tại dịch vụ |
| --- | --- |
| [vink-app](../../services/vink-app/src/http/wire.rs) | `MissingContentType::Reject` (`415`); `default` theo route (`Json` hoặc `Protobuf`); `ApiError`, `Vary: Accept`, `task_local!`, `Wired`/`WireBody`, `common_pb`/`staff_pb` |
| [vink-identity](../../services/vink-identity/src/http/wire.rs) | `MissingContentType::DefaultJson`; `default = Json`; `ContractError`, `MAX_BODY_BYTES`, `Cache-Control: no-store`, không log/echo lỗi parse chứa credential |
| [vink-notifications](../../services/vink-notifications/src/http/wire.rs) | `MissingContentType::DefaultJson` (riêng Web Push đòi chặt `application/protobuf` ở route owner); `default = Json`; mã lỗi cố định và `DefaultBodyLimit` riêng |

## Không thuộc crate này

Mã giải mã/mã hóa JSON hoặc Protobuf, giới hạn kích thước body, ánh xạ status code, `ErrorEnvelope`,
middleware Axum, `Vary`/`Cache-Control` và chính sách phiên hay quyền gọi. Các phần này gắn với
hợp đồng từng dịch vụ và ở lại `http/wire.rs` của dịch vụ đó.

## Kiểm chứng

`cargo xtask verify unit http-negotiation` chạy ma trận unit test và `proptest`;
`cargo xtask verify static repo` kiểm tra bất biến không phụ thuộc của crate.
