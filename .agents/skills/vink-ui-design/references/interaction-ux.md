# Chuẩn Interaction UX của Vink

Chuẩn mô tả và nghiệm thu tương tác cho Leptos Web và Compose Multiplatform. Mở đúng mục cần dùng:
[hợp đồng](#hợp-đồng-tương-tác) khi thiết kế tương tác mới, [bốn dòng](#bản-rút-gọn-cho-một-control) khi sửa một
control, [motion](#motion), [cử chỉ](#cử-chỉ), [focus và IME](#focus-bàn-phím-và-ime),
[ổn định và hiệu năng](#ổn-định-và-hiệu-năng-cảm-nhận), [bằng chứng](#bằng-chứng-theo-loại-tương-tác) khi kiểm.

## Hợp đồng tương tác

1. **Mục tiêu và ngữ cảnh:** người dùng muốn gì, ở thành phần và luồng nào.
2. **Modality:** touch, pointer, bàn phím cứng, công cụ trợ năng (TalkBack, VoiceOver, NVDA/Orca).
3. **Chuỗi trạng thái:** trigger → phản hồi tức thời (pressed, ripple, bám tay, vòng focus) → commit hoặc cancel
   (qua ngưỡng, Enter / kéo ngược, Escape, chạm ngoài) → trạng thái cuối sau hoàn tất và sau hủy.
4. **Quyền sở hữu state:** ai giữ source of truth, phần nào chỉ là biểu diễn tạm thời.
5. **Vòng đời focus:** đặt ở đâu lúc mở, đi thế nào, trả về đâu khi đóng.
6. **Bàn phím, insets và cuộn:** tầng nào quản insets; bàn phím có che input, CTA hay lỗi không; giữ scroll anchor
   ra sao khi bàn phím bật/tắt.
7. **Xung đột và ngắt quãng:** tranh chấp với cuộn cha, chọn văn bản, Back hệ thống; hành vi khi bị ngắt hoặc đảo
   chiều đột ngột.
8. **Reduced motion và đường thay thế:** hiệu ứng tức thời hoặc tối giản; nút, phím hoặc accessibility action cho
   mọi cử chỉ.
9. **Nơi kiểm:** ranh giới đã chạy (logic JVM, render off-screen, emulator, thiết bị, trình duyệt thật). Không suy
   parity sang host chưa chạy.

### Bản rút gọn cho một control

```text
Control: [tên, vai trò, vị trí]
Input & Focus: [modality; focus ban đầu, sau thao tác và khi thoát]
Trigger → Commit/Cancel: [thao tác → phản hồi tức thời → commit khi nào → hủy khi nào]
Fallback & Bounds: [phím/a11y; reduced motion; insets/scroll liên quan]
```

## Motion

- **Spatial** (vị trí, kích thước, bo góc, container transform) dùng `--vk-ease-spatial` /
  `VinkMotionTokens.EaseSpatial` và mở ra từ nguồn thật. **Effects** (màu, opacity, elevation) dùng
  `--vk-ease-emphasized` / `VinkMotionTokens.EaseEmphasized`.
- Motion giúp hiểu không gian hoặc xác nhận hành động. Reader và Bàn viết giữ yên: hạn chế chuyển động ngoại vi,
  không rung hay chuyển cảnh giật. “M3 Expressive” không có nghĩa mọi thứ đều nảy.
- **Animation không quyết định nghiệp vụ.** Request, lưu và chuyển trạng thái chạy ngay khi commit. Người dùng ngắt,
  đảo chiều hoặc thao tác tiếp mà không chờ hết thời lượng.
- **Reduced motion** (`prefers-reduced-motion`, `LocalVink.current.motion.reduced`) đưa chuyển cảnh về 0ms hoặc tối
  thiểu mà không mất trạng thái. Vòng lặp vô tận (spinner, skeleton, dots) **dừng hẳn** (`loopsRun = false`,
  `loop.iterations: 0`) ở khung tĩnh có nhãn hoặc icon; không quay với duration 0ms.
- **Không dùng chung các mốc thời gian.** Motion duration là token; debounce do owner tác vụ chọn và đo; loading gate
  dùng `duration.loading-delay` và `duration.loading-min-visible` trong `tokens.json`; network timeout và SLA thuộc
  transport/domain.

## Cử chỉ

- Khi kéo, thành phần bám tay 1:1. Chưa qua ngưỡng mà thả thì trượt về chỗ cũ.
- Bốn giai đoạn có phản hồi riêng: đang kéo (báo ngưỡng), vượt ngưỡng (visual/haptic nhẹ), thả tay (thực thi hoặc hồi
  phục), đã xác nhận.
- Không cướp cuộn tự nhiên, chọn văn bản hoặc Back cạnh màn hình. Với `NestedScrollConnection`, quyết định rõ con hay
  cha tiêu thụ trước theo hành vi sheet/list.
- Mọi cử chỉ có nút, menu hoặc phím tương đương.
- **Cử chỉ phá hủy là quyết định sản phẩm.** Không tự thêm vuốt để xóa, vuốt toàn màn đổi tab hay vuốt bỏ bản nháp;
  cần chủ sản phẩm duyệt trong kho quyết định (`open_product`).

## Focus, bàn phím và IME

- Bốn trạng thái độc lập: *selected* (dữ liệu được chọn), *pressed* (đang nhấn), *input/keyboard focus* (nhận ký tự) và
  *accessibility focus* (TalkBack/VoiceOver đang đọc).
- **Không cướp focus** khi tải lại ngầm, request nền xong, hydrate hoặc recompose. Chỉ đặt focus trong luồng người
  dùng chủ động mở (dialog, màn mới), không kéo người đang đọc giữa trang.
- **Giữ IME tiếng Việt.** Compose giữ `TextFieldValue` cùng selection/composition. Trên Web, `TextField`,
  `SearchField` và `TextArea` là input/textarea DOM với `Signal<String>` và `TextInput`: giữ node và selection, không
  ghi đè giá trị đang gõ, không submit giữa composition. Chỉ CodeMirror giữ `EditorView`; không đổi input thường sang
  CodeMirror để sửa focus/IME. Kiểm Telex, VNI và NFC/NFD.
- Không remount input để làm transition hay đổi theme: bàn phím ảo đóng/mở lại và mất kết nối IME.
- **Trả focus khi đóng dialog, sheet, menu:** Escape, chạm ngoài hoặc Hủy → trigger ban đầu. Đóng do điều hướng → tiêu
  đề hoặc nội dung chính của trang mới, không về trang cũ. Trigger đã bị xóa → container gần nhất.
- Không cộng insets hai lần: Scaffold hoặc Activity đã dùng `imePadding()`/`safeDrawingPadding()` thì con không áp lại.

## Ổn định và hiệu năng cảm nhận

- Refresh hoặc dữ liệu mới giữ vị trí cuộn. Khóa định danh ổn định (`key(...)`, `Key`) tránh dựng lại cả danh sách.
- Shimmer, skeleton hay spinner không che lỗi decode, nghẽn I/O hoặc việc nặng trên main thread. Tìm kiếm giật thì sửa
  thuật toán lọc, debounce hoặc chuyển sang tác vụ nền.
- Ảnh tĩnh không chứng minh 60/120fps. Bản JVM Desktop hoặc Android debug không đại diện hiệu năng release, theo cả
  hai chiều.
- Không hiện “Đã lưu”, “Đã gửi” hay “Đã xuất bản” trước khi nguồn có thẩm quyền xác nhận, trừ khi nghiệp vụ đã chốt cơ
  chế offline/optimistic.

## Bằng chứng theo loại tương tác

| Tương tác | Cần quan sát | Không đủ |
| --- | --- | --- |
| Focus một field | Click và Tab vào field; caret, composition, phím | Ảnh vòng focus |
| Sheet kéo | Thả tay trước và sau ngưỡng, nested scroll, Back, insets trên host | Test logic JVM |
| Shared transition | Đi và về, ngắt, đảo chiều, focus/scroll, reduced motion trên host được giao | Ảnh đầu và cuối |
| Reduced motion | Bật giữa animation; assertion vòng lặp dừng và khung cuối có nhãn | Duration 0ms, ảnh tĩnh |
| Dialog đóng do điều hướng | Lý do đóng và focus ở trang mới | Dialog đã biến mất |
| Tìm kiếm giật | Profile render/recomposition, debounce và I/O trước và sau | Spinner mới |
