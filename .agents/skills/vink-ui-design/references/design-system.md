# Hệ thiết kế Vink

Giá trị màu, chữ, shape, spacing, mật độ và motion nằm ở
[tokens.json](../../../../packages/ui-system/shared/tokens.json); [baseline](../../../../docs/design-system/README.md#nguyên-tắc-nền)
giải thích các lựa chọn đang áp dụng. Trang này giữ cách dùng chúng. Tìm file sửa ở [bản đồ owner](source-map.md).
Dùng `--vk-*`, utility `*-vk-*` và hook `.vk-*`; không tạo palette thứ hai trong feature hay renderer. Baseline không
phải phê duyệt thương hiệu production.

## Màu và surface

Lavender M3 Expressive của Vink: surface gần trắng tím, `primary` tím, `secondary` cho nút tonal, `tertiary` hồng mận
cho điểm nhấn phụ. Tertiary không có nghĩa lỗi; lỗi, cảnh báo và thành công dùng role riêng kèm chữ hoặc icon. Dark có
phân cấp nền riêng, không đảo màu ảnh light. Không mang token, audio player, parity CMP hay yêu cầu AVIF-only của Cantos
vào Vink.

Đổi role chung thì liệt kê consumer bị ảnh hưởng và đo lại các cặp màu thật ở cả hai theme, gồm
hover/focus/selected/disabled, nền ảnh và scrim nếu có. Tên token hay preview tạo sinh không chứng minh tương phản.

## Chữ và tính toàn vẹn văn bản

UI dùng Be Vietnam Pro, văn đọc/editor/tiêu đề dùng Literata; cả hai tự host, provenance ở
[fonts](../../../../apps/vink-web/assets/fonts/README.md). Fallback vẫn phải đọc được. Thêm weight, italic hay script khác
là quyết định asset riêng: license, dung lượng, coverage, fallback và provenance.

- Kiểm bằng mẫu đủ dấu, dấu kết hợp, tên dài, hội thoại, thơ và văn xuôi, theo từng weight. Chiều cao cố định dễ cắt dấu
  mũ và dấu nặng.
- Chữ dài xuống dòng tự nhiên; không dùng `break-all` để cứu layout. Tên đầy đủ vẫn tới được khi có truncation.
- Giữ paragraph, hard line break và khổ thơ có chủ ý; không áp layout chương lên thơ, không sửa giọng hay chính tả của
  tác giả.
- Editor giữ IME composition, caret, selection, undo và scroll anchor; server echo không ghi đè chữ đang gõ.
- Bề rộng đọc hữu hạn trên desktop; bố cục thích nghi ở màn hẹp và khi tăng chữ. Không ép toàn app dùng serif hay title
  cực lớn.

## Hình, khoảng cách, điều hướng

Chọn một scale nhất quán, dùng khác biệt hình và kích thước để nói vai trò. Ưu tiên tách surface và khoảng trắng; viền
dành cho input, focus và đường phân cách. Chọn top navigation, rail, drawer hay bottom bar theo số mục, chiều rộng, input
và phân cấp thật. Search và overlay có anchor, dismiss, keyboard/focus và responsive được mô tả; overlay hay bàn phím không
che hành động hoặc lỗi đang cần, và đổi bố cục không làm mất caret.

## Copy và trạng thái component

Phân loại copy: **thiết yếu**, **hỗ trợ**, **hướng dẫn**, **dư thừa**. Giữ action, trạng thái, lỗi, giới hạn, blocker và
cách khôi phục ở nơi nhìn thấy; bỏ đoạn lặp tiêu đề hoặc giải thích control quá quen. Tooltip chỉ cho phần tùy chọn, không
giấu lý do duy nhất của nút disabled.

Xét default, hover, focus, pressed, selected, disabled kèm lý do, loading, empty, error, pending và success; chỉ đưa trạng
thái có nghĩa. Error không giống “không có nội dung”. Retry không làm mất bản thảo hay gửi hai lần. Trạng thái luôn có chữ,
icon hoặc semantics ngoài màu.

Dùng lại nhãn của copy owner hiện có. Không viết `Đã lưu` khi mới có local recovery, và không coi nhãn là API enum.

## Accessibility và motion

Kiểm heading/landmark, tên control, thứ tự đọc, keyboard, dialog giữ và trả focus, phương án thay kéo/vuốt. Vùng bấm vừa cảm
ứng, không chỉ icon to hơn. Đo contrast từ màu đã resolve; không tự tuyên bố chứng nhận WCAG. Motion dùng duration và
easing của token theo ý định, không chạy vòng lặp trang trí khi đọc/viết
([quy tắc motion](interaction-ux.md#motion)).
