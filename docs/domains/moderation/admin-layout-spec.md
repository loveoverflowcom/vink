# LayoutSpec · Vink Admin — bốn nhóm, shell và Thành viên (bản nháp Preview)

Trạng thái thiết kế `DESIGN_PROPOSED`, `NO_APPROVED_REFERENCE`. Phạm vi [#833](https://github.com/loveoverflowcom/vink/issues/833),
PR 1/4 của [#832](https://github.com/loveoverflowcom/vink/issues/832) dưới [#747](https://github.com/loveoverflowcom/vink/issues/747).
Đây là bản nháp UX để chủ sản phẩm dùng thử và thiết kế lại; không là mốc nghiệm thu thị giác và không đổi
quyết định sản phẩm. Quyết định áp dụng: `ADM-01@r3` (`PRODUCT_CONFIRMED`: Moderator toàn Vink cho Works + Comments, có hạn
hoặc vô hạn, ghế Admin độc lập với quyền Moderator) và Q13/Q14 của #747. Trường hoặc phản hồi suy từ mô tả mà chưa có nguồn
trong hợp đồng được liệt kê ở [Giả định và khoảng trống](#giả-định-và-khoảng-trống).

Nguồn đã đọc ở `develop@4a2ed7a`: [Admin shell](../../../apps/vink-admin/src/lib.rs), [các nhóm hiện có](../../../apps/vink-admin/src/pages.rs),
[xác thực lại](../../../apps/vink-admin/src/reauth.rs), [Staff HTTP](../../api/staff.md),
[xử lý thành viên và ghế](../../../services/vink-app/src/http/staff_members.rs), fixture
[`staff.members.page.json`](../../../services/vink-app/contracts/http/v1/fixtures/staff.members.page.json) và
[`staff.admin_seats.json`](../../../services/vink-app/contracts/http/v1/fixtures/staff.admin_seats.json),
[ranh giới Web/Preview](../../engineering/web-preview-boundary.md), [UI System](../../../packages/ui-system/README.md).

## Chạy bản nháp

| Việc | Cách làm |
| --- | --- |
| Mở | `cargo xtask dev preview`, rồi mở `#admin/default` từ nhóm bản nháp ở đầu gallery (`Vink Admin — Bản nháp`, chỉ có ở Preview Leptos). Mỗi kịch bản là một đường mở: `#admin/<kịch bản>` |
| Chạy khi tắt App, Identity, PostgreSQL | Mặc định. Màn không gọi dịch vụ nào; dữ liệu là `[Mẫu]` trong [`admin/fixture.rs`](../../../apps/vink-preview/leptos/src/admin/fixture.rs); “máy chủ” là [`Backend`](../../../apps/vink-preview/leptos/src/admin/backend.rs) thuần Rust |
| Chọn phản hồi kế tiếp | Vùng `#adm-fixture` phía trên khung: *Phản hồi kế tiếp* (bình thường, mất kết nối khi đọc/ghi, hết phiên, mất quyền, dữ liệu vừa đổi), *Giữ phản hồi* cùng *Phát phản hồi cũ nhất / mới nhất*, *Mô phỏng quá 5 phút*, *Thêm ghế Admin khác*, *Đặt lại fixture* |
| Màn rộng/hẹp, sáng/tối, chữ 200% | Các điều khiển Preview sẵn có (Khung mẫu 320/390/834/1440, Giao diện, Cỡ chữ). Shell đo bề rộng khung (`ResizeObserver`) chứ không đo cửa sổ |
| Quay lại | Nút Quay lại của trình duyệt (`popstate`) và nút “Danh sách thành viên” cùng đi về mục trước trong lịch sử của màn |

| Kịch bản (`#admin/…`) | Điểm xuất phát |
| --- | --- |
| `default` | Danh sách Thành viên, 14 người, mỗi trang 5 |
| `loading` | Danh sách đang tải: phản hồi bị giữ cho tới khi bấm *Phát phản hồi* |
| `no-results` | Truy vấn đã nhập không khớp ai |
| `error` | Lần đọc đầu lỗi mất kết nối; *Thử lại* thành công |
| `reauth` | Phiên đăng nhập quá 5 phút: thao tác nhạy cảm đầu tiên đòi xác thực lại |
| `last-seat` | Chỉ người đang xem giữ ghế Admin; mở sẵn hồ sơ của chính mình |
| `session-expired`, `permission-lost` | Lần đọc đầu trả hết phiên / mất quyền |
| `moderation`, `feedback`, `system` | Ba nhóm còn lại: vị trí điều hướng và mô tả UX |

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

### Ba nhóm còn lại: vị trí và mô tả UX

Thứ tự cố định **Thành viên · Kiểm duyệt & AI · Phản hồi · Hệ thống** ở rail và thanh dưới. PR này chỉ có màn thật cho
Thành viên; ba nhóm còn lại hiện đúng vị trí điều hướng và trang mô tả UX (“Bản nháp tiếp theo — PR n/4”), không phải màn chạy được.

| Nhóm | PR | Luồng cần phác | Điểm quyết định để thử |
| --- | --- | --- | --- |
| Kiểm duyệt & AI | [#834](https://github.com/loveoverflowcom/vink/issues/834) | Hàng chờ → chi tiết ca tác phẩm/nhận xét → quyết định, hậu kiểm, lịch sử theo phiên bản, phản đối, kết luận Admin | Đổi phiên bản khi đang xem; chế độ AI/Human/Hybrid cho tác phẩm; dừng khẩn cấp không cần xác thực, bật lại cần xác thực gần đây; khôi phục nhận xét chờ OP-03 |
| Phản hồi | [#835](https://github.com/loveoverflowcom/vink/issues/835) | Hộp tiếp nhận → lọc loại/trạng thái → chi tiết → ghi cách xử lý | Phản hồi đã bị người khác xử lý khi đang mở |
| Hệ thống | [#836](https://github.com/loveoverflowcom/vink/issues/836) | Phiên Staff, xác thực lại, Nhật ký lọc theo người thực hiện/hành động/đối tượng/thời gian có phân trang | Bộ lọc rỗng, phiên hết hạn, bản ghi thiếu dữ liệu cũ |

Lịch sử trong chi tiết giải thích quyết định của **một ca, đúng phiên bản**; Nhật ký trong Hệ thống phục vụ tra cứu **qua nhiều ca,
đối tượng và người thực hiện**. Hai thứ không gộp.

## Trạng thái theo màn

Mỗi khu phân biệt **dữ liệu đã đọc** (Content × Phase theo [states.md](../../../packages/ui-system/shared/states.md))
với **thao tác đang chờ** (`ActionState`). Dữ liệu cũ giữ nguyên khi đọc lại.

| Màn | Trạng thái | Hiển thị | Phục hồi |
| --- | --- | --- | --- |
| Danh sách | Đang tải lần đầu | Skeleton; `#members-summary` “Đang tải thành viên” | Tự hoàn tất; không có thao tác chờ |
| | Có dữ liệu | Hàng + “Tải thêm” hoặc ListEnd; dòng “Đã tải N thành viên” | — |
| | Rỗng hoặc không khớp | Empty `NoResults` kèm “Xóa tìm kiếm” | Xóa tìm kiếm trả về danh sách đầy đủ |
| | Lỗi đọc (mất kết nối) | Panel lỗi có “Thử lại”; nếu đã có dữ liệu thì giữ dữ liệu và hiện InlineNotice | Thử lại; đổi truy vấn bỏ lỗi cũ |
| | Hết phiên / mất quyền | Banner hoặc trang riêng “Phiên đã hết hạn” / “Không còn quyền quản trị”; xóa dữ liệu thành viên khỏi màn | Đăng nhập lại; không có thao tác trên dữ liệu cũ |
| | Phản hồi muộn | Bị bỏ (đổi truy vấn, đổi trang) | — |
| Hồ sơ | Đang gửi | Nút ở trạng thái Pending, `StatusBadge` cạnh khu; nút thứ hai bị chặn | Chờ phản hồi |
| | Thành công | InlineNotice Success; dữ liệu hồ sơ và hàng trong danh sách cập nhật | — |
| | Dữ liệu vừa đổi | Notice Warning nêu người khác đã đổi; hồ sơ đọc lại theo thực tế | Xem lại rồi quyết định tiếp |
| | Chưa rõ kết quả (mất kết nối khi ghi) | Notice “Chưa rõ kết quả”, không có “Gửi lại” | “Đọc lại hồ sơ” rồi quyết định |
| | Cần xác thực lại | Mở `#reauth-dialog`; xong thì gửi lại **đúng một lần** thay đổi đã xác nhận | Hủy bỏ thay đổi đang chờ |
| Ghế cuối | Bước hợp lệ | Chỉ một bước hiển thị; mỗi bước giữ `flow` của đúng người và đúng phiên | — |
| | Hủy, đổi người, hết phiên, xác thực lại tạo phiên mới, ghế đã đổi | Bỏ `flow`; challenge cũ không dùng được; trở về bước 1 hoặc hồ sơ kèm lời giải thích | Bắt đầu lại |
| | Thành công | Trang `#last-seat-done`: ghế còn 0, mất quyền Staff, phục hồi bằng `vink-app admin add` do người vận hành | Đăng nhập lại bị từ chối nếu không còn ghế |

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
Dialog hành động: mở → ô lý do (hoặc Select hạn) → Hủy/Xác nhận; đóng → nút đã mở dialog
```

Không bao giờ chuyển focus vì dữ liệu tải xong hoặc vì phản hồi muộn.

## Ma trận hành động → kết quả → cách phục hồi

Mọi thay đổi dưới đây cần ghế Admin hiện hành và xác thực trong 5 phút; lý do là bắt buộc (một dòng, tối đa 200 ký tự).

| Hành động | Điều kiện máy chủ (nguồn) | Kết quả thành công | Từ chối hoặc lỗi → hiển thị | Phục hồi |
| --- | --- | --- | --- | --- |
| Bổ nhiệm Moderator (`POST …/members/{id}/moderator`, hạn tùy chọn) | Chưa có bổ nhiệm; `expires_at` hợp lệ | Hồ sơ “Moderator · hạn …”, hàng trong danh sách có nhãn | `duplicate_grant`: “Người khác đã bổ nhiệm”; `expires_at` sai: lỗi ở ô Hạn | Đọc lại |
| Gia hạn (`PATCH`) | Có bổ nhiệm đang hiệu lực | Hạn mới | `appointment_not_renewable`: “Không còn bổ nhiệm để gia hạn” | Đọc lại, bổ nhiệm lại nếu cần |
| Thu hồi Moderator (`DELETE`) | Có bổ nhiệm | “Không là Moderator”; quyền từ nhóm (nếu có) giữ nguyên và ghi rõ | `404`: “Đã được thu hồi trước đó” | Đọc lại |
| Cấp ghế (`POST /admin-seats`) | Chưa có ghế; principal tồn tại | Hồ sơ “Có ghế Admin”, số ghế tăng | `already_seated`; `404` | Đọc lại |
| Thu hồi ghế khi còn ghế khác (`DELETE /admin-seats/{id}`) | Có ghế; còn ít nhất một ghế sau thu hồi | “Không có ghế”; nếu là chính mình thì mất quyền Staff ngay | `404`: đã bị thu hồi trước | Đọc lại |
| Thu hồi ghế cuối | Chỉ chính người giữ ghế duy nhất; `confirm_last_seat_revocation` và mã của đúng thao tác; mật khẩu + mã email qua `POST …/reauth` | Còn 0 ghế; mất quyền Staff; người vận hành phục hồi | `last_seat_confirmation_required`; `reauthentication_required`; `not_last_seat` (ghế đã đổi); mã sai (`code_rejected`) | Quay lại bước phù hợp; bắt đầu lại nếu challenge không còn hợp lệ |
| Mọi thao tác ghi | Phiên | — | Hết phiên: dừng toàn màn; mất quyền (`staff_ineligible`): dừng toàn màn; mất kết nối: chưa rõ kết quả | Đăng nhập lại hoặc đọc lại |

## Bảng dùng lại

| Nhu cầu | Thành phần có sẵn | Phần ghép riêng cho Admin |
| --- | --- | --- |
| Ô tìm | `SearchField` (có IME) | Quy tắc đổi `q` bỏ cursor; không tìm giữa lúc soạn |
| Lọc nhanh/hạn | `Select` | Lựa chọn hạn: Vô hạn · 30 ngày · 90 ngày · 1 năm |
| Trạng thái thao tác | `StatusBadge` + `ActionState::Pending` | Nối với phiếu chống gửi lặp |
| Xác nhận | `Dialog` (`AlertDialog`) | Cấu trúc lý do + hậu quả; chặn đóng khi đang gửi |
| Thông báo cạnh thao tác | `InlineNotice`, `Banner` | Chiếu `Failure` → `Problem` an toàn |
| Dữ liệu trạng thái | `ContentRegion`, `StatePanel`, `Skeleton`, `ListEnd` | Chiếu `ListState` sang `RegionState` |
| Thời điểm | `Timestamp` (Absolute) | Hạn bổ nhiệm, thời điểm cấp ghế, hạn mã |
| Điều hướng | `AdaptiveScaffold`, `NavigationRail`, `BottomNavigation`, `TopBar` | Bốn nhóm và đo bề rộng khung |
| Nhập | `TextArea` (lý do), `TextField` (mật khẩu, mã), `Button`, `Link`, `Heading`, `Surface`, `Stack` | Danh sách hàng thành viên, thẻ quyền, các bước ghế cuối |

Chỉ cân nhắc đưa lên UI System khi một màn thứ hai cho thấy cùng nhu cầu (EPIC #832): hàng danh sách–chi tiết và quy trình nhiều bước
hiện là mẫu riêng của Admin.

## Mô hình danh sách–chi tiết cho PR 2–4

- **Chủ trạng thái:** host màn giữ `ListState` (truy vấn, các trang đã tải, cursor, cuộn, người được chọn) và `History`; trang danh sách
  và trang chi tiết chỉ là phép chiếu. Do đó Back khôi phục mà không đọc lại.
- **Đọc:** mọi lần đọc có `ReadTicket` (kỷ nguyên, truy vấn, cursor). Đổi truy vấn tăng kỷ nguyên và bỏ cursor; phản hồi mang ticket cũ bị bỏ.
- **Ghi:** một phiếu đang bay mỗi khu; lần bấm thứ hai khi đang gửi không tạo yêu cầu. Phản hồi gắn phiếu; thao tác ghi mất kết nối thành
  `Uncertain`, không gửi lại tự động.
- **Điểm đăng ký màn:** đăng ký riêng trong Preview Leptos qua `DRAFTS` ở
  [`apps/vink-preview/leptos/src/lib.rs`](../../../apps/vink-preview/leptos/src/lib.rs) và `admin::ENTRY` / `admin::specimen`
  ở [`apps/vink-preview/leptos/src/admin/mod.rs`](../../../apps/vink-preview/leptos/src/admin/mod.rs) — không chạm
  `packages/ui-system/shared/preview-catalog.json` hay CMP/Kotlin vì Vink Admin chỉ có Web. PR 2–4 (#834, #835, #836)
  thêm kịch bản vào `admin::ENTRY` và dùng chung `AdminHost`, `Backend` (thêm `Op`/`Reply`), `ListState`, `History` và shell.
- **Vòng đời bản nháp:** khi UI thật trong `apps/vink-admin` thay một màn, PR đó gỡ đồng thời mục/kịch bản gallery,
  fixture, mã và phép kiểm chỉ phục vụ bản nháp của màn đó. Phần dùng chung (`AdminHost`, `ListState`, `History`, shell,
  `ReauthDialog`) giữ đến khi hết nơi dùng. Với Thành viên, phần riêng cần gỡ là
  `apps/vink-preview/leptos/src/admin/{members,profile,last_seat}.rs`, dữ liệu thành viên trong `admin/fixture.rs` và nhánh
  thành viên/ghế trong `admin/backend.rs`, các kịch bản Thành viên trong `admin::ENTRY`, và phép kiểm `adminDraft` trong
  `apps/vink-preview/leptos/e2e/preview-smoke.mjs`. Khi cả 4 nhóm đã được thay, gỡ `admin` khỏi `DRAFTS` ở `lib.rs`,
  thư mục `apps/vink-preview/leptos/src/admin/`, block `.vkp-adm*` trong `style/preview.css` và phép kiểm liên quan.

## Giả định và khoảng trống

| ID | Nội dung | Trạng thái |
| --- | --- | --- |
| A-01 | Mỗi trang 5 người trong fixture; API mặc định 30, tối đa 100 (`limit`) | Giả định để thấy phân trang |
| A-02 | `q` chứa `@` giữa chuỗi tìm theo email qua Identity ở máy chủ; Preview chỉ tìm tên và handle (có hoặc không có `@` đầu) | Không mô phỏng |
| A-03 | API chưa có chi tiết một thành viên; hồ sơ lấy từ dòng danh sách, “Đọc lại” mô phỏng đọc theo handle | Cần endpoint hoặc xác nhận khi ghép |
| A-04 | Lựa chọn hạn 30 ngày/90 ngày/1 năm là gợi ý UX; API nhận `expires_at` RFC 3339 hoặc `null`. Hạn mặc định và tối đa còn `O-18` OPEN | Chờ chủ sản phẩm |
| A-05 | Sau `204` của thu hồi ghế, UI đọc lại `GET /admin-seats` để nêu số ghế còn lại | Đề xuất UI |
| A-06 | Trước bước gửi cuối của ghế cuối, UI đọc lại ghế để phát hiện dữ liệu vừa đổi; API không có phiên bản kỳ vọng | Đề xuất UI, cần rà khi ghép |
| A-07 | Ghi mất kết nối coi là chưa rõ kết quả; các thao tác chưa có khóa idempotency | Giữ cho tới khi API có khóa |
| A-08 | Mật khẩu bất kỳ không rỗng và mã email `042 917` là thông tin giả của fixture | Chỉ Preview |
| A-09 | Ba nhóm Kiểm duyệt & AI, Phản hồi, Hệ thống là mô tả UX, chưa phải màn | Làm ở PR 2–4 |
| A-10 | Chỉ người giữ ghế duy nhất (chính người đang xem) có thể thu hồi ghế cuối: máy chủ trả `not_last_seat` nếu đích khác người đang xem | Theo `start_last_seat` |

`REAL_API=NOT_RUN`, `REAL_BROWSER_IME=NOT_RUN` (xem kết quả kiểm trong PR).
