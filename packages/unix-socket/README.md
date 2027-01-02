# vink-unix-socket

Cơ chế thuần `std` dùng chung cho bước kiểm tra quyền thư mục, thay thế socket stale an toàn, gắn
mode `0660` và dọn tệp socket theo cặp `(dev, ino)` của các dịch vụ private Unix socket
([#1496](https://github.com/loveoverflowcom/vink/issues/1496)).

Crate không có bất kỳ phụ thuộc normal nào (`std` thuần). Chiều phụ thuộc chỉ đi từ `vink-identity`
và `vink-notifications` → `vink-unix-socket`; `cargo xtask verify static repo` từ chối mọi phụ thuộc
normal mới của crate và chặn cạnh vào `vink-app`, `vink-app-core`, `vink-worker` hay Web WASM.

## Consumer hiện tại

| Package | Dùng cho |
| --- | --- |
| [vink-identity](../../services/vink-identity/src/server.rs) | Socket hợp đồng Identity (`VINK_IDENTITY_SOCKET`) |
| [vink-notifications](../../services/vink-notifications/src/server.rs) | Hai socket tách vai trò (`ingest` cho relay, `inbox` cho Gateway) |

## Không thuộc crate này

- Vòng `accept`, HTTP/1.1 (`hyper` / `axum::Router`), `HEADER_TIMEOUT`, `SHUTDOWN_GRACE`, `Peer` và
  `ConnectInfo<Peer>` ở lại `server.rs` của từng dịch vụ để giữ `packages/*` sạch khỏi framework
  HTTP (`xtask/src/checks.rs`).
- Socket `push_authority` trong `vink-app` dùng khung nhị phân riêng và quyền chặt `0o700`/`0o600`,
  không chia sẻ chuẩn `0o750`/`0o660` hay giao thức HTTP/1.1 nên ở lại owner của nó.
- Client `UnixStream::connect` + kiểm `peer_cred()` ở `vink-app` và `vink-worker` giữ nguyên tại từng
  adapter để bảo toàn kiểu lỗi và giới hạn phản hồi riêng.

## Kiểm chứng

`cargo xtask verify unit unix-socket` chạy các ca kiểm tra socket thật trong thư mục tạm;
`cargo xtask verify static repo` kiểm tra bất biến không phụ thuộc của crate.
