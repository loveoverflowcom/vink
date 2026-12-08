# Vink Admin

Ứng dụng quản trị nền tảng tại `admin.vink.forum` ([#747](https://github.com/loveoverflowcom/vink/issues/747)
Q01/Q13/Q14). Leptos CSR, chạy trên cửa Staff của App (`/api/v1/staff/*`). Moderator cộng đồng
làm việc trên Vink Web, không ở đây.

## Ai quyết định

| Câu hỏi | Owner |
| --- | --- |
| Credential nào, purpose gì, còn hạn không, đủ hai yếu tố chưa | Identity (`vink-identity`) |
| Principal có ghế Admin, standing, quyền trên đối tượng, lần đăng nhập đủ gần cho thao tác nhạy cảm | App (`vink-app`), ở mỗi request và lại ở commit |
| Người dùng đang ở đâu, thấy gì | Vink Admin (chỉ hiển thị sự thật và gửi ý định) |

Không có gì trình duyệt gửi (host, đường dẫn, scope, vai trò) cấp quyền. Projection phiên chỉ để hiển thị.

## Thành phần

| Module | Vai trò |
| --- | --- |
| `session.rs` | Một `SessionOwner` (#733) cho tài liệu, scope `vink-admin`, kênh tab `vink-admin-session`; trạng thái `checking/anonymous/expired/ineligible/active/unavailable`. Dữ liệu Staff bị gỡ khi hết phiên, mất ghế hoặc khi có tín hiệu đổi phiên và đang chờ xác minh. |
| `api.rs` | Client cùng origin, `no-store`, giới hạn thời gian, chỉ `/api/v1/staff/`; phân loại lỗi và câu chữ tiếng Việt. |
| `sign_in.rs` | Đăng nhập hai bước: mật khẩu, rồi mã email; xóa mật khẩu khỏi bộ nhớ form khi sang bước mã. |
| `reauth.rs` | Hộp xác thực lại sau `403 reauthentication_required`. Hủy hoặc rời trang bỏ ý định. Sau MFA cùng principal, caller kiểm phiên bản hiện hành trước khi gửi lại đúng một lần. |
| `pages.rs` | Tổng quan và bốn nhóm: Thành viên · Kiểm duyệt & AI · Phản hồi · Hệ thống (gồm Nhật ký). Điều khiển thật: tự động duyệt (dừng MOD-14 không cần xác thực lại, bật lại cần). |
| `lib.rs` | `UiRoot`, router, cổng phiên, shell thích ứng (rail trên màn rộng, thanh trên và bốn mục dưới trên màn hẹp). |

Route: `/`, `/thanh-vien`, `/kiem-duyet`, `/phan-hoi`, `/he-thong`, `/he-thong/nhat-ky`; đường dẫn
khác hiện trang không tìm thấy. Đăng nhập hiện tại chỗ nên deep link được giữ. Focus vào mã email
khi đến bước MFA và vào vùng nội dung khi mở nhóm hoặc dùng Back.

Các call đăng nhập, phiên và điều khiển tự động duyệt ưu tiên Protobuf. Cửa Staff nhận JSON
trong cửa sổ tương thích. Đặt `<meta name="vink-api-codec" content="json">` trong tài liệu
Admin trước khi tải ứng dụng để dùng JSON với App phiên bản cũ. Mất phản hồi của lệnh đổi
chế độ sẽ khóa hành động cho đến khi đọc lại được trạng thái.

[Ma trận hành động và đối soát cho bốn nhóm](../../docs/domains/moderation/admin-staff-contract.md) ·
[Danh mục endpoint, schema, fixture và selector Staff](../../docs/api/staff.md).
Các action Thành viên, Phản hồi, Nhật ký, và kiểm duyệt ngoài điều khiển tự động duyệt dùng
harness hợp đồng trong lát Protobuf. Gắn các action vào màn Draft thuộc #877.

Phụ thuộc thường: `vink-ui`, `vink-patterns`, `vink-web-auth` (browser), Leptos, router, gloo-net.
Không phụ thuộc `apps/vink-web`, `apps/vink-preview`, editor hay crate dịch vụ; guard
`cargo xtask verify static repo` kiểm đồ thị đã resolve. Không dùng browser storage.

## Chạy và kiểm

```sh
cargo xtask build admin            # target/admin/site
cargo xtask build admin --release  # bỏ name section, wasm-release
cargo xtask verify admin           # dựng gói và kiểm inventory
cargo test -p vink-admin
cargo clippy -p vink-admin --features csr --target wasm32-unknown-unknown -- -D warnings
cargo xtask verify web --scenario publication --capture checks
```

Kịch bản trình duyệt phục vụ gói qua host loopback
[`xtask/fixtures/admin-host/serve.mjs`](../../xtask/fixtures/admin-host/serve.mjs) (SPA fallback,
CSP, proxy `/api/v1/staff/*`) với App, Identity `native`, PostgreSQL scratch và hộp thư cục bộ.

Edge production (Cloudflare Access, origin, header): [runbook](../../infra/production/admin-edge.md),
chưa kích hoạt. Phiên, rollback và gate: [Phiên Product và Staff](../../docs/domains/accounts/staff-session.md).
