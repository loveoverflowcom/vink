# LayoutSpec · Vink Admin — bốn nhóm quản trị (bản nháp Preview)

Trạng thái thiết kế `DESIGN_PROPOSED`, `NO_APPROVED_REFERENCE`. Phạm vi [#833](https://github.com/loveoverflowcom/vink/issues/833) (PR 1/4), [#834](https://github.com/loveoverflowcom/vink/issues/834) (PR 2/4) [#835](https://github.com/loveoverflowcom/vink/issues/835) (PR 3/4) và [#836](https://github.com/loveoverflowcom/vink/issues/836) (PR 4/4) của [#832](https://github.com/loveoverflowcom/vink/issues/832) dưới [#747](https://github.com/loveoverflowcom/vink/issues/747).
Đây là bản nháp UX để chủ sản phẩm dùng thử và thiết kế lại; không là mốc nghiệm thu thị giác và không đổi
quyết định sản phẩm. Quyết định áp dụng: `ADM-01@r3` (`PRODUCT_CONFIRMED`), `VDR-MODERATION-COMMENT-RESTORE@r1` (`PRODUCT_CONFIRMED`: OP-03 A — Admin được khôi phục nhận xét ẩn do hậu kiểm, không khôi phục nhận xét tác giả tự gỡ), `USER-05@r1` (`PRODUCT_CONFIRMED`; `USER-05@r2` đang `PENDING`), `ADM-04@r1` (`r3` đang `PENDING`), `O-15@r2` (`r3` đang `PENDING`), `MOD-06..15` và Q06–Q14 của #747. Trường hoặc phản hồi suy từ mô tả mà chưa có nguồn
trong hợp đồng được liệt kê ở [Giả định và khoảng trống](#giả-định-và-khoảng-trống).

Nguồn đã đối chiếu ở `develop@1efef0b`: [Admin shell](../../../apps/vink-admin/src/lib.rs), [các nhóm hiện có và AutomationPanel](../../../apps/vink-admin/src/pages.rs),
[xác thực lại](../../../apps/vink-admin/src/reauth.rs), [API client Staff](../../../apps/vink-admin/src/api.rs), [Staff HTTP](../../api/staff.md),
[xử lý thành viên và ghế](../../../services/vink-app/src/http/staff_members.rs), [kiểm duyệt & tự động](../../../services/vink-app/src/http/moderation.rs), [lịch sử & sửa sai](../../../services/vink-app/src/http/moderation_history.rs), [phản đối](../../../services/vink-app/src/http/appeals.rs), [báo cáo & phản hồi](../../../services/vink-app/src/http/reports.rs) (đối chiếu thêm ở `develop@5c5c22f`), [đặc tả cộng đồng V1](community-moderation-v1.md), fixture HTTP trong [`services/vink-app/contracts/http/v1/fixtures/`](../../../services/vink-app/contracts/http/v1/fixtures/),
[ranh giới Web/Preview](../../engineering/web-preview-boundary.md), [UI System](../../../packages/ui-system/README.md).

## Chạy bản nháp

| Việc | Cách làm |
| --- | --- |
| Mở | `cargo xtask dev preview`, rồi mở `#admin/default` từ nhóm bản nháp ở đầu gallery (`Vink Admin — Bản nháp`, chỉ có ở Preview Leptos). Mỗi kịch bản là một đường mở: `#admin/<kịch bản>` |
| Chạy khi tắt App, Identity, PostgreSQL | Mặc định. Màn không gọi dịch vụ nào; dữ liệu là `[Mẫu]` trong [`admin/fixture.rs`](../../../apps/vink-preview/leptos/src/admin/fixture.rs); “máy chủ” là [`Backend`](../../../apps/vink-preview/leptos/src/admin/backend.rs) thuần Rust |
| Chọn phản hồi kế tiếp | Vùng `#adm-fixture` phía trên khung: *Phản hồi kế tiếp* (bình thường, mất kết nối khi đọc/ghi, hết phiên, mất quyền, dữ liệu vừa đổi), *Giữ phản hồi* cùng *Phát phản hồi cũ nhất / mới nhất*, *Mô phỏng quá 5 phút*, *Thêm ghế Admin khác*, *Đặt lại fixture* |
| Màn rộng/hẹp, sáng/tối, chữ 200% | Các điều khiển Preview sẵn có (Khung mẫu 320/390/834/1440, Giao diện, Cỡ chữ). Shell đo bề rộng khung (`ResizeObserver`) chứ không đo cửa sổ |
| Quay lại | Nút Quay lại của trình duyệt (`popstate`) và nút quay về danh sách cùng dùng lịch sử của màn |

| Kịch bản (`#admin/…`) | Điểm xuất phát |
| --- | --- |
| `default` | Danh sách Thành viên, 14 người, mỗi trang 5 |
| `loading` | Danh sách đang tải: phản hồi bị giữ cho tới khi bấm *Phát phản hồi* |
| `no-results` | Truy vấn đã nhập không khớp ai |
| `error` | Lần đọc đầu lỗi mất kết nối; *Thử lại* thành công |
| `reauth` | Phiên đăng nhập quá 5 phút: thao tác nhạy cảm đầu tiên đòi xác thực lại |
| `last-seat` | Chỉ người đang xem giữ ghế Admin; mở sẵn hồ sơ của chính mình |
| `session-expired`, `permission-lost` | Lần đọc đầu trả hết phiên / mất quyền |
| `moderation` | Nhóm **Kiểm duyệt & AI**: cấu hình chế độ duyệt Works + MOD-14 và hàng chờ ca tác phẩm · nhận xét · phản đối |
| `moderation-work` | Chi tiết ca tác phẩm theo phiên bản kèm lịch sử nhiều revision (`ai_mock`, `ai_real`, thiếu bằng chứng cũ, hậu kiểm, sửa sai) |
| `moderation-appeal` | Chi tiết phản đối của tác giả kèm bản gửi duyệt và kết luận giữ nguyên / đảo của Admin |
| `moderation-comment` | Chi tiết nhận xét: duyệt hàng chờ, ẩn hậu kiểm, khôi phục theo OP-03 A (`VDR-MODERATION-COMMENT-RESTORE@r1`), chặn tự gỡ |
| `moderation-paused` | Trạng thái dừng khẩn cấp MOD-14 hoặc AI chưa đủ điều kiện / lỗi đẩy ca về hàng chờ người |
| `feedback` | Nhóm **Phản hồi**: hộp tiếp nhận gộp phản hồi tài khoản/quyền riêng tư/kỹ thuật và báo cáo nội dung chuyển lên Admin, 9 mục, mỗi trang 5 |
| `feedback-detail` | Chi tiết báo cáo tác phẩm đã chuyển lên Admin, có lý do chuyển lên và nút thử “Admin khác vừa xử lý” |
| `feedback-empty`, `feedback-error` | Hộp phản hồi trống; lần đọc đầu lỗi mất kết nối, *Thử lại* thành công |
| `feedback-session-expired`, `feedback-permission-lost` | Lần đọc đầu của nhóm Phản hồi trả hết phiên / mất quyền |
| `system` | Phiên Staff mẫu và lối mở Nhật ký |
| `audit` | Nhật ký xuyên ca, có phân trang và sự kiện cũ thiếu lý do |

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
  surface Preview Leptos `admin` (`#admin/<kịch bản>`), trạng thái đủ cả đang tải/rỗng/lỗi/xung đột; dữ liệu [Mẫu].
Intent: danh sách + tìm kiếm; trang chi tiết với hai khu quyết định độc lập; quy trình nhiều bước cho ghế cuối.
  Điều người dùng phải làm được: tìm → mở → đổi quyền → quay lại thấy đúng kết quả.
Sources: develop@4a2ed7a; file ở phần Nguồn; chưa có Canvas/Drive.
References: không có mốc được duyệt. Giống: token Lavender, Be Vietnam Pro, shell của Vink Admin hiện có
  (rail/thanh dưới). Được đổi: mọi thứ khác theo phản hồi thử.

Screen #admin — Vink Admin trong khung mẫu
  Region #adm-fixture — điều khiển fixture, chỉ có ở Preview, không thuộc UI thật
  Grid #adm-frame — khung do Preview đo bề rộng (rộng ≥ 1100: rail mở; 760–1099: rail gọn; < 760: thanh dưới)
    Region #adm-rail — NavigationRail: Thành viên · Kiểm duyệt & AI · Phản hồi · Hệ thống; chân rail: Phiên quản trị
    Region #adm-top — TopBar (chỉ màn hẹp): tên + liên kết Phiên quản trị
    Region #adm-bottom — BottomNavigation (chỉ màn hẹp): đúng bốn nhóm, cùng thứ tự
    Region #adm-main (tabindex -1, đích của focus khi đổi trang) — cuộn chính
      Region #adm-banner — Banner phiên (hết hạn, đọc lại phiên lỗi)
      Column #members-page
        Region #members-heading — H1 “Thành viên” + một câu mô tả
        Region #members-search — SearchField (q) + dòng trạng thái #members-summary (aria-live=polite)
        Region #members-results — ContentRegion: danh sách | đang tải | rỗng/không khớp | lỗi có Thử lại
          List #members-list → ListItem [data-member=principal_id] → liên kết tên + @handle + nhãn Moderator/Ghế Admin/Standing
          Region #members-more — “Tải thêm” (khi có next_cursor) | ListEnd
      Column #profile-page
        Region #profile-back — “← Danh sách thành viên”
        Region #profile-heading — H1 tên + @handle + Standing; DescriptionList #profile-facts
        Region #profile-moderator — Surface: trạng thái, hạn, hành động Bổ nhiệm | Gia hạn · Thu hồi; InlineNotice #moderator-notice
        Region #profile-seat — Surface: ghế độc lập với Moderator; hành động Cấp | Thu hồi | Thu hồi ghế cuối…; InlineNotice #seat-notice
      Column #last-seat-page
        Region #last-seat-back — “Hủy, giữ ghế”
        Region #last-seat-heading — H1 “Thu hồi ghế Admin cuối cùng của {tên}”
        List #last-seat-steps — 1 Hậu quả và lý do → 2 Mật khẩu → 3 Mã email (aria-current=step)
        Region #last-seat-panel — nội dung bước hiện tại + InlineNotice #last-seat-notice
        Region #last-seat-done — sau thành công: mất quyền Staff, đường phục hồi qua người vận hành
  Overlay #member-action-dialog — Dialog (lý do + thời hạn); Overlay #reauth-dialog — xác thực lại

Hierarchy: nhóm hiện tại (rail) → tiêu đề trang → hành động chính của trang. Danh sách: ô tìm là điểm vào chính, hàng là
  liên kết có tên đầy đủ. Hồ sơ: hai khu cùng cấp, hành động hủy quyền dùng nút Danger, cấp/gia hạn dùng Filled/Tonal.
  Ghế cuối: nút xác nhận chỉ xuất hiện ở bước cuối, Danger, cạnh “Hủy”.
Sizing: nội dung tối đa 64 rem; hàng danh sách cho phép tên dài xuống dòng; không đặt chiều cao cố định cho nội dung;
  spacing theo token `--vk-space-*`; vùng cuộn của khung mẫu đặt `block-size` để Preview kiểm cuộn.
Responsive: rộng → rail mở; vừa → rail gọn; hẹp → TopBar + thanh dưới. Hàng danh sách đổi từ ba cột (tên | quyền | trạng thái)
  xuống hai dòng. Hành động trong thẻ xuống hàng. Không có phần ẩn sau hover.
Scroll: cuộn chính ở `#adm-main`; thanh dưới và rail cố định. Cuộn của danh sách được ghi vào phiên màn và trả lại khi Back.
Overlays: Dialog mở từ nút hành động (trigger giữ làm điểm trả); Escape đóng khi không đang gửi; đang gửi chặn mọi đường đóng.
  Dialog nhận focus ở ô đầu hoặc tiêu đề theo Dialog sẵn có; đóng trả focus về nút trigger còn tồn tại.
Themes: sáng/tối cùng cấu trúc, màu theo role (surface, container, error cho Danger), không dựa vào riêng màu để báo trạng thái.
States: xem [Trạng thái](#trạng-thái-theo-màn).
Interaction: bấm hàng/liên kết → đổi trang và focus H1 trang đích (chỉ khi người dùng khởi phát); Back → khôi phục truy vấn,
  các trang đã tải, vị trí cuộn và focus vào liên kết của người vừa mở (nếu còn). Nhập tìm kiếm không đóng băng IME: giá trị
  điều khiển bằng SearchField; tìm khi bấm Enter hoặc sau khi ngừng gõ, không tìm giữa phiên soạn IME.
  Reduced motion: không có chuyển động bắt buộc, mọi thao tác hoàn tất không phụ thuộc animation.
Accessibility: landmark `nav` (tên “Nhóm quản trị”), `main`; một H1 mỗi trang; danh sách là `ul`; mỗi nút hành động có tên
  gồm tên người; trạng thái đang gửi và kết quả qua vùng polite cạnh nút; thứ tự focus: bỏ qua điều hướng → rail → trang.
Invariants: tại 320 px và 200% chữ không cuộn ngang trong `#adm-main`; mục tiêu chạm ≥ 44 px; focus ring thấy được trên
  mọi liên kết, nút và ô nhập; Back trả đúng `q`, số trang đã tải, `scrollTop` (±2 px) và phần tử focus.
Compare: 1440 và 390 px; sáng/tối; chữ 100% và 200%; các trạng thái ở bảng dưới. Ghi riêng 100% và 200%.
```

### Điều hướng chung

Thứ tự cố định **Thành viên · Kiểm duyệt & AI · Phản hồi · Hệ thống** ở rail và thanh dưới.
Lịch sử trong chi tiết **Kiểm duyệt & AI** giải thích quyết định của một ca theo đúng phiên bản.
**Nhật ký** trong **Hệ thống** phục vụ tra cứu qua nhiều ca, đối tượng và người thực hiện.

## LayoutSpec · Kiểm duyệt & AI (PR 2/4 · #834)

Khi lập [#834](https://github.com/loveoverflowcom/vink/issues/834) tại `4a2ed7a`, `OP-03` còn mở; tới `develop@1efef0b`, `VDR-MODERATION-COMMENT-RESTORE@r1` (`PRODUCT_CONFIRMED` ngày 04/12/2026) đã chốt **OP-03 theo phương án A** (Admin trên Web Admin được khôi phục nhận xét ẩn do hậu kiểm, không khôi phục nhận xét do chính tác giả tự gỡ) và các hợp đồng #797/#798/#799 đã hợp nhất vào `develop`. Bản nháp PR 2 giữ phương án trang riêng từ danh sách để đồng bộ `Back`, dùng trọn chiều rộng đọc nội dung/lịch sử và tách vùng xử lý khỏi danh sách.

```text
LayoutSpec: Vink Admin · Kiểm duyệt & AI r1 — vùng cấu hình Works/MOD-14 + hàng chờ → trang chi tiết riêng (selected theo #832/#834; chủ sản phẩm chưa duyệt)
Context: Admin đã qua Staff session; tác vụ chuyển chế độ duyệt Works (AI/Human/Hybrid) & dừng khẩn cấp MOD-14,
  duyệt hàng chờ ca tác phẩm / nhận xét / phản đối, thu hồi bản công khai, ẩn/khôi phục nhận xét (OP-03 A),
  xem lịch sử theo từng revision + nguồn quyết định, kết luận phản đối và sửa sai chủ động;
  surface Preview Leptos `admin` (`#admin/moderation`, `#admin/moderation-work`, `#admin/moderation-appeal`,
  `#admin/moderation-comment`, `#admin/moderation-paused`), dữ liệu [Mẫu].
Intent: cấu hình Works/MOD-14 độc lập; hàng chờ có lọc theo loại ca và tìm kiếm; ba trang chi tiết chuyên biệt giữ Back
  về đúng ngữ cảnh hàng chờ; tách rõ vị trí nhập lý do, lời nhắn tới tác giả, lịch sử một ca và lối thoát khi xung đột.
Sources: develop@1efef0b; apps/vink-admin/src/{pages,api}.rs, services/vink-app/src/http/{moderation,moderation_history,appeals}.rs,
  docs/api/staff.md, docs/domains/moderation/community-moderation-v1.md, VDR-MODERATION-COMMENT-RESTORE@r1.
References: không có mốc được duyệt. Giống: shell bốn nhóm, Lavender sáng/tối, Be Vietnam Pro, mẫu danh sách–chi tiết
  và fixture bar của PR 1. Được đổi: bố cục vùng cấu hình, thẻ lịch sử theo revision, hành động theo phản hồi thử.

Screen #admin — trong vùng cuộn #adm-main
  Column #moderation-page — hub Kiểm duyệt & AI
    Region #moderation-heading — H1 “Kiểm duyệt & AI” + mô tả ngắn; nút đọc lại toàn màn
    Surface #mod-automation — cấu hình chế độ duyệt Works & dừng khẩn cấp MOD-14
      Region #mod-automation-status — StatusBadge trạng thái chạy (Đang bật / Đang dừng khẩn cấp MOD-14),
        định tuyến Works hiện hành (scripted_mock / human_queue), mức sẵn sàng evaluator (not_configured / mock_#536),
        version CAS và ghi chú Comments V1 luôn thủ công/hậu kiểm
      Region #mod-emergency-controls — công tắc MOD-14 độc lập: “Dừng khẩn cấp (MOD-14)” (Danger, hiệu lực ngay
        không cần xác thực 5 phút) | “Bật lại tự động” (Filled, yêu cầu xác thực 5 phút)
      Region #mod-policy-controls — RadioGroup (Segmented) chọn chế độ Works: AI · Thủ công · Kết hợp + nút áp dụng
        (chuyển Thủ công dùng phiên hiện tại; chọn AI/Kết hợp yêu cầu xác thực 5 phút)
      InlineNotice #mod-automation-notice — kết quả, xung đột version (nút Đọc lại cấu hình), hoặc chưa rõ khi ghi
      Region #mod-sim-controls — thanh thử [Mẫu] nội tuyến: đổi evaluator_readiness (#182 chưa cấu hình vs mock #536),
        “Mô phỏng bài mới vào luồng”, “Mô phỏng AI lỗi / hết retry (giữ ca chờ người)”
    Column #mod-queue-section — Hàng chờ và đối tượng kiểm duyệt
      Region #mod-filters — nhóm nút lọc loại (FilterChip: Tất cả · Ca tác phẩm · Nhận xét · Phản đối) + SearchField #mod-q
      Region #mod-summary (role=status, aria-live=polite) — tổng số mục đã tải và trạng thái đọc
      Region #mod-results — ContentRegion: danh sách | đang tải | rỗng/không khớp | lỗi có Thử lại
        List #mod-list → ListItem [data-mod-item=kind:id] → liên kết mở trang chi tiết riêng (#mod-item-{id})
        Region #mod-more — “Tải thêm” (next_cursor + authority_key) | ListEnd

  Column #work-case-page — chi tiết ca / tác phẩm
    Region #work-back — “← Hàng chờ Kiểm duyệt & AI” + nút “Đọc lại tác phẩm/ca”
    Region #work-heading — H1 tiêu đề tác phẩm + DescriptionList metadata (work_id, revision đang xem, con trỏ công khai,
      decision_version, case_id/case_version, origin, người nhận ca, tự né nếu là tác giả)
    InlineNotice #work-stale-notice — khi phiên bản đã đổi: khóa nút quyết định, chỉ mở nút “Đọc lại để tiếp tục”
    Surface #work-snapshot — nội dung snapshot gửi duyệt / bản công khai (MOD-15); nếu bài riêng tư/đã xóa hoặc hết ca/phản đối,
      ẩn thân bài và nêu rõ lý do giới hạn đọc
    Surface #work-case-actions — hành động theo trạng thái:
      - Khi có ca mở: Nhận ca | Trả ca | Tiếp quản (Admin, lý do bắt buộc) | Chuyển Admin | Ghi chú nội bộ | Kết luận (Duyệt · Từ chối có lý do)
      - Khi đang công khai: Hậu kiểm “Thu hồi bản công khai” (unpublish đúng revision_id + decision_version, lý do bắt buộc)
      - Khi quyết định đã chốt & không có phản đối mở: “Sửa sai chủ động” (Duyệt · Từ chối, lý do bắt buộc, xác thực 5 phút)
      InlineNotice #work-action-notice — kết quả cạnh hành động, cảnh báo xung đột hoặc chưa rõ + nút Đọc lại
    Surface #work-history — Lịch sử một tác phẩm theo từng revision và decision_version
      List #work-history-list — nhóm theo revision (r1, r2, r3…), từng dòng ghi: hành động/kết quả, nguồn
        (AI thật + model | Mock bootstrap #536 — không phải AI thật | Người duyệt + actor_id/grant_id | Hệ thống | Thiếu bằng chứng cũ),
        mã lý do, lý do, lời nhắn tới tác giả (hoặc thông báo đã che theo MOD-15), dấu publicly_withdrawn, Timestamp

  Column #appeal-page — chi tiết phản đối tác phẩm (MOD-10, Admin kết luận cuối V1)
    Region #appeal-back — “← Hàng chờ Kiểm duyệt & AI” + nút “Đọc lại phản đối”
    Region #appeal-heading — H1 tiêu đề tác phẩm + trạng thái phản đối (Đang mở / Giữ nguyên / Đảo quyết định / Đã tự đóng),
      decision_version bị phản đối, lý do của tác giả (author_reason)
    InlineNotice #appeal-stale-notice — khi decision_version/trạng thái vừa đổi: khóa kết luận, yêu cầu “Đọc lại”
    Surface #appeal-snapshot — nội dung snapshot của quyết định bị phản đối (trong phạm vi MOD-15 khi hồ sơ mở)
    Surface #appeal-decision — hành động kết luận của Admin (cần xác thực 5 phút, tự né):
      “Giữ nguyên quyết định” (uphold) | “Đảo quyết định” (reverse) kèm mô tả tác động con trỏ + InlineNotice #appeal-notice
    Surface #appeal-history — chuỗi quyết định của revision bị phản đối (đọc từ lịch sử tác phẩm)

  Column #comment-mod-page — chi tiết kiểm duyệt và hậu kiểm nhận xét
    Region #comment-back — “← Hàng chờ Kiểm duyệt & AI” + nút “Đọc lại nhận xét”
    Region #comment-heading — H1 ngữ cảnh bài viết + tác giả nhận xét + trạng thái (pending / approved / rejected · đã ẩn / removed · tác giả gỡ)
      + version CAS hiện hành + cờ tự né
    InlineNotice #comment-stale-notice — khi version nhận xét đã đổi: khóa quyết định, yêu cầu “Đọc lại”
    Surface #comment-body — nội dung nhận xét (che khi đã xóa theo chính sách) + ngữ cảnh root/reply
    Surface #comment-actions — hành động theo trạng thái:
      - Hàng chờ (pending): “Duyệt” (approve) | “Từ chối” (reject, lý do bắt buộc) | “Gỡ bỏ” (remove, lý do bắt buộc)
      - Đã duyệt (approved): Hậu kiểm “Ẩn nhận xét” (hide, lý do bắt buộc)
      - Đã ẩn do hậu kiểm (rejected, removed=false): “Khôi phục nhận xét” (restore theo OP-03 A / VDR-MODERATION-COMMENT-RESTORE@r1,
        lý do bắt buộc; tạo event mới, không ghi đè event ẩn trước)
      - Tác giả tự gỡ (removed=true): InlineNotice giải thích “Tác giả đã tự gỡ; theo OP-03 A không khôi phục” và không có nút khôi phục
      InlineNotice #comment-notice — kết quả cạnh hành động / xung đột / chưa rõ + nút Đọc lại
    Surface #comment-history — Lịch sử nhận xét theo moderation_version (admit, approve, reject, hide, restore, remove, hold),
      nguồn, actor/grant, missing_legacy_evidence, lý do và lời nhắn

  Overlay #mod-action-dialog — Dialog xác nhận mọi thao tác cần xác nhận/lý do (từ chối, thu hồi công khai,
    tiếp quản, sửa sai, kết luận phản đối, ẩn/khôi phục/gỡ nhận xét, đổi mode/policy Works)
    - Tóm tắt đối tượng, phiên bản kỳ vọng (CAS) và hậu quả
    - Vùng chọn mức (chỉ khi Sửa sai chủ động hoặc Kết luận nếu cần)
    - TextArea #mod-action-reason (bắt buộc 1 dòng ≤ 240 ký tự cho Works/Automation/Appeal hoặc ≤ 500 ký tự cho nhận xét; lỗi hiển thị ngay dưới ô)
    - Nút Hủy (Text) + Xác nhận (Danger cho dừng khẩn cấp/thu hồi/từ chối/gỡ/ẩn; Filled cho duyệt/khôi phục/bật)
  Overlay #reauth-dialog — dùng chung PR 1 (khi bật lại tự động, chọn AI/Hybrid, sửa sai, kết luận phản đối)

Hierarchy: vùng cấu hình & công tắc khẩn cấp MOD-14 luôn tách khỏi hàng chờ để tránh bấm nhầm; trong trang chi tiết,
  cảnh báo phiên bản cũ (`stale`) đứng ngay trên nội dung và hành động; vị trí lý do bắt buộc nằm cố định trong dialog
  xác nhận (ngay dưới tóm tắt hậu quả), tách biệt với ô ghi chú nội bộ ca và bảng lịch sử đọc-only ở cuối trang.
Sizing: nội dung tối đa 64 rem; ID/hash dùng `.vkp-adm-code` (`overflow-wrap: anywhere`); nút hành động `flex-wrap` không tràn ngang.
Responsive: rộng/vừa/hẹp đổi rail ↔ thanh dưới như PR 1; thẻ cấu hình Works & MOD-14 chuyển từ hàng ngang sang xếp dọc;
  nhóm nút hành động và hàng lịch sử xuống dòng tự nhiên, giữ đủ mục tiêu chạm ≥ 44 px.
Scroll: cuộn chính ở `#adm-main`; vào chi tiết từ hàng chờ lưu `scroll_top` và `focus` hàng đã mở để `Back` trả đúng chỗ.
Overlays: `#mod-action-dialog` dùng `AlertDialog`, Escape đóng khi không đang gửi; đóng trả focus về nút trigger trên trang chi tiết.
Themes: sáng/tối dùng token role (`--vk-error-container`, `--vk-warning-container`, `--vk-success-container`, `--vk-secondary-container`);
  phân biệt nguồn AI thật vs Mock #536 vs Người vs Hệ thống vs Thiếu bằng chứng cũ bằng chữ và biểu tượng, không chỉ màu.
States & Interaction:
  - Phiên bản đã đổi (xung đột 409): đóng dialog xác nhận (không tự gửi lại với phiên bản mới), bật cờ `stale`, khóa các nút quyết định,
    hiện `InlineNotice` cảnh báo kèm nút “Đọc lại”; bấm “Đọc lại” nạp snapshot + version + lịch sử mới rồi mới mở lại nút quyết định.
  - Mất kết nối khi ghi (`Uncertain`): không tự gửi lại; hiện `InlineNotice` cảnh báo + nút “Đọc lại”.
  - Bấm `Back` trình duyệt hoặc nút `← Hàng chờ Kiểm duyệt & AI`: khôi phục bộ lọc loại mục, `q`, số trang đã tải, `scroll_top` và focus hàng vừa mở.
Accessibility: mỗi trang có đúng một H1 (`#moderation-heading`, `#work-heading`, `#appeal-heading`, `#comment-heading`, `tabindex="-1"`),
  focus chuyển có chủ đích khi điều hướng hoặc `Back`, không tự cướp focus khi đọc lại hoàn tất hay khi phản hồi muộn bị bỏ qua.
Invariants: tại 320 px và 200% chữ không cuộn ngang trong `#adm-main`; 0 request mạng ngoài Preview; lịch sử một ca không trộn lẫn
  với Nhật ký Hệ thống; kết quả Mock #536 luôn ghi rõ là mock bootstrap và không gắn nhãn AI thật.
Compare: 1440 px, 390 px, 320 px; sáng/tối; chữ 100% và 200%; đủ các trạng thái xung đột phiên bản, MOD-14 dừng/bật lại, AI lỗi,
  ẩn/khôi phục nhận xét OP-03 A, từ chối tự gỡ và kết luận phản đối.
```

### Vị trí lý do và cách ra khỏi xung đột

- **Vị trí lý do:**
  - *Lý do bắt buộc của thao tác* nằm trong `#mod-action-dialog` (`#mod-action-reason`) kèm bộ đếm/kiểm tra độ dài và thông báo lỗi ngay dưới ô nhập. Các hành động thay đổi chính sách/từ chối/thu hồi/tiếp quản/kết luận phản đối/sửa sai/ẩn/khôi phục đều dùng cùng một vị trí này.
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

```text
LayoutSpec: Vink Admin · Phản hồi r1 — bộ lọc loại/trạng thái → hộp tiếp nhận → trang chi tiết riêng → xử lý (selected theo #832/#835; chủ sản phẩm chưa duyệt)
Context: Admin đã qua Staff session; tác vụ phân biệt hai nguồn việc, mở đúng phản hồi, đọc lý do chuyển lên, ghi cách xử lý
  (đã xử lý / bỏ qua) và thấy danh sách cập nhật; surface Preview Leptos `admin` (`#admin/feedback`, `#admin/feedback-detail`,
  `#admin/feedback-empty`, `#admin/feedback-error`, `#admin/feedback-session-expired`, `#admin/feedback-permission-lost`), dữ liệu [Mẫu].
Intent: một hộp, hai nguồn phân biệt bằng nhãn loại; lời người gửi chỉ có ở trang chi tiết; lý do chuyển lên đứng trước lời người gửi;
  quyết định nằm sau khi đọc; xung đột 409 khóa quyết định tới khi “Đọc lại”.
Sources: develop@5c5c22f; services/vink-app/src/http/reports.rs, services/vink-app/src/persistence/reports.rs, docs/api/staff.md,
  fixture `reports.staff.{feedback,escalated}.{page,detail,resolve.*}.json`, community-moderation-v1.md, #800.
References: không có mốc được duyệt. Giống: shell bốn nhóm, Lavender sáng/tối, Be Vietnam Pro, mẫu danh sách–chi tiết, fixture bar
  và dialog lý do của PR 1–2. Được đổi: nhãn loại, bố cục khối lý do chuyển lên, cách hiển thị kết quả.

Screen #admin — trong vùng cuộn #adm-main
  Column #feedback-page — hộp tiếp nhận
    Region #feedback-heading — H1 “Phản hồi” + mô tả hai nguồn; nút “Đọc lại hộp” (#fb-reload)
    Column #fb-queue-section — H2 “Hộp tiếp nhận”
      Region #fb-kind-filters (role=group, nhãn “Loại”) — FilterChip: Tất cả loại · Phản hồi tài khoản · Báo cáo tác phẩm · Báo cáo nhận xét
      Region #fb-status-filters (role=group, nhãn “Trạng thái”) — FilterChip: Mọi trạng thái · Cần xử lý · Đã xử lý · Đã bỏ qua
      Region #fb-summary (role=status, aria-live=polite) — số mục đã tải, còn trang hay hết
      Region #fb-results — ContentRegion: danh sách | đang tải | hộp trống | không khớp bộ lọc (“Xóa bộ lọc”) | lỗi có “Thử lại”
        List #fb-list → ListItem [data-fb-item=id, data-fb-kind, data-fb-status] → liên kết #fb-item-{id}:
          loại · lý do người gửi chọn, đối tượng rút gọn + phiên bản, nhãn trạng thái, thời điểm gửi (không có lời người gửi)
        Region #fb-more — “Tải thêm” | ListEnd

  Column #feedback-detail-page — chi tiết một phản hồi
    Region .vkp-adm-backbar — “← Hộp phản hồi” (#fb-back) + “Đọc lại phản hồi” (#fb-reload-detail)
    Region #feedback-detail-heading — H1 “<loại> · <lý do>”
    InlineNotice #fb-stale-notice — sau 409: khóa quyết định, nút “Đọc lại”
    InlineNotice #fb-read-error — đọc chi tiết lỗi, nút “Thử lại”
    Region #fb-status — StatusBadge trạng thái + phiên bản CAS
    DescriptionList #fb-facts — loại, lý do, thời điểm, người gửi (mã rút gọn), đối tượng, phiên bản tác phẩm, phiên bản đã thấy, mã báo cáo
    Surface #fb-escalation (chỉ báo cáo nội dung) — H2 “Lý do chuyển lên Admin”: lý do của Moderator, hoặc “Người chuyển lên không ghi lý do”;
      người chuyển + thời điểm
    Surface #fb-details — H2 “Lời người gửi”: chi tiết người gửi viết, hoặc “Người gửi không viết thêm chi tiết”
    Surface #fb-actions — H2 “Cách xử lý”
      Region #fb-outcome (tabindex -1) → #fb-notice — kết quả, chưa rõ, xung đột (nút “Đọc lại”)
      - Khi còn chờ: “Ghi đã xử lý” (Filled) | “Bỏ qua” (Outlined) mở #fb-resolve-dialog; khu thử [Mẫu] “Giả lập Admin khác vừa xử lý (409)”
      - Khi đã đóng: InlineNotice Info + DescriptionList #fb-resolution (kết quả, người xử lý, lúc, lý do, phiên bản quyết định liên quan)
    Section #fb-history — H2 “Lịch sử xử lý”: #fb-history-list (chuyển lên, đã xử lý, bỏ qua; người thực hiện, lý do, phiên bản) | #fb-history-empty

  Overlay #fb-resolve-dialog — AlertDialog “Ghi đã xử lý” / “Bỏ qua”
    - Ngữ cảnh: mã phản hồi + phiên bản kỳ vọng; giải thích 409 không ghi gì
    - #fb-resolve-error — lỗi máy chủ sửa được trong dialog (422 `disposition`, 409 `report_decision_mismatch`)
    - TextField #fb-resolve-reason (bắt buộc, một dòng ≤ 240 ký tự) + bộ đếm #fb-resolve-rule
    - TextField #fb-resolve-related (chỉ “Ghi đã xử lý” báo cáo nội dung): phiên bản quyết định đã ghi ở Kiểm duyệt & AI
    - Hủy (Text) + Xác nhận (Filled); khi Preview giữ phản hồi có nút “Phát phản hồi” ngay trong dialog

Hierarchy: trang chi tiết đọc theo thứ tự trạng thái → sự kiện → lý do chuyển lên → lời người gửi → cách xử lý → lịch sử;
  Admin đọc đủ trước khi tới nút quyết định. Kết quả (#fb-notice) nằm ngay trên nút trong khu “Cách xử lý”.
Sizing: nội dung tối đa 64 rem; mã dùng `.vkp-adm-code` (`overflow-wrap: anywhere`); lời người gửi là `pre` xuống dòng tự nhiên.
Responsive: rộng/vừa/hẹp đổi rail ↔ thanh dưới như PR 1; hai nhóm chip xếp dọc, chip tự xuống dòng; nút hành động `flex-wrap`.
Scroll: cuộn chính ở `#adm-main`; mở chi tiết lưu `scroll_top` và mục focus vào `fb_queue` để Back trả đúng chỗ.
Overlays: Escape đóng khi không đang gửi và trả focus về nút đã mở; gửi thành công hoặc lỗi cần giải thích ở trang thì đóng dialog
  và đưa focus về #fb-outcome (nút mở dialog không còn khi phản hồi đã đóng).
Themes: sáng/tối dùng token role; trạng thái phân biệt bằng chữ trong nhãn, không chỉ màu.
States & Interaction:
  - Ghi thành công: chi tiết thay bằng bản máy chủ trả; hàng trong danh sách được vá tại chỗ (giữ vị trí kể cả khi không còn khớp bộ lọc).
  - Người khác vừa xử lý (409 `report_version_stale` / `report_closed`): đóng dialog, bật cờ stale, khóa nút, hiện #fb-stale-notice;
    “Đọc lại” tải bản mới và cho thấy ai đã xử lý.
  - Mất kết nối khi ghi: chưa rõ kết quả, không có “Gửi lại”; “Đọc lại” cho biết thay đổi đã ghi hay chưa.
  - Hết phiên / mất quyền: dừng toàn màn, xóa dữ liệu phản hồi khỏi màn (cổng chung của PR 1).
Accessibility: mỗi trang đúng một H1 (`#feedback-heading`, `#feedback-detail-heading`, `tabindex="-1"`); nhóm chip có nhãn;
  danh sách là `ul`; kết quả và tóm tắt qua vùng polite; không chuyển focus vì đọc xong hay phản hồi muộn.
Invariants: tại 320 px và 200% chữ không cuộn ngang trong `#adm-main`; 0 request mạng ngoài Preview; danh sách không chứa
  lời người gửi hay mã người gửi; một lần ghi cho mỗi lần xác nhận.
Compare: 1440, 390, 320 px; sáng/tối; chữ 100% và 200%; giảm chuyển động; các trạng thái ở bảng dưới.
```

### Vị trí lý do, kết quả và thông báo khi hồ sơ vừa đổi

- **Lý do chuyển lên:** khối `#fb-escalation`, ngay sau dữ kiện và trước lời người gửi, chỉ với báo cáo tác phẩm/nhận xét. Lấy từ mục
  `escalated` trong `staff.history`; mục không có lý do hiện câu “Người chuyển lên không ghi lý do” thay vì để trống.
- **Lý do của Admin:** ô `#fb-resolve-reason` trong dialog, lưu vào lịch sử. Phiên bản quyết định liên quan (`#fb-resolve-related`) chỉ hiện
  khi ghi đã xử lý một báo cáo nội dung, theo `Disposition::validate` của App.
- **Kết quả:** `#fb-notice` ngay trên nút quyết định; khi đã đóng, `#fb-resolution` thay chỗ các nút. Hàng trong hộp hiện cùng nhãn trạng thái.
- **Hồ sơ vừa đổi:** `#fb-stale-notice` ngay dưới H1, trên mọi dữ kiện; nút quyết định khóa tới khi “Đọc lại” thành công.

| Trạng thái | Hiển thị | Phục hồi |
| --- | --- | --- |
| Hộp đang tải lần đầu | Skeleton; `#fb-summary` “Đang tải hộp phản hồi…” | Tự hoàn tất |
| Hộp trống | Empty `FirstUse` “Hộp phản hồi đang trống” | — |
| Không khớp bộ lọc | Empty `NoResults` nêu hai bộ lọc + “Xóa bộ lọc” | Về Tất cả loại · Mọi trạng thái |
| Lỗi đọc hộp | Panel lỗi có “Thử lại”; nếu đã có trang trước thì giữ hàng đã tải | Thử lại đúng cursor |
| Phản hồi muộn | Bị bỏ khi bộ lọc đã đổi hoặc đã mở báo cáo khác (kể cả mở lại cùng báo cáo — ABA) | — |
| Đang gửi quyết định | Nút Xác nhận Pending; lần bấm thứ hai không tạo yêu cầu; Escape bị chặn | Chờ phản hồi |
| Lỗi sửa được (422 `disposition`, 409 `report_decision_mismatch`, lý do sai) | Lỗi trong dialog, dialog giữ nguyên | Sửa rồi xác nhận lại |
| Người khác vừa xử lý (409) | `#fb-stale-notice`, nút khóa | “Đọc lại” |
| Chưa rõ kết quả | `#fb-notice` cảnh báo, không có “Gửi lại” | “Đọc lại” |
| Hết phiên / mất quyền | Cổng `#adm-gate-expired` / `#adm-gate-lost`; dữ liệu phản hồi bị xóa | Đăng nhập lại |

## LayoutSpec · Hệ thống và Nhật ký (PR 4/4 · #836)

Bản nháp dùng bố cục trang riêng của #832. Nguồn đối chiếu tại `develop@51c3a3bc` gồm
[phiên Staff](../accounts/staff-session.md), [Staff System API](../../api/staff.md),
[mã truy vấn Nhật ký](../../../services/vink-app/src/http/staff_system.rs) và [#799](https://github.com/loveoverflowcom/vink/issues/799).

```text
Screen #admin — giữ thanh điều hướng và màu Lavender sáng/tối của shell
  Region #adm-main — cuộn chính
    Page #system-page — H1 Hệ thống
      Card Phiên quản trị [Mẫu] — người đang xem, phiên, thời điểm và xác thực lại
      Card Nhật ký — lối mở danh sách tra cứu xuyên ca
    Page #audit-page — quay về Hệ thống, H1 Nhật ký
      Form #audit-filters — người thực hiện, hành động, loại đối tượng, từ ngày và đến ngày (UTC)
        Apply — áp dụng tổ hợp bộ lọc từ trang đầu
        Reset — xóa bộ lọc và quay về trang đầu
      Region #audit-results — thông báo số sự kiện, danh sách hoặc trạng thái rỗng/lỗi/đang tải
        List #audit-list — mỗi hàng mở một sự kiện, kèm người thực hiện, đối tượng và thời điểm
        Button #audit-more — tải trang kế khi còn cursor
    Page #audit-event-page — quay về Nhật ký, H1 Chi tiết sự kiện
      Facts — thời điểm, người thực hiện, hành động, đối tượng, kết quả và lý do
      Notice — sự kiện cũ thiếu lý do hiển thị giải thích ngay tại chi tiết
Responsive: rộng dùng rail; hẹp dùng thanh dưới, bộ lọc và các trường chi tiết xuống dòng.
  Cả hai giữ một thứ tự đọc và một trang cho mỗi điểm đến. Chừa mép cho vòng focus.
Interaction: mở trang đưa focus vào H1. Back qua UI hoặc trình duyệt khôi phục bộ lọc,
  các trang đã tải, vị trí cuộn và focus của hàng vừa mở; từ Nhật ký về Hệ thống trả focus về lối mở.
  Đổi bộ lọc phải bỏ cursor cũ. Phiên mất hiệu lực gỡ dữ liệu và hiện cổng phiên chung.
Accessibility: điều khiển có nhãn, focus nhìn thấy, thông báo tải/rỗng, thao tác độc lập với animation.
Compare: cửa sổ 1440 và 390 px; sáng/tối; chữ 100% và 200%; bàn phím; không cuộn ngang.
```

Bộ lọc ngày dùng hai đầu mút bao gồm cả ngày theo UTC. Tên người thực hiện, khóa hàng và lý do
đọc được là dữ liệu minh họa. Hợp đồng hiện trả `actor_id`, `occurred_at`, loại hành động,
loại/mã đối tượng, `related_id` và `result` cùng cursor. Chi tiết Preview đọc metadata của
hàng đã tải. Khi ghép API, cần chốt nguồn hiển thị tên người thực hiện, khóa sự kiện và
lý do được phép xem. Fixture chỉ chứa mã và nhãn giả cùng lý do soạn riêng cho bản nháp.

### Thử bốn nhóm từ gallery

Chạy `cargo xtask dev preview` rồi chọn **Vink Admin — Bản nháp**. Có thể mở trực tiếp
`#admin/system` hoặc `#admin/audit` để thử riêng Nhật ký. Hành trình dưới đây có regression trong
[`admin-audit.mjs`](../../../apps/vink-preview/leptos/e2e/admin-audit.mjs). Các ca riêng của ba nhóm
đầu vẫn có regression riêng trong cùng lệnh `cargo xtask verify preview`.

| AC của #832 | Thao tác để tái hiện |
| --- | --- |
| AC-01 | Chọn lần lượt Thành viên, Kiểm duyệt & AI, Phản hồi, Hệ thống trong cùng shell. Từ Hệ thống mở Nhật ký, mở một hàng rồi quay lại. Thử rail ở 1440 px và thanh dưới ở 390 px. |
| AC-02 | Từ gallery chọn `last-seat` rồi mở thu hồi ghế cuối. Đọc hậu quả còn 0 ghế, hủy để tiếp tục cùng phiên. Dùng ca Thành viên riêng để xác nhận đến bước mã email, hết hạn và mất quyền. |
| AC-03 | Từ rail vào Kiểm duyệt & AI, mở chi tiết một tác phẩm và xem lịch sử theo revision. Dùng ca Kiểm duyệt & AI riêng để thử phản đối, đổi chế độ, dừng và AI lỗi. |
| AC-04 | Từ rail vào Phản hồi, mở báo cáo tác phẩm chuyển lên và xem lý do. Dùng ca Phản hồi riêng để thử xử lý, quay lại và gặp xung đột. |
| AC-05 | Mở Hệ thống rồi vào Nhật ký. Chọn Quản trị viên mẫu và khoảng 30/11–04/12/2026 (UTC), tải thêm để thấy ca phản đối và nhận xét. Mở A-015 rồi quay lại để kiểm bộ lọc, số hàng, cuộn và focus. Xóa lọc, chọn “Thu hồi ghế Admin” và mở bản ghi cũ. Để thử hết phiên, chọn phản hồi kế tiếp là “Hết phiên Staff (401)” rồi áp dụng lọc hoặc tải thêm. |
| AC-06 | Dùng bàn phím mở và quay về, kiểm focus ở tiêu đề và hàng. Thử trang danh sách/chi tiết ở 1440/390 px, sáng/tối, chữ 200% và giảm chuyển động. Theo dõi mạng trong phiên thử từ gallery. |

Nhật ký đọc snapshot cố định gồm bảy sự kiện, mỗi trang ba mục. Mỗi nhóm dùng fixture riêng để
thử thao tác trong cùng shell.
Khi redesign, cần thử với lượng dữ liệu đủ lớn để chốt mặc định khoảng ngày và cách tìm người
thực hiện. Khi ghép Staff API, đối chiếu cách đổi ngày UTC thành `from` bao gồm đầu ngày và
`until` loại trừ đầu ngày kế tiếp.

## Trạng thái theo màn (Thành viên + Kiểm duyệt & AI)

Mỗi khu phân biệt **dữ liệu đã đọc** (Content × Phase theo [states.md](../../../packages/ui-system/shared/states.md))
với **thao tác đang chờ** (`ActionState`). Dữ liệu cũ giữ nguyên khi đọc lại.

| Màn | Trạng thái | Hiển thị | Phục hồi |
| --- | --- | --- | --- |
| Danh sách Thành viên | Đang tải lần đầu | Skeleton; `#members-summary` “Đang tải thành viên” | Tự hoàn tất; không có thao tác chờ |
| | Có dữ liệu | Hàng + “Tải thêm” hoặc ListEnd; dòng “Đã tải N thành viên” | — |
| | Rỗng hoặc không khớp | Empty `NoResults` kèm “Xóa tìm kiếm” | Xóa tìm kiếm trả về danh sách đầy đủ |
| | Lỗi đọc (mất kết nối) | Panel lỗi có “Thử lại”; nếu đã có dữ liệu thì giữ dữ liệu và hiện InlineNotice | Thử lại; đổi truy vấn bỏ lỗi cũ |
| | Hết phiên / mất quyền | Banner hoặc trang riêng “Phiên đã hết hạn” / “Không còn quyền quản trị”; xóa dữ liệu thành viên khỏi màn | Đăng nhập lại; không có thao tác trên dữ liệu cũ |
| | Phản hồi muộn | Bị bỏ (đổi truy vấn, đổi trang) | — |
| Hồ sơ Thành viên | Đang gửi | Nút ở trạng thái Pending, `StatusBadge` cạnh khu; nút thứ hai bị chặn | Chờ phản hồi |
| | Thành công | InlineNotice Success; dữ liệu hồ sơ và hàng trong danh sách cập nhật | — |
| | Dữ liệu vừa đổi | Notice Warning nêu người khác đã đổi; hồ sơ đọc lại theo thực tế | Xem lại rồi quyết định tiếp |
| | Chưa rõ kết quả (mất kết nối khi ghi) | Notice “Chưa rõ kết quả”, không có “Gửi lại” | “Đọc lại hồ sơ” rồi quyết định |
| | Cần xác thực lại | Mở `#reauth-dialog`; xong thì gửi lại **đúng một lần** thay đổi đã xác nhận | Hủy bỏ thay đổi đang chờ |
| Ghế cuối | Bước hợp lệ | Chỉ một bước hiển thị; mỗi bước giữ `flow` của đúng người và đúng phiên | — |
| | Hủy, đổi người, hết phiên, xác thực lại tạo phiên mới, ghế đã đổi | Bỏ `flow`; challenge cũ không dùng được; trở về bước 1 hoặc hồ sơ kèm lời giải thích | Bắt đầu lại |
| | Thành công | Trang `#last-seat-done`: ghế còn 0, mất quyền Staff, phục hồi bằng `vink-app admin add` do người vận hành | Đăng nhập lại bị từ chối nếu không còn ghế |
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
#profile-heading (tabindex -1) → “← Danh sách thành viên” → nút Moderator → nút ghế
         │ Back / liên kết quay lại                                  │ nút “Thu hồi ghế cuối…”
         ▼                                                           ▼
liên kết hàng k (nếu còn; không thì #members-heading)        #last-seat-heading → bước 1 → 2 → 3
                                                                      │ Hủy → #profile nút ghế

Rail "Phản hồi" → #fb-reload → #fb-kind-filters → #fb-status-filters → liên kết #fb-item-{id} hàng k → “Tải thêm”
         │ mở hàng k
         ▼
#feedback-detail-heading (tabindex -1) → “← Hộp phản hồi” / “Đọc lại phản hồi” → “Ghi đã xử lý” | “Bỏ qua”
         │ Back / nút “← Hộp phản hồi”                                 │ xác nhận xong → #fb-outcome
         ▼
liên kết #fb-item-{id} vừa mở (nếu còn; không thì #feedback-heading)

Rail "Kiểm duyệt & AI" → #mod-automation (MOD-14 / Works policy) → #mod-filters / #mod-q → #mod-list hàng k
         │ mở ca tác phẩm / phản đối / nhận xét
         ▼
#work-heading | #appeal-heading | #comment-heading (tabindex -1) → nút “Đọc lại” → hành động → lịch sử ca
         │ Back / nút “← Hàng chờ Kiểm duyệt & AI”
         ▼
liên kết #mod-item-{id} vừa mở (nếu còn trong danh sách; không thì #moderation-heading)

Dialog hành động (#member-action-dialog / #mod-action-dialog / #fb-resolve-dialog): mở → ô lý do (hoặc Select hạn) → Hủy/Xác nhận; đóng → nút đã mở dialog
```

Không bao giờ chuyển focus vì dữ liệu tải xong hoặc vì phản hồi muộn.

## Ma trận hành động → kết quả → cách phục hồi

Mọi thay đổi Thành viên (và các thao tác nhạy cảm Kiểm duyệt gồm: bật lại MOD-14, chọn chế độ AI/Hybrid cho Works, kết luận phản đối, sửa sai chủ động) cần ghế Admin hiện hành và xác thực trong 5 phút. Riêng dừng khẩn cấp MOD-14, chọn chế độ Thủ công (`human`), nhận/trả/chuyển/kết luận ca thường, thu hồi bản công khai, duyệt/ẩn/khôi phục/gỡ nhận xét chỉ cần phiên Staff có ghế Admin hiện hành. Lý do là bắt buộc với mọi thao tác từ chối, thu hồi, tiếp quản, sửa sai, kết luận phản đối, đổi chế độ/MOD-14, ẩn/khôi phục/gỡ nhận xét.

| Hành động | Điều kiện máy chủ (nguồn) | Kết quả thành công | Từ chối hoặc lỗi → hiển thị | Phục hồi |
| --- | --- | --- | --- | --- |
| Bổ nhiệm Moderator (`POST …/members/{id}/moderator`, hạn tùy chọn) | Chưa có bổ nhiệm; `expires_at` hợp lệ | Hồ sơ “Moderator · hạn …”, hàng trong danh sách có nhãn | `duplicate_grant`: “Người khác đã bổ nhiệm”; `expires_at` sai: lỗi ở ô Hạn | Đọc lại |
| Gia hạn (`PATCH`) | Có bổ nhiệm đang hiệu lực | Hạn mới | `appointment_not_renewable`: “Không còn bổ nhiệm để gia hạn” | Đọc lại, bổ nhiệm lại nếu cần |
| Thu hồi Moderator (`DELETE`) | Có bổ nhiệm | “Không là Moderator”; quyền từ nhóm (nếu có) giữ nguyên và ghi rõ | `404`: “Đã được thu hồi trước đó” | Đọc lại |
| Cấp ghế (`POST /admin-seats`) | Chưa có ghế; principal tồn tại | Hồ sơ “Có ghế Admin”, số ghế tăng | `already_seated`; `404` | Đọc lại |
| Thu hồi ghế khi còn ghế khác (`DELETE /admin-seats/{id}`) | Có ghế; còn ít nhất một ghế sau thu hồi | “Không có ghế”; nếu là chính mình thì mất quyền Staff ngay | `404`: đã bị thu hồi trước | Đọc lại |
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
| Ô tìm | `SearchField` (có IME) | Quy tắc đổi `q` bỏ cursor; không tìm giữa lúc soạn |
| Lọc loại / hạn | `FilterChip`, `Select` | Chip lọc loại mục hàng chờ; hai nhóm chip loại/trạng thái có nhãn (`.vkp-adm-filter-group`) của Phản hồi; lựa chọn hạn Moderator |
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
- **Điểm đăng ký màn:** đăng ký riêng trong Preview Leptos qua `DRAFTS` ở
  [`apps/vink-preview/leptos/src/lib.rs`](../../../apps/vink-preview/leptos/src/lib.rs) và `admin::ENTRY` / `admin::specimen`
  ở [`apps/vink-preview/leptos/src/admin/mod.rs`](../../../apps/vink-preview/leptos/src/admin/mod.rs) — không chạm
  `packages/ui-system/shared/preview-catalog.json` hay CMP/Kotlin vì Vink Admin chỉ có Web.
- **Vòng đời bản nháp — phần riêng cần gỡ khi UI thật thay từng màn:**
  - *Dùng chung (giữ đến khi hết PR 2–4 sử dụng):* `admin/host.rs`, `admin/history.rs`, `admin/groups.rs` (shell, `FixtureControls`, `ReauthDialog`), `admin/mod.rs`, `.vkp-adm*` trong `style/preview.css`, mục `DRAFTS` ở `lib.rs`.
  - *Thành viên (PR 1 · ĐÃ GỠ SAU #879):* UI thật đã ghép vào [`apps/vink-admin`](../../../apps/vink-admin/src/members/mod.rs); phần nháp Thành viên (`{members,profile,last_seat,flow,list}.rs`, dữ liệu thành viên/ghế ở `fixture.rs`/`backend.rs`, các kịch bản Thành viên và `e2e/admin-draft.mjs`) đã được gỡ khỏi Preview. Route `#admin` nhóm Thành viên hiện chỉ giữ `MembersMovedPage` trỏ sang Vink Admin cho tới khi shell Preview ngừng phục vụ #880–#882.
  - *Kiểm duyệt & AI (PR 2):* `admin/{moderation,mod_queue,mod_work,mod_appeal,mod_comment,mod_fixture,mod_backend}.rs` (hoặc module con riêng của Kiểm duyệt & AI), các kịch bản `moderation*` trong `admin::ENTRY`, và phép kiểm riêng của Kiểm duyệt & AI trong `apps/vink-preview/leptos/e2e/`. Khi UI thật thay màn Kiểm duyệt & AI trong `apps/vink-admin`, PR thay thế phải gỡ đồng thời các file/fixture/test này.
  - *Phản hồi (PR 3):* lối vào là kịch bản `feedback*` trong `admin::ENTRY` và `Route::{Feedback, FeedbackDetail}`. Phần riêng cần gỡ: `admin/{feedback,fb_host,fb_model,fb_backend,fb_fixture}.rs`, nhánh `Op::Fb`/`Reply::Fb` và trường `feedback` trong `admin/backend.rs`, các trường `fb_*` và nhánh `Feedback*` trong `admin/host.rs`, `.vkp-adm-filter-group*` trong `style/preview.css` (nếu không màn nào khác dùng), `apps/vink-preview/leptos/e2e/admin-feedback.mjs` và lời gọi trong `preview-smoke.mjs`. Khi gỡ, `FeedbackGroupPage` trở lại trang mô tả trong `admin/groups.rs` hoặc rời Preview cùng shell.
  - *Hệ thống và Nhật ký (PR 4):* lối vào là `system`, `audit` trong `admin::ENTRY`.
    Khi thay màn, gỡ nội dung `SystemGroupPage` trong `admin/groups.rs`, `Route::{Audit, AuditEvent}`,
    `admin/{audit,audit_fixture,audit_host}.rs`, nhánh `Op::Audit`/`Reply::Audit`,
    các trường và nhánh Audit của `admin/host.rs`, các lớp `.vkp-adm-audit-*` và
    `.vkp-adm-page--system` trong `style/preview.css`,
    `e2e/admin-audit.mjs` và lời gọi kiểm liên nhóm trong `preview-smoke.mjs`. Giữ shell và lịch sử
    từng ca khi chúng còn được dùng.


## Giả định và khoảng trống

| ID | Nội dung | Trạng thái |
| --- | --- | --- |
| A-01 | Mỗi trang 5 người (Thành viên) hoặc 5 mục (Kiểm duyệt & AI) trong fixture; API mặc định 30–50, tối đa 100 (`limit`) | Giả định để thấy phân trang |
| A-02 | `q` chứa `@` giữa chuỗi tìm theo email qua Identity ở máy chủ; Preview chỉ tìm tên và handle (có hoặc không có `@` đầu) | Không mô phỏng |
| A-03 | API chưa có chi tiết một thành viên; bản ghép #879 dùng `find_member_by_id` (CHOICE-01: hint query tối đa 10×100 rồi quét theo UUID tối đa 20×100 có cắt sớm) | Đã xử lý phía client (#879); mở nếu danh bạ > 2.000 người |
| A-04 | Lựa chọn hạn 30 ngày/90 ngày/1 năm là gợi ý UX; API nhận `expires_at` RFC 3339 hoặc `null`. Hạn mặc định và tối đa còn `O-18` OPEN | Chờ chủ sản phẩm |
| A-05 | Sau `204` của thu hồi ghế, UI đọc lại `GET /admin-seats` để nêu số ghế còn lại | Đề xuất UI |
| A-06 | Trước bước gửi cuối của ghế cuối, UI đọc lại ghế để phát hiện dữ liệu vừa đổi; API không có phiên bản kỳ vọng | Đề xuất UI, cần rà khi ghép |
| A-07 | Ghi mất kết nối coi là chưa rõ kết quả; các thao tác chưa có khóa idempotency | Giữ cho tới khi API có khóa |
| A-08 | Mật khẩu bất kỳ không rỗng và mã email `042 917` là thông tin giả của fixture | Chỉ Preview |
| A-10 | Chỉ người giữ ghế duy nhất (chính người đang xem) có thể thu hồi ghế cuối: máy chủ trả `not_last_seat` nếu đích khác người đang xem | Theo `start_last_seat` |
| A-11 | Hợp đồng hàng chờ `/staff/moderation/works/queue/page` và `/appeals/page` hiện có `limit`/`cursor` và chưa có tham số tìm kiếm `q` hay hàng chờ gộp Works + Comments + Appeals từ một endpoint; bản nháp gộp lọc loại và tìm kiếm trên client để chủ sản phẩm thử hành trình trước khi redesign | Cần xác nhận khi ghép API hoặc giữ nhiều tab riêng |
| A-12 | API nhận xét Staff hiện có `GET /staff/moderation/comments` (pending), `POST …/decisions`, `GET …/post-review`, `POST …/hide`, `POST …/restore`, `GET …/history/comments/{id}`; chưa có endpoint đọc riêng một nhận xét đã ẩn/đã duyệt theo `comment_id` như `works/cases/{id}` hay `appeals/{id}` | Cần rà hoặc bổ sung khi ghép `apps/vink-admin` |
| A-13 | `USER-05@r2` (Works AI/Human/Hybrid), `ADM-04@r3` và `O-15@r3` vẫn ở trạng thái `PENDING` chờ signoff dù code API #798/#799/#840/#843 đã có trên `develop`; riêng `VDR-MODERATION-COMMENT-RESTORE@r1` (OP-03 A) đã `PRODUCT_CONFIRMED` | Theo kho quyết định `develop@1efef0b` |
| A-14 | Nút mô phỏng `Mô phỏng bài mới vào luồng`, `Mô phỏng AI lỗi` và chuyển `evaluator_readiness` trong `#mod-automation` là công cụ thử nghiệm của Preview để kiểm chứng `AC-03` khi tắt Worker/PostgreSQL, không thuộc UI thật `apps/vink-admin` | Chỉ Preview |
| A-15 | Bộ đếm/lỗi lý do trong Preview dùng đúng ngưỡng 1–240 ký tự một dòng cho các lệnh Staff Works/Automation/Appeal/Correction (`DecisionReason`) và 1–500 ký tự (cho phép xuống dòng) cho quyết định/ẩn/khôi phục nhận xét (`ModerationReason`) của App | Theo `services/vink-app` |
| A-16 | Hộp Phản hồi gộp hai luồng `GET /staff/feedback` và `GET /staff/moderation/reports` thành một danh sách và lọc loại/trạng thái trên client. Máy chủ hiện chỉ nhận `cursor`/`limit` (1–50, mặc định 20), trả mọi trạng thái theo `report_id` giảm dần và không có tham số loại hay trạng thái. Preview dùng 5 mục mỗi trang và cursor riêng theo bộ lọc | Cần chọn khi ghép API: hai tab theo luồng, hoặc thêm tham số lọc ở máy chủ (#800) |
| A-17 | `reason` trong một mục `staff.history[]` được coi là có thể vắng (mục cũ); UI hiện “người thực hiện không ghi lý do” thay vì lỗi. Fixture hợp đồng luôn có `reason` | Rà lại khi ghép API |
| A-18 | Hợp đồng chỉ trả `actor_id` và `reporter_id`; tên “Moderator mẫu”, “Admin khác (mẫu)” trong lịch sử là nhãn của fixture. UI thật cần nguồn tên hiển thị Staff hoặc giữ mã rút gọn như người gửi | Cần quyết định khi ghép |
| A-19 | Chi tiết không trả các phiên bản quyết định đã ghi trên đối tượng; Admin tự nhập `related_decision_version` lấy từ Kiểm duyệt & AI, fixture đối chiếu với danh sách giả `recorded_decisions`. Fixture không mô phỏng tự né (`reporter_id`/chủ tác phẩm/tác giả nhận xét là chính Admin) của luồng chuyển lên | Đề xuất UI; cần liên kết sang lịch sử đối tượng khi ghép |
| A-20 | Nút “[Mẫu] Giả lập Admin khác vừa xử lý (409)” và các kịch bản `feedback-empty`, `feedback-error`, `feedback-session-expired`, `feedback-permission-lost` là công cụ thử của Preview để kiểm `AC-03` khi tắt App/Identity/PostgreSQL, không thuộc UI thật `apps/vink-admin` | Chỉ Preview |

`REAL_API=NOT_RUN`, `REAL_BROWSER_IME=NOT_RUN` (xem kết quả kiểm trong PR).
