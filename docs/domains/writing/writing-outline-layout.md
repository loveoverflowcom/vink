# LayoutSpec r5 · Dàn ý khi viết và đọc

Issue [#1425](https://github.com/loveoverflowcom/vink/issues/1425). Chủ sản phẩm **duyệt cả bốn nhóm A, B, C, D**
ngày 28/12/2026 sau khi xem bản thử r5. [Lời duyệt, ảnh và SHA-256](https://github.com/loveoverflowcom/vink/issues/1425#issuecomment-8153742709) ·
[thư mục Drive](https://drive.google.com/drive/folders/1oybheIpG8Y5H1uBXck1zVptmgddRk6QJ) ·
[bản thử HTML](https://drive.google.com/file/d/13YKGqPoSlCckwOCpSa8bQztXhVctyxhd/view) (tải về rồi mở bằng trình duyệt).

| Chiều | Trạng thái |
| --- | --- |
| Thiết kế | Đã duyệt r5 |
| Quy tắc tên tác phẩm mà nhóm B, C dùng | [VDR-DOCUMENT-SOURCE-FORMAT@r4](../../decisions/proposals/content/VDR-DOCUMENT-SOURCE-FORMAT.r4.toml) [ACCEPTED](../../decisions/signoffs/content/VDR-DOCUMENT-SOURCE-FORMAT.r4.toml) |
| Triển khai | Product Web trong [#1425](https://github.com/loveoverflowcom/vink/issues/1425), cùng [Editor R4](editor-layout.md) và [trang đọc](../public-reading/design.md) |
| Kiểm chứng | Bằng chứng Product theo SHA trong PR. [Bản thử](#mức-kiểm-chứng-của-bản-mẫu) chỉ minh họa thiết kế |

Bản thiết kế đối chiếu code trước thay đổi tại `develop@44129e4ad226d9c0661f4f45a08d350642da3944`. Lời duyệt chốt thiết kế giao diện, không đổi quy tắc
công khai, duyệt bài hay quyền.

## Phạm vi

- Product Web, máy tính và web trên điện thoại: Bàn viết (`/desk/new`, `/desk/{id}`), Xem nháp và trang đọc công khai.
- “Chương” là đề mục trong cùng một tài liệu. Nhiều chương phát hành độc lập (WR-04) vẫn hoãn.
- Không gồm: ứng dụng CMP native, Staff, chèn ảnh, xử lý xung đột, luồng gửi duyệt.

## Cây vùng

```text
Bàn viết
├─ W1 Thanh đầu: Bàn viết · trạng thái lưu · Lưu nháp / Lưu
├─ W2 Giấy
│  ├─ W2.1 Thanh soạn: [Kiểu dòng ▾] | B I Liên kết Ảnh Tìm
│  └─ W2.2 Vùng viết (nguồn Markdown)
└─ W3 Bảng bên
   ├─ W3.1 Tab Tùy chọn / Mục lục, nút thu bảng
   ├─ W3.2 Tùy chọn: Dạng bài → Chủ đề → ghi chú lựa chọn tạm → Công khai
   └─ W3.3 Mục lục: ô Tên tác phẩm → cây đề mục → Thêm chương → tổng số từ

Trang đọc (Xem nháp / Công khai)
├─ R1 Cột mục lục (chỉ khi đủ rộng)
├─ R2 Bài: Quay lại → tên bài → tác giả → nút Mục lục (khi hẹp) → thân bài
└─ R3 Nút nổi “mục đang đọc” (chỉ khi hẹp)
```

Thứ tự đọc và Tab theo đúng thứ tự trên. Khi hẹp, W3 và R1 thành bảng trượt mở bằng nút, đóng thì trả focus về nút đã mở.

## A. Tùy chọn trước khi gõ (W3.2)

- Dạng bài mặc định “Chưa chọn”. Chủ đề 0/3. Không gợi ý sẵn thẻ.
- Ô Dạng bài và ô Chủ đề dùng cùng kiểu: cao tối thiểu 44 px, bo 14 px, nền `surface-container-high`, mũi tên bên phải. Danh sách mở ngay dưới ô, rộng bằng ô.
- Bỏ Dạng bài bằng cách chọn lại “Chưa chọn”. Bỏ Chủ đề bằng dấu đóng trên từng thẻ.
- Chỉ chọn thẻ thì không tạo nháp (WR-01). Bảng ghi: “Đang giữ lựa chọn trên trang này. Vink lưu cùng bản nháp khi bài có chữ.”
- Rời trang khi chỉ có thẻ: hỏi một lần, “Ở lại viết” hoặc “Bỏ lựa chọn và rời đi”.
- Công khai trước lần lưu đầu: “Chỉ mình bạn thấy” cùng điều kiện gửi duyệt. Không có ổ khóa, không có nút mờ. Hai lựa chọn Chỉ mình tôi / Công khai hiện sau lần lưu đầu.
- Lỗi chỉ ở thẻ: chữ vẫn tính là đã lưu. Bảng báo thẻ chưa lưu, giữ lựa chọn, có “Thử lại”.

**Interaction của danh sách:** Enter, Space hoặc ↓ để mở. ↑ ↓ Home End di chuyển. Gõ chữ đầu để tới mục, gõ lặp để sang mục kế. Escape đóng và trả focus về ô.

## B. Nút kiểu dòng (W2.1)

| Markdown | Tên trong menu | Nhãn khi hẹp | Ghi chú |
| --- | --- | --- | --- |
| Đoạn | Đoạn văn | Đoạn | |
| `#` ở khối đầu bài | Tên tác phẩm | Tên | Chỉ hiện khi con trỏ ở khối đầu |
| `##` | Chương / Phần | Chương | |
| `###` | Mục | Mục | |
| `####` | Mục nhỏ | M.nhỏ | |
| `#####`, `######` | Tiêu đề 5, Tiêu đề 6 | H5, H6 | Trong “Cấp khác” |
| `#` ở chỗ khác | Tiêu đề 1 | H1 | Trong “Cấp khác”, ghi rõ không đổi tên bài |

- Nút phẳng, ôm sát chữ, cùng nền với thanh soạn. Từ 768 px có vạch 1 px ngăn với B.
- Mỗi dòng menu hiện mẫu chữ thật và ký hiệu Markdown.
- Mỗi lúc chỉ **một** dòng được tô nền, đi theo chuột hoặc phím. Kiểu đang dùng chỉ có dấu tích. Không vẽ thêm viền focus trong menu, trừ khi hệ thống bật forced-colors.
- Vùng chọn nhiều cấp hiện “Nhiều kiểu”. Chọn một cấp thì áp cho mọi dòng có chữ, hoàn tác bằng một bước.
- Đổi cấp tên tác phẩm: thông báo “… không còn là tên tác phẩm. Bài chưa có tên.” kèm **Hoàn tác**. Ô tên ở mục lục có nút “Dùng lại … làm tên”.
- Lệnh không chạy khi bộ gõ đang tổ hợp chữ.

## C. Mục lục khi viết (W3.3)

**Phân cấp nhìn thấy**

| Phần | Chữ | Màu |
| --- | --- | --- |
| Tên tác phẩm | `font-reading`, 1.375rem, 600, có nhãn nhỏ “Tên tác phẩm” phía trên và vạch ngăn phía dưới | `on-surface` |
| Chương | `font-ui`, cỡ label, 500 | `on-surface` |
| Mục con | `font-ui`, cỡ label, 400 | `on-surface-variant` |
| Số từ | 0.75rem, 400, chỉ ở dòng chương, chỉ con số | `on-surface-variant` |

**Dòng**

- Cao tối thiểu 34 px trên máy tính, 44 px trên máy tính bảng và điện thoại. Thụt 12 px mỗi cấp, cách nhau 2 px.
- Mũi tên mở nhánh là nút riêng, không nền, rộng 22 px trên máy tính và 32 × 44 px trên màn chạm. Mũi tên nằm ngoài nền chọn.
- Nền chọn `primary-container` chỉ ôm phần bấm để tới đề mục.
- Không có tay nắm kéo.
- Trên máy tính, nút “…” hiện khi rê chuột hoặc focus, tại chỗ của số từ. Trên màn chạm nút luôn hiện, rộng 44 px.
- Tên dài xuống dòng, không cắt.

**Thao tác**

- “+ Thêm chương” thêm ở cuối bài. Enter thêm tiếp chương sau. Escape dừng.
- Menu dòng: Đổi tên (F2), Thêm mục con, Thêm ngay sau mục này, Chuyển lên (Alt+↑), Chuyển xuống (Alt+↓). Không có Xóa.
- Escape hoặc tên trống: bài giữ nguyên từng chữ. Bấm ra ngoài khi đã gõ tên: giữ tên.
- Kéo cả dòng chỉ bằng chuột, vạch 3 px chỉ chỗ thả. Trên màn chạm dùng menu, chạm để cuộn và mở mục.
- Di chuyển mang theo đoạn, thơ và mục con, không đổi cấp. Mục được sang chương khác. Chương không chui vào giữa một chương. Tên tác phẩm đứng yên. Không thả vào nhánh con của chính nó.
- Mỗi lệnh là một bước Hoàn tác. Nguồn đã đổi giữa chừng hoặc khối mã chưa đóng làm ranh giới không chắc: hủy lệnh, bài giữ nguyên.
- Số từ tính cả mục con, không tính tên đề mục, đếm theo khoảng trắng. Tổng cả bài ở cuối mục lục.

**Trống:** bài chưa có tên thì ô đầu mời đặt tên. Chưa có đề mục thì hiện “+ Thêm chương”.

## D. Mục lục khi đọc (R1–R3)

- Hiện khi có từ hai đề mục, không tính tên bài. Ít hơn thì không có nút và không chừa cột.
- Mục lục lấy từ đúng bản đang mở. Trang công khai không chứa đề mục nào chỉ có trong nháp, kể cả trong HTML SSR.
- Đủ rộng: cột trái 15rem, cách bài 40 px, dính khi cuộn. Ngưỡng là vùng nội dung chứa đủ cột, khoảng cách và cột chữ (57rem + 40 px). Thu gọn chỉ còn nút, cột chữ không xê dịch.
- Hẹp: nút “Mục lục · N mục” ngay dưới tác giả, mở bảng dưới. Cuộn qua nút rồi cuộn ngược lên thì hiện nút nổi ghi tên mục đang đọc. Cuộn xuống thì ẩn.
- Dòng đầu là “Đầu bài”, không lặp tên bài. Hiện hai cấp đầu, cấp sâu hơn chỉ mở trong nhánh đang đọc.
- Bấm mục: tới đúng đề mục, cách mép trên 24 px, focus vào đề mục, bảng đóng.
- Lịch sử: nhảy nhiều mục chỉ thêm một bước. Quay lại lần đầu về chỗ đang đọc trước khi nhảy, lần sau mới rời trang.

**Cỡ chữ đề mục, áp cho mọi trang đọc Markdown**

| Cấp | Trước | r5 |
| --- | --- | --- |
| Chương (`##`) | `headline`, 30 px | 1.5rem (24 px), 600, dòng 1.3 |
| Mục (`###`) | `title`, 22 px | 1.25rem (20 px), 500, dòng 1.4 |
| Mục nhỏ (`####`) | 1.1875rem (19 px), 600 | 1.0625rem (17 px), 600 |

## Theo cỡ màn

| | Từ 1024 px | 768–1023 px | Dưới 768 px |
| --- | --- | --- | --- |
| Bảng bên khi viết | Cột bên phải, thu được | Bảng trượt bên phải | Bảng dưới, cao tối đa 82% |
| Thanh soạn | Một hàng | Một hàng | Một hàng tới 320 px, hai hàng khi chữ 200% |
| Mục lục đọc | Cột trái khi đủ chỗ | Nút và bảng trượt | Nút, bảng dưới, nút nổi |

Ở 320 px với chữ 200%: không cuộn ngang, chữ dài xuống dòng.

## Theme, focus, chuyển động

- Chỉ dùng token hiện có. Menu dùng nền `surface` khi sáng, `surface-container-high` khi tối, có `shadow`.
- Focus nhìn thấy ở mọi nút. Trong bảng bên, viền focus dày 2 px nằm trong mép.
- `prefers-reduced-motion`: bỏ chuyển động. `forced-colors`: giữ viền cho mục đang chọn và dòng menu đang focus.

## Invariants

1. Nguồn Markdown là nguồn duy nhất của tên bài, đề mục và mục lục.
2. Tên tác phẩm chỉ là H1 có chữ ở khối đầu ngoài cùng, đúng [quy tắc tên](title-authority.md).
3. Không mất hoặc đổi chữ khi thêm, đổi tên, di chuyển, hủy hay hoàn tác.
4. Chọn thẻ, lưu nháp và sửa dàn ý không gửi duyệt, không đăng, không đổi bản công khai.
5. Thanh soạn và giấy không nhảy khi trạng thái lưu đổi.

## Bản mẫu khác sản phẩm, đừng chép

- Bảng bên trong mẫu rộng 320 px. Lưới sản phẩm hiện dùng cột 17rem, nới tới 19rem. Giữ lưới sản phẩm, trừ khi có quyết định riêng.
- Product Web tự lưu sau 3 giây kể từ lần gõ hoặc đổi Dạng bài, Chủ đề cuối. Bấm Bàn viết thì lưu ngay và đợi xác nhận. Xem [quy tắc khi mất mạng và rời trang](unified-save-design.md).
- Thanh đầu trong mẫu rút gọn. “Gửi bản mới” (#1256), Chi tiết lưu và menu Quản lý giữ như sản phẩm.
- Thanh đen trên cùng và nút “Giả lập: duyệt và đăng” chỉ là điều khiển của bản thử.
- Truyện, tác giả và ngày tháng là dữ liệu mẫu.

## Đối chiếu Product Web

- [Editor R4](editor-layout.md) và [lưu nháp](unified-save-design.md) mô tả lựa chọn trong phiên soạn và lần ghi đầu.
- [Trang đọc](../public-reading/design.md) mô tả mục lục theo bản đang xem và cỡ chữ đề mục.
- [Kiểm thử Bàn viết](../../../apps/vink-web/e2e/editor-desk-regressions.mjs) kiểm không ghi nháp trắng, thử lại thẻ và hoàn tác chuyển chương.
- [Kiểm thử xuất bản](../../../apps/vink-web/e2e/publication-author-smoke.mjs) kiểm cả SSR và hydration sau khi nháp riêng thay đổi.

## Lệch thấy trong code tại `44129e4a`

- Mục lục khi viết coi H1 đầu tiên ở bất kỳ đâu là tên bài, khác quy tắc ở Invariant 2. Đã chạy lại hàm và thấy đúng như vậy.
- Lệnh đổi cấp chỉ sửa dòng chứa con trỏ và có thể để sót dòng gạch chân Setext. Mới đọc từ code, chưa tái hiện trên giao diện.

## Mức kiểm chứng của bản mẫu

Chrome trên Linux, chạy tự động trên đúng file HTML trong thư mục Drive.
[Kết quả từng phép kiểm](https://drive.google.com/file/d/1axJ8JnjjdmKX5ULq1ShGWrheqUIJdEzK/view).

- **PASS:** luồng chính A–D, hoàn tác, gõ tổ hợp tiếng Việt mô phỏng, tương phản sáng và tối, 390 px, 320 px, 320 px với chữ 200%.
- **NOT_RUN:** điện thoại thật, bàn phím ảo, trình đọc màn hình, Product Web, SSR, máy chủ, xung đột hai máy, đổi tài khoản, duyệt và đăng thật.

AC-02 đến AC-10 của #1425 phải kiểm trên Product Web.
