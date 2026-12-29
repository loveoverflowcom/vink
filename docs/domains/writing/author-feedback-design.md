# Bàn viết — trạng thái và số liệu bản công khai (#214)

> **Cập nhật 25/11/2026 (#323 / #514 / Work Views r3):** hàng tác phẩm Bàn viết hiện theo
> [LayoutSpec Lượt xem r3](../work-views/design.md) và [R4.3 §5.3](../../design-system/application-layout.md#53-thẻ-tác-phẩm):
> cụm số liệu cố định thứ tự **Thấm → Nhận xét → Lượt xem** (`D-01`), bỏ hẳn liên kết sibling
> “Đọc bản công khai” (`D-02`), bài riêng tư/ẩn giữ số Lượt xem lịch sử (`OQ-1 = A`), và nút giải
> thích “Cách tính lượt xem” mở sheet ở đầu danh sách. Phần dưới đây giữ lịch sử LayoutSpec r1 của #214.

> **Cập nhật 17/12/2026 (#1153, CHOICE-01 = A) & 18/12/2026 (menu tác giả trên Reader):** thẻ đọc trước, sửa sau. Liên kết chính của
> thẻ mở bản đang công khai trong Reader; bài chưa công khai mở `/desk/:id/read` (nháp chỉ đọc,
> không có Thấm hay Nhận xét) hoặc bản đã gửi khi không còn nháp. `Sửa` là liên kết anh em, không
> lồng trong liên kết chính, đứng trước `Xem kiểm duyệt`. Trên Reader công khai, nút `⋯`
> (“Thao tác khác”, `#reader-author-menu-trigger`) đặt ở mép phải hàng tác giả của `#reader-header`
> chỉ hiện sau khi trình duyệt xác nhận tác giả có ít nhất một hành động hợp lệ (“Sửa bài viết”
> khi đọc được nháp riêng của đúng phiên; “Tắt nhận xét” / “Mở nhận xét” từ chủ sở hữu thảo luận).
> Phía trên tiêu đề không còn hàng `Bàn viết · Sửa` nên không dịch chuyển `H1` sau hydrate. Gửi duyệt
> thành công trả tác giả về Bàn viết. Dòng “link editor khi có draft” và “điểm chính vẫn là mở bản nháp” ở bên dưới là lịch sử.

```text
Row #work — AuthorWorkRow (#1189)
  Bản nháp → /desk/:id/read · biểu tượng có tên “Bản nháp”, thời gian, tên, trích đoạn thơ tối đa hai dòng
  Đã đăng → Reader | /desk/:id/read | bản đã gửi · giữ phạm vi, trạng thái và số liệu
  Bút sửa nhanh ở nháp là liên kết riêng, tooltip và tên truy cập “Sửa [tên bài]”
  Actions — Sửa (chỉ khi có nháp) · Xem kiểm duyệt (khi có ngữ cảnh; từ VDR-DESK-TABS@r1 là khiên chỉ icon theo tone, xem application-layout §5.5)
Screen #draft-read — Xem bản nháp (#1171, CHOICE-01 = A)
  Row #draft-read-bar — ← Bàn viết (BackLink) | [≡ Mục lục] (khi hẹp và có từ hai đề mục) | [⋯] (#draft-read-actions, “Thao tác bản nháp”, ≥48px)
    Menu — bút Sửa | thùng rác Xóa (màu cảnh báo) → xác nhận #delete-work-dialog
  Header #draft-read-header
    H1 Display — tên, nhãn hoặc “Bản nháp mới”. Đưa H1 mở đầu lên trước thời gian và giữ neo. H1 muộn giữ vị trí trong thân bài.
    Meta #draft-read-meta — riêng tư (chỉ trình đọc màn hình) · “Cập nhật lúc 09:30, 14/12/2026”
    Dùng giờ địa phương, chữ thường, một khoảng trắng giữa nhãn và giờ. Cho xuống dòng khi thiếu chỗ.
    Thẻ ở Bàn viết giữ mốc ngắn như “6 ngày trước” hoặc “14/12”.
  Article #draft-read-content — chỉ đọc, không Thấm, Nhận xét, lượt xem hay ô nhập
    Khi không còn khối nào sau khi tách tiêu đề, hiện hình minh họa sổ tay, “Bản nháp chưa có nội dung.” và nút chính
    “Viết tiếp” có bút, căn giữa cột đọc, mở đúng nháp (29/12/2026).
    Khi có nội dung, chỉ hiện bài và giữ đường sửa qua ⋯ → Sửa. Không lặp nút “Viết tiếp”.
Reader #reader-header (chủ bài, sau hydrate) — hàng tác giả: avatar · tên · @handle · thời gian | [⋯] (#reader-author-menu-trigger, đích ≥48px)
  Menu #reader-author-menu — Sửa bài viết (khi có nháp) · ─ · Tắt nhận xét / Mở nhận xét (khi được phép)
```

[Mục D của LayoutSpec](writing-outline-layout.md#d-mục-lục-khi-đọc-r1r3) quy định cột, ngăn mục lục và focus.
Nút “Viết tiếp” là liên kết tới `/desk/:id` của chính bản nháp theo [#1440](https://github.com/loveoverflowcom/vink/pull/1440).
Không tự focus vùng viết khi xem. Trên thẻ Bàn viết, Sửa và Xem kiểm duyệt là mục Tab riêng, đích ≥48px.
Trên Reader công khai, nút `⋯` nằm cuối hàng tác giả sau ngày giờ, mở bằng Enter/Space/↓, đóng bằng Esc và trả focus về nút; không chèn hàng trên tiêu đề.
Khi xem nháp (`/desk/:id/read`), Tab đi từ Bàn viết qua nút Mục lục (nếu có) đến nút menu. Enter hoặc chạm mở, Escape hoặc chạm ngoài đóng. Khi hủy xóa hay thoát menu bằng Escape, focus về nút mở. Xác nhận kiểm lại tác phẩm, phiên bản và phạm vi, khóa gửi đúp. Thành công về Bản nháp, lỗi giữ thông báo trong hộp thoại.
Ở 320px và chữ 200%, tên dài xuống dòng, giữ nút trong màn hình, dùng màu theo giao diện sáng/tối. Hàng trên cách tiêu đề 24px,
tiêu đề cách trạng thái 8px, trạng thái cách nội dung 32px. Nếu tiêu đề nằm trong thân bài,
trạng thái ở ngay dưới hàng trên. Cho phép trạng thái xuống dòng khi phóng to chữ.

LayoutSpec r1, hướng triển khai theo issue #214, kế thừa compact R6/#213. Mục tiêu: tác giả
quét được trạng thái và hai số riêng trên từng tác phẩm; điểm chính vẫn là mở bản nháp để viết.
Nguồn: `develop@b28e4bdd42eb84c1f45a7ebff4b983cfbc9f9567`, `DeskIndex`, pattern
`AuthorWorkRow`; luật và data flow ở [registry](author-feedback-implementation.md).
Reference: ảnh thư mục issue là **historical regression input**, đã mở ảnh desk-list-1440
web-013; không golden, không có mốc mới được duyệt (`NO_APPROVED_REFERENCE`).

```text
Screen #desk — Bàn viết
  Region #heading — Bàn viết | Tạo bản thảo
  Region #drafts — Tác phẩm của bạn
    Row #controls — tìm theo tên bản thảo | sắp xếp | tải lại
    Region #draft-results — một surface, một row/WorkId
      Column #work — tên (link editor khi có draft)
        trạng thái · Cập nhật <thời điểm máy>
        Thấm N · Nhận xét M (chỉ bản đang công khai)
        phạm vi / tên bản công khai nếu khác tên nháp
        link sibling: Đọc bản công khai
    Region #continuation — tải thêm / lỗi / phần tiếp / hết
  Region #privacy — nháp riêng; số liệu thuộc bản công khai; lưu không gửi duyệt
```

Tên > trạng thái/thời điểm > số liệu/phạm vi. Không resume, hero, pill hoặc tổng “tương tác”.
Bản công khai và bản sửa cùng tồn tại; pending/rejected mới không thay nhãn bản đang đọc.
Không có draft: hiện đủ tên, ghi rõ không có bản nháp để sửa; không tạo editor link giả.
Work riêng tư chưa có draft/revision hiện “Chỉ mình tôi”, không gắn nhãn “Bản nháp”
chỉ từ generation ban đầu; trạng thái nháp cần có draft thật.
Nháp/private/unknown không hiện zero giả. Public zero là `0`; unavailable là `—` kèm lý do.

320/390/834/1440 CSS px dùng cùng cấu trúc, metadata/số dài wrap, cuộn chính toàn trang;
không overlay/cuộn riêng. Hai theme theo token Lavender, body/caption phân tầng. 100% ưu tiên
quét gọn; 200% root font-size ưu tiên đọc/reflow và tới đủ hành động, không thay browser zoom.
Invariant: không cuộn ngang (sai số hình học tối đa 1 CSS px); tên Unicode đầy đủ trong DOM,
focus/hover mở toàn bộ tên draft; link ≥48px, không nested link/button.

Interaction: submit/clear/composition tiếp tục do SearchField và ReadOwner hiện có sở hữu.
Refresh/reconnect là đọc, giữ input identity/text/selection và anchor khi còn hợp lệ, không
phát mutation. Snapshot giữ lại khi lỗi đọc cùng account có nhãn stale; 401/403/logout/đổi
scope xóa dữ liệu. Reduced motion không che state. OS IME/screen-reader cần kiểm riêng.

Ngân sách: tối đa hai vòng capture-review-fix; self-review theo năm chiều, kết quả và gap
ở registry. Ảnh chỉ chứng minh Visual; race, focus và privacy cần assertion trên runtime.
