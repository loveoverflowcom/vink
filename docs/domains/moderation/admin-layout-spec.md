# LayoutSpec · Vink Admin — bốn nhóm quản trị

Trạng thái thiết kế **`DESIGN_PROPOSED`, `NO_APPROVED_REFERENCE`**. Phạm vi [#833](https://github.com/loveoverflowcom/vink/issues/833) (PR 1/4), [#834](https://github.com/loveoverflowcom/vink/issues/834) (PR 2/4), [#835](https://github.com/loveoverflowcom/vink/issues/835) (PR 3/4) và [#836](https://github.com/loveoverflowcom/vink/issues/836) (PR 4/4) của [#832](https://github.com/loveoverflowcom/vink/issues/832) dưới [#747](https://github.com/loveoverflowcom/vink/issues/747); màn [Thống kê](#layoutspec--hệ-thống--thống-kê-1030) thuộc [#1030](https://github.com/loveoverflowcom/vink/issues/1030) của Epic #971.
Riêng Tổng quan, 404, hồ sơ, Hệ thống, Nhật ký, hộp thoại, xác thực lại và trạng thái cả trang theo [LayoutSpec R3](#layoutspec--r3-tổng-quan-hồ-sơ-hệ-thống-hộp-thoại-và-trạng-thái-trang-1353); chỗ nào r1 khác R3 thì R3 thắng.
Bài và tài khoản bot theo [LayoutSpec R3 phần bot](#layoutspec--r3-bài-và-tài-khoản-bot-1277), chủ sản phẩm duyệt ngày 28/12/2026.
Đây là bản nháp thiết kế UX r1 (không phải mốc nghiệm thu thị giác được phê duyệt và không đổi quyết định sản phẩm). Caller thật hiện hành là [`apps/vink-admin-web`](../../../apps/vink-admin-web/README.md) (đã ghép thật ở `#879`–`#882` và tiếp tục cập nhật R2 ở `#926`/`#947`; hợp đồng Staff xem [admin-staff-contract.md](admin-staff-contract.md) và [Staff HTTP](../../api/staff.md)). Quyết định áp dụng: `ADM-01@r3` (`PRODUCT_CONFIRMED`), `VDR-MODERATION-COMMENT-RESTORE@r1` (`PRODUCT_CONFIRMED`: OP-03 A — Admin được khôi phục nhận xét ẩn do hậu kiểm, không khôi phục nhận xét tác giả tự gỡ), `USER-05@r1` (`PRODUCT_CONFIRMED`; `USER-05@r2` đang `PENDING`), `ADM-04@r1` (`r3` đang `PENDING`), `O-15@r2` (`r3` đang `PENDING`), `MOD-06..15` và Q06–Q14 của #747. Trường hoặc phản hồi suy từ mô tả mà chưa có nguồn trong hợp đồng được liệt kê ở [Giả định và khoảng trống](#giả-định-và-khoảng-trống).

**Nguồn đối chiếu:**
- **Hiện hành:** [`apps/vink-admin-web`](../../../apps/vink-admin-web/README.md), [ma trận hợp đồng Staff](admin-staff-contract.md), [Staff HTTP](../../api/staff.md), [xử lý thành viên và ghế](../../../services/vink-app/src/http/staff_members.rs), [kiểm duyệt & tự động](../../../services/vink-app/src/http/moderation.rs), [lịch sử & sửa sai](../../../services/vink-app/src/http/moderation_history.rs), [phản đối](../../../services/vink-app/src/http/appeals.rs), [báo cáo & phản hồi](../../../services/vink-app/src/http/reports.rs), [đặc tả cộng đồng V1](community-moderation-v1.md), fixture HTTP trong [`services/vink-app/contracts/http/v1/fixtures/`](../../../services/vink-app/contracts/http/v1/fixtures/), [ranh giới Web/Preview](../../engineering/web-preview-boundary.md), [UI System](../../../packages/ui-system/README.md).
- **Lịch sử trước khi đổi tên `apps/vink-admin` → `apps/vink-admin-web` (#931/#935):** snapshot `develop@1efef0b` (`apps/vink-admin/src/{lib,pages,reauth,api}.rs`, `system/mod.rs`).

## Trạng thái danh sách (#1444)

Ngày 29/12/2026, Mạnh (chủ sản phẩm) chốt **A · chỉ biểu tượng** trong yêu cầu triển khai
[#1444](https://github.com/loveoverflowcom/vink/issues/1444). Lựa chọn này áp dụng cho bảy danh sách dưới đây.

| Vùng | Khi chưa có dữ liệu |
| --- | --- |
| `#mod-results` | Tác phẩm dùng `DescriptionOutline`, Nhận xét dùng `ChatBubbleOutline`, Phản đối dùng `Balance` |
| `#fb-results` | Phản hồi dùng `Mail`, Chuyển lên Admin dùng `FlagOutline` |
| `#members-results` | Thành viên dùng `Group` |
| `#audit-results` | Nhật ký dùng `History` |

Khi không khớp dùng `Search`. Khi lỗi tải dùng `Error`. Giữ nguyên cách báo các giới hạn quyền và phiên.
Biểu tượng trang trí trong ô vuông bo góc 3,75 rem (60 px ở cỡ chữ mặc định), tiếp theo là tiêu đề
kiểu `title`, lời giải thích và nút `Tonal` khi có. Các phần cách nhau `--vk-space-4`, căn giữa,
được xuống dòng khi tăng cỡ chữ. Dùng màu theo vai trò trong cả giao diện sáng và tối.

Danh sách cuối trang căn giữa theo chiều dọc trong phần còn lại dưới bộ lọc. Kiểm duyệt giữ
`#mod-lookup-form` trong màn đầu ở 1440 × 900 khi hàng chờ trống. Khi danh sách chuyển sang rỗng,
`ContentRegion` báo tiêu đề một lần, dòng tóm tắt chỉ đọc số lượng khi có hàng.
Riêng Nhật ký dùng `PageState` và chỉ báo qua `#audit-summary`.

Khi đã có hàng mà trang kế tải lỗi, cả bốn danh sách giữ nguyên các hàng và báo “Chưa tải thêm được. Bấm “Tải thêm” để thử lại.” ngay trên nút “Tải thêm”; focus ở lại nút này.

## Bản nháp Preview đã gỡ

Bốn nhóm đã có màn thật trong [`apps/vink-admin-web`](../../../apps/vink-admin-web/README.md):
Thành viên (#879), Kiểm duyệt & AI (#880, cập nhật R2 #947), Phản hồi (#881), cấu hình Works/MOD-14,
Hệ thống và Nhật ký (#882). `#882` đã gỡ toàn bộ bản nháp Preview Leptos (`#admin/*`,
`apps/vink-preview/leptos/src/admin/`, `.vkp-adm*`, `FixtureControls`, các nút mô phỏng `[Mẫu]`,
`e2e/admin-{moderation,audit}.mjs` và cơ chế `DRAFTS` của gallery; xem danh sách chi tiết bản nháp đã gỡ tại [snapshot lịch sử](https://github.com/loveoverflowcom/vink/blob/f03e7916759eae53b48c949ad5916e3586a64f15/docs/domains/moderation/admin-layout-spec.md)). LayoutSpec dưới đây giữ nguyên các constraint bố cục, focus, trạng thái và hợp đồng còn dùng; trạng thái vẫn là **`DESIGN_PROPOSED`**, không nâng thành approved reference. Màn thật chạy bằng `cargo xtask build admin`, `cargo xtask verify admin` và kịch bản trình duyệt `cargo xtask verify web --scenario publication`.

## Quyết định bố cục: trang riêng hay hai cột

Cùng ca khó: **người đang xem là người giữ ghế Admin duy nhất và thu hồi ghế đó**, ở 1440 px và 390 px, sáng/tối, chữ 200%.

| | A · Danh sách + chi tiết hai cột | B · Danh sách mở trang chi tiết riêng (**chọn**) |
| --- | --- | --- |
| Cây | `members` → `list` (30–40%) · `detail` (60–70%); chi tiết là panel | `members` → `profile` (trang) → `last-seat` (trang con) |
| Ca ghế cuối | Quy trình nhiều bước (lý do, hậu quả, mật khẩu, mã) nằm trong panel hẹp hoặc dialog chồng lên danh sách. Người điều hành vẫn thấy hàng của chính mình đổi trạng thái ở bên trái khi chưa xong | Cả trang dành cho một quyết định; danh sách không hiển thị, nên không có dữ liệu cũ cạnh thao tác |
| Màn hẹp | Phải thành danh sách → chi tiết riêng nên có hai bố cục cần giữ nhất quán | Cùng một bố cục ở mọi kích thước; chỉ đổi rail ↔ thanh dưới |
| Chữ 200% | Hai cột sụp về một cột, mất lợi thế; panel hẹp cuộn lồng | Một cột, đọc tuyến tính |
| Quay lại | Chọn hàng không đổi lịch sử nên “Back” rời hẳn màn | Mỗi bước là một mục lịch sử; Back trả đúng truy vấn, trang, cuộn, focus |
| Đánh đổi | Duyệt nhanh nhiều người một lúc | Thêm một lần đi–về mỗi người; bù lại giữ ngữ cảnh bằng khôi phục |

Chọn **B**: ca ghế cuối cần chú ý trọn vẹn và hậu quả không đảo ngược được; V1 ưu tiên đúng và rõ hơn duyệt nhanh. Hướng A
không bị loại vĩnh viễn: chỉ nên mở lại khi chủ sản phẩm báo nhu cầu duyệt nhiều người liên tiếp.

## LayoutSpec

```text
LayoutSpec: Vink Admin · Thành viên r1 — danh sách → trang riêng (selected, theo yêu cầu #833; chủ sản phẩm chưa duyệt)
Context: Admin đã qua Staff session; tác vụ tìm người, xem quyền Moderator/ghế Admin và thay đổi chúng;
  trạng thái đủ cả đang tải/rỗng/lỗi/xung đột (bản nháp r1 từng chạy trong Preview `#admin/<kịch bản>`, đã gỡ ở #879/#882; màn thật nằm ở `apps/vink-admin-web/src/members/`).
Intent: danh sách + tìm kiếm; trang chi tiết với hai khu quyết định độc lập; quy trình nhiều bước cho ghế cuối.
  Điều người dùng phải làm được: tìm → mở → đổi quyền → quay lại thấy đúng kết quả.
Sources: develop@4a2ed7a (lịch sử r1); file hiện hành ở phần Nguồn; chưa có Canvas/Drive.
References: không có mốc được duyệt. Giống: token Lavender, Be Vietnam Pro, shell của Vink Admin hiện có
  (rail/thanh dưới). Được đổi: mọi thứ khác theo phản hồi thử.

Screen #admin — Vink Admin (constraint bố cục r1; vùng fixture Preview `#adm-fixture` đã gỡ)
  Grid #adm-frame — (rộng ≥ 1100: rail mở; 760–1099: rail gọn; < 760: thanh dưới)
    Region #adm-rail — NavigationRail: Thành viên · Kiểm duyệt & AI · Phản hồi · Hệ thống; chân rail: Phiên quản trị
    Region #adm-top — TopBar (chỉ màn hẹp): tên + liên kết Phiên quản trị
    Region #adm-bottom — BottomNavigation (chỉ màn hẹp): đúng bốn nhóm, cùng thứ tự
    Region #adm-main (tabindex -1, đích của focus khi đổi trang) — cuộn chính
      Region #adm-banner — Banner phiên (hết hạn, đọc lại phiên lỗi)
      Column #members-page
        Region #members-heading — H1 “Thành viên”
        Region #members-search — SearchBar (q) rộng tối đa 35 rem, canh trái; nút xóa rồi nút tìm nằm ở cuối thanh, không có nút “Tìm” bên ngoài. #members-summary (aria-live=polite) chỉ dành cho trình đọc màn hình
          Gợi ý “Tên, email hoặc @địa chỉ…”, bản hẹp “Tên, email, @địa chỉ…” được xuống dòng khi cần
        Region #members-results — ContentRegion: danh sách | đang tải | rỗng/không khớp | lỗi có Thử lại; rỗng và lỗi nằm giữa vùng danh sách
          List #members-list → ListItem [data-member=principal_id] → liên kết có tên nổi bật, dòng email đã xác minh (`.vk-admin-row__email`, hoặc một trong ba trạng thái phân biệt `Chưa có email`, `Đã xóa (không còn email)`, `Chưa đọc được email`), nhãn Moderator/Ghế Admin/Standing ở cuối hàng. Hàng không có nền riêng, cách nhau bằng đường kẻ 1 px `outline-variant` như `#fb-list`; không hiện UUID trên mặt chính
            Dòng phụ nhỏ và nhạt hơn ghi `@địa chỉ` hoặc “Chưa có địa chỉ”, giống đầu hồ sơ
          Region #members-more — “Tải thêm” (khi có next_cursor) | ListEnd
      Column #profile-page
        (theo LayoutSpec R3 bên dưới)
      Column #last-seat-page
        Region #last-seat-back — “Hủy, giữ ghế”
        Region #last-seat-heading — H1 “Thu hồi ghế Admin cuối cùng”
        Region #last-seat-notice — thông báo cho bước hiện tại
        Region #last-seat-panel — 1 Hậu quả, “Lý do nội bộ” (một dòng, 0/200) và ô xác nhận → 2 Mật khẩu → 3 Mã email
          Bước 1 và 3 ghi tên người giữ ghế, @địa chỉ nếu có, còn 0 ghế Admin, mất quyền Staff ngay, cách cấp lại
          bằng vink-app admin add qua người vận hành. Bước 3 nhắc lại lý do trước khi gửi. Không hiện UUID.
        Region #last-seat-revoked-notice — sau thành công: mất quyền Staff, đường phục hồi qua người vận hành
  Overlay #member-action-dialog — Dialog (lý do + thời hạn); Overlay #reauth-dialog — xác thực lại

Hierarchy: nhóm hiện tại (rail) → tiêu đề trang → hành động chính của trang. Danh sách: ô tìm là điểm vào chính, hàng là
  liên kết có tên đầy đủ. Hồ sơ: hai khu cùng cấp, hành động hủy quyền dùng nút Danger, cấp/gia hạn dùng Filled/Tonal.
  Ghế cuối: nút xác nhận chỉ xuất hiện ở bước cuối, Danger, cạnh “Hủy”.
Sizing: nội dung tối đa 64 rem; hàng danh sách cho phép tên dài xuống dòng; không đặt chiều cao cố định cho nội dung;
  spacing theo token `--vk-space-*`.
Responsive: rộng → rail mở; vừa → rail gọn; hẹp → TopBar + thanh dưới. Hàng danh sách đổi từ ba cột (tên | quyền | trạng thái)
  xuống hai dòng. Hành động trong thẻ xuống hàng. Không có phần ẩn sau hover.
Scroll: cuộn chính ở `#adm-main`; thanh dưới và rail cố định. Cuộn của danh sách được ghi vào phiên màn và trả lại khi Back.
Overlays: Dialog mở từ nút hành động (trigger giữ làm điểm trả); Escape đóng khi không đang gửi; đang gửi chặn mọi đường đóng.
  Dialog nhận focus ở ô đầu hoặc tiêu đề theo Dialog sẵn có; đóng trả focus về nút trigger còn tồn tại.
Themes: sáng/tối cùng cấu trúc, màu theo role (surface, container, error cho Danger), không dựa vào riêng màu để báo trạng thái.
States: xem [Trạng thái](#trạng-thái-theo-màn).
Interaction: bấm hàng/liên kết → đổi trang và focus H1 trang đích (chỉ khi người dùng khởi phát); Back → khôi phục truy vấn,
  các trang đã tải, vị trí cuộn và focus vào liên kết của người vừa mở (nếu còn). Nhập tìm kiếm không đóng băng IME: giá trị
  điều khiển bằng SearchBar; tìm khi bấm Enter hoặc sau khi ngừng gõ, không tìm giữa phiên soạn IME.
  Reduced motion: không có chuyển động bắt buộc, mọi thao tác hoàn tất không phụ thuộc animation.
Accessibility: landmark `nav` (tên “Nhóm quản trị”), `main`; một H1 mỗi trang; danh sách là `ul`; mỗi nút hành động có tên
  gồm tên người; trạng thái đang gửi và kết quả qua vùng polite cạnh nút; thứ tự focus: bỏ qua điều hướng → rail → trang.
Invariants: tại 320 px và 200% chữ không cuộn ngang trong `#adm-main`; mục tiêu chạm ≥ 44 px; focus ring thấy được trên
  mọi liên kết, nút và ô nhập; Back trả đúng `q`, số trang đã tải, `scrollTop` (±2 px) và phần tử focus.
Compare: 1440 và 390 px; sáng/tối; chữ 100% và 200%; các trạng thái ở bảng dưới. Ghi riêng 100% và 200%.
```

### Điều hướng chung

Thứ tự cố định **Kiểm duyệt & AI · Thành viên · Phản hồi · Hệ thống** ở rail, thanh dưới và thẻ Tổng quan (R3, #1353).
Lịch sử trong chi tiết **Kiểm duyệt & AI** giải thích quyết định của một ca theo đúng phiên bản.
**Nhật ký** trong **Hệ thống** phục vụ tra cứu qua nhiều ca, đối tượng và người thực hiện.

## LayoutSpec · Kiểm duyệt & AI (PR 2/4 · #834)

Khi lập [#834](https://github.com/loveoverflowcom/vink/issues/834) tại `4a2ed7a`, `OP-03` còn mở; tới `develop@1efef0b`, `VDR-MODERATION-COMMENT-RESTORE@r1` (`PRODUCT_CONFIRMED` ngày 04/12/2026) đã chốt **OP-03 theo phương án A** (Admin trên Web Admin được khôi phục nhận xét ẩn do hậu kiểm, không khôi phục nhận xét do chính tác giả tự gỡ) và các hợp đồng #797/#798/#799 đã hợp nhất vào `develop`. Bản nháp PR 2 giữ phương án trang riêng từ danh sách để đồng bộ `Back`, dùng trọn chiều rộng đọc nội dung/lịch sử và tách vùng xử lý khỏi danh sách.

> **Delta đã ghép ở caller thật (`apps/vink-admin-web/src/moderation/`):** `#880` tách hàng chờ thành ba tab nguồn độc lập (`Ca tác phẩm`, `Nhận xét`, `Phản đối`) với cursor riêng theo `CHOICE-01` thay cho hộp gộp trên client; `#947` (R2) thêm banner dừng khẩn MOD-14 và bố cục hai cột trên màn rộng cho trang chi tiết (`apps/vink-admin-web/README.md`). LayoutSpec r1 bên dưới giữ để tra cứu các constraint focus/trạng thái/thao tác còn dùng.

```text
LayoutSpec: Vink Admin · Kiểm duyệt & AI r1 — vùng cấu hình Works/MOD-14 + hàng chờ → trang chi tiết riêng (selected theo #832/#834; chủ sản phẩm chưa duyệt)
Context: Admin đã qua Staff session; tác vụ chuyển chế độ duyệt Works (AI/Human/Hybrid) & dừng khẩn cấp MOD-14,
  duyệt hàng chờ ca tác phẩm / nhận xét / phản đối, thu hồi bản công khai, ẩn/khôi phục nhận xét (OP-03 A),
  xem lịch sử theo từng revision + nguồn quyết định, kết luận phản đối và sửa sai chủ động;
  (bản nháp Preview `#admin/moderation*` đã gỡ ở #880/#882; màn thật nằm ở `apps/vink-admin-web/src/moderation/`).
Intent: cấu hình Works/MOD-14 độc lập; hàng chờ có lọc theo loại ca và tìm kiếm; ba trang chi tiết chuyên biệt giữ Back
  về đúng ngữ cảnh hàng chờ; tách rõ vị trí nhập lý do, lời nhắn tới tác giả, lịch sử một ca và lối thoát khi xung đột.
Sources: develop@1efef0b (lịch sử r1: apps/vink-admin/src/{pages,api}.rs); services/vink-app/src/http/{moderation,moderation_history,appeals}.rs,
  docs/api/staff.md, docs/domains/moderation/community-moderation-v1.md, VDR-MODERATION-COMMENT-RESTORE@r1.
References: không có mốc được duyệt. Giống: shell bốn nhóm, Lavender sáng/tối, Be Vietnam Pro, mẫu danh sách–chi tiết.
  Được đổi: bố cục vùng cấu hình, thẻ lịch sử theo revision, hành động theo phản hồi thử.

Screen #admin — trong vùng cuộn #adm-main
  Column #moderation-page — hub Kiểm duyệt & AI
    Region #moderation-heading — H1 “Kiểm duyệt & AI” + mô tả ngắn; nút đọc lại toàn màn
    Surface #mod-automation — cấu hình chế độ duyệt Works & dừng khẩn cấp MOD-14
      Region #mod-automation-status — StatusBadge trạng thái chạy (Đang bật / Đang dừng khẩn cấp MOD-14),
        định tuyến Works hiện hành (scripted_mock / openai_moderation / human_queue), mức sẵn sàng evaluator
        (not_configured / mock_#536 / openai_moderation_unqualified),
        version CAS và ghi chú Comments V1 luôn thủ công/hậu kiểm
      Region #mod-emergency-controls — công tắc MOD-14 độc lập: “Dừng khẩn cấp (MOD-14)” (Danger, hiệu lực ngay
        không cần xác thực 5 phút) | “Bật lại tự động” (Filled, yêu cầu xác thực 5 phút)
      Region #mod-policy-controls — RadioGroup (Segmented) chọn chế độ Works: AI · Thủ công · Kết hợp + nút áp dụng
        (chuyển Thủ công dùng phiên hiện tại; chọn AI/Kết hợp yêu cầu xác thực 5 phút)
      InlineNotice #mod-automation-notice — kết quả, xung đột version (nút Đọc lại cấu hình), hoặc chưa rõ khi ghi
      (Vùng #mod-sim-controls của Preview đã gỡ ở #882)
    Column #mod-queue-section — Hàng chờ và đối tượng kiểm duyệt
      Region #mod-filters — nhóm nút lọc loại (FilterChip: Tất cả · Ca tác phẩm · Nhận xét · Phản đối) + SearchBar #mod-q
      Region #mod-summary (role=status, aria-live=polite) — tổng số mục đã tải và trạng thái đọc
      Region #mod-results — ContentRegion: danh sách | đang tải | rỗng/không khớp | lỗi có Thử lại
        List #mod-list → ListItem [data-mod-item=kind:id] → liên kết mở trang chi tiết riêng (#mod-item-{id})
        Region #mod-more — “Tải thêm” (next_cursor + authority_key) | ListEnd

  Column #work-case-page — chi tiết ca / tác phẩm
    Region #work-back — BackLink “Kiểm duyệt & AI” + nút “Đọc lại tác phẩm/ca”
    Region #work-heading — H1 tiêu đề tác phẩm + DescriptionList metadata (work_id, revision đang xem, con trỏ công khai,
      decision_version, case_id/case_version, origin, người nhận ca, tự né nếu là tác giả)
    InlineNotice #work-stale-notice — khi phiên bản đã đổi: khóa nút quyết định, chỉ mở nút “Đọc lại để tiếp tục”
    Surface #work-snapshot — nội dung snapshot gửi duyệt / bản công khai (MOD-15); nếu bài riêng tư/đã xóa hoặc hết ca/phản đối,
      ẩn thân bài và nêu rõ lý do giới hạn đọc
    Surface #work-case-actions — hành động theo trạng thái:
      - Khi có ca mở: Nhận ca | Trả ca | Tiếp quản (Admin, lý do bắt buộc) | Chuyển Admin | Ghi chú nội bộ | Kết luận (Duyệt · Từ chối có lý do)
      - Khi đang công khai: Hậu kiểm “Thu hồi bản công khai” (unpublish đúng revision_id + decision_version, lý do bắt buộc);
        `DangerTonal` rộng hết thẻ, dưới đường kẻ và một câu nói rõ phần nào của tác giả được giữ
      - Khi quyết định đã chốt & không có phản đối mở: “Sửa sai chủ động” (Duyệt · Từ chối, lý do bắt buộc, xác thực 5 phút)
      InlineNotice #work-action-notice — kết quả cạnh hành động; xung đột hoặc chưa rõ thì chỉ hiện ở #work-stale-notice
    Surface #work-history — Lịch sử một tác phẩm theo từng revision và decision_version
      List #work-history-list — nhóm theo revision (r1, r2, r3…), từng dòng ghi: hành động/kết quả, nguồn
        (AI thật + model | Mock bootstrap #536 — không phải AI thật | Người duyệt + actor_id/grant_id | Hệ thống | Thiếu bằng chứng cũ),
        mã lý do, lý do, lời nhắn tới tác giả (hoặc thông báo đã che theo MOD-15), dấu publicly_withdrawn, Timestamp

  Column #appeal-page — chi tiết phản đối tác phẩm (MOD-10, Admin kết luận cuối V1)
    Region #appeal-back — BackLink “Kiểm duyệt & AI” + nút “Đọc lại phản đối”
    Region #appeal-heading — H1 tiêu đề tác phẩm + trạng thái phản đối (Đang mở / Giữ nguyên / Đảo quyết định / Đã tự đóng),
      decision_version bị phản đối, lý do của tác giả (author_reason)
    InlineNotice #appeal-stale-notice — khi decision_version/trạng thái vừa đổi: khóa kết luận, yêu cầu “Đọc lại”
    Surface #appeal-snapshot — nội dung snapshot của quyết định bị phản đối (trong phạm vi MOD-15 khi hồ sơ mở)
    Surface #appeal-decision — hành động kết luận của Admin (cần xác thực 5 phút, tự né):
      “Giữ nguyên quyết định” (uphold) | “Đảo quyết định” (reverse) kèm mô tả tác động con trỏ + InlineNotice #appeal-notice
    Surface #appeal-history — chuỗi quyết định của revision bị phản đối (đọc từ lịch sử tác phẩm)

  Column #comment-mod-page — chi tiết kiểm duyệt và hậu kiểm nhận xét
    Region #comment-back — BackLink “Kiểm duyệt & AI” + nút “Đọc lại nhận xét”
    Region #comment-heading — H1 ngữ cảnh bài viết + tác giả nhận xét + trạng thái (pending / approved / rejected · đã ẩn / removed · tác giả gỡ)
      + version CAS hiện hành + cờ tự né
    InlineNotice #comment-stale-notice — khi version nhận xét đã đổi: khóa quyết định, yêu cầu “Đọc lại”
    Surface #comment-body — nội dung nhận xét (che khi đã xóa theo chính sách) + ngữ cảnh root/reply
    Surface #comment-actions — “Quyết định kiểm duyệt”, hành động theo trạng thái:
      - Hàng chờ (pending): “Duyệt” (Filled) | “Từ chối” (Tonal, lý do bắt buộc) chia đều một hàng; dưới đường kẻ là
        “Gỡ bỏ” (`DangerTonal`, rộng hết thẻ, lý do bắt buộc)
      - Đã duyệt (approved): Hậu kiểm “Ẩn nhận xét” (hide, lý do bắt buộc)
      - Đã ẩn do hậu kiểm (rejected, removed=false): “Khôi phục nhận xét” (restore theo OP-03 A / VDR-MODERATION-COMMENT-RESTORE@r1,
        lý do bắt buộc; tạo event mới, không ghi đè event ẩn trước)
      - Tác giả tự gỡ (removed=true): InlineNotice giải thích “Tác giả đã tự gỡ; theo OP-03 A không khôi phục” và không có nút khôi phục
      InlineNotice #comment-notice — kết quả cạnh hành động; xung đột hoặc chưa rõ thì chỉ hiện ở #comment-stale-notice
    Surface “Thông tin nhận xét” — ngay dưới #comment-actions: tác phẩm, phiên bản, tác giả, “Thông tin đối chiếu”
    Surface #comment-history — Lịch sử nhận xét theo moderation_version (admit, approve, reject, hide, restore, remove, hold),
      nguồn, actor/grant, missing_legacy_evidence, lý do và lời nhắn

  Overlay #mod-action-dialog — Dialog xác nhận mọi thao tác cần xác nhận/lý do (từ chối, thu hồi công khai,
    tiếp quản, sửa sai, kết luận phản đối, ẩn/khôi phục/gỡ nhận xét, đổi mode/policy Works)
    - Tiêu đề, câu hậu quả, nhãn ô nhập và giới hạn theo bảng hộp thoại của LayoutSpec R3; tối đa một ô TextArea #mod-action-reason
    - Nút Hủy (Tonal) + Xác nhận (Danger cho dừng khẩn cấp/thu hồi/từ chối/gỡ/ẩn/giữ nguyên quyết định; Filled cho phần còn lại)
  Overlay #reauth-dialog — dùng chung PR 1 (khi bật lại tự động, chọn AI/Hybrid, sửa sai, kết luận phản đối)

Hierarchy: vùng cấu hình & công tắc khẩn cấp MOD-14 luôn tách khỏi hàng chờ để tránh bấm nhầm; trong trang chi tiết,
  cảnh báo phiên bản cũ (`stale`) đứng ngay trên nội dung và hành động; vị trí lý do bắt buộc nằm cố định trong dialog
  xác nhận (ngay dưới tóm tắt hậu quả), tách biệt với ô ghi chú nội bộ ca và bảng lịch sử đọc-only ở cuối trang.
Sizing: nội dung tối đa 64 rem; ID/hash dùng `.vk-admin-code` (`overflow-wrap: anywhere`); nút hành động `flex-wrap` không tràn ngang.
  Thẻ thông tin ở cột phải dùng `.vk-admin-facts--rows`: tên bên trái, giá trị sát mép phải, mã rút gọn luôn trên một dòng;
  khi thiếu chỗ cả giá trị xuống dưới tên. Thẻ bo `Radius::Lg` như Thành viên.
  Nút ở các trang chi tiết không có viền: Filled cho hành động chính, Tonal cho hành động phụ, `DangerTonal` cho bước đầu phá hủy, Text cho lối phụ.
Responsive: rộng/vừa/hẹp đổi rail ↔ thanh dưới như PR 1; thẻ cấu hình Works & MOD-14 chuyển từ hàng ngang sang xếp dọc;
  nhóm nút hành động và hàng lịch sử xuống dòng tự nhiên, giữ đủ mục tiêu chạm ≥ 44 px.
Scroll: từ 60 rem ngang và 40 rem cao, cột phải của trang Tác phẩm và Nhận xét ghim cách mép trên `--vk-space-6`. Trang ca không ghim
  vì cột phải có form và ghi chú, thường cao hơn cửa sổ. Cuộn chính ở `#adm-main`; vào chi tiết từ hàng chờ lưu `scroll_top` và `focus` hàng đã mở để `Back` trả đúng chỗ.
Overlays: `#mod-action-dialog` dùng `AlertDialog`, Escape đóng khi không đang gửi; đóng trả focus về nút trigger trên trang chi tiết.
Themes: sáng/tối dùng token role (`--vk-error-container`, `--vk-warning-container`, `--vk-success-container`, `--vk-secondary-container`);
  phân biệt nguồn AI thật vs Mock #536 vs Người vs Hệ thống vs Thiếu bằng chứng cũ bằng chữ và biểu tượng, không chỉ màu.
States & Interaction:
  - Phiên bản đã đổi (xung đột 409): đóng dialog xác nhận (không tự gửi lại với phiên bản mới), bật cờ `stale`, khóa các nút quyết định,
    hiện một `InlineNotice` ở `#*-stale-notice` nói điều máy chủ báo, kèm nút “Đọc lại”; trong thẻ hành động chỉ có một dòng
    “Đọc lại để quyết định tiếp.” mà mọi nút bị khóa cùng trỏ tới; bấm “Đọc lại” nạp snapshot + version + lịch sử mới rồi mới mở lại nút quyết định.
  - Mất kết nối khi ghi (`Uncertain`): không tự gửi lại; cũng dùng `#*-stale-notice`, câu báo là “Chưa rõ … đã lưu hay chưa”.
  - Bấm `Back` trình duyệt hoặc BackLink “Kiểm duyệt & AI”: khôi phục bộ lọc loại mục, `q`, số trang đã tải, `scroll_top` và focus hàng vừa mở.
Accessibility: mỗi trang có đúng một H1 (`#moderation-heading`, `#work-heading`, `#appeal-heading`, `#comment-heading`, `tabindex="-1"`),
  focus chuyển có chủ đích khi điều hướng hoặc `Back`, không tự cướp focus khi đọc lại hoàn tất hay khi phản hồi muộn bị bỏ qua.
Invariants: tại 320 px và 200% chữ không cuộn ngang trong `#adm-main`; lịch sử một ca không trộn lẫn
  với Nhật ký Hệ thống; kết quả Mock #536 luôn ghi rõ là mock bootstrap và không gắn nhãn AI thật.
Compare: 1440 px, 390 px, 320 px; sáng/tối; chữ 100% và 200%; đủ các trạng thái xung đột phiên bản, MOD-14 dừng/bật lại, AI lỗi,
  ẩn/khôi phục nhận xét OP-03 A, từ chối tự gỡ và kết luận phản đối.
```

### Vị trí lý do và cách ra khỏi xung đột

- **Vị trí lý do:**
  - *Lời nhắn hoặc lý do bắt buộc của thao tác* nằm trong hộp xác nhận (`#mod-action-reason`) kèm bộ đếm và lỗi ngay dưới ô nhập. Riêng kết luận phản đối viết lời nhắn ở trang (`#appeal-message`), hộp xác nhận không có ô nhập (R3).
  - *Ghi chú nội bộ ca* (`InternalNote`) nằm ở form riêng bên trong `#work-case-actions` (không gửi cho tác giả).
  - *Lý do trong lịch sử & lời nhắn tác giả* nằm trong `#work-history` / `#comment-history`, ghi rõ `reason_code`, `reason`, `author_message` và trạng thái che theo `MOD-15` hoặc `missing_legacy_evidence`.
- **Cách ra khỏi xung đột (`409` / phiên bản đổi khi đang xem):**
  1. Nếu một bản mới hơn / quyết định khác đã xảy ra (bởi mô phỏng trong fixture hoặc bởi `Plan::Concurrent`), lần bấm xác nhận gửi `expected_version` / `expected_decision_version` cũ bị từ chối.
  2. Dialog đóng ngay; màn chi tiết hiện `#work-stale-notice` / `#appeal-stale-notice` / `#comment-stale-notice` (hoặc `#mod-automation-notice`) và khóa các nút quyết định.
  3. Admin bấm **"Đọc lại"** → tải lại trạng thái, `version` và lịch sử mới nhất → xem lại rồi mới thực hiện quyết định mới (hoặc quay về hàng chờ nếu ca đã đóng).

## LayoutSpec · Phản hồi (PR 3/4 · #835)

Hai luồng Staff khác nhau cùng đổ về một hộp: phản hồi tài khoản/quyền riêng tư/kỹ thuật đi thẳng tới Admin
(`GET /staff/feedback`), còn báo cáo tác phẩm/nhận xét chỉ tới Admin khi Moderator chuyển lên
(`GET /staff/moderation/reports`). Màn gửi báo cáo ở Product Web và hàng chờ Product Moderator thuộc phạm vi riêng.
Bản nháp giữ phương án **B** (danh sách mở trang chi tiết riêng) như PR 1–2.

Ghép thật ở #881 (`apps/vink-admin-web`, `/feedback`): giữ trang chi tiết riêng, nhưng thay hộp gộp có chip loại bằng hai tab theo luồng (CHOICE-01 của #881, A-16). Cập nhật #1459 theo đề xuất R4 (`#1462`, `DESIGN_PROPOSED`, chưa có chữ ký duyệt giao diện của chủ sản phẩm): bỏ ô nhập phiên bản quyết định nội bộ và dialog cũ, thay bằng khu Kết luận trực tiếp theo năm trạng thái cùng liên kết “Về báo cáo” qua tham số `?from=/feedback/escalated/:id` đã kiểm tra (`CHOICE-01` của #1459). Cập nhật #1443 và phần Admin của #1460: dùng tên người (ảnh, tên, `@địa chỉ`, nhãn “Kiểm duyệt viên” chỉ khi có `moderator_grant_id`), hàng phẳng không nền riêng như Thành viên, tiêu đề/tác giả/trạng thái nội dung từ `ReportTarget` (#1469), liên kết tác giả tách khỏi liên kết mở báo cáo, và nút “Xem tác phẩm” khi đang có bản công khai. Theo #1463, chỉ chi tiết báo cáo chuyển lên mới hiện email của tác giả và người viết nhận xét khi được phép hiện danh tính. `UX-02` (“Đã có bản công khai mới”) và `UX-06` (không hiện người chuyển lên trên hàng) đang giữ theo R4 đến khi chủ sản phẩm chốt #1462. Quy tắc đóng báo cáo “Sửa sai → Từ chối” và “Đóng do nội dung đã thay đổi” thuộc #1461 (chưa triển khai ở đây).

```text
LayoutSpec: Vink Admin · Phản hồi (cập nhật #1443, #1459, #1460 Admin theo R4) — hàng phẳng có tiêu đề/tác giả/trạng thái, tên người thay mã ID, khu Kết luận dẫn đúng trang kiểm duyệt (DESIGN_PROPOSED; chủ sản phẩm chưa duyệt giao diện R4)
Context: Admin đã qua Staff session; tác vụ phân biệt hai nguồn việc, nhận diện ngay nội dung bị báo cáo trên danh sách, mở đúng phản hồi,
  đọc lý do chuyển lên (tên người xử lý, không mã kỹ thuật), xử lý nội dung bên trang Kiểm duyệt & AI rồi quay lại đúng báo cáo để ghi kết luận.
Intent: gỡ nội dung và đóng báo cáo là hai lệnh riêng; không bắt Admin đọc UUID hay số phiên bản nội bộ trên mặt chính; chỉ hiện nút kết luận
  mà trạng thái dữ liệu cho phép; giữ lý do viết dở trong bộ nhớ trang theo tài khoản (không ghi vào storage hay URL).
Sources: apps/vink-admin-web/src/feedback/{state.rs,inbox_page.rs,detail_page.rs,mod.rs}, apps/vink-admin-web/src/moderation/{mod.rs,work_page.rs,work_case_page.rs,comment_page.rs},
  apps/vink-admin-web/src/report_return.rs, apps/vink-admin-web/src/drafts.rs, apps/vink-admin-web/src/api.rs (`ReportTarget`), services/vink-app/src/persistence/reports.rs (`recorded_action`), #1443, #1459, #1460, #1462 (R4 Drive folder 18jhv6TbHi-Oeyz6HlFbJdL4NwtNbAVa9).
References: R4 HTML prototype SHA-256 `46fd06715cc18a6a4e333a771d9b3803c6fdc96ba2c111f8342aa43510890a17` (`DESIGN_PROPOSED`, #1462).

Screen #admin — trong vùng cuộn #main
  Column #feedback-page — hộp tiếp nhận
    Row — H1 “Phản hồi” (#feedback-heading) … IconButton #fb-reload “Đọc lại hộp”, đọc lại tab đang mở
    Column #fb-queue-section — H2 “Hộp tiếp nhận theo luồng”
      Region #fb-tabs — Tabs có icon: Phản hồi tài khoản · Báo cáo chuyển lên; trang hẹp thì hai tab bằng nhau trên một hàng, icon trên nhãn
      Region #fb-status-filters (role=group, nhãn “Trạng thái”) — FilterChip có icon, màu như #mod-work-filters: Mọi trạng thái · Cần xử lý · Đã xử lý · Nội dung đã thay đổi (chỉ tab Báo cáo chuyển lên) · Đã bỏ qua
      Notice #fb-filter-scope — chỉ dùng ở Phản hồi tài khoản hoặc App cũ thiếu cờ lọc trên máy chủ. Chỉ hiện khi đang lọc khác “Mọi trạng thái”, có dữ liệu và còn trang chưa tải
      Region #fb-summary (visually-hidden, role=status khi có hàng, aria-live=polite) — tóm tắt số mục cho trình đọc màn hình
      Region #fb-results — ContentRegion: danh sách | đang tải | hộp trống (một tiêu đề căn giữa) | không khớp bộ lọc (“Xóa bộ lọc”) | lỗi có “Thử lại”
        List #fb-list (hàng phẳng ngăn bằng đường 1 px, không nền riêng) → ListItem [data-fb-item=id, data-fb-kind, data-fb-status] → `.vk-admin-row--feedback`:
          - Báo cáo nội dung có `target`: liên kết chính `#fb-item-{id}` (kéo phủ cả hàng, Literata khi có tiêu đề) gồm tiêu đề hoặc “Nhận xét trong “{tên bài}”” / “Tác phẩm không có tiêu đề” / “Tác phẩm không còn công khai”; dòng phụ tác giả/người viết là liên kết riêng không lồng trong liên kết chính; dòng meta gồm lý do và giờ; nhãn trạng thái nội dung (UX-02 giữ “Đã có bản công khai mới” theo R4) và nhãn trạng thái báo cáo (không có `hồ sơ v…`, UUID hay người báo cáo; UX-06 theo R4 chưa hiện người chuyển lên).
          - App cũ thiếu `target`: giữ mã rút gọn đối tượng ở dòng phụ (không có “quyết định đã thấy v…” / “phiên bản đã thấy v…”).
          - Phản hồi tài khoản: loại · lý do, giờ, nhãn loại/lý do và nhãn trạng thái.
        Region #fb-more — “Tải thêm” khi còn trang, kể cả khi chưa có hàng khớp bộ lọc | ListEnd khi đã hết trang và có hàng

  Column #feedback-detail-page — chi tiết một phản hồi
    Region .vk-admin-backbar — BackLink về hộp phản hồi (#fb-back) + “Đọc lại phản hồi / báo cáo” (#fb-reload-detail)
    Region #fb-status — nhãn loại, nhãn trạng thái, nhãn trạng thái nội dung nếu có (không có “hồ sơ v…”)
    Note #fb-new-revision-time — “Tác giả đã đăng bản mới” và giờ địa phương nếu chi tiết có thời điểm công khai bản khác và đích đọc hợp lệ
    Note #fb-current-title-note — “Tiêu đề hiện tại” khi `work_title_matches_reported_revision = false`
    Region #feedback-detail-heading — H1 tiêu đề nội dung (Literata khi có tiêu đề) hoặc “<loại> · <lý do>”
    Region #fb-target-people (báo cáo nội dung khi được phép lộ) — tác giả bài viết / người viết nhận xét (ảnh, tên, `@địa chỉ`, liên kết hồ sơ; thiếu thì “Không rõ tác giả” / “Không rõ người viết”; đã xóa thì “Tài khoản đã xóa” không liên kết). Mỗi người có email đã xác minh hoặc nhãn Bot, chưa có email, đã xóa, chưa đọc được. App cũ thiếu trường thì không thêm dòng.
    Action #fb-view-public-work — nút “Xem tác phẩm” mở `https://vink.forum/w/...` ở tab mới, chỉ hiện với `work_public_path` hợp lệ trỏ đúng tác phẩm. Trạng thái tác phẩm không rõ hoặc không công khai thì ẩn nút
    InlineNotice #fb-stale-notice — khi đọc lại sau 409 hoặc mất ACK bị lỗi: khóa quyết định, nút “Đọc lại báo cáo” (#fb-stale-reload)
    InlineNotice #fb-read-error — đọc chi tiết lỗi, nút “Thử lại”
    Region #fb-reporter — ảnh, tên người gửi (liên kết hồ sơ; thiếu → “Không rõ người gửi”; đã xóa → “Tài khoản đã xóa” không liên kết), `#fb-reporter-email` (hoặc 3 trạng thái vắng email) kèm nút sao chép `#fb-copy-reporter-email`, dòng phụ `@địa chỉ` nếu có (không có mã hồ sơ rút gọn)
    DescriptionList #fb-facts — loại, lý do, liên kết kiểm duyệt `#fb-goto-work` / `#fb-goto-comment` bằng chữ đọc được (chỉ dùng mã rút gọn khi App cũ thiếu `target`; mang `?from=` khi là báo cáo chuyển lên; không có “Phiên bản đã thấy”)
    Disclosure #fb-reference (“Thông tin đối chiếu”, gập sẵn) — mã đầy đủ của hồ sơ, người gửi, tác phẩm, bản gửi, nhận xét, người xử lý và quyền theo từng phiên bản. Mỗi mã có nút sao chép riêng.
    Surface #fb-escalation (chỉ báo cáo nội dung) — H2 “Lý do chuyển lên Admin”: lý do của Moderator, hoặc “Người chuyển lên không ghi lý do”;
      ảnh, tên, `@địa chỉ`, nhãn “Kiểm duyệt viên” chỉ khi có `moderator_grant_id`, và thời điểm (không in `actor=` hay `grant=`)
    Surface #fb-details — H2 “Lời người gửi”: chi tiết người gửi viết, hoặc “Người gửi không viết thêm chi tiết”
    Surface #fb-actions — H2 “Kết luận” (`#fb-actions-heading`, `tabindex="-1"`)
      Region #fb-outcome (tabindex -1) → #fb-notice — thông báo kết quả / lỗi gửi không gắn với trường
      - Tự né (`#fb-recused`): “Bạn là người gửi. Cần quản trị viên khác kết luận.” (không hiện ô nhập hay nút)
      - Phản hồi tài khoản đang mở: ô “Lý do kết luận” (`#fb-resolve-reason` + `#fb-resolve-rule`) + “Ghi đã xử lý” (Filled) + “Bỏ qua báo cáo” (Text); không có “Mở trang kiểm duyệt”
      - Báo cáo chuyển lên đang mở (năm trạng thái, không có ô nhập phiên bản):
        1. Chưa có quyết định phù hợp: “Chưa có quyết định gỡ.” / “Chưa có quyết định ẩn hoặc gỡ.” + nút chính “Mở trang kiểm duyệt” (`#fb-open-moderation`, `<a>` mang `?from=/feedback/escalated/:id`) + “Bỏ qua báo cáo” (`#fb-open-dismiss`; mở ô “Lý do bỏ qua” + “Bỏ qua báo cáo” Filled + “Thôi”)
        2. Có một quyết định phù hợp: thẻ `#fb-candidates` nền thành công (hành động: “Đã thu hồi bản bị báo cáo” / “Đã ẩn nhận xét” / “Đã gỡ nhận xét”, ảnh đại diện, tên người xử lý, vai trò, thời điểm) + ô “Lý do kết luận” + “Ghi đã xử lý” (Filled) + “Bỏ qua báo cáo” (Text)
        3. Có nhiều quyết định phù hợp: nhóm radio `#fb-candidates` (“Chọn quyết định làm căn cứ”, mỗi mục gồm hành động, người, vai trò, giờ thiết bị như thẻ đơn (dự phòng có nhãn UTC); không dùng nhãn “v…”) + ô “Lý do kết luận” + “Ghi đã xử lý” (Filled) + “Bỏ qua báo cáo” (Text)
        4. Không tải được lịch sử: `#fb-candidates` lỗi “Chưa tải được quyết định.” + “Thử lại” (`#fb-candidates-retry`, Tonal) + “Bỏ qua báo cáo” (`#fb-open-dismiss`); không nói “chưa có quyết định” và không hiện “Ghi đã xử lý”
        5. Người khác vừa kết luận / mất ACK: tự đọc lại hồ sơ (không tự gửi lần hai); nếu đã ghi đúng kết luận của mình thì xóa nháp. Nếu người khác đã ghi thì hiện `#fb-conflict-unwritten` (“Kết luận của bạn chưa được ghi.”) trên thẻ `#fb-resolution`, giữ lý do đang viết trong `<details id="fb-unsent-draft" open>` (“Lý do bạn đang viết”) kèm nút “Sao chép” (`#fb-copy-draft`). Nếu đọc lại lỗi thì giữ `#fb-stale-notice` và nút “Đọc lại báo cáo”.
      - Khi đã đóng: thẻ `#fb-resolution` (kết luận: “Đã xử lý” / “Đã bỏ qua”, người xử lý, nhãn “Kiểm duyệt viên” khi có `moderator_grant_id` và “Bạn” khi là mình, thời điểm, lý do; không hiện dòng “v…”) + nút “Về danh sách” (`#fb-back-list`, Tonal, mũi tên quay lại ở đầu)
    Section #fb-history — H2 “Lịch sử xử lý”: #fb-history-list (tên bước không kèm `v…`, thời điểm, người thực hiện kèm ảnh/`@địa chỉ`/nhãn “Kiểm duyệt viên” khi có `moderator_grant_id`, lý do; không in `actor=`/`grant=`/`quyết định liên quan v…`) | #fb-history-empty

  Trang kiểm duyệt đích (`/moderation/works/:id`, `/moderation/cases/:id`, `/moderation/comments/:id`)
    - Khi `?from=` là đường dẫn báo cáo chuyển lên hợp lệ trong Vink Admin (`/feedback/escalated/<id>`): liên kết quay lại đổi thành “Về báo cáo” (`show_destination=true`) và giữ `?from=` khi mở ca can thiệp hoặc mở trang tác phẩm từ ca.
    - Khi mở từ hàng chờ hoặc URL thường (hoặc `?from=` trỏ ra ngoài Vink Admin): bỏ qua `?from=`, giữ nút quay lại “Kiểm duyệt & AI”.

Hierarchy: trang chi tiết đọc theo thứ tự trạng thái → sự kiện → lý do chuyển lên → lời người gửi → kết luận → lịch sử;
  khu Kết luận chỉ hiện trạng thái, người, giờ, ô lý do và nút (không lặp lại tooltip hay đoạn hướng dẫn dư).
Sizing: nội dung tối đa 64 rem; mã dùng `.vk-admin-code` (`overflow-wrap: anywhere`); lời người gửi là `pre` xuống dòng tự nhiên.
Responsive: rộng/vừa/hẹp đổi rail ↔ thanh dưới như PR 1; hai nhóm chip xếp dọc, chip tự xuống dòng; nút hành động xếp dọc và rộng hết cột trong thẻ Kết luận. Khi vùng nội dung hồ sơ hẹp dưới 48 rem, dữ kiện, Kết luận và lịch sử lần lượt xếp một cột cả trên màn hình rộng. Khi cột Kết luận hẹp dưới 16 rem, thẻ giảm đệm ngang, ảnh đại diện, nút radio và biểu tượng xác nhận nằm trên chữ để giữ trọn từ khi tăng cỡ chữ.
Scroll: cuộn chính theo cửa sổ; mở chi tiết lưu `scroll_y` và mục focus vào `fb_queue` để Back trả đúng chỗ.
Themes: sáng/tối dùng token role `--vk-*` có sẵn; không chép mã màu viết thẳng.
States & Interaction:
  - Đổi trạng thái trên hàng chuyển lên với App hỗ trợ lọc thì đọc lại từ trang đầu. Bỏ kết quả cũ, kể cả khi quay về cùng bộ lọc. Hàng được xếp mới nhất trước theo lần gửi.
  - “Về danh sách” sau vòng kiểm duyệt mở lại danh sách báo cáo chuyển lên. Nếu hồ sơ đã được người khác đóng trong lúc đi kiểm duyệt, giữ riêng lý do chưa gửi trong thẻ sao chép.
  - Ghi thành công: cập nhật trạng thái tại chỗ, xóa nháp lý do của báo cáo, đọc lại hồ sơ và đưa focus về `#fb-resolution`.
  - Quay lại từ trang kiểm duyệt qua “Về báo cáo”: đọc lại hồ sơ không tải lại trang, giữ lý do viết dở trong bộ nhớ trang (`Drafts`) đúng tài khoản và đưa focus về `#fb-actions-heading`.
  - `report_decision_mismatch` (409): giữ nguyên lý do đang viết, báo một câu ngắn ở `#fb-resolve-error` và đọc lại hồ sơ một lần để cập nhật quyết định hoặc hiển thị kết luận mới nhất.
  - Người khác vừa xử lý (`report_version_stale` / `report_closed`) hoặc mất kết nối khi ghi: giữ lý do, khóa nút, tự đọc lại một lần (không tự gửi lại `POST /resolve`). Nếu vẫn chưa đọc được thì giữ `#fb-stale-notice` và nút “Đọc lại báo cáo”.
  - Hết phiên / mất quyền: dừng toàn màn, xóa dữ liệu phản hồi và nháp khỏi màn (`Drafts` theo cổng phiên).
Accessibility: mỗi trang đúng một H1 (`#feedback-heading`, `#feedback-detail-heading`, `tabindex="-1"`); nhóm chip và nhóm radio có nhãn;
  danh sách là `ul`; kết quả và tóm tắt qua vùng polite; không chuyển focus vì tải nền hay phản hồi muộn (chỉ chuyển khi người dùng vừa ghi kết luận hoặc vừa bấm “Về báo cáo”).
Invariants: tại 320, 390, 834, 1280 px và 200% chữ không cuộn ngang trong `#main`; danh sách không chứa
  lời người gửi hay mã người gửi; không ghi lý do nháp vào `localStorage`, `sessionStorage` hay URL; một lần ghi cho mỗi lần xác nhận.
Compare: 1280, 834, 390, 320 px; sáng/tối; chữ 100% và 200%; giảm chuyển động; năm trạng thái khu Kết luận.
```

### Vị trí lý do, kết quả và thông báo khi hồ sơ vừa đổi

- **Lý do chuyển lên:** khối `#fb-escalation`, chỉ với báo cáo tác phẩm/nhận xét. Lấy từ mục `escalated` trong `staff.history`; mục không có lý do hiện câu “Người chuyển lên không ghi lý do” thay vì để trống.
- **Lý do của Admin:** ô `#fb-resolve-reason` ngay trong thẻ Kết luận (giữ nháp trong bộ nhớ trang qua `Drafts`, theo tài khoản). Không còn ô nhập phiên bản quyết định; Admin chọn từ danh sách quyết định hợp lệ mà App trả về qua lịch sử.
- **Kết quả:** `#fb-notice` nằm ở đầu khu Kết luận; khi đã đóng, `#fb-resolution` thay chỗ biểu mẫu kèm nút “Về danh sách”.
- **Hồ sơ vừa đổi / mất ACK:** tự đọc lại hồ sơ; nếu người khác đã đóng thì hiện `#fb-conflict-unwritten` (“Kết luận của bạn chưa được ghi.”) kèm tên người đó và khối `#fb-unsent-draft` (“Lý do bạn đang viết”). Nếu đọc lại lỗi thì `#fb-stale-notice` và nút “Đọc lại báo cáo” ở ngay dưới đầu trang giữ khóa thao tác.

| Trạng thái | Hiển thị | Phục hồi |
| --- | --- | --- |
| Hộp đang tải lần đầu | Khung chờ danh sách; `#fb-summary` giữ chỗ, “Đang tải hộp phản hồi…” chỉ cho trình đọc màn hình | Tự hoàn tất |
| Hộp trống | Empty `FirstUse` “Hộp phản hồi đang trống” | — |
| Không khớp bộ lọc | Empty `NoResults` nêu hai bộ lọc + “Xóa bộ lọc” | Về Tất cả loại · Mọi trạng thái |
| Lỗi đọc hộp | Panel lỗi có “Thử lại”; nếu đã có trang trước thì giữ hàng đã tải | Thử lại đúng cursor |
| Phản hồi muộn | Bị bỏ khi bộ lọc đã đổi hoặc đã mở báo cáo khác (kể cả mở lại cùng báo cáo — ABA) | — |
| Chưa có quyết định phù hợp | “Chưa có quyết định gỡ.” / “…ẩn hoặc gỡ.” + “Mở trang kiểm duyệt” (Filled) + “Bỏ qua báo cáo” (Text) | Mở trang kiểm duyệt hoặc bỏ qua |
| Có một quyết định phù hợp | Thẻ quyết định (hành động, người, vai trò, giờ) + ô lý do + “Ghi đã xử lý” (Filled) + “Bỏ qua báo cáo” (Text) | Ghi kết luận |
| Có nhiều quyết định phù hợp | Nhóm radio “Chọn quyết định làm căn cứ” + ô lý do + “Ghi đã xử lý” + “Bỏ qua báo cáo” | Chọn rồi ghi kết luận |
| Lỗi tải lịch sử đối tượng | “Chưa tải được quyết định.” + “Thử lại” (Tonal) + “Bỏ qua báo cáo” (Text), không hiện “Ghi đã xử lý” | “Thử lại” |
| Đang gửi quyết định | Nút đang bấm Pending; nút còn lại khóa; lần bấm thứ hai không tạo yêu cầu | Chờ phản hồi |
| Lỗi sửa được (`report_decision_mismatch`, `invalid`, lý do trống) | Lỗi ngắn tại `#fb-resolve-error` hoặc dưới `#fb-resolve-reason`, giữ nguyên lý do; mismatch tự tải lại danh sách quyết định | Sửa / chọn lại rồi gửi |
| Người khác vừa xử lý (`report_version_stale` / `report_closed`) hoặc mất ACK | Tự đọc lại không gửi lần hai; nếu đã đóng bởi người khác thì hiện “Kết luận của bạn chưa được ghi.” + tên người + “Lý do bạn đang viết” | Đọc lại báo cáo nếu lần tự đọc lại lỗi |
| Hết phiên / mất quyền | Cổng `#adm-gate-expired` / `#adm-gate-lost`; dữ liệu phản hồi và nháp trong `Drafts` bị xóa | Đăng nhập lại |

## LayoutSpec · R3: Tổng quan, hồ sơ, Hệ thống, hộp thoại và trạng thái trang (#1353)

Phạm vi [#1353](https://github.com/loveoverflowcom/vink/issues/1353), lát 5/6 của Admin R3; thay LayoutSpec Hệ thống và Nhật ký
r1 (#836, #882). Chủ sản phẩm duyệt ngày 27/12/2026 bằng câu “Duyệt cả hai” cho đúng hai bộ ảnh, theo digest ghi ở #1353:

| Bộ ảnh | Digest |
| --- | --- |
| [04 · Tổng quan, thành viên, hệ thống](https://drive.google.com/drive/folders/1t81T1j9ztUu1x0hd1U0wnagb2rPpf8Xt) | `faa5313e82a61686fdc1f64f3efe357e96cc831a4b95d7fddeb3158e7adf53c4` |
| [05 · Hộp thoại, xác thực, trạng thái](https://drive.google.com/drive/folders/1EP4atU1d_rm0nTUFSuTbkUjVvToBBj77) | `93bf5e7f11d677ae4283408c49757be0909975a61b127db08ef036dd8cba3564` |

Caller: [`pages.rs`](../../../apps/vink-admin-web/src/pages.rs), [`members/profile_page.rs`](../../../apps/vink-admin-web/src/members/profile_page.rs),
[`system/`](../../../apps/vink-admin-web/src/system/mod.rs), [`automation/`](../../../apps/vink-admin-web/src/automation/mod.rs), [`ask.rs`](../../../apps/vink-admin-web/src/ask.rs), [`ask_dialog.rs`](../../../apps/vink-admin-web/src/ask_dialog.rs), [`reauth.rs`](../../../apps/vink-admin-web/src/reauth.rs),
[`drafts.rs`](../../../apps/vink-admin-web/src/drafts.rs), [`lib.rs`](../../../apps/vink-admin-web/src/lib.rs).

```text
LayoutSpec: Vink Admin R3 — Tổng quan, 404, hồ sơ, Hệ thống, Nhật ký, hộp thoại, trạng thái trang
Region #main — cuộn chính, trong shell bốn nhóm
  Page #overview-page
    H1 “Tổng quan”
    Banner “Đang dừng tự động duyệt” + nút “Chạy lại” — chỉ khi App báo đang dừng
    List — bốn thẻ liên kết, hai cột khi đủ chỗ; mỗi thẻ có ô biểu tượng, tên, mũi tên: Kiểm duyệt & AI · Thành viên · Phản hồi · Hệ thống; không câu mô tả, không lời chào
      Thẻ Kiểm duyệt & AI: #overview-comments-waiting
  Page #not-found-page — H1 “Không tìm thấy trang này”, nút “Về Tổng quan”
    Không tìm thấy thành viên hoặc trang → focus vào chính H1. Phản hồi đến muộn giữ nguyên focus nếu đã chuyển sang nút khác.
  Page #profile-page
    BackLink “Thành viên”
    Header — không nền thẻ: ảnh, H1 #profile-heading (thêm “(Bạn)” khi là chính mình), #profile-email-row (`#profile-email` + nút `#profile-copy-email` khi đã xác minh), #profile-handle, #profile-standing.
      Tên và email đã xác minh là thông tin nhận diện chính (`VDR-ADMIN-MEMBER-IDENTITY@r1`, `PRODUCT_CONFIRMED`). `@địa chỉ` có thể thay đổi nên chỉ là thông tin phụ.
      Dòng phụ nhỏ và nhạt hơn ghi `@địa chỉ` hoặc “Chưa có địa chỉ”. Mã thành viên đầy đủ nằm trong khối gập `#profile-reference` (“Thông tin đối chiếu”) kèm nút `#profile-copy-id`; không lấy UUID thay email.
    Hai thẻ cạnh nhau khi đủ chỗ; trạng thái là nhãn ở cuối dòng tiêu đề, có chữ và biểu tượng
      Card #profile-moderator — #moderator-status, #moderator-notice, các nút
      Card #profile-seat — #seat-status, #seat-notice, nút
    Card #moderator-groups — mỗi nhóm một dòng; chỉ khi có nhóm. Nhóm không cấp quyền Moderator
  Page #system-page — H1 “Hệ thống”
    Card “Phiên của bạn” — ảnh, tên, @địa chỉ, “Xác thực gần nhất”, “Phiên hết hạn”, “Xác thực lại”, “Đăng xuất”
    Card “Vận hành” — #system-status-facts: “Chế độ duyệt tác phẩm”, “Bộ đánh giá”, “Việc nền bị lỗi”,
      “Đăng nhập quản trị mới”; nút #system-policy “Đổi chế độ duyệt” mở hộp thoại; “Thử lại” khi đọc lỗi
      Cạnh tên chế độ có nhãn #system-automation-mode “Đang chạy” (success) hoặc “Đang dừng” (error), có biểu tượng; chưa rõ thì không có nhãn.
      Khi đang dừng, trang này không có “Chạy lại”; nút đó ở Tổng quan và Kiểm duyệt & AI
    Hai thẻ cạnh nhau cao bằng nhau, hàng nút thẳng nhau. Mỗi dữ kiện một dòng: tên bên trái, giá trị bên phải; thiếu chỗ thì giá trị xuống dưới tên
    Nav “Công cụ hệ thống” — hai hàng nối liền, mỗi hàng có biểu tượng, tên và mũi tên: “Nhật ký quản trị” · “Thống kê”
    Nav “Công cụ hệ thống” — hai dòng liên kết “Nhật ký quản trị”, “Thống kê”
  Page #audit-page — BackLink “Hệ thống”; H1 “Nhật ký” … IconButton #audit-reload “Đọc lại”
    Form #audit-filters — luôn hiện: ô tìm #audit-actor (chọn người) cao 56px, rồi ba chip mở danh sách “Hành động”, “Đối tượng”, “Ngày”; thiếu chỗ thì chip xuống dòng. Chip đang lọc hiện giá trị đã chọn, dấu ✓ và màu đã chọn
      Người đã chọn là một chip có ảnh, tên và nút bỏ chọn, thay cho ô tìm
      Menu #audit-action, #audit-target — một lựa chọn, mục đầu là “Mọi hành động”, “Mọi đối tượng”
      Panel #audit-days-panel — “Mọi ngày”, “Hôm nay”, “7 ngày qua”, “30 ngày qua”, rồi hai ô “Từ ngày”, “Đến hết ngày”
      Nút #audit-reset “Xóa bộ lọc” — chỉ khi đang lọc
    Region #audit-results — #audit-list: mỗi ngày một tiêu đề (“Hôm nay”, “Hôm qua”, “24/12/2026”) và các hàng phẳng ngăn bằng nét 1 px. Ngày theo kiểu `section`, nổi hơn tên việc; giờ theo cỡ `label`, nhạt hơn
      Hàng — giờ | việc, người thực hiện kèm vai trò | đối tượng | nhãn kết quả khi có, sát mép phải. Khi hẹp: nhãn đứng ngay sau tên việc, đối tượng xuống dòng dưới
    Text #audit-count “25+ sự kiện” trên danh sách. #audit-summary nói đủ câu cho trình đọc màn hình
    “Tải thêm” ở cuối; trang kế lỗi thì báo ngay trên nút này
  Overlay — hộp xác nhận, #reauth-dialog, #member-overtaken (quyền vừa đổi)
Trạng thái cả trang (thay toàn bộ shell) — hết phiên, mất ghế, chưa kiểm tra được phiên. Cùng 404 và mục không tìm thấy,
  và danh sách Nhật ký trống hoặc lỗi, dùng một bố cục giữa trang: ô biểu tượng, H1, tối đa một câu, nút
Responsive: rail khi rộng, thanh dưới khi hẹp. Thẻ hồ sơ và Hệ thống xếp hai cột khi đủ chỗ, một cột khi hẹp;
  thứ tự đọc giữ nguyên. Danh sách chọn người phủ lên các ô lọc bên dưới, không đẩy trang.
Themes: sáng/tối cùng cấu trúc, màu theo role. Mọi trạng thái có chữ.
Interaction: đóng hộp thoại trả focus về nút đã mở. Chọn người xong focus ở nút bỏ chọn; bỏ chọn trả focus về ô nhập.
Invariants: 320 px và chữ 200% không cuộn ngang; mục tiêu chạm ≥ 44 px; không style nội tuyến.
Compare: 390, 834, 1280 px; chữ 200%; sáng/tối; bàn phím; trình đọc màn hình.
```

**Số trên Tổng quan.** `#overview-comments-waiting` đọc `pending_total` của hàng chờ nhận xét với `limit=1`: lớn hơn 0 hiện
“12 nhận xét đang chờ”, bằng 0 không ghi gì, đọc lỗi hiện “Chưa tải được số đang chờ”. API chưa trả tổng số bài và phản đối nên không hiện số nào cho hai loại đó.

**Quyền Moderator trên hồ sơ**

| Trạng thái | Chữ | Thao tác |
| --- | --- | --- |
| Chưa có quyền | “Chưa có” | “Bổ nhiệm” |
| Có thời hạn | “Tới 19/01/2027” | “Gia hạn”, “Thu hồi quyền” |
| Vô hạn | “Vô hạn” | “Đổi thời hạn” (khóa), “Thu hồi quyền” |
| Đã hết hạn | “Hết hạn 02/12/2026” | “Bổ nhiệm lại” |
| Đang bị đình chỉ | “Chưa dùng được: tài khoản đang bị đình chỉ.” | “Thu hồi quyền” |
| Tài khoản đã xóa | “Tài khoản đã xóa” | — |

Tài khoản bị đình chỉ hiện câu trên trong nhãn cảnh báo. Ngày theo múi giờ của trình duyệt. App chỉ kéo dài thời hạn: `PATCH …/moderator` từ chối đặt hạn cho bổ nhiệm vô hạn
(`appointment_not_renewable`). Vì vậy “Đổi thời hạn” khóa kèm lý do “Muốn đặt hạn, hãy thu hồi rồi bổ nhiệm lại.” cho tới khi App có lệnh này.
“Bổ nhiệm lại” dùng `PATCH`, vì App còn giữ bổ nhiệm đã hết hạn. Lựa chọn hạn không dài hơn hạn hiện tại không được đưa ra.

**Ghế Admin.** “Chưa có” → “Cấp ghế”; “Đang có ghế” → “Thu hồi ghế”; “Ghế Admin duy nhất” → “Thu hồi ghế cuối”, chỉ cho chính người giữ ghế.

**Giá trị ở Hệ thống.** Số 0 App trả hiện là 0. App báo chưa cấu hình bộ đánh giá hiện “Không có”. Đọc lỗi hoặc trường vắng hiện
“Chưa đọc được”, không bao giờ là “Không có” hay 0.

**Chọn người trong Nhật ký** ([`people_picker.rs`](../../../apps/vink-admin-web/src/system/people_picker.rs)). Từ hai ký tự, sau 300 ms ngừng gõ,
gọi `GET /members?q=…&limit=10`; dán `principal_id` đầy đủ thì đọc `GET /members/{principal_id}`. Không gọi khi bộ gõ đang ghép chữ; kết quả
của chữ cũ bị bỏ. `role="combobox"` và `role="listbox"`, dùng phím lên, xuống, Enter, Escape; chỉ người đã chọn vào `actor`. Không có người khớp:
“Không tìm thấy thành viên.” Thành phần nằm trong `system/` (CHOICE-01 A) vì Vink Admin chỉ có một nơi dùng.

**Hàng Nhật ký.** Người hiện bằng tên và liên kết hồ sơ; đối tượng khác hiện loại và mã rút gọn, có liên kết khi Vink Admin có màn của nó. Bản ghi cũ
thiếu người thực hiện hiện “Không ghi nhận (bản ghi cũ)”. Nhãn kết quả ở mép phải như Phản hồi và Thành viên, khi hẹp thì ngay sau tên việc; nhiều loại sự kiện (quyền, ghế, nhóm, nhận xét) không bao giờ có kết quả nên hàng đó không ghi gì. Chính mình hiện “Bạn”. Chưa có dữ liệu hiện “Nhật ký đang trống”. Khi lọc không khớp hiện “Không có sự kiện khớp”, “Xóa bộ lọc”. Lỗi: “Chưa tải được nhật ký.”,
“Thử lại”. Đổi bộ lọc bỏ cursor cũ; danh sách và bộ lọc giữ trong shell khi rời rồi quay lại.

**Bộ lọc Nhật ký.** Ngày 30/12/2026 chủ sản phẩm duyệt hai phác thảo thay ảnh 04-09 và 04-10 bằng câu “Duyệt, tạo PR từ latest develop”; bản gộp HTML và WebP ở
[04b · Nhật ký quản trị](https://drive.google.com/drive/folders/18KW8iwPt5xHvE31Ce1dCD4IWpNcWLzAE). Ảnh 04-11 (trống, lỗi) vẫn dùng, riêng ô “Từ ngày” nay nằm trong khung chọn ngày.
Ngày 01/01/2027 chủ sản phẩm xem mock đối chiếu với Kiểm duyệt và Phản hồi rồi chọn “Làm phương án A: Chip mở danh sách, hàng phẳng, sửa cả hai lỗi”. Phương án này thắng 04b ở dáng bộ lọc, dáng hàng và
bề rộng trang; bỏ nút gập “Lọc nhật ký” vì nó che bộ lọc đang bật khi quay lại trang trên điện thoại. Trong danh sách của chip, gõ một chữ cái thì tới mục kế tiếp bắt đầu bằng chữ đó.
Không có nút “Áp dụng”: chọn người, hành động, đối tượng hoặc mốc ngày là đọc lại trang đầu. Ngày gõ tay chỉ lọc khi cả hai ô đọc được;
rời ô hoặc Enter khi sai thì hiện “Viết theo dạng 26/12/2026.” hay “Ngày kết thúc phải từ ngày bắt đầu trở đi.”, không gọi API. Ngày bị bỏ qua khi múi giờ đổi mốc cũng không gửi lên App, ô nhập báo “Ngày này không có trong múi giờ của bạn.” Đóng khung ngày bỏ chữ chưa hợp lệ.
Ngày tính theo múi giờ của trình duyệt, như giờ trong danh sách; “7 ngày qua” gồm cả hôm nay. `until` gửi đầu ngày kế tiếp vì App loại trừ mốc này.
Chọn mốc ngày hoặc Escape trả focus về `#audit-days`; “Xóa bộ lọc” đưa focus về `#audit-heading`.

**Hộp thoại.** Nhãn “Lời nhắn” chỉ dùng khi App đưa chữ đó tới người dùng. Còn lại là “Lý do nội bộ”, chỉ có trong lịch sử của Admin.

| Hộp thoại | Câu hậu quả | Nhãn ô nhập | Trường API | Giới hạn |
| --- | --- | --- | --- | --- |
| “Từ chối nhận xét này?” | — | “Lời nhắn gửi người viết” | `decisions.reason` | 500 |
| “Ẩn nhận xét này?” | “Có thể khôi phục sau.” | “Lời nhắn gửi người viết” | `hide.reason` | 500 |
| “Khôi phục nhận xét này?” | — | “Lý do nội bộ” | `restore.reason` | 500 |
| “Gỡ bỏ nhận xét này?” | “Không khôi phục được.” | “Lời nhắn gửi người viết” | `decisions.reason` | 500 |
| “Thu hồi bản đang công khai?” | “Tác giả vẫn giữ bài và bản nháp.” | “Lời nhắn gửi tác giả” | `unpublish.reason` | 240 |
| “Đổi quyết định thành duyệt?” | — | “Lời nhắn gửi tác giả” | `corrections.reason` | 240 |
| “Đổi quyết định thành từ chối?” | “Bản đang công khai sẽ bị rút.” | “Lời nhắn gửi tác giả” | `corrections.reason` | 240 |
| “Tiếp quản bài này?” | “{người đang duyệt} sẽ mất lượt duyệt.” | “Lý do nội bộ” | `takeover.reason` | 240 |
| “Thôi duyệt bài này?” (chỉ khi đã viết lời nhắn) | “Lời nhắn đang viết sẽ mất.” | — | — | — |
| “Giữ nguyên quyết định?” | “Tác giả không phản đối tiếp được.” | — (lời nhắn viết ở `#appeal-message`) | `conclude.reason` | 240 |
| “Đảo quyết định?” | “Bài công khai ngay nếu tác giả vẫn muốn đăng.” | — (lời nhắn viết ở `#appeal-message`) | `conclude.reason` | 240 |
| “Dừng tự động duyệt?” | “Mọi bài sẽ chờ người duyệt.” | “Lý do nội bộ” | `mode.reason` | 240 |
| “Chạy lại tự động duyệt?” | “Chỉ áp dụng cho bài gửi từ giờ.” | “Lý do nội bộ” | `mode.reason` | 240 |
| “Đổi chế độ duyệt tác phẩm” | “Chỉ áp dụng cho bài gửi từ giờ.” | “Lý do nội bộ” | `mode.reason` | 240 |
| “Bổ nhiệm … làm Moderator?” | — | “Lý do nội bộ” | `moderator.reason` | 200 |
| “Gia hạn quyền Moderator của …?” | — | “Lý do nội bộ” | `moderator.reason` | 200 |
| “Thu hồi quyền Moderator của …?” | “Bài đang duyệt dở trở lại hàng chờ.” | “Lý do nội bộ” | `moderator.reason` | 200 |
| “Cấp ghế Admin cho …?” | “Không kèm quyền Moderator.” | “Lý do nội bộ” | `admin-seats.reason` | 200 |
| “Thu hồi ghế Admin của …?” | “Bạn sẽ mất quyền vào Vink Admin ngay.” khi là chính mình | “Lý do nội bộ” | `admin-seats.reason` | 200 |

Nút xác nhận mang tên việc: “Ẩn nhận xét”, “Gỡ bỏ”, “Thu hồi”, “Tiếp quản”, “Dừng ngay”, “Đổi chế độ”, “Thu hồi quyền”. Việc App luôn đòi xác thực
gần đây (chạy lại, bổ nhiệm, gia hạn, cấp ghế) ghi “Tiếp tục”. Thời hạn chọn bằng radio gốc trên một hàng gọn, xuống dòng khi thiếu chỗ.
Vùng bấm cao ít nhất 48 px. Phím mũi tên đổi lựa chọn, dấu gạch dưới chỉ lựa chọn hiện tại kể cả khi bật màu tương phản cao.
Với thiết lập tự động, chế độ duyệt chọn bằng thẻ radio có câu giải thích (`RadioGroup` kiểu `Tiles`): ba thẻ nối liền, thẻ đang chọn
đậm hơn và giữ nguyên hình dạng. Chế độ đang dùng được chọn sẵn và nút
khóa tới khi chọn chế độ khác. Chỉ hộp dừng khẩn cấp có ô cảnh báo. Đang gửi: “Đang gửi…”.
Mọi hộp xác nhận dùng chung một khung (`AskConfirm` trên `ConfirmDialog`). Tiêu đề dùng chữ giao diện (vai trò `page-title`). Ô nhập
kiểu gạch chân, mở một dòng rồi cao dần theo chữ, tối đa tám dòng; ô `#appeal-message` ở trang phản đối dùng cùng ô này. Hộp mở ở nút
“Hủy”; khi nội dung dài hơn khung nhìn thì mở ở tiêu đề.
“Hủy” ở mọi hộp thoại, kể cả xác thực lại, dùng `Tonal` với nền pha 12% `primary` vào mặt hộp thoại, vì `secondary-container`
gần trùng nền hộp thoại sáng. Nút xác nhận vẫn là nút nổi nhất.

**Xác thực lại.** `#reauth-dialog` có tiêu đề và một dòng mô tả ngay dưới, rồi tới khối tài khoản và ô nhập. Không có chỉ báo bước.
[Bố cục và chuyển bước](../accounts/admin-auth-design.md#hộp-thoại-xác-thực-lại)

| Bước | Tiêu đề | Mô tả | Nội dung | Nút |
| --- | --- | --- | --- | --- |
| Mật khẩu | “Xác thực lại” | “Để tiếp tục: **Bổ nhiệm Bùi Đăng Khoa làm Moderator, 90 ngày**”; “Thao tác nhạy cảm cần bạn xác thực trong 5 phút gần nhất.” khi không có việc chờ | Ảnh, tên, `@địa chỉ`; mật khẩu | “Hủy”, “Tiếp tục” |
| Mã | “Nhập mã email” | “Mã 6 chữ số đã gửi tới email của bạn.” | “Mã email”, “Hết hạn lúc 14:32”; mã sai thêm “Lấy mã mới” | “Quay lại”, tên việc (“Bổ nhiệm”); “Xác nhận” khi không có việc chờ |
| Mã không còn dùng được | “Mã đã hết hạn” | Như bước mật khẩu | — | “Hủy”, “Lấy mã mới” (về bước mật khẩu) |

Escape hủy việc ở mọi bước. Trang đăng nhập giữ bố cục riêng. Xác thực xong, trang đọc lại hồ sơ, ghế hoặc phiên bản
hiện hành rồi gửi việc đó đúng một lần. Quyền vừa đổi thì không gửi: “Chưa bổ nhiệm được”, “Quyền của {tên} vừa thay đổi.”, “Xem hồ sơ”.

**Khác với ảnh duyệt.** Số việc nền bị lỗi bằng 0 hiện “0” theo AC-03, ảnh ghi “Không có”. Thứ tự nhóm, logo và nhãn “Admin” trên thanh điều hướng, và
thẻ tự động duyệt ở Kiểm duyệt & AI không thuộc lát này. Ô mã sáu số giữ mẫu gạch chân dùng chung.

**Trạng thái cả trang**

| Trạng thái | Chữ và nút |
| --- | --- |
| Hết phiên | “Phiên quản trị đã hết”; “Chữ đang viết chưa được gửi.” chỉ khi có chữ; “Đăng nhập lại” |
| Mất ghế Admin | “Ghế Admin của bạn đã bị thu hồi”, “Về vink.forum”, “Đăng xuất”. Dữ liệu quản trị rời khỏi màn |
| Chưa kiểm tra được phiên | “Chưa kiểm tra được phiên”, “Thử lại” |
| Không có mục theo mã | “Không tìm thấy nhận xét này” (tương tự cho bài, phản đối), “Về hàng chờ” |
| Mất mạng | “Mất kết nối. Đang xem bản lúc 14:20.”, “Thử lại”; giờ là lần cuối App trả lời |
| Vừa làm xong | Thông báo ngắn trong vùng `aria-live="polite"`, ví dụ “Đã ẩn nhận xét.” |

**Chữ đang viết khi hết phiên.** Chỉ nằm trong bộ nhớ của trang, theo đúng tài khoản và đúng hộp thoại hoặc hồ sơ. Cùng tài khoản đăng nhập lại rồi mở lại
chỗ đó thì thấy chữ cũ; không tự gửi. Đăng xuất, mất ghế hoặc tài khoản khác thì xóa. Không ghi browser storage.

## LayoutSpec · R3: bài và tài khoản bot (#1277)

Phạm vi [#1277](https://github.com/loveoverflowcom/vink/issues/1277), lát 02B của [EPIC #1269](https://github.com/loveoverflowcom/vink/issues/1269).
Phần này đặt lên bố cục hàng chờ, màn duyệt ([#1352](https://github.com/loveoverflowcom/vink/issues/1352)) và [hồ sơ thành viên](#layoutspec--r3-tổng-quan-hồ-sơ-hệ-thống-hộp-thoại-và-trạng-thái-trang-1353), không tạo bố cục thứ hai.
Quy tắc thuộc [MOD-17](README.md#mod-17) và [đặc tả tài khoản bot](../accounts/bot-accounts.md).

- D4 · Hàng chờ ([#1292](https://github.com/loveoverflowcom/vink/issues/1292)) — `web` trong [Vink Admin](../../../apps/vink-admin-web/src/moderation/hub_page.rs).
- D5 · Chi tiết ca ([#1292](https://github.com/loveoverflowcom/vink/issues/1292)) — `web` trong [Vink Admin](../../../apps/vink-admin-web/src/moderation/work_case_page/bot.rs).
- D7 · Danh sách và hồ sơ thành viên ([#1293](https://github.com/loveoverflowcom/vink/issues/1293)) — `web` trong [Vink Admin](../../../apps/vink-admin-web/src/members).

### Trạng thái duyệt phần bot

Chủ sản phẩm duyệt trong phiên Claude Code ngày 28/12/2026 bằng hai dòng “Ký cả 7 mục” và “Duyệt bộ ảnh 03 kèm sáu mục theo đề xuất; mình viết LayoutSpec, chưa ký VDR”.
Bộ ảnh: [03 · Bài và tài khoản bot](https://drive.google.com/drive/folders/1kkOruBH69Eo0P0ab7mLBFKXzjCA5aKGY), 11 ảnh, digest `ade1cb652f4730aaae47a32ecf9a056a3c259bc4973dc97b80bb5fd6d86c3c4d`.

| Mục đã ký | Nội dung | Hạng mục |
| --- | --- | --- |
| 1 | Bộ ảnh 03 theo digest trên | D4, D5, D7 |
| 2 | Q1: chữ “Bot”. N12: chuyển hoặc trả ca không đổi mức duyệt. N13: lý do biên tập chỉ dùng để từ chối bản đang chờ | D4, D5, D7 |
| 3 | Hồ sơ bot có câu “Bot không thể làm Moderator hoặc giữ ghế Admin.” | D7 |
| 4 | Bài bot luôn ghi mức ở hàng chờ và chi tiết ca, trừ trường hợp ở mục 9. Trên thẻ, mức nằm ở hàng tác giả, góc phải dành cho trạng thái giữ ca | D4, D5 |
| 5 | Hai bộ lọc mức chia trọn hàng chờ, chỉ chọn một, kết hợp được với “Bài của bot” | D4 |
| 6 | Bài bot không ghi nguồn ca | D4 |
| 7 | Mất ghế Admin dùng trạng thái cả trang đã duyệt ngày 27/12/2026 | D5 |

Cùng ngày, sau khi đặc tả được viết, chủ sản phẩm trả lời “Duyệt, mở PR” và “Duyệt †, ẩn mức khi đã chuyển Admin; commit, push và mở PR”:

| Mục bổ sung | Nội dung | Hạng mục |
| --- | --- | --- |
| 8 | Chữ và hành vi đánh dấu † bên dưới | D4, D5, D7 |
| 9 | Ẩn nhãn mức trong lúc ca ở trạng thái đã chuyển Admin. Mức đã lưu không đổi | D4, D5 |

Các mục 3–9 thắng ảnh ở chỗ khác nhau. Các lời duyệt này không ký `VDR-BOT-ACCOUNT@r2` hay `VDR-REVIEW-LEVEL@r1`; quyết định hiện hành là [VDR-BOT-ACCOUNT@r3](../../decisions/signoffs/account/VDR-BOT-ACCOUNT.r3.toml) và [VDR-REVIEW-LEVEL@r2](../../decisions/signoffs/moderation/VDR-REVIEW-LEVEL.r2.toml).
Dấu † là chỗ ảnh không vẽ: đã duyệt theo chữ ở đây, chưa có ảnh để đối chiếu.

```text
LayoutSpec: Vink Admin R3 — bài và tài khoản bot; chủ sản phẩm duyệt 28/12/2026
Region #main — cuộn chính, trong shell bốn nhóm
  Page #moderation-page, tab “Tác phẩm” (D4)
    Row — H1 … IconButton #mod-reload “Đọc lại”, đọc lại cả chế độ duyệt lẫn tab đang mở
    Card #mod-automation — chế độ duyệt, “Đổi chế độ”, “Dừng khẩn”; khi đang dừng chỉ có “Chạy lại”
    #mod-tabs có icon; trang hẹp thì ba tab bằng nhau trên một hàng, icon trên nhãn
    Row #mod-queue-tools — SearchBar #mod-q, rồi #mod-work-filters: “Cần Admin duyệt” | “Moderator duyệt được” · “Bài của bot”; thiếu chỗ thì chip xuống dưới ô tìm
    Text #mod-summary — “25+ tác phẩm”
    List #mod-list — hàng phẳng trên nền trang, mỗi hàng là một liên kết
      Row — thời điểm gửi … trạng thái giữ ca (góc phải; chưa ai giữ thì trống)
      Tên bài · trích đoạn
      Row — ảnh, bút danh, #bot-label … mức duyệt (bài bot) hoặc lý do cần người duyệt (bài thành viên)
  Page #work-case-page (D5)
    Region — thời điểm gửi, H1 tên bài, ảnh, bút danh, #bot-label, nguyên văn bản gửi
    Card #work-decision — khung bên
      Row — ai đang giữ ca, “Thôi duyệt”
      Mức duyệt — chỉ bài bot, ẩn khi ca đã chuyển Admin
      Choice #work-verdict — “Duyệt” | “Từ chối”
      Choice #work-reason-kind — “Vi phạm quy tắc” | “Lý do biên tập”; chỉ bài bot, sau khi chọn Từ chối
      TextArea #work-author-message — “Lời nhắn gửi tác giả”, đếm 0/240; sau khi chọn Từ chối
      Notice — lý do khóa, lỗi hoặc xung đột, ngay trên nút gửi
      Nút gửi — “Duyệt và công khai” hoặc “Từ chối”; chỉ hiện sau khi chọn
    Disclosure #work-case-notes “Ghi chú nội bộ” · “Lịch sử bản này” · “Thông tin đối chiếu” — gập sẵn
  Page #members-page (D7) — #bot-label ngay sau bút danh; nhãn vai trò và đình chỉ giữ ở cuối hàng
  Page #profile-page của bot (D7)
    Header — ảnh, H1 bút danh, #bot-label cỡ hồ sơ, @địa chỉ
    Card #profile-account — “Loại tài khoản: Bot”, “Trạng thái”, #profile-bot-notice
    Không có Card #profile-moderator, #profile-seat và #moderator-groups
```

### D4 · Hàng chờ có bài bot

Ngày 31/12/2026, chủ sản phẩm yêu cầu vẽ lại hàng chờ sau khi xem ảnh chụp: thêm icon và phân cấp cho phần đầu, bỏ dòng giải thích ô lọc,
chỉ ghi “số tác phẩm”, và chuyển từng mục sang kiểu phẳng như Product. Cùng ngày, chủ sản phẩm xem mock và chọn “Khung mới + A”.
Phần dưới đây thắng bộ ảnh 03 và phần cấu hình trong LayoutSpec r1 ở các chỗ đó.

- **Khung chế độ duyệt:** tên chế độ, câu giải thích và, khi cần, một dòng `#automation-note` nói ai đang thật sự xét bài mới (AI giả lập, AI chưa sẵn sàng, chưa rõ).
  Không hiện mã phiên bản, tên evaluator hay số issue. “Đổi chế độ” (`Tonal`) mở cùng hộp thoại với trang Hệ thống. “Dừng khẩn” (`DangerText`) luôn hiện khi đang chạy; nền đỏ đặc chỉ ở nút xác nhận trong hộp thoại.
  Khi đang dừng, cả khung dùng `error-container` và chỉ có “Chạy lại”; vẫn đổi chế độ được ở trang Hệ thống. Lỗi đọc có “Thử lại” tại chỗ.

- **Phân cấp phần đầu:** tab đang chọn dùng `primary-container`; ô tìm cao 56 px chiếm phần rộng còn lại; chip nghỉ dùng `surface-container-high`,
  chip đang chọn dùng `primary-container` và dấu ✓ thay icon. Ba tab và ba chip đều có icon. Khi cuộn tới, vùng này cách mép trên `--vk-space-6`.
- **Số lượng:** `#mod-summary` ghi số hàng đang hiện, thêm “+” khi còn trang chưa tải (“25+ tác phẩm”, “32 tác phẩm”). Danh sách rỗng hoặc lỗi thì ẩn dòng này.
  Dòng này là nhãn của danh sách: `type.label` màu `on-surface`, cách hàng đầu 20 px.
  Phạm vi của ô tìm nằm trong tên đọc “Lọc nhanh trong các mục đã tải” và trong thông báo không khớp.
- **Hàng phẳng** theo [hàng bài của Product](../discovery/work-list-design.md): không nền thẻ, nét 1 px `outline-variant` giữa các hàng, nhan đề `type.card-title`,
  trích đoạn tối đa hai dòng, bút danh `type.label`. Ba tab dùng chung `QueueRow`. Hàng Nhận xét và Phản đối không ghi phiên bản hay mã bản gửi; trang chi tiết vẫn có.
- **Nền của trạng thái:** chỉ “Cần Admin duyệt”, “Đã chuyển Admin”, “Tự né” (cảnh báo) và “Bạn đang duyệt” (`primary-container`) có nền. Các trạng thái khác là chữ phụ.

- **Nhãn Bot** theo hình thức [D1](../accounts/bot-label-design.md#d1--viên-nhãn), là chữ tĩnh trong liên kết của thẻ. Icon là `smart_toy` của Material, khác nét robot trong ảnh 03. Tên đọc của thẻ gồm bút danh rồi “Bot”.
  Chỉ hiện khi `author_kind = "bot"`; thiếu trường hoặc giá trị lạ thì không hiện. Bút danh trùng một thành viên vẫn phân biệt bằng nhãn này.
- **Mức duyệt** đọc từ `review_level`, chỉ hiện ở bài bot: `admin` là “Cần Admin duyệt”, nền cảnh báo và khiên; `moderator` là “Moderator duyệt được”, chữ phụ không nền.
  Giá trị khác hoặc vắng thì không ghi mức, không suy ra mức thấp hơn †.
- **Trạng thái giữ ca** dùng chữ của R3: “Bạn đang duyệt”, “Người khác đang duyệt”, “Đã chuyển Admin”, “Bạn không xử lý được”. Trạng thái này và mức có thể cùng hiện,
  trừ “Đã chuyển Admin” (`state = escalated`): lúc đó ẩn mức, vì chỉ Admin nhận được ca. Admin tiếp quản hoặc ca trở lại hàng chờ thì mức hiện lại.
- **Nguồn ca:** bài thành viên giữ “AI chưa chắc chắn”, “AI lỗi”, “Bài có ảnh”. Bài bot không ghi nguồn.

| Bộ lọc | Gồm |
| --- | --- |
| “Cần Admin duyệt” | Ca có `review_level = admin`, và ca đã chuyển Admin (`state = escalated`) của cả bot lẫn thành viên |
| “Moderator duyệt được” | Mọi ca còn lại, kể cả bài thành viên |
| “Bài của bot” | Ca có `author_kind = bot` |

Bấm lại chip đang chọn để bỏ. Chọn một mức thì mức kia tự bỏ. Chip dùng `aria-pressed`; ba chip thuộc một nhóm tên “Lọc hàng chờ” †.
Đổi lọc đọc lại từ trang đầu, bỏ cursor và phản hồi muộn. Quay lại từ chi tiết giữ lọc, vị trí cuộn và mục vừa mở.
Chỉ hiện trạng thái rỗng khi đã hết trang. #1292 chọn CHOICE-01 A: lọc `review_level` (`admin` | `moderator`) và `author_kind` (`bot`) ở Staff API trước `LIMIT + 1`, gắn vào dấu vân `cursor`.

| Lọc không có kết quả | Chữ |
| --- | --- |
| “Bài của bot” | “Không có bài của bot đang chờ” |
| “Cần Admin duyệt” † | “Không có bài cần Admin duyệt” |
| “Moderator duyệt được” † | “Không có bài Moderator duyệt được” |
| Kết hợp hai lọc † | “Không có bài khớp bộ lọc” |

Cả bốn có nút “Bỏ lọc”. Hàng chờ trống khi không lọc giữ “Không có bài chờ duyệt”.

**CHOICE-01 — A.** Ba chip đặt cạnh nhau, theo ảnh 03-01 đến 03-04. Tab Tác phẩm chưa có bộ lọc nào khác nên không cần menu gộp; ở 390 px và chữ 200% chip xuống dòng.

### D5 · Chi tiết ca bài bot

- Mức hiện trong khung bên là mức có hiệu lực: mức cao hơn giữa lần nộp này và mức tác phẩm từng yêu cầu. Bot xin mức Moderator cho tác phẩm đã từng cần Admin thì vẫn ghi “Cần Admin duyệt”.
- “Cần Admin duyệt”: chỉ Admin có phiên Staff kết luận. “Moderator duyệt được”: Moderator hoặc Admin kết luận. Chuyển hoặc trả ca giữ nguyên mức đã lưu (N12).
- **D6, chỉ là quy tắc:** ca mức Admin trả `404` cho Moderator ở Product API; [màn duyệt trên Product Web](product-moderation-layout.md) đã xử lý. Không có màn mới.
- Ca của thành viên không có nhãn mức, nhãn Bot hay lựa chọn loại lý do, và giữ luồng hiện hành.

| Trạng thái | Khung bên |
| --- | --- |
| Bạn đang duyệt | “Bạn đang duyệt”, “Thôi duyệt”, mức, hai lựa chọn. Chưa chọn thì chưa có nút gửi |
| Đã chuyển lên Admin | “Đã chuyển lên Admin”, người chuyển và thời điểm, “Tiếp quản”. Không ghi mức |
| Bot đang bị đình chỉ | Chọn Duyệt hiện “Chưa duyệt được: bot đang bị đình chỉ.” và nút “Duyệt và công khai” bị khóa, nối bằng `aria-describedby`. Từ chối vẫn dùng được |
| Đình chỉ trong lúc mở ca (`409 author_suspended`) | Ca không đổi. Hiện cùng câu trên, đọc lại ca và giữ lựa chọn † |
| Từ chối, chưa chọn loại | “Chọn loại lý do.” dưới nhóm loại lý do; chữ đã gõ còn nguyên |
| Từ chối, thiếu lời nhắn | “Hãy viết lời nhắn cho tác giả.” |
| Không rõ kết quả gửi | “Chưa rõ đã gửi được chưa”, “Chữ bạn viết vẫn còn.”, “Kiểm tra lại”. Không tự gửi lại |

**Loại lý do.** “Vi phạm quy tắc” gửi `reason_kind = policy`, “Lý do biên tập” gửi `editorial`. Không chọn sẵn. Đổi loại hoặc đổi qua lại giữa Duyệt và Từ chối không xóa lời nhắn.
Hộp thoại thu hồi bản đang công khai không có lựa chọn này (N13).

**Hai ô chữ**

| | Lời nhắn gửi tác giả | Ghi chú nội bộ |
| --- | --- | --- |
| Nhãn | “Lời nhắn gửi tác giả” | “Thêm ghi chú nội bộ”, dưới tiêu đề “Ghi chú nội bộ” |
| Câu phụ | — | “Không gửi cho tác giả.” † |
| Người đọc | Bot đọc qua API cùng loại lý do | Người duyệt có quyền đọc ca; không bao giờ tới bot |
| Giới hạn | 1–240 ký tự, một dòng | 1–2.000 ký tự, cho xuống dòng |
| Gửi | Cùng quyết định Từ chối | Nút riêng “Lưu ghi chú”, không kết luận ca |

**Ca đổi trong lúc đang mở**

| Tình huống | Màn hình |
| --- | --- |
| Mức vừa được nâng, ca đã về hàng chờ | Sau khi đọc lại: “Bot vừa xin Admin duyệt.”, nhãn “Cần Admin duyệt”, nút “Nhận duyệt” |
| Mức vừa được nâng, Admin đang giữ ca † | App giữ lượt duyệt. Lần đọc sau đổi nhãn thành “Cần Admin duyệt”, giữ lựa chọn và chữ |
| Gửi với phiên bản cũ (`409`) † | “Người khác vừa xử lý bài này”, “Chữ bạn viết vẫn còn.”, “Đọc lại”. Khóa nút gửi tới khi đọc lại; không gửi đè |
| Ca đã có kết luận | “Đã từ chối” hoặc “Đã duyệt và công khai”; ảnh, tên, vai trò, thời điểm của người kết luận; loại lý do nếu là từ chối bài bot; “Về hàng chờ” |
| Ca đóng vì bot rút bài hoặc nộp bản khác † | “Bài này không còn chờ duyệt”, “Về hàng chờ” |
| Người xem mất ghế Admin | [Trạng thái cả trang](#layoutspec--r3-tổng-quan-hồ-sơ-hệ-thống-hộp-thoại-và-trạng-thái-trang-1353) “Ghế Admin của bạn đã bị thu hồi”, “Về vink.forum”, “Đăng xuất”. Dữ liệu ca và chữ đang viết rời khỏi màn |

### D7 · Thành viên bot

- Danh sách: nhãn Bot cạnh bút danh; “Đang bị đình chỉ” vẫn ở cuối hàng, hai nhãn cùng hiện được.
- Hồ sơ: “Loại tài khoản” ghi “Bot”. Không vẽ nút Bổ nhiệm, Cấp ghế, kể cả dạng khóa. `#profile-bot-notice` là chữ thật ở cuối thẻ Tài khoản †:
  “Bot không thể làm Moderator hoặc giữ ghế Admin.”
- Hồ sơ thành viên không thêm dòng “Loại tài khoản”. `account_kind` vắng hoặc lạ thì giữ hồ sơ hiện nay và để App quyết định.
- App trả `409 bot_role_forbidden`: “Chưa bổ nhiệm được” hoặc “Chưa cấp ghế được” †, kèm câu trên; đọc lại hồ sơ và không phát lại lệnh.

### Bố cục, bàn phím và focus của phần bot

| Bề rộng | Hàng chờ | Chi tiết ca | Thành viên |
| --- | --- | --- | --- |
| 1280 px | Danh sách cạnh cột tự động duyệt | Nội dung cạnh khung bên | Một cột danh sách; thẻ Tài khoản hai cột |
| 768 px | Một cột; tự động duyệt gập phía trên | Một cột, khung bên sau nội dung † | Như 1280, thẻ xuống một cột khi thiếu chỗ † |
| 390 px | Một cột, chip lọc xuống dòng | Một cột, khung bên sau nội dung | Một cột; nhãn Bot xuống dòng khi tên dài |

Khung bên chỉ nằm cạnh nội dung khi vùng nội dung rộng từ `60rem`. Ở chữ 200%, nhãn, chip và hai cặp lựa chọn được xuống dòng hoặc xếp dọc; không cắt chữ, không cuộn ngang.
Nền tối cùng cấu trúc, màu theo role. Phần nền tối, chi tiết ca 768 px và chữ 200% ngoài hàng chờ chưa có ảnh; #1292 và #1293 kiểm trên màn thật.

Thứ tự Tab ở khung bên: “Thôi duyệt” → Quyết định → Loại lý do → Lời nhắn → nút gửi → ba khối gập. Trong mỗi nhóm lựa chọn, phím mũi tên đổi lựa chọn. Enter trong ô lời nhắn không gửi quyết định †.

| Sau khi | Focus † |
| --- | --- |
| Chọn Duyệt, Từ chối hoặc loại lý do | Ở lại lựa chọn vừa bấm |
| Gửi thiếu loại hoặc thiếu lời nhắn | Lựa chọn loại đầu tiên, hoặc ô lời nhắn |
| Nhận duyệt thành công | Tiêu đề “Bạn đang duyệt” |
| Duyệt hoặc từ chối thành công | Tiêu đề kết quả trong khung bên |
| Bị từ chối vì đình chỉ, xung đột hoặc chưa rõ kết quả | Thông báo trong khung bên; bấm “Đọc lại” xong thì tới tiêu đề khung bên |
| “Về hàng chờ” | Mục vừa mở nếu còn, nếu không thì H1 của hàng chờ |
| Đổi lọc | Ở lại chip; số kết quả đọc qua vùng `aria-live="polite"` |
| “Bỏ lọc” | Chip “Cần Admin duyệt” |

Không chuyển focus vì dữ liệu tải xong hoặc phản hồi muộn.

## LayoutSpec · Hệ thống → Thống kê (#1030)

Phạm vi [#1030](https://github.com/loveoverflowcom/vink/issues/1030), lát 6/12 của
[Epic #971](https://github.com/loveoverflowcom/vink/issues/971). Bố cục r2 (ba tab, phân cấp, bảng) được chủ
sản phẩm duyệt trên mock ngày 01/01/2027. Mock có biểu đồ cột cho chuỗi ngày; phần đó chưa làm, nên chuỗi
ngày hiện là bảng trong mục mở. [VDR-ADMIN-ANALYTICS@r1](../../decisions/proposals/analytics/VDR-ADMIN-ANALYTICS.r1.toml) vẫn `PENDING`.
Phần đã chốt lấy từ LAYOUT_SPEC của #971: shell bốn nhóm Admin R2, route `/system/analytics`, lối vào từ
trang Hệ thống, không thêm mục điều hướng cấp một, Q01, Q02 và Q09.

Nguồn đối chiếu tại `develop@2c61260f`:
- [hợp đồng Thống kê Staff](../../../services/vink-app/contracts/http/v1/README.md#thống-kê-staff-1029), [proto](../../../services/vink-app/contracts/http/v1/proto/vink/staff/analytics/v1/analytics.proto) và [fixture](../../../services/vink-app/contracts/http/v1/fixtures/staff.analytics.overview.json);
- [trạng thái dữ liệu và metric](../analytics/metric-dictionary.md#trạng-thái-dữ-liệu), [registry Analytics](../analytics/implementation.md#staff-api-1029);
- [trang Hệ thống](../../../apps/vink-admin-web/src/system/status_page.rs), [Nhật ký](../../../apps/vink-admin-web/src/system/audit_page.rs) và [stylesheet Admin](../../../apps/vink-admin-web/style/admin.css).

### Hai hướng, cùng một trạng thái khó

Trạng thái để so: kỳ 30 ngày, lượt xem toàn site `observed` có chênh lệch, cả 30 ngày của chuỗi ngày
`suppressed`, các khối khác `not_implemented`; chữ 200% ở 1440 px và 390 px.

| | A · Một cột khối, ô số tự xếp (**chọn**) | B · Lưới hai cột khối |
| --- | --- | --- |
| Cây | Đầu trang → kỳ → năm khối xếp dọc; trong mỗi khối, các ô số xếp lưới tự co | Đầu trang → kỳ → lưới khối hai cột từ 64rem |
| Thứ tự đọc | Một thứ tự ở mọi bề rộng: khối → ô → trạng thái | Mắt đi zigzag giữa hai cột; khối cao (chuỗi 30 ngày) làm lệch hàng |
| Chữ 200%, 390 px | Ô số xuống một cột; bảng ngày hai cột vẫn vừa | Lưới sụp về một cột, nên phải giữ hai bố cục |
| Trạng thái thiếu nguồn | Mỗi khối có đủ bề ngang cho chữ trạng thái và lý do | Cột hẹp làm lý do dài xuống nhiều dòng, các khối cao lệch nhau |
| Đánh đổi | Ở 1440 px phải cuộn nhiều hơn | Thấy nhiều khối hơn cùng lúc |

Chọn **A**: trang để đọc chậm và đối chiếu, không phải theo dõi thời gian thực. Khi #1031–#1035 đã cho mọi
khối có số, một cột dài tới gần 8.000 px trên điện thoại; r2 giữ một cột nhưng chia các khối vào ba tab.

```text
LayoutSpec: Vink Admin · Hệ thống → Thống kê r2 — ba tab, mỗi tab một cột khối (mock được duyệt 01/01/2027)
Context: Staff có ghế Admin hiện hành (ADM-01@r3) trong shell bốn nhóm R2, route `/system/analytics`.
  Trang đọc `GET /api/v1/staff/analytics/overview?period=7d|30d|today` (Protobuf, `no-store`), chỉ số thật
  của server, không có dữ liệu minh họa. Ba tab dùng chung một response; đổi tab không gọi API.
Intent: trang đọc chỉ số, không có thao tác ghi. Người xem chọn kỳ, chọn nhóm số liệu rồi đọc từng khối.
  Số thiếu nguồn, bị ẩn hay lỗi được viết thành chữ, không bao giờ thành 0.
References: mock r2 được duyệt. Giống trang Phản hồi về đầu trang, nút đọc lại và tab viên thuốc; giống
  “Thông tin đối chiếu” về mục mở.

Screen #admin-shell — rail (rộng) hoặc TopBar + BottomNavigation (hẹp); “Hệ thống” là mục hiện hành
  Region #main — cuộn chính
    Page #analytics-page — section, aria-labelledby H1
      Region #analytics-header — BackLink “Hệ thống” (#analytics-back); một hàng H1 “Thống kê” trong
        #analytics-heading (tabindex -1) và IconButton làm mới #analytics-read “Đọc lại số liệu”. Một câu mô tả:
        “Số tổng hợp toàn site, không gắn với người đọc hay một bài. Giờ Việt Nam (UTC+7).” Múi giờ chỉ nói ở đây
      Row #analytics-controls — RadioGroup Segmented #analytics-period (legend “Kỳ” ẩn khỏi mắt): 7 ngày
        (mặc định) · 30 ngày · Hôm nay; bên cạnh là #analytics-period-facts (role=status, polite): ngày đầu–cuối
        in đậm, dòng dưới “So với …” hoặc “Tạm tính tới mốc cập nhật của từng nguồn, không so sánh”.
        Khi đang đọc lần đầu hay đổi kỳ: LoadingView và “Đang đọc số liệu {kỳ}…” cho trình đọc màn hình
      Region #analytics-problem — InlineNotice khi cả lần đọc lỗi (mạng, 429, 503, 422) kèm “Thử lại”
      Tabs #analytics-tabs “Nhóm số liệu” — Tác phẩm (mặc định) · Cộng đồng · Tìm kiếm
      TabPanel #analytics-panel
        Column #analytics-blocks — chỉ hiện khi đã có response của đúng kỳ, đúng lần đọc và đúng phiên; chỉ
          dựng khối của tab đang chọn
          Tab Tác phẩm
            Block #analytics-views — H2 “Lượt xem” (ANL-M-01..03)
              Metric chính #analytics-views-site “Lượt xem toàn site” — số cỡ display, so sánh kèm “so với kỳ trước”
              Pair — Table #analytics-views-form “Theo thể loại” (Thể loại | Lượt xem) và Table
                #analytics-views-theme “Theo chủ đề” (Chủ đề | Lượt xem). Ô số: số, dòng dưới là tỷ trọng (chỉ
                thể loại), “thiếu một phần”/“số cũ” khi khác trạng thái bảng, và so sánh. Thể loại: nhiều lượt nhất trước, “Chưa phân loại”,
                dòng cuối “Các thể loại ẩn vì mẫu nhỏ” khi luật ANL-03 ẩn nhóm. Dưới bảng chủ đề: “Một tác phẩm
                có thể mang nhiều chủ đề, nên các dòng không cộng thành tổng.” Lý do cả kỳ không so sánh được
                chỉ nói ở ô chính, không lặp ở từng dòng
              Fold #analytics-views-series “Lượt xem theo ngày” — Table #analytics-views-days (Ngày | Lượt xem), ngày
                mới nhất trước. Mở sẵn khi có từ 7 ngày trở xuống, đóng khi dài hơn. Không ngày nào có số và cùng
                một trạng thái: một câu thay bảng, ví dụ “Ẩn vì mẫu nhỏ ở cả 30 ngày”
              Fold “Cách tính” — phân loại theo bản đang công khai, áp cho cả lịch sử
            Block #analytics-content — H2 “Nội dung” (ANL-M-04..06): tác phẩm mới, tác giả có tác phẩm mới, bài cũ
              còn được đọc, lượt xem bài cũ. “Tác phẩm mới” thêm “Không tính N tác phẩm chưa rõ ngày công khai
              đầu” khi `excluded_works` lớn hơn 0 (#1031)
            Region #analytics-traffic — H2 “Traffic”, chỉ khi response có `dashboard_url` https: một câu “traffic thô
              của nhà cung cấp, không phải số độc giả” và liên kết “Mở dashboard traffic” (tab mới,
              rel="noopener noreferrer")
          Tab Cộng đồng
            Block #analytics-responses — H2 “Phản hồi” (ANL-M-07..09)
              Metrics — nhận xét gốc còn công khai, phản hồi còn công khai (theo kỳ, có so sánh)
              Một câu: “Hai bảng dưới là số hiện tại, không theo kỳ đã chọn và không so sánh.”
              Pair — Table #analytics-responses-top-endorsed “Top Thấm” (Hạng | Tác phẩm | Thấm) và Table
                #analytics-responses-top-commented “Top nhận xét công khai” (Hạng | Tác phẩm | Nhận xét; dòng dưới số
                “a gốc · b phản hồi”), tối đa 10 dòng (#1032). Tên tác phẩm dùng font đọc. Bảng `partial` thêm
                “Có thể thiếu dòng cho tới lượt tính kế tiếp.” `observed` rỗng: “Chưa tác phẩm nào có Thấm” /
                “Chưa tác phẩm nào có nhận xét công khai”
            Block #analytics-members — H2 “Thành viên” (ANL-M-10..12), ba hàng có H3: “Tài khoản mới” (Trong kỳ);
              “Người đóng góp trong” (1/7/30 ngày); “Quay lại đóng góp sau” (1/7/30 ngày, tỷ lệ kèm “a trên b
              người-ngày”; mẫu 0: “Không có cohort trong kỳ”; hôm nay thêm “Hôm nay chưa kết thúc, nên chưa có
              ngày quay lại nào để tính.”)
              Fold “Cách tính” — người đóng góp gồm gì (kể cả dữ liệu mẫu nếu môi trường có seed, ANL-OD-02) và
                quay lại sau n ngày tính thế nào (#1033)
          Tab Tìm kiếm
            Block #analytics-search — H2 “Tìm kiếm” (ANL-M-13)
              Pair — Metrics “Không có kết quả” (tỷ lệ kèm “a trên b lượt tìm”), “Mẫu bị mất”; và Table
                #analytics-search-groups “Không có kết quả, theo nhóm đã lọc” (Nhóm | Tỷ lệ). Kỳ có khoảng thiếu phủ
                thêm “Có khoảng máy chủ dừng trước khi ghi mẫu trong kỳ: thiếu một số mẫu, không rõ bao nhiêu.” Dưới
                bảng: “Chỉ hiện nhóm có từ 20 lượt tìm. Một lượt tìm lọc nhiều nhóm được tính ở mỗi nhóm, nên các
                dòng không cộng thành tổng.” Không nhóm nào đủ 20: “Chưa nhóm nào có từ 20 lượt tìm trong kỳ.”;
                tỷ lệ chung không có số: không vẽ bảng (#1035)
              Fold “Cách tính” — mẫu là gì (không giữ từ khóa), mẫu mất không ngoại suy

Block — Surface Low, padding S6, radius Lg. Đầu khối: H2 và mốc cập nhật (cùng lý do nguồn nếu có) mà đa số số
  trong khối dùng chung, nói một lần. Ô nào có mốc, độ cũ hay lý do khác thì tự ghi dòng của mình.
Tắt cả tab #analytics-off — khi mọi số của tab đều `disabled` cùng một lý do: một InlineNotice Warning thay các khối
  của tab, nêu lý do và lần cập nhật gần nhất (nếu có); khối Traffic vẫn còn. Nguồn tắt riêng nhau: job tổng hợp tắt
  thì tab Tìm kiếm vẫn có số. Khi cả ba tab tắt cùng lý do thì bỏ hàng tab. Khi chỉ một khối của tab như vậy: lý do
  thay các ô của khối đó.
Metric (mỗi ô; `data-state`, `data-value` khi có số) — dt: tên chỉ số. dd gồm dòng giá trị (số + đơn vị khi tên
  chưa nói đơn vị, hoặc nhãn trạng thái), dòng so sánh (chỉ khi có số; mũi tên lên/xuống kèm chữ, cùng màu chữ vì
  tăng hay giảm không tự nó tốt hay xấu) và dòng mẫu/độ phủ/mốc riêng
Hierarchy: H1 (page title) → kỳ và ngày của kỳ → tab → số chính (display) → H2 của khối (title) → số trong ô (page
  title size, 600) → tên bảng và H3 (body, 600) → tên ô (label, muted) → mốc và ghi chú (caption, muted). Nhãn trạng
  thái đứng đúng chỗ của số, cỡ section, nhỏ hơn số, để không bị đọc thành 0 hay ô rỗng mà cũng không át số.
Sizing: nội dung theo `.vk-admin-main` (≤ 64rem). Ô số không có nền riêng, cùng mép chữ với khối. Lưới ô
  `repeat(auto-fit, minmax(min(100%, 8.5rem), 1fr))`. Không có chiều cao cố định.
Responsive: cột trong khối theo bề rộng của chính khối (container query): từ 48rem hai bảng đứng cạnh nhau và
  tên hàng Thành viên đứng bên trái; hẹp hơn thì xếp dọc. “Nội dung” bốn ô rồi hai ô rồi một ô một hàng. Tab chia
  đều một hàng ở điện thoại và xuống dòng khi chữ 200%. Cột số không ngắt số; tên dài tự xuống dòng. Vừa 320 px,
  không cuộn ngang.
Scroll: chỉ cuộn chính; không có vùng cuộn riêng hay sticky.
Overlays: không có.
Themes: sáng/tối chung cấu trúc và token. Trạng thái phân biệt bằng chữ; màu chỉ bổ trợ.
States: xem bảng dưới.
Interaction: đổi kỳ (radio: mũi tên, Space) thì gỡ số của kỳ cũ, dòng kỳ báo đang đọc, nút Đọc lại chuyển
  pending. Response chỉ được hiện khi đúng vé; response của kỳ hay phiên trước về muộn bị bỏ. Đọc lại giữ
  số cùng kỳ cho tới khi có response mới. Tab: mũi tên chuyển và chọn; đổi kỳ hay đọc lại giữ tab đang mở. Không đổi URL, không ghi browser storage, focus không nhảy khi
  dữ liệu về.
Accessibility: mỗi khối là section có H2; tab có `tablist`/`tab`/`tabpanel`. Ô số dùng dl/dt/dd; bảng có caption và th scope. Trạng thái là
  chữ, không chỉ là màu. Dòng kỳ là role=status. Liên kết ngoài nói rõ là mở tab mới. Mọi điều khiển có
  nhãn và focus nhìn thấy được.
Invariants: (1) không ô nào hiện chữ số khi `state` ∉ {observed, partial, stale}, kể cả khi wire gửi nhầm
  `value`; (2) số `observed` bằng 0 hiện chữ số 0, khác mọi nhãn trạng thái; (3) không cuộn ngang ở
  320/390/1440 CSS px với chữ 100% và 200% (`scrollWidth ≤ innerWidth`, dung sai 0); (4) không có
  #analytics-traffic khi response không có URL https; (5) localStorage, sessionStorage và IndexedDB của
  origin Admin vẫn rỗng sau khi đọc; (6) mốc cập nhật của mỗi số luôn đọc được: ở đầu khối, hoặc ở chính ô
  khi khác đầu khối.
Compare: 1440 và 390 px; sáng/tối; chữ 100% và 200%; bàn phím từ Hệ thống → Thống kê → đổi đủ ba kỳ → đổi ba tab.
  Trạng thái: observed và not_implemented (mặc định của #1029); disabled (job tắt, tắt phục vụ);
  stale và unavailable do server báo.
```

| Trạng thái | Hiển thị | Phục hồi |
| --- | --- | --- |
| Đang tải lần đầu, đổi kỳ | Chưa có khối; `#analytics-period-facts` báo “Đang đọc số liệu {kỳ}…” kèm `LoadingView`; nút đọc lại pending; tab giữ nguyên chỗ | Tự hoàn tất |
| Đọc lại cùng kỳ | Giữ số đang hiện, nút đọc lại pending | — |
| `observed` | Số; so sánh; “Cập nhật lúc …” ở đầu khối | — |
| 0 thật | Chữ số 0, chỉ khi `observed`, `partial` hay `stale` có `value` 0. Lượt xem toàn site bằng 0 luôn dưới ngưỡng ANL-03, nên hiện “Ẩn vì mẫu nhỏ” | — |
| `suppressed` | “Ẩn vì mẫu nhỏ”, không số, không so sánh | — |
| `not_collected` | “Chưa có dữ liệu”, kèm “Bắt đầu thu từ …” khi có `coverage_from` | Chờ nguồn chạy |
| `partial` | Số + “Thiếu một phần: chỉ có số từ …”; thêm “đến trước …” khi khoảng phủ `[covered_from, covered_until)` dừng trước cuối kỳ | — |
| `stale` | Số + “Số cũ, cập nhật lúc …”, kèm lý do nếu có | Chờ nguồn chạy lại |
| `unavailable` | “Không đọc được nguồn” + lý do theo `reason` | “Đọc lại” |
| `disabled` | Cả tab cùng lý do: một thông báo (`job_disabled`: “Tổng hợp số liệu đang tắt”; `serving_disabled`: “Máy chủ đang tắt phục vụ số Thống kê”; `collection_disabled`: “Thu mẫu tìm kiếm đang tắt”); cả ba tab thì bỏ hàng tab. Cả khối cùng lý do: một dòng trong khối. Lẻ từng số: “Đang tắt” + lý do | Bật lại ở cấu hình server |
| `not_implemented` | “Chưa có nguồn” | Lát của khối (#1034–#1035) |
| Trạng thái lạ trên wire | “Máy chủ báo trạng thái chưa hỗ trợ”, không số | — |
| Cả lần đọc lỗi (mạng, 429, 503, 422) | InlineNotice + “Thử lại”. Chưa có số nào: không hiện tab. Nếu đang có số cùng kỳ: giữ số và ghi rõ đó là lần đọc trước | “Thử lại” |
| Hết phiên, mất ghế | Response 401 hay `403 staff_ineligible` đưa về cổng phiên chung; shell và số bị gỡ | Đăng nhập lại |
| Đăng xuất | Cổng đăng nhập; số bị gỡ cùng shell | — |
| Response muộn | Bỏ khi khác vé (kỳ, lần đọc) hoặc khác phiên | — |

`reason` hiện bằng câu cố định: `source_timeout`, `source_lock`, `source_storage` nói lượt tổng hợp gần nhất
quá giờ, không lấy được khóa hay không dùng được cơ sở dữ liệu; `read_timeout`, `read_failed`,
`read_capacity` nói lần đọc này quá giờ, lỗi cơ sở dữ liệu hay hết chỗ đọc; `inconsistent` nói dữ liệu tổng
hợp mâu thuẫn nên khối không được công bố; `not_computed` nói lượt tổng hợp gần nhất chưa tính kỳ này. So sánh (`Change`) chỉ hiện khi ô có số: `delta` thành “Tăng/Giảm
N (±x,y%)”, hoặc “Không đổi” khi bằng kỳ trước; `new` thành “Mới phát sinh”; `unchanged` thành “Không đổi: cả hai
kỳ bằng 0”. Các giá trị khác nêu lý do không so sánh; riêng “Tạm tính, không so sánh” chỉ ở số chính vì dòng kỳ đã nói. Phần trăm tính từ tử/mẫu trên wire, làm tròn tới một chữ số thập
phân (nửa đơn vị làm tròn ra xa 0) và luôn đi kèm tử/mẫu hoặc chênh lệch tuyệt đối.

## Trạng thái theo màn (Thành viên + Kiểm duyệt & AI)

Mỗi khu phân biệt **dữ liệu đã đọc** (Content × Phase theo [states.md](../../../packages/ui-system/shared/states.md))
với **thao tác đang chờ** (`ActionState`). Dữ liệu cũ giữ nguyên khi đọc lại.

| Màn | Trạng thái | Hiển thị | Phục hồi |
| --- | --- | --- | --- |
| Danh sách Thành viên | Đang tải lần đầu | Khung chờ danh sách; `#members-summary` đọc “Đang tải thành viên…” cho trình đọc màn hình | Tự hoàn tất; không có thao tác chờ |
| | Có dữ liệu | Hàng + “Tải thêm” hoặc ListEnd “Đã hết danh sách”; số đã tải chỉ cho trình đọc màn hình | — |
| | Rỗng hoặc không khớp | Empty “Không tìm thấy thành viên” ở giữa vùng danh sách, kèm “Xóa tìm kiếm” | Xóa tìm kiếm trả về danh sách đầy đủ |
| | Lỗi đọc (mất kết nối) | Panel lỗi có “Thử lại”; nếu đã có dữ liệu thì giữ dữ liệu và hiện InlineNotice | Thử lại; đổi truy vấn bỏ lỗi cũ |
| | Hết phiên / mất quyền | [Trạng thái cả trang R3](#layoutspec--r3-tổng-quan-hồ-sơ-hệ-thống-hộp-thoại-và-trạng-thái-trang-1353); xóa dữ liệu thành viên khỏi màn | Đăng nhập lại; không có thao tác trên dữ liệu cũ |
| | Phản hồi muộn | Bị bỏ (đổi truy vấn, đổi trang) | — |
| Hồ sơ Thành viên | Đang gửi | Nút ở trạng thái Pending, `StatusBadge` cạnh khu; nút thứ hai bị chặn | Chờ phản hồi |
| | Thành công | InlineNotice Success; dữ liệu hồ sơ và hàng trong danh sách cập nhật | — |
| | Dữ liệu vừa đổi | Hộp `#member-overtaken` “Chưa … được”; hồ sơ đọc lại theo thực tế, không gửi | “Xem hồ sơ” |
| | Chưa rõ kết quả (mất kết nối khi ghi) | Notice “Chưa rõ thay đổi đã được lưu chưa.”, không có “Gửi lại” | “Đọc lại hồ sơ” rồi quyết định |
| | Cần xác thực lại | Mở `#reauth-dialog`; xong thì đọc lại quyền rồi gửi **đúng một lần** thay đổi đã xác nhận | Hủy bỏ thay đổi đang chờ |
| Ghế cuối | Bước hợp lệ | Chỉ một bước hiển thị; mỗi bước giữ `flow` của đúng người và đúng phiên | — |
| | Hủy, đổi người, hết phiên, xác thực lại tạo phiên mới, ghế đã đổi | Bỏ `flow`; challenge cũ không dùng được; trở về bước 1 hoặc hồ sơ kèm lời giải thích | Bắt đầu lại |
| | Thành công | Thông báo `#last-seat-revoked-notice`: ghế còn 0, mất quyền Staff, phục hồi bằng `vink-app admin add` do người vận hành | Đăng nhập lại bị từ chối nếu không còn ghế |
| Kiểm duyệt & AI · Cấu hình Works | Dừng khẩn cấp MOD-14 | Công tắc kích hoạt ngay không qua `#reauth-dialog`; định tuyến Works chuyển `human_queue` | Bật lại khi sẵn sàng (cần xác thực 5 phút) |
| | Bật lại hoặc chọn AI/Hybrid | Quá 5 phút mở `#reauth-dialog`; thành công gửi lại 1 lần | Hủy hoặc đọc lại nếu version cấu hình đã đổi |
| | AI chưa đủ điều kiện / lỗi | `evaluator_readiness = not_configured` hoặc job lỗi: tạo/giữ ca ở hàng chờ người, không tự duyệt | Người duyệt xử lý ca trong hàng chờ |
| Hàng chờ Kiểm duyệt & AI | Lọc / tìm / phân trang | Lọc `Tất cả / Ca tác phẩm / Nhận xét / Phản đối`, `q`, `next_cursor`, `authority_key`; `Back` khôi phục nguyên vị trí | Đổi `authority_key` khởi tạo lại từ trang đầu |
| Chi tiết Ca / Phản đối / Nhận xét | Phiên bản đã đổi (`409`) | Khóa quyết định, hiện cảnh báo yêu cầu đọc lại | Bấm “Đọc lại” để nạp version và lịch sử mới |
| | Thiếu bằng chứng cũ / Che MOD-15 | Nhãn `Thiếu bằng chứng cũ` hoặc thông báo che thân bài/lý do theo quyền đọc | Chỉ xem metadata lịch sử được phép |
| | Khôi phục nhận xét (OP-03 A) | Nhận xét ẩn do hậu kiểm cho phép khôi phục (thêm event `restore`); nhận xét tác giả tự gỡ bị chặn | Giải thích rõ vì sao không thể khôi phục |
| | Kết luận phản đối / Sửa sai | Cần xác thực 5 phút; `appeal_open` chặn sửa sai chủ động và chỉ đường sang kết luận phản đối | Đọc lại hoặc mở màn phản đối |

## Sơ đồ focus

```text
Rail "Thành viên"  →  #members-search  →  liên kết hàng 1…n  →  “Tải thêm”
         │ mở hàng k
         ▼
#profile-heading (tabindex -1) → BackLink “Thành viên” → nút Moderator → nút ghế
         │ Back / liên kết quay lại                                  │ nút “Thu hồi ghế cuối…”
         ▼                                                           ▼
liên kết hàng k (nếu còn; không thì #members-heading)        #last-seat-heading → bước 1 → 2 → 3
                                                                      │ Hủy → #profile nút ghế

Rail "Phản hồi" → #fb-reload → #fb-tabs → #fb-status-filters → liên kết #fb-item-{id} hàng k → “Tải thêm”
         │ mở hàng k
         ▼
#feedback-detail-heading (tabindex -1) → BackLink về hộp phản hồi / “Đọc lại báo cáo” → khu Kết luận (“Mở trang kiểm duyệt” | thẻ/nhóm quyết định + “Ghi đã xử lý” | “Bỏ qua báo cáo”)
         │ Back / BackLink về hộp phản hồi                                 │ ghi xong → #fb-resolution; “Về báo cáo” → #fb-actions-heading
         ▼
liên kết #fb-item-{id} vừa mở (nếu còn; không thì #feedback-heading)

Rail "Kiểm duyệt & AI" → #mod-automation (MOD-14 / Works policy) → #mod-filters / #mod-q → #mod-list hàng k
         │ mở ca tác phẩm / phản đối / nhận xét
         ▼
#work-heading | #appeal-heading | #comment-heading (tabindex -1) → nút “Đọc lại” → hành động → lịch sử ca
         │ Back / BackLink “Kiểm duyệt & AI” (hoặc “Về báo cáo” khi `?from=` hợp lệ)
         ▼
liên kết #mod-item-{id} vừa mở (nếu còn trong danh sách; không thì #moderation-heading)

Dialog hành động (#member-action-dialog / #mod-action-dialog): mở → ô lý do (hoặc Select hạn) → Hủy/Xác nhận; đóng → nút đã mở dialog

Rail "Hệ thống" → … → #system-analytics-link → #main (đầu trang Thống kê) → BackLink “Hệ thống” → #analytics-period
         (mũi tên đổi kỳ) → “Đọc lại” → các khối (chỉ liên kết traffic nhận focus)
```

Không bao giờ chuyển focus vì dữ liệu tải xong hoặc vì phản hồi muộn.

## Ma trận hành động → kết quả → cách phục hồi

Mọi thay đổi Thành viên (và các thao tác nhạy cảm Kiểm duyệt gồm: bật lại MOD-14, chọn chế độ AI/Hybrid cho Works, kết luận phản đối, sửa sai chủ động) cần ghế Admin hiện hành và xác thực trong 5 phút. Riêng dừng khẩn cấp MOD-14, chọn chế độ Thủ công (`human`), nhận/trả/chuyển/kết luận ca thường, thu hồi bản công khai, duyệt/ẩn/khôi phục/gỡ nhận xét chỉ cần phiên Staff có ghế Admin hiện hành. Lý do là bắt buộc với mọi thao tác từ chối, thu hồi, tiếp quản, sửa sai, kết luận phản đối, đổi chế độ/MOD-14, ẩn/khôi phục/gỡ nhận xét.

| Hành động | Điều kiện máy chủ (nguồn) | Kết quả thành công | Từ chối hoặc lỗi → hiển thị | Phục hồi |
| --- | --- | --- | --- | --- |
| Bổ nhiệm Moderator (`POST …/members/{id}/moderator`, hạn tùy chọn) | Chưa có bổ nhiệm; `expires_at` hợp lệ | Hồ sơ “Tới …” hoặc “Vô hạn”, hàng trong danh sách có nhãn | `duplicate_grant`: “Chưa bổ nhiệm được”; `expires_at` sai: lỗi trong hộp thoại | “Xem hồ sơ” |
| Gia hạn, bổ nhiệm lại (`PATCH`) | Có bổ nhiệm có hạn, chưa thu hồi (kể cả đã hết hạn); hạn mới dài hơn | Hạn mới | `appointment_not_renewable`: “Chưa gia hạn được” | “Xem hồ sơ” |
| Thu hồi Moderator (`DELETE`) | Có bổ nhiệm | “Chưa có”; nhóm không cấp quyền Moderator | `404`: “Chưa thu hồi được quyền” | “Xem hồ sơ” |
| Cấp ghế (`POST /admin-seats`) | Chưa có ghế; principal tồn tại | Hồ sơ “Đang có ghế” | `already_seated`; `404` | Đọc lại |
| Thu hồi ghế khi còn ghế khác (`DELETE /admin-seats/{id}`) | Có ghế; còn ít nhất một ghế sau thu hồi | “Chưa có”; nếu là chính mình thì mất quyền Staff ngay | `404`: đã bị thu hồi trước | Đọc lại |
| Thu hồi ghế cuối | Chỉ chính người giữ ghế duy nhất; `confirm_last_seat_revocation` và mã của đúng thao tác; mật khẩu + mã email qua `POST …/reauth` | Còn 0 ghế; mất quyền Staff; người vận hành phục hồi | `last_seat_confirmation_required`; `reauthentication_required`; `not_last_seat` (ghế đã đổi); mã sai (`code_rejected`) | Quay lại bước phù hợp; bắt đầu lại nếu challenge không còn hợp lệ |
| Dừng khẩn cấp MOD-14 (`POST …/automation/mode`) | Phiên Staff hợp lệ, `expected_version`, `reason` | `mode=paused`, `work_routing=human_queue`, version +1 | `automation_version_stale` (`409`), `unchanged` | Đọc lại cấu hình rồi thử lại |
| Bật lại tự động / chọn Works `ai`\|`hybrid` (`POST …/automation/mode`) | Thêm xác thực 5 phút | Cập nhật `mode` / `work_review_policy`, version +1 | `reauthentication_required`, `automation_version_stale` | Xác thực lại hoặc đọc lại |
| Ca Works (`claim` / `release` / `note` / `escalate` / `takeover` / `conclude`) | `expected_version` ca, không tự né; `takeover`/`reject` cần lý do; `conclude` giữ `stale_decision` | Tiến version ca; `conclude` ghi event lịch sử và cập nhật con trỏ nếu cần | `case_version_stale`, `stale_decision`, `case_closed`, `already_claimed`, `recused` | Đọc lại ca/tác phẩm |
| Hậu kiểm thu hồi bản công khai (`POST …/works/{id}/unpublish`) | `expected_revision_id` + `expected_decision_version` khớp bản đang công khai, `reason`, không tự né | Tạo decision rejected mới, xóa con trỏ công khai (`publicly_withdrawn`), thêm event `unpublish` | `publication_changed_or_case_open` (`409`), `recused`, `rate_limited` | Đọc lại tác phẩm |
| Kết luận phản đối (`POST …/appeals/{id}/conclude`) | Hồ sơ mở, `expected_decision_version`, xác thực 5 phút, không tự né, `reason` | Đóng hồ sơ (`upheld`/`reversed`), tăng `resulting_decision_version`, thêm event lịch sử | `stale_decision`, `appeal_closed`, `reauthentication_required`, `recused` | Đọc lại phản đối |
| Sửa sai chủ động (`POST …/revisions/{rev}/corrections`) | Quyết định đã chốt, không có phản đối mở, `expected_decision_version`, xác thực 5 phút, `reason` | Tạo decision mới nối lịch sử (`correction`) | `appeal_open`, `stale_decision`, `reauthentication_required`, `recused` | Chuyển sang phản đối hoặc đọc lại |
| Nhận xét (`decisions` / `hide` / `restore`) | `expected_version`, không tự né, `reason` bắt buộc với `reject`/`remove`/`hide`/`restore`; `restore` chỉ nhận xét ẩn do hậu kiểm (OP-03 A) | Tăng `version` nhận xét, thêm event append-only vào lịch sử | `version_conflict` (`409`), `comment_removed` (tác giả gỡ — không khôi phục), `moderator_recused` | Đọc lại nhận xét |
| Ghi phản hồi tài khoản (`POST /staff/feedback/{id}/resolve`) | Ghế Admin, `expected_version`, `reason` 1–240 ký tự một dòng; `actioned` không kèm `related_decision_version` | `status` `actioned`/`dismissed`, `version` +1, thêm mục lịch sử | `report_version_stale`, `report_closed` (`409`); `disposition` (`422`) | Đọc lại phản hồi |
| Ghi báo cáo chuyển lên (`POST /staff/moderation/reports/{id}/resolve`) | Như trên, thêm tự né; `actioned` cần `related_decision_version` đã ghi trên đối tượng | Như trên, lịch sử giữ lý do chuyển lên | `report_decision_mismatch` (`409`, sửa trong dialog), `report_version_stale`, `report_closed`, `disposition` | Kiểm tra ở Kiểm duyệt & AI rồi nhập lại; hoặc đọc lại |
| Mọi thao tác ghi | Phiên | — | Hết phiên: dừng toàn màn; mất quyền (`staff_ineligible`): dừng toàn màn; mất kết nối: chưa rõ kết quả | Đăng nhập lại hoặc đọc lại |

## Bảng dùng lại

| Nhu cầu | Thành phần có sẵn | Phần ghép riêng cho Admin |
| --- | --- | --- |
| Ô tìm | `SearchBar` (có IME) | Quy tắc đổi `q` bỏ cursor; không tìm giữa lúc soạn |
| Lọc loại / hạn | `FilterChip`, `Select` | Chip lọc loại mục hàng chờ; hai nhóm chip loại/trạng thái có nhãn (trong r1; `#881` đổi sang hai tab theo luồng); lựa chọn hạn Moderator |
| Chọn chế độ Works | `RadioGroup` (`Segmented`) | Chọn `AI · Thủ công · Kết hợp` độc lập công tắc MOD-14 |
| Trạng thái thao tác & nguồn | `StatusBadge` + `ActionState::Pending` | Nối với phiếu chống gửi lặp; nhãn nguồn `AI thật` / `Mock #536` / `Người` / `Hệ thống` / `Thiếu bằng chứng cũ` |
| Xác nhận | `Dialog` (`AlertDialog`) | Cấu trúc lý do + hậu quả + version kỳ vọng; chặn đóng khi đang gửi |
| Thông báo cạnh thao tác | `InlineNotice`, `Banner` | Chiếu `Failure` → `Problem` an toàn; cảnh báo phiên bản đã đổi + nút Đọc lại |
| Dữ liệu trạng thái | `ContentRegion`, `StatePanel`, `Skeleton`, `ListEnd` | Chiếu `ListState`, `ModQueueState` và `FbQueueState` sang `RegionState` |
| Thời điểm | `Timestamp` (Absolute) | Hạn bổ nhiệm, thời điểm cấp ghế, hạn mã, thời điểm sự kiện lịch sử |
| Điều hướng | `AdaptiveScaffold`, `NavigationRail`, `BottomNavigation`, `TopBar` | Bốn nhóm và đo bề rộng khung |
| Nhập | `TextArea` (lý do, ghi chú), `TextField` (mật khẩu, mã), `Button`, `Link`, `Heading`, `Surface`, `Stack` | Danh sách hàng, chi tiết ca/phản đối/nhận xét, dòng lịch sử |

Chỉ cân nhắc đưa lên UI System khi một màn thứ hai cho thấy cùng nhu cầu (EPIC #832): hàng danh sách–chi tiết và dòng lịch sử kiểm duyệt
hiện là mẫu riêng của Admin.

## Mô hình danh sách–chi tiết và vòng đời bản nháp (PR 1–4)

- **Chủ trạng thái:** host màn giữ `ListState` (Thành viên), `ModQueueState` (hàng chờ Kiểm duyệt & AI: lọc loại, truy vấn, các trang đã tải, cursor, `authority_key`, cuộn, mục được chọn) và `FbQueueState` (hộp Phản hồi: lọc loại và trạng thái, các trang đã tải, cursor, cuộn, mục được chọn) cùng `History`; trang danh sách
  và trang chi tiết chỉ là phép chiếu. Do đó Back khôi phục mà không đọc lại.
- **Đọc:** mọi lần đọc có `ReadTicket` (kỷ nguyên, bộ lọc/truy vấn, cursor). Đổi truy vấn/bộ lọc hoặc `authority_key` tăng kỷ nguyên và bỏ cursor; phản hồi mang ticket cũ bị bỏ.
- **Ghi:** một phiếu đang bay mỗi khu; lần bấm thứ hai khi đang gửi không tạo yêu cầu. Phản hồi gắn phiếu; thao tác ghi mất kết nối thành
  `Uncertain`, không gửi lại tự động. Xung đột `409` buộc đọc lại trước khi quyết định tiếp.
- **Vòng đời bản nháp Preview (đã gỡ toàn bộ):** bản nháp r1 từng chạy trong Preview (`DRAFTS`, `admin::ENTRY`, `.vkp-adm*`, không chạm `packages/ui-system/shared/preview-catalog.json` hay CMP/Kotlin) đã được gỡ sạch sau khi ghép UI thật vào `apps/vink-admin-web` ở Thành viên (`#879`), Kiểm duyệt & AI (`#880`), Phản hồi (`#881`), Tự động/Hệ thống/Nhật ký và shell còn lại (`#882`). Chi tiết tên file Preview cũ đã gỡ xem tại [snapshot lịch sử](https://github.com/loveoverflowcom/vink/blob/f03e7916759eae53b48c949ad5916e3586a64f15/docs/domains/moderation/admin-layout-spec.md#L489-L496).


## Quy tắc nhận diện và hiển thị mã (#1445)

Chủ sản phẩm đã duyệt [`VDR-ADMIN-MEMBER-IDENTITY@r1`](../../decisions/proposals/moderation/VDR-ADMIN-MEMBER-IDENTITY.r1.toml) ngày 29/12/2026 ([`PRODUCT_CONFIRMED`](../../decisions/signoffs/moderation/VDR-ADMIN-MEMBER-IDENTITY.r1.toml)).

- **Thứ bậc nhận diện (Thành viên và Phản hồi):**
  - Danh sách thành viên (`#members-list`), hồ sơ thành viên (`#profile-page`) và đầu trang chi tiết phản hồi (`#fb-reporter`) hiện **tên hiển thị** và **email đã xác minh** làm nhận diện chính. `@địa chỉ` do người dùng tự sửa nằm ở dòng phụ nhỏ và nhạt hơn. Khi chưa có địa chỉ, danh sách và hồ sơ ghi “Chưa có địa chỉ”. Chi tiết phản hồi bỏ phần này trên dòng thông tin hồ sơ.
  - Với báo cáo chuyển lên Admin, email nhận diện người gửi, tác giả và người viết nhận xét trong phần chi tiết riêng của Staff, theo quyền đọc hiện tại. Bản thân báo cáo, tác phẩm, bản gửi và nhận xét được đối chiếu bằng mã.
  - Không tạo hệ mã ngắn riêng kiểu `TV-7K3M`; không hiện UUID trên mặt chính để phân biệt thành viên.
- **Bốn trạng thái email (`data-email-state`):**
  - `verified`: hiện địa chỉ email đã xác minh (màu chính `--vk-on-surface`, kèm nút sao chép trên hồ sơ `#profile-copy-email` và chi tiết phản hồi `#fb-copy-reporter-email`).
  - `absent`: `Chưa có email` (màu phụ `--vk-on-surface-variant`).
  - `deleted`: `Đã xóa (không còn email)` (màu phụ `--vk-on-surface-variant`).
  - `unavailable`: `Chưa đọc được email` (màu phụ `--vk-on-surface-variant`) khi Identity lỗi hoặc timeout; trang vẫn dùng được và **không bao giờ lấy UUID thay email**.
- **Ranh giới riêng tư và dữ liệu:**
  - Identity sở hữu email; App hỏi theo lô qua RPC riêng và không chép email sang PostgreSQL của App.
  - Chỉ Staff Admin nhận email; Moderator, Product API, trang công khai, URL, log và audit không nhận (giữ nguyên từ khóa `q` Admin tự gõ ở ô tìm thành viên).
  - Khóa chính, quyền, lịch sử và URL vẫn neo theo `principal_id` (UUID).
- **Khối gập “Thông tin đối chiếu” và sao chép một chạm:**
  - Mã đầy đủ 36 ký tự của thành viên, tác phẩm, bản gửi (revision), nhận xét, báo cáo, ca kiểm duyệt và phản đối đặt trong `<details class="vk-admin-ref">` gập sẵn mang nhãn “Thông tin đối chiếu”.
  - Trong thẻ, khối gập không có nền và không thụt vào: chữ và mũi tên thẳng mép các dòng phía trên. Khi đứng riêng trên nền trang, khối là một thẻ với padding ngang bằng các thẻ khác. Cả hai chỗ phân cấp bằng cỡ và màu chữ.
  - Ở ca thường và ca bot, liên kết “Mở trang Tác phẩm” nằm ngoài khối gập. Người dùng mở được tác phẩm ngay cả khi khối còn đóng.
  - Mã rút gọn đứng ngoài khối gập, như bản công khai ở trang Tác phẩm, dùng `CopyableId`: nút chỉ có biểu tượng 14 px, vùng chạm bằng một điều khiển đầy đủ, sao chép mã đủ 36 ký tự. Biểu tượng đổi thành dấu tích khi xong; chỉ lỗi mới hiện chữ.
  - Mỗi dòng mã có nút “Sao chép” (`CopyButton`, vùng chạm ≥ 44 px) kèm vùng `role="status" aria-live="polite"` báo kết quả mà không cướp focus.
- **Một hàm rút gọn `short_id` duy nhất:**
  - Mọi nơi trong Vink Admin bắt buộc hiện mã rút gọn dùng chung `apps/vink-admin-web/src/identity.rs::short_id`, lấy **8 ký tự cuối ngẫu nhiên** có tiền tố `…` (`…xxxxxxxx`) để hai UUIDv7 tạo cùng mili giây vẫn phân biệt được.
- **Chống tràn ngang:**
  - Chuỗi email 254 byte liền mạch dùng `overflow-wrap: anywhere`, `min-inline-size: 0`, `max-inline-size: 100%` và flex-basis `min(100%, …)` để không gây cuộn ngang ở 320 px và cỡ chữ 200%.

## Giả định và khoảng trống

| ID | Nội dung | Trạng thái |
| --- | --- | --- |
| A-03 | API đọc một thành viên theo ID: `GET /staff/members/{principal_id}` | Đã đóng (#1349); `find_member_by_id` gọi một lần |
| A-04 | Lựa chọn hạn 30 ngày/90 ngày/1 năm là gợi ý UX; API nhận `expires_at` RFC 3339 hoặc `null`. Hạn mặc định và tối đa còn `O-18` OPEN | Chờ chủ sản phẩm |
| A-05 | Sau `204` của thu hồi ghế, UI đọc lại `GET /admin-seats` để nêu số ghế còn lại | Đề xuất UI |
| A-06 | Trước bước gửi cuối của ghế cuối, UI đọc lại ghế để phát hiện dữ liệu vừa đổi; API không có phiên bản kỳ vọng | Đề xuất UI, cần rà khi ghép |
| A-07 | Ghi mất kết nối coi là chưa rõ kết quả; các thao tác chưa có khóa idempotency | Giữ cho tới khi API có khóa |
| A-10 | Chỉ người giữ ghế duy nhất (chính người đang xem) có thể thu hồi ghế cuối: máy chủ trả `not_last_seat` nếu đích khác người đang xem | Theo `start_last_seat` |
| A-11 | Hợp đồng hàng chờ `/staff/moderation/works/queue/page` và `/appeals/page` hiện có `limit`/`cursor` và chưa có tham số tìm kiếm `q` hay hàng chờ gộp Works + Comments + Appeals từ một endpoint; bản nháp gộp lọc loại và tìm kiếm trên client để chủ sản phẩm thử hành trình trước khi redesign | `#880` tách 3 tab nguồn độc lập với cursor riêng; hộp gộp/tìm theo `q` cần hợp đồng API nếu yêu cầu |
| A-12 | Staff API đọc riêng một nhận xét đang hiển thị hoặc đang ẩn do hậu kiểm: `GET /staff/moderation/comments/{id}` ([hợp đồng](admin-staff-contract.md)) | Đã đóng ở API (#1350); màn hình hiện nội dung ở lát 3 của Admin R3 (#1351) |
| A-13 | `USER-05@r2` (Works AI/Human/Hybrid), `ADM-04@r3` và `O-15@r3` vẫn ở trạng thái `PENDING` chờ signoff dù code API #798/#799/#840/#843 đã có trên `develop`; riêng `VDR-MODERATION-COMMENT-RESTORE@r1` (OP-03 A) đã `PRODUCT_CONFIRMED` | Kiểm tra hiện trạng bằng `cargo xtask decision query` |
| A-15 | Bộ đếm/lỗi lý do dùng đúng ngưỡng 1–240 ký tự một dòng cho các lệnh Staff Works/Automation/Appeal/Correction (`DecisionReason`) và 1–500 ký tự (cho phép xuống dòng) cho quyết định/ẩn/khôi phục nhận xét (`ModerationReason`) của App | Theo `services/vink-app` |
| A-16 | Bản nháp r1 gộp hai luồng `GET /staff/feedback` và `GET /staff/moderation/reports` thành một danh sách và lọc loại/trạng thái trên client. Hai luồng xếp `report_id` giảm dần, nhận `cursor`/`limit` (1–50, mặc định 20) | #881 chọn CHOICE-01 hai tab theo luồng, mỗi tab một cursor; hàng chuyển lên lọc theo `status` trước phân trang (#1463). Phản hồi tài khoản và App cũ chỉ lọc phần đã tải. Hộp gộp cần hợp đồng lọc/thứ tự từ #800 |
| A-17 | `reason` trong một mục `staff.history[]` được coi là có thể vắng (mục cũ); UI hiện “người thực hiện không ghi lý do” thay vì lỗi. Fixture hợp đồng luôn có `reason` | #881 giữ cách hiện này; nhãn loại, lý do, trạng thái hoặc kết luận chưa biết hiện giá trị thô |
| A-18 | Staff API trả tên, địa chỉ và ảnh của người xử lý, người phản đối và người báo cáo ([hợp đồng](admin-staff-contract.md#danh-tính-người-xử-lý-1349)) | Đã đóng ở API (#1349). Hồ sơ, Hệ thống và Nhật ký hiện tên, ảnh (#1353); màn kiểm duyệt và phản hồi theo #1351, #1352 |
| A-19 | Chi tiết không trả các phiên bản quyết định đã ghi trên đối tượng | #881 đọc lịch sử Works/nhận xét của đối tượng để gợi ý quyết định (vẫn cho nhập tay), liên kết sang `/moderation/works/:work_id` hoặc `/moderation/comments/:comment_id`; App kiểm lại ở commit (`report_decision_mismatch`). Luồng chuyển lên đã lọc tự né ở máy chủ; luồng phản hồi khóa kết luận khi người gửi là chính Admin |

> **Các giả định fixture Preview đã gỡ ở `#882`:** `A-01` (5 mục/trang fixture; API thật dùng 30–50/tối đa 100), `A-02` (tìm `@` ở client Preview), `A-08` (mật khẩu/mã email giả `042 917`), `A-14` (nút mô phỏng AI trong `#mod-automation`), `A-20` (nút giả lập 409 và kịch bản `feedback-*` của Preview). Giữ mã tham chiếu tại [snapshot lịch sử](https://github.com/loveoverflowcom/vink/blob/f03e7916759eae53b48c949ad5916e3586a64f15/docs/domains/moderation/admin-layout-spec.md#L503-L521).

*(Mục `REAL_API=NOT_RUN`, `REAL_BROWSER_IME=NOT_RUN` trong các lượt r1 là giới hạn của bản nháp Preview đã gỡ; kiểm thử Admin thật xem tại [`apps/vink-admin-web`](../../../apps/vink-admin-web/README.md#chạy-và-kiểm).)*
