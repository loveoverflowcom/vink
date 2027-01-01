# Trạng thái và phản hồi — hướng dẫn thiết kế (UIS-03)

**NEW** · [#21](https://github.com/loveoverflowcom/vink/issues/21). Hướng dẫn cho người thiết kế màn
và viết copy; contract kỹ thuật (kiểu, tổ hợp hợp lệ, props) nằm ở
[states.md](../../packages/ui-system/shared/states.md), bằng chứng chạy ở
Product Web dùng các primitive UIS-03 trong Bàn viết, Khám phá và các vùng đọc bên dưới. [Inventory theo caller](../domains/discovery/discovery-interface.md#loading-v%C3%A0-ph%E1%BB%A5c-h%E1%BB%93i-624).

Nguyên tắc: giữ dữ liệu và đường phục hồi đúng quan trọng hơn làm mọi lỗi trông giống nhau. Người
đọc/viết phải biết điều gì đang xảy ra, chữ nào vẫn an toàn và có thể làm gì tiếp.

## Chọn trạng thái theo câu hỏi

| Người dùng cần biết | Trạng thái | Không được nhầm với |
| --- | --- | --- |
| Đang lấy nội dung lần đầu | Skeleton cùng hình nội dung thật (chỉ sau 300ms); danh sách theo [khung chờ danh sách](#khung-chờ-danh-sách) | Trang trắng, spinner toàn trang, một khung lẻ giữa màn |
| Vẫn đang lấy sau 8 giây | Ghi chú "Vẫn đang tải" cạnh skeleton | Lỗi hay hết thời gian |
| Đang làm mới, nội dung cũ còn | Thanh mỏng ở mép trên vùng, nội dung giữ nguyên | Xóa danh sách rồi tải lại |
| Chưa có gì (lần đầu) | Panel mời bắt đầu | Lỗi; số đếm 0 khi chưa biết số |
| Bộ lọc/tìm không khớp | Panel "Không có kết quả" + Xóa bộ lọc | Empty lần đầu |
| Ít nội dung thật | Hiện đúng phần có + ghi chú nhẹ | Nhân bản spotlight/feed để lấp chỗ |
| Đã hết danh sách | "Đã hết danh sách" dưới nội dung | Empty, nút tải thêm |
| Một phần không tải được | Ghi chú trên phần còn lại + Thử lại | Panel lỗi thay cả trang |
| Không lấy được (mạng/dịch vụ) | Panel lỗi + Thử lại do màn cấp | "Không có nội dung" |
| Không có quyền / không tìm thấy | Panel trung tính + Quay lại | Lộ tên hay nội dung nháp |
| Cần đăng nhập | Panel giải thích; **không** nút đăng nhập khi auth chưa có | Login wall trước nội dung public |
| Đã huỷ | Trạng thái trung tính | Lỗi đỏ |
| Gửi không rõ đã ghi chưa | Cảnh báo + Đối chiếu; chữ còn | Thử lại tự động, "đã gửi" |
| Lưu xung đột phiên bản | Cảnh báo cạnh nút lưu + Đối chiếu/Tải bản sao | Snackbar tự biến mất, ghi đè |
| Phiên hết hạn lúc đang viết | Hộp thoại cần quyết định, chữ còn, không tự tải lại | Snackbar, chuyển trang |
| Đã lưu (máy chủ xác nhận) | Snackbar ngắn hoặc trạng thái "Đã lưu lúc …" | Báo "đã lưu" trước khi có xác nhận |

## Vị trí thông báo theo tác động

Field (lỗi của một ô) → Inline (cạnh vùng/hành động) → Region (vùng không có dữ liệu) → Banner (cả
trang) → Dialog (cần quyết định). Snackbar chỉ cho xác nhận ngắn không cần quyết định; snackbar có
hành động không tự đóng. Lỗi, xung đột, phiên hết hạn và trạng thái không chắc chắn **không bao giờ**
chỉ nằm trong snackbar. Tone luôn có icon **và** chữ, không chỉ màu.

Chỉ đọc to (live region) khi thông điệp đổi; `Assertive` chỉ cho phiên hết hạn ở banner. Không tự
chuyển focus khi người dùng còn đang nhập, trừ gửi form lỗi (focus tóm tắt lỗi) và mở hộp thoại.
Hộp thoại phá hủy: focus ban đầu vào lựa chọn an toàn; Escape/bấm ngoài theo chính sách; đóng thì
trả focus về nút đã mở.

### Anatomy và phân cấp hành động Dialog (R1, #208)

`Dialog` dùng chung (`vink-ui`) sở hữu bề mặt, gutter ngoài (`--vk-overlay-gutter`, 24px ở 390px/desktop
100%), cuộn dọc và khoảng cách vùng (`title` → `context` `--vk-space-3`, trước `actions` và giữa nhóm
chính/phụ `--vk-space-4`, **không divider**):

- Tối đa **một** CTA `Filled` chính trong một hộp thoại. Hộp thoại rời editor có ba lựa chọn: nút đóng X tonal ở
  đầu (giữ tác giả lại), `Bỏ thay đổi` (`DangerText`, rời ngay vì chính hộp thoại đã là bước xác nhận) và
  `Lưu và rời trang` (`Filled`). Khi lưu bị khóa do xung đột, nút lưu giữ `Filled` nhưng vô hiệu, lý do gắn vào
  `#leave-editor-context` qua `aria-describedby`.
- Nút phá hủy bước đầu (mở hộp thoại xác nhận) dùng `ButtonVariant::DangerText`, hoặc `DangerTonal` trên Web khi
  nút đứng riêng một hàng hay cạnh các nút có khung; chỉ nút xác nhận không hoàn
  tác cuối cùng mới dùng `ButtonVariant::Danger` đặc.
- Lựa chọn an toàn luôn đứng đầu thứ tự DOM và giữ focus khởi đầu an toàn. Chi tiết: R1 #208.

## Copy

- Tiêu đề nói chuyện gì xảy ra, thông điệp nói chữ/dữ liệu nào còn an toàn, hành động là động từ
  ("Thử lại", "Đối chiếu", "Tải bản sao (.txt)", "Quay lại", "Xóa bộ lọc").
- Lỗi không rõ nguyên nhân không hứa "đã thất bại chắc chắn". Lỗi mạng không suy "bạn đang
  offline" từ trình duyệt. 401 đơn lẻ không thành "phiên đã hết hạn".
- Mã chẩn đoán chỉ dạng ổn định (`works.list.network`), chữ nhỏ cuối panel; không stack trace,
  token, phản hồi thô.
- API trả 429 khi vượt giới hạn; giữ chữ và nêu lúc thử lại.

## Chuyển động

Trên Web, `LoadingView` hiển thị trạng thái mà vùng nghiệp vụ cung cấp. **Shimmer** mô phỏng
thẻ, dòng danh sách, đoạn văn, ảnh hoặc thẻ lọc trong lần đọc đầu. Các dòng cùng khối dùng chung
chu kỳ 1.400 ms. Thảo luận cạnh bài đọc dùng khối tĩnh. **Arc** dành cho thao tác, tải thêm
và trạng thái chưa biết bố cục. Nút có icon đổi icon thành cung; nút chỉ có nhãn đặt cung ngay sau nhãn. Bề rộng nút giữ nguyên và không thêm dòng chữ bên dưới; trạng thái chờ chỉ còn cho trình đọc màn hình. **Edge** nằm
ở mép vùng khi làm mới, giữ dữ liệu đang đọc và chỉ hiện phần trăm khi có tiến độ thật.

`LoadingGate` trì hoãn 300 ms, giữ chỉ báo tối thiểu 500 ms khi vùng còn gắn và báo chậm
sau 8 giây. Khi thay toàn bộ fallback bằng kết quả hoặc lỗi, hủy gate cùng fallback.
Giảm chuyển động, tab ẩn hoặc vùng không hoạt động đều dừng các vòng lặp.

### Khung chờ danh sách

Danh sách Product Web chưa có hàng nào dùng `PendingList`
([ui/pending_list.rs](../../apps/vink-web/src/ui/pending_list.rs)). Màn chỉ chọn nhãn, hình và khi cần thì số hàng;
vị trí, bề rộng và thời gian chờ thuộc component. Hai mục xem trước ở trang cá nhân
(Đọc gần đây, Đã lưu) chưa chuyển sang khung này.

```text
PendingList — role=status, một nhãn ẩn, thay chỗ danh sách
  Rows      — bắt đầu ở mép trên, rộng bằng danh sách; giữ chỗ ngay, chỉ vẽ sau 300 ms;
              mờ dần về cuối để không hứa số mục
  Slow      — nhãn “Vẫn đang tải…” nổi trên hàng sau 8 giây, không đẩy nội dung
```

| Hình (`SkeletonShape`) | Dùng cho | Số hàng mặc định |
| --- | --- | --- |
| `WorkRow` | Tác phẩm ở hàng phẳng: Khám phá, thẻ, Đang theo dõi | 3 |
| `Card` | Tác phẩm dạng thẻ: Bàn viết, Đã lưu, hàng chờ duyệt | 3 |
| `Byline` | Hàng người hoặc mục ngắn: tìm tác giả, quan hệ, tuyển tập, thông báo, danh sách Admin | 6 |
| `Ranked` | Bảng xếp hạng: thứ hạng, tác giả, giá trị | 6 |

- Đổi tab, bộ lọc hoặc từ khóa mà phạm vi mới chưa có hàng thì hiện khung chờ. Edge chỉ hiện khi
  các hàng của đúng phạm vi đó vẫn còn trên màn. Riêng [Tìm kiếm Web khi đổi từ khóa](../domains/discovery/search-reputation-r1.md#delta-1250-25122026--ấn-để-tìm)
  giữ các hàng cũ đã khóa trong cùng nhóm và bộ lọc, dùng Edge chung ở đầu vùng kết quả.
- Hai khung chờ nối nhau (kiểm phiên rồi đọc danh sách, tab này sang tab khác) giữ nguyên hàng đang
  hiện, không chờ lại 300 ms.
- Popover và hộp thoại hẹp truyền số hàng nhỏ hơn. Nhận xét cạnh bài đọc dùng cùng hình nhưng đứng yên.
- Admin dùng `ContentRegion` với cùng hình, số hàng và độ trễ.

## Kiểm trước khi chuyển màn sang component

- Màn chiếu nguồn thật (`LoadError`, `ApiError`, `CreateState`, `EditorSession`) vào trạng thái;
  thư viện không fetch, không retry, không điều hướng, không xóa chữ.
- Mọi hành động phục hồi do màn cấp; khi chưa có auth không cấp "Đăng nhập lại".
- Hình học ổn định (#860): pending, ACK, lỗi, retry và refresh giữ nội dung không làm mốc xung quanh
  lệch quá 1 CSS px; xem [tiêu chí và ngoại lệ authority](../../packages/ui-system/shared/states.md#hình-học-ổn-định-khi-tải-làm-mới-và-ghi).
- Xem cả hai preview ở `#state.<họ>/<kịch bản>` (hẹp/rộng, Sáng/Tối, chữ 200%, giảm chuyển động) và
  sân thử `#state.playground/<recipe>`.
