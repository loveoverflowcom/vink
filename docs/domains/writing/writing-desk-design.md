# HOW · Bàn viết tìm, đọc và khôi phục danh sách

Trace gốc tại `develop@2712145b08a6a4c7a12c1d57033ecd2a5bd33b26`. Người viết đã vào `/ban-viet`,
mở kính lúp, nhập “đường về”, chọn sắp xếp và mở một bản thảo. Nếu mạng rớt sau khi đã tải,
họ vẫn xem được kết quả trước đó trong cùng phiên và có cách thử lại.

1. **SSR.** [Session::provide](../../../apps/vink-web/src/account.rs#L92) khởi tạo phiên `Unknown`,
   chưa có scope riêng. [DeskIndex](../../../apps/vink-web/src/pages/desk.rs#L43) render heading,
   thông báo `noscript` và [DeskLoading](../../../apps/vink-web/src/pages/desk.rs#L171). Skeleton
   có trong markup nhưng ẩn. HTML không serialize dữ kiện của tác giả.
   **Sau hydrate.** `browser::watch` kiểm phiên. [DeskSession](../../../apps/vink-web/src/pages/desk.rs#L96)
   dùng `DeskAccess` cho khách, người thiếu bút danh, phiên bị khóa hoặc không kiểm tra được. Khi
   xác nhận scope riêng, `DeskIndex` mount `DeskWorks` theo scope và mới phát GET danh sách.
2. [DeskWorks](../../../apps/vink-web/src/pages/desk/works.rs#L29) giữ `query` của ô nhập, `applied`
   của danh sách, trạng thái và `sort` trong scope phiên. Adapter này giữ transport, focus, IME và dock; trạng
   thái đọc thuộc [`author_works`](../../../apps/vink-web/src/author_works.rs). Theo [delta #531](../../design-system/application-layout.md#51-header-tìm-và-phục-hồi),
   mở dock đưa focus vào `#draft-search` ở hàng riêng. Nút mở/đóng, tạo và sort
   vẫn ở vị trí cũ. Form đóng thu về hàng cao 0 và dùng `inert` để giữ node, buffer và thứ tự Tab. Submit sau composition
   mới đổi scope đọc hoặc refresh cùng scope. Nút đóng, Escape và Back giữ nguyên hai chuỗi.
   `#draft-filter` hiện cụm đã áp dụng dù người dùng đang sửa ô nhập hoặc đã thu gọn.
   “Bỏ lọc tên” giữ trạng thái và thứ tự đã chọn. Sau “Xem tất cả tác phẩm”, cả hai điều kiện được bỏ và ô tìm
   đang mở giữ focus nếu còn tác phẩm. Khi danh sách không lọc xác nhận thư viện trống,
   ô tìm đóng và focus về H1, trừ khi người viết đã nhập tiếp hoặc bắt đầu tổ hợp ký tự.
   Khi form đã đóng, focus phục hồi về
   launcher, hoặc H1 nếu công cụ bị ẩn. Một thao tác lấy focus sau đó được ưu tiên.
3. [read_list](../../../apps/vink-web/src/pages/desk/works.rs#L117) nhận ticket `ReadOwner` cho
   scope/intent và cursor. [Client](../../../apps/vink-web/src/api.rs#L1000) gửi GET tới
   `/api/v1/author/works`. [HTTP](../../../services/vink-app/src/http/api.rs#L421) lấy owner
   từ phiên, parse query, gọi [application](../../../services/vink-app/src/application/author_works.rs#L55)
   rồi [PostgreSQL](../../../services/vink-app/src/persistence/author_works.rs#L255). HTTP dùng
   no-store với dữ kiện riêng. Cursor là vị trí đọc chứ không cấp quyền. Đổi account hoặc scope
   làm kết quả muộn mất hiệu lực. Máy chủ lọc theo tên và trạng thái trước khi sắp xếp và phân trang.
4. [AuthorWorkListView](../../../apps/vink-web/src/pages/desk/works.rs#L503) nhận projection chỉ đọc
   cùng callback, render danh sách đã đọc và `AuthorWorkRow` key bằng Work ID. Trang 24 mục, tối đa 240 mục mỗi phần.
   Khi tác phẩm còn hoạt động và server xác nhận audience riêng tư, hàng hiện ổ khóa cùng
   “Chỉ mình tôi” kể cả ngay lúc vừa tạo. Phiên bản nháp xác định đích mở Editor. Bản đang đăng,
   bản sửa, kiểm duyệt và các trạng thái ẩn, gỡ, xóa dùng dữ kiện riêng của chúng.
   Thẻ kết thúc sau nội dung và nút “Xem kiểm duyệt” khi có ngữ cảnh, dùng khiên dấu kiểm nét
   viền (#810). Tác giả mở Editor để xóa. Hai trạng thái lượt xem chưa có số dùng mắt và dấu “—”,
   với lý do phân biệt cho trình đọc màn hình. Giữ mốc ngày cho số đã thống kê khi có.
   Không còn liên kết “Đọc” trên thẻ theo `D-02` ([LayoutSpec Lượt xem r3](../work-views/design.md)),
   hàng số liệu theo thứ tự `Thấm → Nhận xét → Lượt xem` (`D-01`) kèm mô tả ngữ nghĩa `#draft-privacy-description`
   và [registry Lượt xem](../work-views/implementation.md). [Registry tác giả](author-feedback-implementation.md)
   sở hữu quy tắc Thấm/Nhận xét và quyền.
5. [Desk R5](../../design-system/application-layout.md#54-desk-r5-614) dùng thanh gợi mở một nút `#create-draft`
   (Avatar tài khoản + câu gợi mở trong bộ 20 câu + pill “Viết”) phía trên thanh bộ lọc (`#draft-status`, `#draft-sort`).
   Hai trạng thái có tác phẩm và kho rỗng dùng chung thanh gợi mở này, luôn tạo bản thảo Markdown.
   Khi mất ACK, “Tải lại danh sách” và “Viết thêm” giữ thứ tự đối soát của luồng tạo.

## Mở chi tiết kiểm duyệt (#477)

Từ hàng có ngữ cảnh, “Xem kiểm duyệt” mở `/ban-viet?review={WorkId}`. [Tín hiệu ngữ cảnh](author-feedback-implementation.md#ngữ-cảnh-kiểm-duyệt-614)
đi cùng trang tác phẩm và gồm lịch sử qua nhiều revision, kể cả khi revision mới nhất chưa được gửi.
Cùng một chi tiết nhận liên kết từ Editor, URL cũ và đích thông báo có thêm `revision` cùng `decision`. Component
[DeskReview](../../../apps/vink-web/src/pages/desk_review.rs) tải một tác phẩm theo phiên đã
xác nhận, độc lập với phần danh sách đang hiển thị. Khi đóng, bộ lọc và vị trí trên Bàn viết
vẫn thuộc owner danh sách. [LayoutSpec R4.4](../moderation/desk-moderation-design.md) ghi trạng thái và cách điều hướng.

## Failure và phục hồi

- [Nhánh hoàn thành](../../../apps/vink-web/src/pages/desk/works.rs#L164) bỏ response sai ticket/phiên;
  [`AuthorWorkReads::settle`](../../../apps/vink-web/src/author_works/read_state.rs#L104) commit trang cùng cursor.
  Refresh tạm lỗi giữa cùng phiên giữ kết quả và ô tìm, thông báo dữ liệu cũ, có `#retry-drafts`
  khi có thể thử lại. 401/403 gỡ dữ kiện riêng. First use chưa viết khác query không có kết quả.
- [Lifecycle](../../../apps/vink-web/src/pages/desk/works.rs#L217) refresh khi tab hiện và `wake.due`;
  không gửi mutation vì reconnect. Phân trang cursor `Invalid` có `#restart-drafts`, lỗi append
  còn thử tải tiếp, `#first-draft-page` về phần đầu. `NotFound` có nhánh riêng trong code hiện
  tại, cần tái hiện nếu muốn mở rộng CTA restart cho ca này.
- [CreateNotice](../../../apps/vink-web/src/pages/desk.rs#L228) giữ “Tải lại danh sách” cho POST
  tạo bản thảo chưa xác nhận. GET đối soát giúp mở bản tìm thấy hoặc cho phép chủ động tạo thêm,
  không tự lặp POST và không chứng minh request ban đầu đã ghi. [Đích focus](../../../apps/vink-web/src/pages/desk/works.rs#L184)
  hiện gồm restart, heading khi sang phần, input/launcher khi phục hồi, H1 khi bỏ lọc xác nhận
  thư viện trống, hoặc khôi phục anchor khi refresh nền.

[Smoke source](../../../apps/vink-web/e2e/browser-smoke.mjs#L3694) có mở/đóng dock, UI lỗi,
đổi scope, query riêng, giữ node và simulated composition.
có SHA và môi trường riêng. Không chạy lại browser hoặc IME hệ điều hành trong lượt tài liệu.
