# HOW · Bàn viết tìm, đọc và khôi phục danh sách

Trace gốc tại `develop@2712145b08a6a4c7a12c1d57033ecd2a5bd33b26`. Người viết đã vào `/ban-viet`,
mở kính lúp, nhập “đường về”, chọn sắp xếp và mở một bản thảo. Nếu mạng rớt sau khi đã tải,
họ vẫn xem được kết quả trước đó trong cùng phiên và có cách thử lại.

1. **SSR.** [Session::provide](../../../apps/vink-web/src/account.rs) khởi tạo phiên `Unknown`,
   chưa có scope riêng. [DeskIndex](../../../apps/vink-web/src/pages/desk.rs) render heading,
   thông báo `noscript` và [DeskLoading](../../../apps/vink-web/src/pages/desk.rs). Skeleton
   có trong markup nhưng ẩn. HTML không serialize dữ kiện của tác giả.
   **Sau hydrate.** `browser::watch` kiểm phiên. [DeskSession](../../../apps/vink-web/src/pages/desk.rs)
   dùng `DeskAccess` cho khách, người thiếu bút danh, phiên bị khóa hoặc không kiểm tra được. Khi
   xác nhận scope riêng, `DeskIndex` mount `DeskWorks` theo scope và mới phát GET danh sách.
2. [DeskWorks](../../../apps/vink-web/src/pages/desk/works.rs) giữ `query` của ô nhập, `applied`
   của danh sách, trạng thái và `sort` trong scope phiên. Adapter này giữ transport, focus và IME; trạng
   thái đọc thuộc [`author_works`](../../../apps/vink-web/src/author_works.rs). Theo
   [§5.1](../../design-system/application-layout.md#51-header-tìm-và-phục-hồi), `#draft-search` là công cụ
   đầu của hàng `#draft-tools`, trước Trạng thái và Sắp xếp; header không có nút mở hay đóng ô tìm.
   Ô tìm giữ một node và buffer qua mọi trạng thái danh sách. Submit sau composition
   mới đổi scope đọc hoặc refresh cùng scope.
   `#draft-filter` hiện cụm đã áp dụng dù người dùng đang sửa ô nhập.
   “Bỏ lọc tên” giữ trạng thái và thứ tự đã chọn. Sau “Xem tất cả tác phẩm”, cả hai điều kiện được bỏ và ô tìm
   giữ focus nếu còn tác phẩm. Khi danh sách không lọc xác nhận thư viện trống, hàng công cụ ẩn
   và focus về H1, trừ khi người viết đã nhập tiếp hoặc bắt đầu tổ hợp ký tự.
   Khi phục hồi, focus về ô tìm, hoặc H1 nếu công cụ bị ẩn. Một thao tác lấy focus sau đó được ưu tiên.
3. [read_list](../../../apps/vink-web/src/pages/desk/works.rs) nhận ticket `ReadOwner` cho
   scope/intent và cursor. [Client](../../../apps/vink-web/src/api.rs) gửi GET tới
   `/api/v1/author/works`. [HTTP](../../../services/vink-app/src/http/api.rs) lấy owner
   từ phiên, parse query, gọi [application](../../../services/vink-app/src/application/author_works.rs)
   rồi [PostgreSQL](../../../services/vink-app/src/persistence/author_works.rs). HTTP dùng
   no-store với dữ kiện riêng. Cursor là vị trí đọc chứ không cấp quyền. Đổi account hoặc scope
   làm kết quả muộn mất hiệu lực. Máy chủ lọc theo tên và trạng thái trước khi sắp xếp và phân trang.
4. [AuthorWorkListView](../../../apps/vink-web/src/pages/desk/works.rs) nhận projection chỉ đọc
   cùng callback, render danh sách đã đọc và `AuthorWorkRow` key bằng Work ID. Trang 24 mục, tối đa 240 mục mỗi phần.
   Khi tác phẩm còn hoạt động và server xác nhận audience riêng tư, hàng hiện ổ khóa cùng
   “Chỉ mình tôi” kể cả ngay lúc vừa tạo. Phiên bản nháp xác định đích mở Editor. Bản đang đăng,
   bản sửa, kiểm duyệt và các trạng thái ẩn, gỡ, xóa dùng dữ kiện riêng của chúng.
   Thẻ kết thúc sau nội dung và nút “Xem kiểm duyệt” khi có ngữ cảnh, dùng khiên dấu kiểm nét
   viền (#810). Tác giả mở Editor để xóa. Chưa bắt đầu đếm hiện “0”, chưa từng công khai thì ẩn, không đọc được hiện “—” kèm lý do
   cho trình đọc màn hình. Giữ mốc ngày cho số đã thống kê khi có.
   Không còn liên kết “Đọc” trên thẻ theo `D-02` ([LayoutSpec Lượt xem r3](../work-views/design.md)),
   hàng số liệu theo thứ tự `Thấm → Nhận xét → Lượt xem` (`D-01`) kèm mô tả ngữ nghĩa `#draft-privacy-description`
   và [registry Lượt xem](../work-views/implementation.md). [Registry tác giả](author-feedback-implementation.md)
   sở hữu quy tắc Thấm/Nhận xét và quyền.
5. [Desk R5](../../design-system/application-layout.md#54-desk-r5-614) dùng thanh gợi mở một nút `#create-draft`
   (Avatar tài khoản + câu gợi mở trong bộ 20 câu + pill “Viết”) phía trên thanh bộ lọc (`#draft-status`, `#draft-sort`).
   Hai trạng thái có tác phẩm và kho rỗng dùng chung thanh gợi mở này, luôn tạo bản thảo Markdown.
   Khi mất ACK, “Tải lại danh sách” và “Viết thêm” giữ thứ tự đối soát của luồng tạo.

## Hai tab và hàng phẳng Bàn viết

[`VDR-DESK-TABS@r2`](../../decisions/signoffs/writing/VDR-DESK-TABS.r2.toml) (`PRODUCT_CONFIRMED`, 26/12/2026;
kế thừa hai tab của [r1](../../decisions/signoffs/writing/VDR-DESK-TABS.r1.toml)) chia danh sách thành “Đã đăng”
và “Bản nháp” theo lịch sử công khai, chỉ cho tìm và lọc trạng thái ở “Đã đăng”, và
chuyển sang hàng phẳng trên `bg-page`. LayoutSpec ở
[§5.5](../../design-system/application-layout.md#55-hai-tab-và-hàng-phẳng-bàn-viết) và
[work-list-design.md](../discovery/work-list-design.md#bàn-viết).

| Phần | Hiện trạng |
| --- | --- |
| `tab=published\|drafts`, `tab_counts` (chỉ ở trang đầu có tab) và cursor riêng theo tab trên `/api/v1/author/works` | `persistence-api`: [lineage](../../../services/vink-app/src/persistence/author_works.rs) dùng `publications`, `review_withdrawn_revision_id` và `work_first_publications`; proto `AuthorWorkTabCounts` |
| Trích đoạn riêng của tác giả trên hàng | `persistence-api` + `web`: `public_excerpt` trên bản nháp; nháp đọc lỗi chỉ mất trích đoạn |
| Tablist, tìm/lọc và sắp xếp chỉ ở “Đã đăng”, `/desk?tab=drafts` | `web`: [DeskTabs](../../../apps/vink-web/src/pages/desk/works.rs); URL giữ tab, hộp kiểm duyệt (`?review=`) không đổi tab bên dưới; `#draft-tools` dùng cặp nút nối Trạng thái/Sắp xếp ở “Đã đăng” |
| Bản nháp trên Web và CMP | Theo yêu cầu mới của chủ sản phẩm thay phần sắp xếp nháp của #1371 AC-05, bỏ hàng công cụ ở “Bản nháp”. Luôn dùng thứ tự mới cập nhật trước (`recent`). Không hiện nhãn “Chưa có bản công khai” và biểu tượng đi kèm. Trạng thái duyệt, quyền xem và thao tác giữ nguyên |
| Quay về đúng tab | `web`: nút “Bàn viết” của trình soạn và trang đọc nháp, lối về sau khi gửi duyệt, xoá bài hay đóng kiểm duyệt mở tab tác giả vừa xem trong phiên trang ([`DeskReturn`](../../../apps/vink-web/src/pages/desk_return.rs)); bài mới tạo về “Bản nháp”. Tải lại trang thì mở tab mặc định. r1 không nói về lối về; đây là lựa chọn triển khai, chờ chủ sản phẩm xem lại |
| Quay về đúng chỗ trong danh sách | `web`: mở một bài từ danh sách rồi quay lại (Back hoặc nút “Bàn viết”) thì giữ tên đang lọc, trạng thái, sắp xếp; hàng vừa mở nằm đúng vị trí cũ trên màn hình và nhận focus, kể cả khi hàng ở trang đã tải thêm (#1153 AC-06, cùng [`DeskReturn`](../../../apps/vink-web/src/pages/desk_return.rs)). Chỉ giữ trong bộ nhớ của trang, theo từng phiên tài khoản; tải lại trang thì bỏ lọc. Hàng không còn hoặc thuộc phần sau 10 trang đầu thì mở ở đầu danh sách |
| Hàng phẳng, dải báo liên kết, khiên và phục hồi tiêu điểm (#1371) | `web`: [AuthorWorkRow](../../../packages/ui-system/patterns/leptos/src/author_work.rs), [adapter](../../../apps/vink-web/src/ui/adapters.rs), [DeskReview](../../../apps/vink-web/src/pages/desk_review.rs). Liên kết đọc bọc nhan đề và trích đoạn (`CHOICE-01 B`). Tên truy cập chỉ gồm nhan đề. Lớp `::after` mở rộng vùng bấm phía sau chữ để tác giả vẫn kéo chọn được văn bản. Dải báo giữ phần giải thích cho trình đọc màn hình. Khi dải dẫn tới kiểm duyệt, cả dải là liên kết có mũi tên và thay nút khiên. Khung chờ dùng `SkeletonShape::WorkRow` |
| Thể loại trên dòng đầu | `NOT_IMPLEMENTED`: danh sách riêng chưa đọc thẻ chủ đề của bản nháp |
| Không có chip “Đã đăng” | `web`: tab đã nói trạng thái nên bài đang công khai chỉ giữ chữ “Đã đăng” cho trình đọc màn hình; theo yêu cầu của chủ sản phẩm ngày 20/12/2026, khớp artboard DeskTabs |
| Phần dùng chung ở Khám phá và hồ sơ | `persistence-api` + `web`: [PublicWorkStats](../../../packages/ui-system/patterns/leptos/src/work_card.rs) (số rút gọn, số 0 chỉ còn icon) trên thẻ Khám phá, Đang theo dõi và hồ sơ; Khám phá đã chuyển sang [hàng phẳng](../discovery/work-list-design.md) với tác giả và số liệu ở cuối hàng (#1346); hồ sơ giữ cỡ chữ và số dòng trích đoạn của #587 |

## Mở chi tiết kiểm duyệt (#477)

Từ hàng có ngữ cảnh, “Xem kiểm duyệt” mở `/desk?review={WorkId}`. [Tín hiệu ngữ cảnh](author-feedback-implementation.md#ngữ-cảnh-kiểm-duyệt-614)
đi cùng trang tác phẩm và gồm lịch sử qua nhiều revision, kể cả khi revision mới nhất chưa được gửi.
Cùng một chi tiết nhận liên kết từ Editor, URL cũ và đích thông báo có thêm `revision` cùng `decision`. Component
[DeskReview](../../../apps/vink-web/src/pages/desk_review.rs) tải một tác phẩm theo phiên đã
xác nhận, độc lập với phần danh sách đang hiển thị. Khi đóng, bộ lọc và vị trí trên Bàn viết
vẫn thuộc owner danh sách. [LayoutSpec R4.4](../moderation/desk-moderation-design.md) ghi trạng thái và cách điều hướng.

## Failure và phục hồi

- [Nhánh hoàn thành](../../../apps/vink-web/src/pages/desk/works.rs) bỏ response sai ticket/phiên;
  [`AuthorWorkReads::settle`](../../../apps/vink-web/src/author_works/read_state.rs) commit trang cùng cursor.
  Refresh tạm lỗi giữa cùng phiên giữ kết quả và ô tìm, thông báo dữ liệu cũ, có `#retry-drafts`
  khi có thể thử lại. 401/403 gỡ dữ kiện riêng. First use chưa viết khác query không có kết quả.
- [Lifecycle](../../../apps/vink-web/src/pages/desk/works.rs) refresh khi tab hiện và `wake.due`;
  không gửi mutation vì reconnect. Phân trang cursor `Invalid` có `#restart-drafts`, lỗi append
  còn thử tải tiếp, `#first-draft-page` về phần đầu. `NotFound` có nhánh riêng trong code hiện
  tại, cần tái hiện nếu muốn mở rộng CTA restart cho ca này.
- [CreateNotice](../../../apps/vink-web/src/pages/desk.rs) giữ “Tải lại danh sách” cho POST
  tạo bản thảo chưa xác nhận. GET đối soát giúp mở bản tìm thấy hoặc cho phép chủ động tạo thêm,
  không tự lặp POST và không chứng minh request ban đầu đã ghi. [Đích focus](../../../apps/vink-web/src/pages/desk/works.rs)
  hiện gồm restart, heading khi sang phần, ô tìm khi phục hồi, H1 khi bỏ lọc xác nhận
  thư viện trống, hoặc khôi phục anchor khi refresh nền.

[Smoke source](../../../apps/vink-web/e2e/browser-smoke.mjs) có ô tìm trong hàng công cụ, UI lỗi,
đổi scope, query riêng, giữ node và simulated composition.

