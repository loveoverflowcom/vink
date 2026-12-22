# Drive protocol cho Vink UI evidence

## Đích đã kiểm tra ngày 03/11/2026

| Vai trò | URL/ID |
| --- | --- |
| CURRENT DESIGN root | [1miGZyG1oW7Dj2c9BUIekCuIJpXz_n3tR](https://drive.google.com/drive/folders/1miGZyG1oW7Dj2c9BUIekCuIJpXz_n3tR) |
| Current manifest | [00_START_HERE](https://drive.google.com/file/d/1cNYQh-iukYP-nP0cphLOGdywROAmtkSr/view) |
| Explore/Reader reference | [01_CURRENT — Khám phá v4](https://drive.google.com/drive/folders/1n8myZWf2NPMEzoC5-rRvLChY0o0_cGKr) |
| Desk/editor/Me reference | [02_CURRENT — Bàn viết](https://drive.google.com/drive/folders/1uMb10V-oRIbvZ7dBUwAfIEQ8v3qpG9WH) |
| Implementation root (đích ghi) | [03_IMPLEMENTATION — UI Captures · Web + CMP](https://drive.google.com/drive/folders/1spa8XFvX26LnJapd8nK7yJhtEHeCtE-D) |
| Runs (đích tạo run) | [1eCOyci9XObF-OmhIr_047RGLuHlbvOF2](https://drive.google.com/drive/folders/1eCOyci9XObF-OmhIr_047RGLuHlbvOF2) |
| Draft đầu vào, chỉ đọc | [00_CAPTURE_PROTOCOL_SUDOLANG.md](https://drive.google.com/file/d/1WZjF1854xqcxvsT9ejSf6mQid53yXGad/view) |

Đây là locator có ngày, không phải baseline vĩnh viễn. Mỗi run đọc lại current manifest, amendment và đúng asset; phân xử phạm vi theo chỉ
dẫn hiện tại của người dùng và nguồn confirmed. Không tự chọn phiên bản lớn nhất, không áp v4/v5 cho toàn app. Không truy cập được hoặc
parent sai thì báo gap và giữ local; không tạo root thay thế, không ghi vào My Drive/root.

Chỉ tạo và cập nhật trong implementation root đã được giao. Không sửa, rename, move hay ghi đè current manifest, folder/asset thiết kế,
draft protocol hoặc `99_ARCHIVE`; không đổi sharing/permission; không upload skill hay source repo khi chỉ được giao UI evidence.

## Công cụ

Dùng connector Google Drive của phiên. Tìm capability theo mô tả rồi đọc schema hiện có; tên hàm và field khác nhau giữa các runtime.

| Việc | Cần đạt |
| --- | --- |
| Ground file/parent | Đọc id, name, mimeType, parents, trashed, size, URL; image metadata và checksum nếu có |
| Liệt kê | Theo parent, đọc hết các trang. Danh sách có thể bị cắt; không suy “không tồn tại” từ trang đầu |
| Tạo thư mục, upload file | Parent là raw ID đúng schema, file từ đường dẫn local tuyệt đối, MIME đúng |
| Cập nhật index | Thay bytes của raw Markdown trên cùng file ID, không import thành Google Docs |
| Đọc lại | Nội dung Markdown/JSON; ảnh bằng raw download khi cần so byte |

Không giả có CLI `drive`, OAuth token, signed upload hay batch API. Connector không đọc được đường dẫn local thì dùng cơ chế transfer mà môi
trường hỗ trợ; không tạo credential hoặc URL công khai để lách. Phần bị chặn thì giữ file và báo lại.

## Giao dịch và retry

1. **Run folder:** tìm theo `run_id` trong đúng runs parent. Một folder khớp thì resume; nhiều folder cùng tên thì dùng ledger ID đã xác minh
   hoặc báo ambiguous. Chưa có mới tạo, rồi đọc lại. Tạo web/previews/cmp/sources/reports theo bundle và lưu ID từng thư mục.
2. **Ledger local:** artifact_id/path/hash, folder/file ID, URL và kết quả từng call. Trước retry đọc lại remote. Chỉ bỏ qua khi đã xác nhận
   cùng nội dung bằng checksum cùng thuật toán hoặc so byte; trùng tên và size chưa đủ. SHA-256 local luôn giữ; remote chỉ có MD5 thì tính
   thêm MD5 local, không đổi nghĩa `local_sha256`.
3. **Artifact:** đọc lại parent, tên, type, byte size và kích thước ảnh nếu có. Dùng URL do tool trả về, không tự dựng link. Không kiểm được
   nội dung thì ghi `integrity=metadata-only/unavailable` và vẫn bàn giao với giới hạn đó.
4. **Timeout sau write là `UNCERTAIN`:** đối chiếu ledger với file trong đúng parent và kiểm nội dung trước khi upload lại. Trùng tên khác
   bytes thì đổi run/capture ID hoặc ghi conflict, không ghi đè lịch sử. Retry một lần sau khi xử lý nguyên nhân; lặp lại thì giữ
   `FAILED`/`UNCERTAIN` và làm tiếp artifact độc lập. Không xác định được kết quả thì dừng artifact đó, không tạo thêm bản trùng.
5. **Report, graph rồi manifest:** report trỏ link đã xác minh và ghi cả mục thất bại. Upload manifest sau cùng rồi đọc lại run_id, SHA,
   record, link và tổng đếm. Receipt local giữ manifest ID/checksum. Không xoá file phục hồi khi run còn partial.

`VERIFIED` không đồng nghĩa đã mở ảnh, được design review thông qua hay người khác có quyền đọc.

## Canonical index và run history

Tìm đúng `00_SCREEN_INDEX.md` trong implementation root; đọc file ID, parent, MIME, modified time và toàn bộ nội dung trước khi sửa. Chưa có
mới upload một raw Markdown file. Nhiều file trùng tên thì báo ambiguous và giữ run riêng; không tạo index thứ ba, không xoá file của người
khác.

Index gồm metadata/scope/build; latest attempted và latest complete; bảng
`Screen ID | Surface/host | Route/scenario/state | Capture | Reference/version/authority | Review status/gap`; graph navigation có link thật
và adjacency fallback; bảng component/preview và tokens; coverage, blockers, findings nếu đã review; lịch sử trỏ mọi run/manifest/report.
Inventory preview không trở thành product navigation.

Đọc lại modified time và nội dung ngay trước khi update; có thay đổi thì hợp nhất history theo run_id, không ghi đè bằng bản cache. Connector
không cam kết compare-and-swap nên tránh nhiều writer đồng thời; xung đột lặp lại thì giữ run upload và báo index pending. Update xong đọc lại
history và link; chưa khớp hoặc thiếu run thì chưa phải thành công.

LATEST dựa trên thời gian capture/build và scope, không dựa trên thời điểm upload hay retry. Run hẹp hoặc partial không che gap của run rộng.
Review sau pin run_id và variant; link “latest” chỉ để khám phá.
