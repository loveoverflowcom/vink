# LayoutSpec R2 · Kiểm duyệt tác phẩm cho Moderator (Product Web)

**Chủ sản phẩm đã duyệt thiết kế ngày 25/12/2026 · mốc: canvas thiết kế của [#1298](https://github.com/loveoverflowcom/vink/issues/1298)**

Lối vào, hàng chờ và màn duyệt tác phẩm trên Product Web cho Moderator toàn Vink còn bổ nhiệm.
Tài liệu này thuộc [#1298](https://github.com/loveoverflowcom/vink/issues/1298), issue con của [#747](https://github.com/loveoverflowcom/vink/issues/747).

## 1. Trạng thái

| Chiều | Hiện hành | Nguồn |
| --- | --- | --- |
| Quyết định sản phẩm | `PRODUCT_CONFIRMED` cho phần nền | Q02, Q05, Mục III và Mục X của [#747](https://github.com/loveoverflowcom/vink/issues/747); [`ADM-01@r3`](../../decisions/proposals/moderation/ADM-01.r3.toml); [`VDR-CANONICAL-URLS@r1`](../../decisions/proposals/platform/VDR-CANONICAL-URLS.r1.toml). Tài liệu này không đổi trạng thái của proposal nào. |
| Thiết kế | Đã duyệt ngày 25/12/2026 | Chủ sản phẩm duyệt canvas sau sáu vòng: “Duyệt, thêm cả 4 trường API rồi viết UI đi. Thôi duyệt nhớ là cần xác nhận nhé”. Sau đó bổ sung cho màn báo kết quả từ chối: “Cái này dùng popup / dialog nhé, có dấu X tonal như ui system”. |
| Triển khai | `/moderation` và `/moderation/cases/:id` trên Product Web | `apps/vink-web/src/pages/moderation/` |
| Kiểm chứng | `cargo xtask verify web --scenario moderator-review` | Kết quả tại SHA và phần chưa chạy ghi ở PR đóng #1298. |

**Trong phạm vi:** lối vào theo quyền, hàng chờ, đọc đúng bản đã gửi kèm ảnh, nhận duyệt, thôi duyệt, duyệt, từ chối, chuyển lên Admin, ghi chú nội bộ và các trạng thái lỗi.

**Ngoài phạm vi:** hàng chờ nhận xét, thu hồi bài đang công khai, báo cáo nội dung, tiếp quản, kết luận phản đối, bổ nhiệm, và màn kiểm duyệt trên CMP Mobile.

## 2. Hợp đồng dữ liệu

| Hạng mục | Quy tắc |
| --- | --- |
| Quyền mở màn | `CurrentAccount.moderation.works` từ phiên sẵn có. Người không có quyền thấy `NotFoundContent`, không gửi yêu cầu tới `/api/v1/moderation/*` và không có thêm lượt gọi xác thực. |
| Hàng chờ | `GET /api/v1/moderation/works/queue/page`, cũ trước. `authority_key` đổi giữa hai trang thì bỏ chuỗi cũ và tải lại từ đầu. |
| Thẻ hàng chờ | `CaseSummary` có thêm `author_name`, `avatar` và `excerpt`. Trích đoạn lấy từ đúng bản đã gửi. Vắng `avatar` thì hiện chữ cái đầu của bút danh; vắng `excerpt` thì bỏ dòng đó. |
| Chi tiết | `CaseDetail` có thêm `avatar`. Ghi chú trên bề mặt Product chỉ gồm ghi chú của chính người xem. |
| Người đang giữ | `claimed_by` chỉ có giá trị khi chính người xem đang giữ. `state = "claimed"` mà vắng `claimed_by` nghĩa là người khác đang giữ. |
| Lời nhắn khi từ chối | Bắt buộc, một dòng, 1–240 ký tự. Khi duyệt thì không bắt buộc. |
| Ghi chú nội bộ | 1–2.000 ký tự, cho xuống dòng, chỉ người đang giữ bài lưu được. |
| Sau khi từ chối | Đọc lại trả `404` vì bản đó đã ra khỏi phạm vi đọc. Giao diện báo kết quả bằng hộp thoại, không đọc lại để hiện “Không tìm thấy”. |

Mọi lệnh ghi mang `expected_version`. Lệnh ghi mất phản hồi không được gửi lại mù: giao diện đọc lại bài để đối soát.

## 3. LayoutSpec

```text
Shell
  NavigationRail (≥ 760 px) và drawer: Khám phá · Bàn viết · Kiểm duyệt · Thông báo; chân rail giữ ngôn ngữ và tài khoản
    — mục “Kiểm duyệt” (VerifiedUserOutline, /moderation) chỉ có khi còn quyền
  BottomNavigation (< 760 px): giữ bốn tab; Tài khoản được đánh dấu khi ở /moderation*
  /me (< 760 px): hàng “Kiểm duyệt” ngay dưới thẻ tài khoản; web rộng hơn không lặp lối vào này

Screen #moderation-queue — /moderation
  BackLink “Tài khoản” (< 760 px)
  Heading H1 “Kiểm duyệt”
  List #mod-queue-list: thẻ như thẻ tác phẩm thật
    thời gian gửi · viên trạng thái (chỉ “Bạn đang duyệt”, “Người khác đang duyệt”, “Đã chuyển Admin”)
    nhan đề · trích đoạn tối đa hai dòng · avatar và bút danh
  Cuối danh sách: tự tải khi gần tới (“Đang tải thêm”); lỗi thì “Thử lại”; hết thì “Đã hết danh sách”
  Rỗng: “Không có bài chờ duyệt”

Screen #moderation-case — /moderation/cases/:id
  BackLink “Kiểm duyệt”
  Grid #mod-case-workspace
    Surface #mod-case-manuscript: thời gian · H1 nhan đề · avatar và bút danh · bản đọc
      mỗi ảnh: “Ảnh n/tổng · mô tả”, “Xem lớn”; ảnh lỗi giữ khung và có “Thử lại ảnh n”
    Column #mod-case-side
      Surface #mod-decision-panel
        H2 “Bạn đang duyệt” + nút chữ “Thôi duyệt”
        Segmented “Duyệt” | “Từ chối”
        TextArea “Lời nhắn gửi tác giả” (đậm) + “Bắt buộc” | “Không bắt buộc” + n/240
        [Duyệt khi còn ảnh lỗi] thay ô lời nhắn bằng cảnh báo “Ảnh n chưa tải được” + “Đến ảnh n”
        Button “Duyệt và công khai” | “Từ chối”
      Surface #mod-escalate-panel: “Không tự quyết được?” + “Chuyển lên Admin”
      Surface #mod-note-panel: “Ghi chú nội bộ”, thu gọn mặc định; mở ra có “Chỉ bạn và Admin thấy”, ô nhập, “Lưu”
  Chưa ai duyệt: khung quyết định chỉ có “Nhận duyệt”
  Người khác đang duyệt, đã chuyển Admin, đã xong: một thông báo ngắn, không có nút ghi

Dialogs
  “Thôi duyệt bài này?” — bài trở lại hàng chờ, lời nhắn đang viết sẽ mất
  “Chuyển lên Admin?” — người chuyển không duyệt được bài này nữa
  #mod-outcome “Đã từ chối” — mở trên hàng chờ; một hàng: icon X nền lỗi · tiêu đề · IconButton X tonal để đóng; dưới là lời nhắn đã gửi, kể cả ở 320 px với chữ 200%; không từ nào của tiêu đề bị gãy
  Trình xem ảnh của Reader
```

- **Cỡ:** hàng chờ rộng tối đa `--vk-size-page-column`. Màn duyệt rộng tối đa `--vk-measure-wide`; cột quyết định 20–22rem, phần còn lại là cột đọc.
- **Hai cột theo vùng nội dung, không theo cửa sổ:** rail mở chiếm 220 px nên cửa sổ 1100 px không đủ chỗ cho hai cột. Vùng nội dung từ 60rem trở lên mới xếp hai cột; hẹp hơn thì bài đọc trước, quyết định sau.
- **Ô nhập:** không viền, nền `surface-container-high`; vòng nhấn chỉ hiện khi có focus.
- **Lý do nút bị khóa** luôn hiện thành chữ cạnh nút và chỉ xuất hiện ở lựa chọn mà nó áp dụng.
- **Focus:** đúng một H1 mỗi trang. Sau một lệnh làm nút cũ biến mất, focus về tiêu đề khung quyết định. Lưu ghi chú xong thì ở lại ô ghi chú. Đóng hộp thoại kết quả thì focus về tiêu đề hàng chờ. Đóng hộp thoại trả focus về nút đã mở.
- **Chữ hiện ra** không dùng từ “ca”, mã, phiên bản hay nguồn ca.

## 4. Trạng thái và cạnh tranh

| Tình huống | Giao diện |
| --- | --- |
| Đang kiểm tra phiên | Chỉ báo đang kiểm tra, chưa gọi API kiểm duyệt. |
| Lỗi đọc | Lần đầu: thông báo và “Thử lại”. Lỗi khi tải thêm: giữ các bài đã có. |
| Tự làm mới | Khi mở màn, khi quay lại tab và sau khoảng hai phút, theo `freshness::Policy::V1`. Không có nút đọc lại thường trực. |
| Người khác nhận trước, tác giả rút hoặc gửi bản khác | Đọc lại bài, nói rõ điều đã đổi, không giữ nút ghi cũ. |
| Mất phản hồi khi ghi | Tự kiểm tra. Kiểm tra cũng lỗi thì hiện “Kiểm tra lại”. Chữ đã gõ được giữ. |
| Từ chối thành công | Về hàng chờ và mở hộp thoại “Đã từ chối” với lời nhắn đã gửi, đóng bằng nút X tonal, `Escape` hoặc bấm ra ngoài. Địa chỉ của bài được thay bằng hàng chờ nên Back không mở lại bài. |
| Bản không còn chờ duyệt | Cũng về hàng chờ và báo bằng cùng hộp thoại. |
| Mất quyền hoặc hết phiên | Gỡ danh sách, bài, ảnh, ghi chú và chữ đang gõ; làm mới phiên. |
| Đổi tài khoản | Phản hồi của tài khoản cũ bị bỏ; chữ đang gõ không chuyển sang tài khoản mới. |
| Bài mức Admin hoặc không còn trong phạm vi | `NotFoundContent` trung tính, không gợi ý lý do. |
| Có phản đối đang mở | Không ghi; nói rằng chỉ Admin kết luận được. |

**Riêng tư:** hai route là trang vỏ riêng tư, `no-store`, `noindex`. Danh sách, nội dung, ghi chú, URL ảnh và cursor không vào HTML phía máy chủ, `localStorage`, `sessionStorage`, `IndexedDB`, Service Worker hay cache công khai.

## 5. Lựa chọn kỹ thuật

| Lựa chọn | Đã chọn | Lý do |
| --- | --- | --- |
| Mở thẳng URL khi không có quyền | Trang vỏ riêng tư như `/desk` | Edge và SSR không đọc phiên; dùng đúng một lượt đọc phiên sẵn có. |
| Đóng gói mã | Nhóm `wasm_split` riêng `moderator_review` | Khách, thành viên và tác giả không tải mã màn duyệt. |

## 6. Khác với nội dung ban đầu của #1298

- API có thêm bốn trường đọc nêu ở mục 2 theo yêu cầu của chủ sản phẩm; trường cũ và quy tắc quyền giữ nguyên.
- “Trả ca” đổi thành “Thôi duyệt” và cần xác nhận.
- Ghi chú nội bộ có mức ưu tiên thấp, thu gọn dưới cùng.
- Bỏ nút “Đọc lại”, chế độ xem nguồn và phần thông tin kỹ thuật.
