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
| `pages.rs` | Tổng quan và các nhóm điều hành: Phản hồi · Hệ thống (gồm Nhật ký) và `AutomationPanel` (điều khiển dừng khẩn cấp MOD-14 giữ nguyên cho `qualifyStaffBrowser`). |
| `members/` (`mod.rs`, `state.rs`, `list_page.rs`, `profile_page.rs`, `last_seat_page.rs`) | Nhóm Thành viên (#879): tìm và phân trang con trỏ `/members`, đọc hồ sơ theo ID (CHOICE-01: hint query tối đa 10×100 rồi quét theo UUID tối đa 20×100 có cắt sớm), bổ nhiệm/gia hạn/thu hồi Moderator (`ADM-01@r3`), xem nhóm kiểm duyệt (chỉ đọc), cấp/thu hồi ghế Admin và luồng thu hồi ghế cuối riêng (`/ghe-cuoi`, bước 1→2→3). |
| `moderation/` (`mod.rs`, `state.rs`, `shared.rs`, `hub_page.rs`, `work_case_page.rs`, `work_page.rs`, `appeal_page.rs`, `comment_page.rs`) | Nhóm Kiểm duyệt & AI (#880): giữ `AutomationPanel`, ba tab hàng chờ theo nguồn độc lập (`Ca tác phẩm`, `Nhận xét`, `Phản đối` với cursor riêng theo CHOICE-01 + lọc trên trang + mở trực tiếp theo ID), xử lý ca tác phẩm (nhận/trả/chuyển cấp/tiếp quản/ghi chú/kết luận, khóa 409), hậu kiểm rút bản công khai (giữ nguyên tác phẩm tác giả), sửa sai chủ động & kết luận phản đối (xác thực lại 5 phút), hàng chờ & deep link A-12 nhận xét (ẩn hậu kiểm, khôi phục OP-03 A theo `VDR-MODERATION-COMMENT-RESTORE@r1`, từ chối bản tác giả tự gỡ, tự né MOD-12) và lịch sử theo revision/nhận xét phân biệt rõ `human`/`ai_real`/`ai_mock`/`system`/`missing_legacy_evidence`. |
| `lib.rs` | `UiRoot`, router, cổng phiên, shell thích ứng (rail trên màn rộng, thanh trên và bốn mục dưới trên màn hẹp). |

Route: `/`, `/thanh-vien`, `/thanh-vien/:principal_id`, `/thanh-vien/:principal_id/ghe-cuoi`, `/kiem-duyet`, `/kiem-duyet/ca/:case_id`, `/kiem-duyet/tac-pham/:work_id`, `/kiem-duyet/phan-doi/:appeal_id`, `/kiem-duyet/nhan-xet/:comment_id`, `/phan-hoi`, `/he-thong`, `/he-thong/nhat-ky`; đường dẫn
khác hiện trang không tìm thấy. Đăng nhập hiện tại chỗ nên deep link được giữ. Focus vào mã email
khi đến bước MFA và vào vùng nội dung hoặc hàng vừa mở khi dùng Back.

Các call đăng nhập, phiên, điều khiển tự động duyệt, nhóm Thành viên/Moderator/Ghế Admin (#879) và luồng hàng chờ/ca/hậu kiểm/lịch sử/phản đối (#880) ưu tiên Protobuf. Cửa Staff nhận JSON
trong cửa sổ tương thích. Đặt `<meta name="vink-api-codec" content="json">` trong tài liệu
Admin trước khi tải ứng dụng để dùng JSON với App phiên bản cũ. Mất phản hồi của lệnh đổi
trạng thái khóa hành động cho đến khi đọc lại được trạng thái từ máy chủ.

[Ma trận hành động và đối soát cho bốn nhóm](../../docs/domains/moderation/admin-staff-contract.md) ·
[Danh mục endpoint, schema, fixture và selector Staff](../../docs/api/staff.md).
Nhóm Thành viên & ghế Admin (#879) và Kiểm duyệt & AI — hàng chờ, ca tác phẩm, hậu kiểm, lịch sử & phản đối (#880) đã ghép caller thật trong `apps/vink-admin`. Các action Phản hồi (#881), Nhật ký & chính sách Works/MOD-14 nâng cao (#882) đang dùng bản nháp Preview và harness hợp đồng trong lát Protobuf; gắn caller thật vào Admin thuộc #881–#882.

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
