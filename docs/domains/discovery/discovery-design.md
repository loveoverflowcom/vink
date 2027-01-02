# HOW · Khám phá tìm, lọc và quay lại kết quả

Người đọc mở `/?q=...`, thêm một thẻ rồi vào Reader. Đường dẫn giữ ngữ cảnh đã áp dụng,
kể cả khi mở trực tiếp hoặc dùng Back. Chữ đang soạn sống ở giao diện.

1. [DiscoveryPage và DiscoverShell](../../../apps/vink-web/src/pages/discovery.rs) và
   [navigation](../../../apps/vink-web/src/pages/discovery/navigation.rs) đọc
   mode, scope tìm, q, tag và cursor từ router. Thanh chế độ và Search dock giữ
   hai nhóm link riêng. URL tìm tác giả cũ tiếp tục vào phạm vi Tác giả. Trang
   `/tags/:tagId/:slug` (cũ `/the/:slug` → 301) giữ ô “Tìm trong thẻ” riêng. [LayoutSpec R1](search-reputation-r1.md)
   sở hữu anatomy và tương tác hiện hành.
2. [works_resource](../../../apps/vink-web/src/public_reads.rs) ở SSR gọi `SharedPublicReads` trực
   tiếp. [PublicReadsAdapter::works](../../../services/vink-app/src/http/ssr.rs) gọi
   [discover_works](../../../services/vink-app/src/application/discovery.rs) để đọc snapshot
   công khai qua store. SSR không gọi HTTP vòng về chính server. Trình duyệt hydrate dùng
   resource và adapter public-read. Lần điều hướng sau có thể đọc HTTP `GET /api/v1/works`
   qua [gateway](../../../services/vink-app/src/http/api.rs) với chính sách
   [READ-01/02](../public-reading/read-freshness.md).
3. [Search submit](../../../apps/vink-web/src/pages/discovery.rs) thay q, reset cursor và
   điều hướng qua [navigation](../../../apps/vink-web/src/pages/discovery/navigation.rs).
   [FilterForm](../../../apps/vink-web/src/pages/discovery/filters.rs) dựng mỗi lựa chọn
   thành một link GET, bấm là đổi URL ngay; “Xóa lọc” bỏ mọi thẻ. Giữ tối đa 4 thẻ theo AND ở [hợp đồng discovery](discovery-api.md).
4. [WorkCardRow](../../../apps/vink-web/src/pages/discovery/work_row.rs) dựng liên kết Reader mang ngữ
   cảnh và ghi nhận điểm quay lại qua [return_position](../../../apps/vink-web/src/pages/discovery/return_position.rs).
   [Registry Khám phá](discovery-interface.md) mô tả context quay lại, focus hàng
   và đích dự phòng khi hàng biến mất. [Đóng dock](../../../apps/vink-web/src/pages/discovery.rs)
   tạo href bỏ q/cursor, giữ các tag và khôi phục focus/scroll theo ngữ cảnh.

## Failure và phục hồi

- Query miss đã xác nhận dùng X trong dock để xóa q. Link bỏ lọc vẫn phục hồi trạng thái thẻ.
  Tất cả chỉ báo rỗng khi hai resource hiện tại cùng xác nhận không có kết quả.
  [DiscoveryFailure](../../../apps/vink-web/src/pages/discovery/results.rs) phân loại 422 cursor
  không dùng được để quay về trang đầu với cùng bộ lọc, 422 đầu vào để bỏ bộ lọc lỗi, và lỗi
  không tải được để thử lại. Catalog lỗi có link GET hoặc nút retry khi hydrate.
- Đọc lại có thể giữ snapshot công khai gần nhất kèm trạng thái, theo [READ-02](../public-reading/read-freshness.md).
  Khi authority nhận 404 cho một publication, cache gỡ card liên quan. Không mở rộng cơ chế
  cache công khai sang query riêng của Bàn viết.

[Discovery smoke](../../../apps/vink-web/e2e/discovery-smoke.mjs) kiểm 422 input/cursor,
SSR trước JavaScript, đóng dock bằng nút và Escape khi URL có q/tag/cursor, và thứ tự Tab/cây
trợ năng ở các mức chữ theo #427. [Author Search smoke](../../../apps/vink-web/e2e/author-search-smoke.mjs)
kiểm cùng document và node khi đổi chế độ, chờ API, Back và Forward.
