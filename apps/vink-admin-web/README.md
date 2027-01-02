# Vink Admin

Ứng dụng quản trị nền tảng tại `admin.vink.forum` ([#747](https://github.com/loveoverflowcom/vink/issues/747)
Q01/Q13/Q14). Leptos CSR, chạy trên cửa Staff của App (`/api/v1/staff/*`). Moderator cộng đồng
làm việc trên Vink Web, không ở đây.

Tên build: thư mục `apps/vink-admin-web`, Cargo package `vink-admin-web`, gói
`vink-admin-web.{js,css}`, `vink-admin-web_bg.wasm`, `vink-admin-web-boot.js` và
`vink-admin-web-manifest.json` (#931). Định danh runtime giữ vòng đời riêng: tên sản phẩm
Vink Admin, host `admin.vink.forum`, `/api/v1/staff/*`, scope `vink-admin`, kênh tab
`vink-admin-session` và lệnh `cargo xtask build|verify admin`.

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
| `sign_in.rs` | Đăng nhập bằng email (tạm nhận tên cũ) và mật khẩu, rồi mã email. Xác thực lại chỉ gửi mật khẩu theo phiên. Xóa mật khẩu khi sang bước mã. |
| `ask.rs` | Chữ của mọi hộp xác nhận: tiêu đề, câu hậu quả, nhãn theo người sẽ đọc và giới hạn ký tự ([bảng R3](../../docs/domains/moderation/admin-layout-spec.md#layoutspec--r3-tổng-quan-hồ-sơ-hệ-thống-hộp-thoại-và-trạng-thái-trang-1353)). |
| `drafts.rs` | Chữ đang viết khi hết phiên, chỉ trong bộ nhớ trang và theo tài khoản; cùng tài khoản mở lại thì còn, không tự gửi; đăng xuất, mất ghế hoặc đổi tài khoản thì xóa. |
| `identity.rs` | Ảnh, tên và `@địa chỉ`. Ảnh chỉ lấy từ catalogue `/_h/<sha>/avatars/` đóng trong gói Admin. |
| `reauth.rs` | Hộp xác thực lại sau `403 reauthentication_required`, nêu tên việc đang chờ. Hủy hoặc rời trang bỏ ý định. Sau MFA cùng principal, caller kiểm phiên bản hiện hành trước khi gửi lại đúng một lần. |
| `subject.rs` | Trang chi tiết đang hiện đối tượng nào (ca, tác phẩm, nhận xét, phản đối, thành viên). Lượt đọc cũ bị bỏ. Kết quả ghi về muộn chỉ đổi trang còn mở đúng đối tượng; nếu đã sang trang khác thì chỉ gỡ hàng chờ và bỏ chữ đã gửi. |
| `queue.rs` | Danh sách đọc theo trang cho hàng chờ Kiểm duyệt, hai hộp Phản hồi và Nhật ký: con trỏ, vé đọc, bỏ trùng, phản hồi muộn. Mỗi lượt đọc gắn với phiên Staff đã hỏi; phiên đổi giữa chừng thì lượt đó đóng lại, hàng cũ giữ nguyên và đọc lại được. Endpoint, bộ lọc và khóa hàng do từng nhóm giữ. |
| `report_return.rs` | Đường từ báo cáo chuyển lên sang trang kiểm duyệt rồi về (`?from=`): chỉ nhận báo cáo chuyển lên trong Vink Admin, và ghi nhớ đang về báo cáo nào. Phản hồi và Kiểm duyệt cùng dùng, không biết nhau. |
| `page_nav.rs`, `list_view.rs`, `notice.rs` | Vị trí cuộn, focus, Back và link về danh sách; trạng thái chờ và “Chưa tải thêm được” quanh danh sách; trạng thái chiếm cả trang và thông báo kết quả thao tác. |
| `automation/` (`mod.rs`, `state.rs`) | Chế độ duyệt Works (AI · Thủ công · Kết hợp, `USER-05`) và công tắc MOD-14 (#882), dùng ở `/moderation`, Tổng quan và `/system`. `AutomationPanel` hiện riêng công tắc, chế độ, readiness evaluator và định tuyến do App báo (Mock #536 không bao giờ ghi là AI thật; MOD-06 giữ nguyên). Dừng khẩn cấp và chọn Thủ công dùng phiên hiện tại; bật lại hoặc chọn AI/Kết hợp có thể mở xác thực lại rồi gửi đúng một lần nếu version và thay đổi còn khớp. Sau mỗi thay đổi đọc lại trạng thái; vé đọc bỏ phản hồi muộn. |
| `pages.rs` | Danh sách bốn nhóm và Tổng quan (số nhận xét chờ từ `pending_total`, banner đang dừng tự động duyệt). |
| `system/` (`mod.rs`, `state.rs`, `status_page.rs`, `audit_page.rs`, `people_picker.rs`, `day_picker.rs`, `analytics.rs`, `analytics_page.rs`) | Nhóm Hệ thống (#882). `/system` có thẻ Phiên của bạn và thẻ Vận hành (`/staff/system/status`), với “Đổi chế độ duyệt” mở cùng hộp thoại của `/moderation`. `/system/audit-log` lọc theo người chọn từ danh sách thành viên, hành động, loại đối tượng và khoảng ngày UTC, phân trang con trỏ, hiện mọi trường ngay trên hàng (CHOICE-01) và nhãn “Không ghi nhận (bản ghi cũ)” cho trường vắng. `/system/analytics` (#1030) đọc `/staff/analytics/overview` theo kỳ 7 ngày, 30 ngày hay hôm nay: chữ số chỉ hiện ở trạng thái `observed`/`partial`/`stale`, mọi trạng thái khác là chữ của từ điển chỉ số; giờ theo giờ Việt Nam; vé đọc bỏ response của kỳ hay phiên cũ; kỳ không vào URL hay browser storage ([registry](../../docs/domains/analytics/implementation.md#trang-admin-1030)). |
| `members/` (`mod.rs`, `state.rs`, `list_page.rs`, `profile_page.rs`, `option_row.rs`, `last_seat_page.rs`) | Nhóm Thành viên (#879): tìm và phân trang con trỏ `/members`, đọc hồ sơ theo ID (`GET /members/{principal_id}`), sáu trạng thái quyền Moderator và ba trạng thái ghế Admin (`state.rs`), bổ nhiệm/gia hạn/thu hồi Moderator (`ADM-01@r3`), xem tên nhóm kiểm duyệt (chỉ đọc), cấp/thu hồi ghế Admin và luồng thu hồi ghế cuối riêng (`/last-seat`, bước 1→2→3). |
| `moderation/` (`mod.rs`, `state.rs`, `shared.rs`, `hub_page.rs`, `work_case_page.rs`, `work_page.rs`, `appeal_page.rs`, `comment_page.rs`) | Nhóm Kiểm duyệt & AI (#880): ghép `AutomationPanel`, ba tab hàng chờ theo nguồn độc lập (`Ca tác phẩm`, `Nhận xét`, `Phản đối` với cursor riêng theo CHOICE-01 + lọc trên trang + mở trực tiếp theo ID), xử lý ca tác phẩm (nhận/trả/chuyển cấp/tiếp quản/ghi chú/kết luận, khóa 409), hậu kiểm rút bản công khai (giữ nguyên tác phẩm tác giả), sửa sai chủ động & kết luận phản đối (xác thực lại 5 phút), hàng chờ & deep link A-12 nhận xét (ẩn hậu kiểm, khôi phục OP-03 A theo `VDR-MODERATION-COMMENT-RESTORE@r1`, từ chối bản tác giả tự gỡ, tự né MOD-12) và lịch sử theo revision/nhận xét phân biệt rõ `human`/`ai_real`/`ai_mock`/`system`/`missing_legacy_evidence`. |
| `feedback/` (`mod.rs`, `state.rs`, `inbox_page.rs`, `detail_page.rs`) | Nhóm Phản hồi (#881, #1461): hai tab theo luồng với cursor riêng (CHOICE-01, A-16) — `Phản hồi tài khoản` (`/staff/feedback`) và `Báo cáo chuyển lên` (`/staff/moderation/reports`); lọc trạng thái chỉ trên trang đã tải (tab chuyển lên có riêng `Nội dung đã thay đổi`); hàng không chứa người gửi hay lời người gửi. Chi tiết đọc đúng luồng, hiện lý do chuyển lên của Moderator (kèm grant), lời người gửi, lịch sử và dùng `resolution_options` do App trả trong cùng snapshot đọc (khi App cũ chưa trả trường này, chỉ gợi ý thu hồi trong ca hoặc ẩn, gỡ nhận xét theo lịch sử) để chỉ hiện kết luận (`Ghi đã xử lý`, `Đóng do nội dung đã thay đổi`, `Bỏ qua báo cáo`) và quyết định hợp lệ (kể cả sửa sai rút bản công khai). `report_version_stale`/`report_closed` đọc lại hồ sơ, `report_decision_mismatch`/`report_content_changed_ineligible` báo lỗi tại chỗ rồi đọc lại, mất phản hồi thì đối chiếu với bản ghi, `404` gỡ dữ liệu, Admin tự né phản hồi của chính mình. |
| `levels.rs` | Test kiểm module nào được gọi tên module nào: năm nhóm không gọi nhau (trừ bảng tự động duyệt), phần dùng chung không gọi lên nhóm, không module nào gọi `lib.rs` (#1492). |
| `lib.rs` | `UiRoot`, router, cổng phiên, shell thích ứng (rail trên màn rộng, thanh trên và bốn mục dưới trên màn hẹp). |

Route: `/`, `/members`, `/members/:principal_id`, `/members/:principal_id/last-seat`, `/moderation`, `/moderation/cases/:case_id`, `/moderation/works/:work_id`, `/moderation/appeals/:appeal_id`, `/moderation/comments/:comment_id`, `/feedback`, `/feedback/accounts/:report_id`, `/feedback/escalated/:report_id`, `/system`, `/system/audit-log`, `/system/analytics`; đường dẫn
khác hiện trang không tìm thấy. Đăng nhập hiện tại chỗ nên deep link được giữ. Focus vào mã email
khi đến bước MFA và vào vùng nội dung hoặc hàng vừa mở khi dùng Back.

Các call đăng nhập, phiên, điều khiển tự động duyệt, nhóm Thành viên/Moderator/Ghế Admin (#879) và luồng hàng chờ/ca/hậu kiểm/lịch sử/phản đối (#880), Phản hồi (#881), tự động duyệt, trạng thái hệ thống và Nhật ký (#882), Thống kê (#1030) ưu tiên Protobuf. Cửa Staff nhận JSON
trong cửa sổ tương thích. Đặt `<meta name="vink-api-codec" content="json">` trong tài liệu
Admin trước khi tải ứng dụng để dùng JSON với App phiên bản cũ. Mất phản hồi của lệnh đổi
trạng thái khóa hành động cho đến khi đọc lại được trạng thái từ máy chủ.

[Ma trận hành động và đối soát cho bốn nhóm](../../docs/domains/moderation/admin-staff-contract.md) ·
[Danh mục endpoint, schema, fixture và selector Staff](../../docs/api/staff.md).
Nhóm Thành viên & ghế Admin (#879), Kiểm duyệt & AI — hàng chờ, ca tác phẩm, hậu kiểm, lịch sử & phản đối (#880), Phản hồi (#881), chế độ duyệt Works/MOD-14, Hệ thống và Nhật ký (#882) đã ghép caller thật trong `apps/vink-admin-web`. Bản nháp Preview Admin đã gỡ hết.

Phụ thuộc thường: `vink-ui`, `vink-patterns`, `vink-web-auth` (browser), Leptos, router, gloo-net.
Không phụ thuộc `apps/vink-web`, `apps/vink-preview`, editor hay crate dịch vụ; guard
`cargo xtask verify static repo` kiểm đồ thị đã resolve. Không dùng browser storage.

## Chạy và kiểm

```sh
cargo xtask build admin            # target/admin/site, kèm avatar ở _h/<sha>/avatars/
cargo xtask build admin --release  # bỏ name section, wasm-release
cargo xtask verify admin           # dựng gói và kiểm inventory
cargo test -p vink-admin-web
cargo clippy -p vink-admin-web --features csr --target wasm32-unknown-unknown -- -D warnings
cargo xtask verify web --scenario publication --capture checks
```

Kịch bản trình duyệt phục vụ gói qua host loopback
[`xtask/fixtures/admin-host/serve.mjs`](../../xtask/fixtures/admin-host/serve.mjs) (SPA fallback,
CSP, proxy `/api/v1/staff/*`) với App, Identity `native`, PostgreSQL scratch và hộp thư cục bộ.

Edge production (Cloudflare Access, origin, header): [runbook](../../infra/production/admin-edge.md),
chưa kích hoạt. Phiên, rollback và gate: [Phiên Product và Staff](../../docs/domains/accounts/staff-session.md).
