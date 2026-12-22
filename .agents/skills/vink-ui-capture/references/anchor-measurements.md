# Số đo anchor và capture focus

Phần optional của bundle format 1. Dùng khi số đo trả lời một invariant của LayoutSpec hoặc một finding cụ thể.
Bundle không có số đo vẫn hợp lệ. Không dump cả cây layout, không xây framework đo mọi node.

## Số đo anchor optional

**Ảnh sạch là bằng chứng chính.** Số đo và overlay lấy từ **cùng lượt render** với ảnh sạch và trỏ về `capture_id`/`artifact_id` của nó.
Ghi trong record capture (`measurements`) hoặc sidecar có ID/hash riêng; không tạo manifest thứ hai.

| Trường | Nội dung |
| --- | --- |
| `anchors[]` | `anchor_id` (ID vùng của spec hoặc locator ổn định: testid, semantics tag, selector), `locator`, `coordinate_space` (`document-css`, `viewport-css`, `root-dp`, `window-px`…), `unit`, `bounds` {x,y,width,height}; `visible_bounds`/`clip`, `scroll_offset` khi đo được; `font` {family đã resolve, size, line_height} khi API thật cung cấp |
| `provenance` | `measured` (đọc từ renderer trong lượt này), `derived` (ghi công thức) hoặc `unavailable` (kèm lý do). Số suy từ source không phải `measured` |
| `frames` | Tách `host`/canvas, `requested_frame`, `measured_specimen`, `content_bounds` và từng gutter. Requested frame không thay số đo |
| `invariants[]` | `id`, phát biểu, anchors, `tolerance` có đơn vị và lý do, ngoại lệ có chủ ý, `result` (`PASS`/`FAIL`/`NOT_EVALUATED`), revision của spec nguồn |
| `overlay` | Bản sao vẽ bounds/ID; `derived_from` là ảnh sạch cùng lượt. Không ghi đè, không thay ảnh sạch |

## Giới hạn khi đọc số đo

- DOM rect, `SemanticsNode` hay accessibility tree là số đo của node đó, **không** là toàn bộ layout: semantics có thể đã merge, bounds
  chạm khác bounds vẽ, không có glyph/paint. Trường API không cung cấp ghi `unavailable`.
- Geometry `PASS` không chứng minh tương phản, hit testing, glyph/dấu tiếng Việt, luồng accessibility hay phân cấp. Invariant `FAIL`
  chặn kết luận đạt nhưng ảnh vẫn phải mở để chẩn đoán.
- Clipping, overlap, alignment, touch target chỉ xét khi spec có ngữ cảnh. Overlap chủ ý, vùng cuộn riêng, căn quang học và làm tròn
  sub-pixel là ngoại lệ được ghi, không phải lỗi mặc định.
- Đo không được đổi layout, state, focus hay semantics production. Đo xong xác nhận viewport/scroll/focus và bounds không đổi (cách
  `captureTransaction` của Preview Leptos đang làm); đổi thì bỏ lượt đo.
- Kích hoạt bằng script (`element.click()`, gán state) không tương đương thao tác người dùng: không kết luận về trả focus, hover hay thứ
  tự bàn phím. Ghi vị trí con trỏ giả lập hoặc đưa nó ra ngoài vùng chụp.
- Chỉ dùng fixture an toàn. Không thu token, cookie, header xác thực hay bản thảo riêng vào số đo, overlay hoặc log.

## Capture focus

Dùng `capture_mode=specimen`, ghi `raw_artifact_id`, `clip_css`, `source_bounds_css`, padding và `tile/tiles` khi chia specimen cao.
Artifact raw và focus có ID/hash/kích thước riêng; không ghi đè raw, không suy `inspected=true` từ thành công của runner. Ảnh raw của
Leptos Preview giới hạn 6000 CSS px nên ghi `capture_mode=document-capped`, không gọi là full-page.

`focus-manifest.json` do preview runner xuất là subset `vink-preview-focus-v1` (source fingerprint, expected records, raw ↔ focus,
bounds/PNG/hash, coverage), không phải bundle hoàn chỉnh. Import theo bảng của contract, giữ tên raw và provenance. SHA khi dirty chỉ là
base; source fingerprint và build context mới xác định đầu vào đã chụp.

## Runner đo được gì

Đối chiếu tại `develop@e54db0d` (12/11/2026) và delta pilot #174; kiểm lại trước khi dùng.

- **Leptos Preview:** `focus-manifest.json` có `bounds_css`, `document_css`, `viewport_css`, `clip_css`, `scroll_css` và kết quả tải font
  của `#specimen`; `select-geometry.mjs` đo theo control; `overlay-contexts.json` có DOM rect, font, scroll/focus, ảnh sạch và overlay
  cùng lượt cho dialog/sheet ở viewport thật.
- **CMP:** `screen-contexts.json` và `interaction-contexts.json` ghi host, density, font scale, padding và state. `InteractionCaptureTest`
  thêm `anchors` theo `window-px`, bounds/visible bounds, scroll range, pointer exit và tile phủ vùng cuộn; `interaction-run.json` pin
  SHA/fingerprint. Chưa có glyph metrics, OS insets hay bằng chứng screen reader. Phần geometry còn thiếu thuộc
  [#24](https://github.com/loveoverflowcom/vink/issues/24), không mở implementation song song.
- Các sidecar này là output hẹp của runner, không phải bundle format 1. Ảnh vừa mở và tile sau khi cuộn là hai state khác nhau.
  `inspected=false` chỉ đổi khi có người mở ảnh.
