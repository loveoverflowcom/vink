# Runtime CodeMirror dùng chung của Vink

Gói TypeScript riêng cho vùng soạn nội dung trong `/desk/{id}`. Đây không phải ứng dụng web
thứ hai: Leptos vẫn sở hữu trang, trạng thái lưu và giao tiếp với máy chủ.

| Phần | Owner |
| --- | --- |
| `EditorView`, lịch sử undo/redo, keymap, IME, sự kiện thay đổi | [src/editor.ts](src/editor.ts) |
| Cầu JS mà wasm-bindgen nạp cùng `vink.js`; tải runtime khi editor mount | [bridge.js](bridge.js) |
| `EditorHandle`, `BodySource::snapshot`, mount/teardown có kiểm owner | [src/editor.rs](../src/editor.rs) |
| Dirty/saving/saved/conflict, ticket version, ý định rời trang | [src/desk_state.rs](../src/desk_state.rs) (`EditorSession`, `LeaveGuard`) |
| Dán, thả, chỗ đứng và khung của ảnh | [src/images.ts](src/images.ts), [slots.ts](src/images/slots.ts), xem [Chèn ảnh](#chèn-ảnh-1219) |
| Chuẩn bị ảnh trong Web Worker | [src/images](#chuẩn-bị-ảnh-1218) |
| Phiên, tải lên và gọi App cho ảnh | [image_upload.rs](../src/image_upload.rs), [desk/images.rs](../src/pages/desk/images.rs), [draft_images.rs](../src/api/draft_images.rs) |
| Chữ nguồn ↔ document v1 | [src/document.rs](../src/document.rs) |
| Màu, chữ, khoảng cách của editor | `.vk-editor-body` trong [vink.css](../style/vink.css); rule `.cm-*` không layer trong [web.css](../../../packages/ui-system/leptos/tailwind/web.css) |

CodeMirror sửa **chữ nguồn**: đoạn văn và câu thơ ngăn bằng xuống dòng, khổ ngăn bằng dòng trống.
Với bản Markdown, runtime trang trí Live Preview, đọc mục lục và xử lý định dạng ([markdown.ts](src/markdown.ts)),
không sinh HTML và không đổi contract document v1. Enter chỉ xuống
dòng (không tự chép thụt lề); Tab để chuyển focus. Mỗi bản nháp đang mở có đúng một `EditorView`;
đổi theme là thay CSS variables; hộp thoại và thông báo lưu
không remount view.

Lưu và guard rời trang đều đọc `BodySource::snapshot()`, tức
`view.state.doc.toString()` tại thời điểm đó. Ctrl/⌘+S chờ IME commit xong.

## Định dạng và tìm trong bài

Bàn viết và Nhận xét cùng dùng cây CommonMark để gỡ đậm hoặc nghiêng tại con trỏ.
Riêng Bàn viết, nếu con trỏ ở giữa từ chưa định dạng thì lệnh áp dụng cho từ đó.
Vùng chọn nhiều dòng giữ thụt lề, dòng trống và tiền tố tiêu đề, danh sách, trích dẫn.
Không sửa nếu thao tác cắt qua cú pháp khó phân tách hoặc chạm nội dung mã và URL.

Nút kính lúp và Ctrl/⌘+F mở [bảng tìm](src/search.ts) trên toàn nguồn của Bàn viết,
kể cả phần ngoài màn hình. Enter đi tới kết quả kế, Shift+Enter đi ngược, Escape đóng bảng
và trả vùng chọn về bài. Ctrl/⌘+H hoặc Ctrl/⌘+Alt+F mở thêm hàng thay thế.
Tìm theo chữ, không phân biệt hoa thường, giữ dấu tiếng Việt. Chỉ lệnh thay thế mới
đổi nguồn. Thay tất cả là một lần sửa có thể hoàn tác. Nhận xét giữ phím tìm của trình duyệt.

## Focus và selection

Focus từ rail, overlay hoặc phím Tab dùng lại `EditorView.focus()` ngay trong focus handler
của runtime để khôi phục selection từ state trước khi trình duyệt đọc lại caret tạm ở đầu
`contenteditable`. Không tạo view mới, sửa nội dung hay ghi thêm lịch sử undo. Browser smoke
kiểm cả Tab và native blur/focus sau đổi theme/rail; đây vẫn là input mô phỏng trên Chrome.

Khi dialog đóng trong lúc resize, fallback focus vào shell có thể đưa DOM caret
vào đầu editor đã blur. Cầu giữ selection cuối của editor đang focus, map qua
document changes và khôi phục khi focus trở lại; caret phát sinh khi blur không
ghi đè lựa chọn này. Regression `shellWithDirtyEditor` giữ nguyên kiểm selection
sau mobile resize, EditorView/text/undo và không phát draft writes.
Giữ vùng chọn qua frame đầu sau focus rồi khôi phục ở frame kế tiếp, vì Chrome có thể
gửi sự kiện đổi caret của hộp thoại sau frame đầu;
keydown, mousedown, document edit, lần focus mới hoặc destroy hủy callback cũ.
Keydown/mousedown là `domEventObservers`, không phải handler: CodeMirror dừng ở handler
đầu tiên nhận sự kiện, và keymap nhận End, mũi tên, Mod-a, undo… trước. Khi còn là handler,
End bấm trong hai frame đó (CI Linux, ~20 ms sau khi hộp thoại rời trang đóng) bị lần khôi
phục chọn lại cả dòng, rồi chữ gõ tiếp thay mất dòng ấy. Smoke giữ animation frame từ lúc
focus trở lại tới khi phím vào editor, nên kiểm được cửa sổ này trên mọi nền tảng.
Chọn vị trí bằng chuột tiếp tục dùng hành vi CodeMirror hiện có.

## Preset, định dạng và vòng đời (#617)

Cả hai preset dùng cùng `createEditor(host, options)`, history, keymap, grammar CommonMark và cơ chế giữ vùng chọn qua focus. Mỗi host nhận một handle. `preset` chọn bề mặt. Bàn viết luôn soạn Markdown. Reader dùng TextArea của #616 ngay khi mở. Aa kích hoạt preset Comment cho nháp mới chưa chỉnh; khi textarea đã có lịch sử, runtime áp dụng cùng phép biến đổi Markdown vào textarea hiện hữu qua `insertText`, không thay node.

| Khả năng | `document` | `comment` |
| --- | --- | --- |
| Enter xuống dòng, Tab chuyển focus, undo/redo | Có | Có |
| Live Preview B/I/link, quote và marker theo caret trong Markdown | Có | Có |
| Heading trang giấy, projection H1, lịch mục lục và nhảy đến heading | Có, projection khi có subscriber | Giữ ký hiệu heading như chữ nguồn |
| Lệnh toolbar B/I/link | Khi Markdown, có quyền sửa và IME đã commit | Cùng điều kiện |
| Hình học | Giấy Bàn viết, chiều cao nội dung tối thiểu 50vh | Chữ UI, một dòng gọn và tự giãn, padding riêng |

Rust gọi `editor::bridge::EditorHandle::load().await` khi cần nhập. Owner kiểm tra lại chính host và trạng thái còn sống **sau await**, rồi gọi `mount(host, MountOptions { preset, format, text, labelled_by, described_by, read_only, on_change, on_composition, on_outline })`. Mount giữ nguyên focus. Các ID nhãn và mô tả do caller cấp. Lần load đồng thời dùng chung promise của bridge.

- `on_change()` báo source đã đổi. Đọc `handle.text()` tại thời điểm cần snapshot. Gõ một ký tự trong Bàn viết không buộc Rust sao chép toàn bộ tài liệu qua WASM.
- `on_composition(true|false)` báo cả khi source giữ nguyên. Bàn viết theo dõi cả form vì tiêu đề và thẻ cũng nhập bằng IME. Caller compact có thể dùng callback này để giữ trạng thái soạn của đúng composer.
- `on_outline(json)` dành cho Document. Snapshot có generation để từ chối mục lục cũ. Comment không tạo owner mục lục. Preset chỉ điều khiển runtime, quyền submit và lưu vẫn thuộc caller.
- `read_only` ở lúc mount áp dụng cho nội dung DOM và lệnh sửa. Khi owner bị thay, thả handle. Rust gọi destroy trước khi nhả closures. JS hủy frame khôi phục selection, frame cuộn caret, timer sau composition và frame mục lục.
- Adapter Discussion sở hữu fallback TextArea, thời điểm nâng cấp, draft theo ComposerKey, quote/list actions, send/retry, format lưu trữ và render nhận xét. Khi dùng kết quả load trễ, caller phải kiểm lại quyền, selection, focus và IME của đúng composer trước khi nâng cấp.

Chạy corpus bằng `node apps/vink-web/editor/scripts/build.mjs --check`. Với Chrome và PostgreSQL scratch, `cargo xtask verify web --scenario editor-format --release` đo trên route Product và fixture runtime. `desk-core-budget.json` giữ mẫu cold/warm, typing/caret, khoảng cách frame, long task và 40 vòng teardown. `editor-markdown-p95.json` giữ các cỡ corpus 10k–200k scalar.

## Chèn ảnh (#1219)

Preset `document` nhận ảnh khi caller truyền `onImage`. Bàn viết chỉ truyền khi App bật thử nghiệm, tức trang có
`<meta name="vink-work-images" content="enabled">`. Không có `onImage`, ở preset `comment` hoặc khi chỉ đọc, dán và thả giữ
nguyên cách xử lý của CodeMirror. `pictures` là danh sách `{ asset, url, width, height }` App đã gắn cho nháp vừa mở. Ở tài liệu
ghi được, các tham chiếu đó hiện hình kể cả khi không có `onImage`. Bàn viết luôn truyền danh sách này, kể cả rỗng, để tham chiếu
bị từ chối còn được đánh dấu.

**Ảnh chờ không nằm trong văn bản.** [slots.ts](src/images/slots.ts) giữ danh sách `{ id, pos }` bên cạnh tài liệu, CodeMirror
dời `pos` theo từng lần sửa. `getText`, autosave và mục lục đọc tài liệu nên không thể thấy ảnh chờ. Khi App đã cấp ID,
một transaction đổi chỗ đứng đó thành `![mô tả](vink-media:ID)`. Mỗi lượt thêm, bỏ hoặc thành chữ là một bước hoàn tác riêng.
Khi tác giả còn bước để làm lại, ảnh vào bài mà không ghi vào lịch sử, vì một bước mới sẽ xóa các bước đó. Ảnh này bỏ bằng nút.

| Hàm | Ai gọi, khi nào |
| --- | --- |
| `onImage(id, 'start' \| 'retry' \| 'replace' \| 'stop')` | Editor báo ảnh vào bài, tác giả bấm Thử lại, chọn tệp khác cho cùng chỗ, hoặc ảnh rời bài |
| `onImage(n, 'waiting')`, `onImage(id, 'landed:<asset>')` | Số ảnh chưa thành chữ vừa đổi; tham chiếu của một ảnh vừa vào chữ |
| `prepareImage(handle, id)` | Rust lấy blob, MIME, số byte và SHA-256. Mọi lượt gửi của một ảnh nhận cùng byte |
| `reportImage(handle, id, state)` | Rust báo tiến độ hoặc lỗi. Chữ và nút của từng trạng thái nằm ở `COPY` trong [images.ts](src/images.ts) |
| `landImage(handle, id, asset)` | Rust trao ID đã `ready`. Không làm gì nếu ảnh đã rời bài |
| `chooseImages(handle)` | Nút Chèn ảnh mở hộp chọn tệp của hệ thống. Editor giữ chỗ con trỏ lúc đó và trả focus khi tác giả hủy |
| `refuseImages(handle, assets)` | App từ chối lưu các tham chiếu này. Khung tại chỗ nêu mô tả và cho Bỏ ảnh |
| `revealImage(handle)` | Cuộn và đưa focus tới ảnh đầu tiên cần xử lý. `false` khi không có |

Lỗi mà thử lại chắc chắn vẫn hỏng (loại tệp, tệp hỏng, quá lớn) cho **Chọn ảnh khác**, giữ nguyên chỗ đứng.

- **Dán.** Chỉ nhận tệp ảnh có trong clipboard, không tải địa chỉ trong HTML. Có cả chữ và ảnh thì chữ vào một lần, ảnh đứng
  sau. Tên tệp do trình quản lý tệp kèm theo bị bỏ. HTML không có `<img>` là ảnh chụp phần chữ của Office, nên chỉ dán chữ.
- **Không xóa chữ đang chọn** khi chỉ dán hoặc thả ảnh.
- **Tên bài.** Chỉ H1 mở đầu bài là tên bài, nên ảnh không đứng trên nó. Ảnh dán vào bài trống xuống dưới tên bài viết sau đó.
- **Chỗ đứng hợp lệ.** Ảnh không cắt đôi tiêu đề, chữ đậm, liên kết hay khối mã. Trước khi ghi, bản thử được phân tích lại để
  chắc nút ảnh là ảnh thật và cú pháp quanh nó không đổi.
- **IME và mô tả.** Không ghi vào văn bản khi đang gõ tổ hợp, đang gõ dở một từ hoặc đang mở trường mô tả. Gboard trong Chrome Android
  viết qua EditContext mà không báo composition, nên từ đang dở được nhận ra từ các phím vừa gõ: hết từ, rời ô soạn hoặc hai giây
  không có phím thì ảnh mới vào. Con trỏ giữ chỗ trên màn hình khi khung ảnh phía trên đổi chiều cao.
- **Mô tả** là chữ thường, mọi ký hiệu Markdown trong đó được escape. Ảnh còn trong phiên hiện hình thay cho tham chiếu.
  Đưa vùng chọn vào tham chiếu để sửa nguồn. Mở lại bài thì dựng ảnh có trong `pictures`; byte không tải được thì giữ mô tả
  và cho thử lại.

[test-images.mjs](scripts/test-images.mjs) chạy các transaction này trên state và history thật ở mỗi lượt build: mọi thứ tự trả lời
của ba ảnh, 400 lượt sửa ngẫu nhiên, hoàn tác, làm lại và bộ mẫu cú pháp chung. Hành vi trong trình duyệt nằm ở
[editor-images-smoke.mjs](../e2e/editor-images-smoke.mjs).

## Chuẩn bị ảnh (#1218)

[src/images](src/images) chuẩn bị ảnh của [WR-08](../../../docs/domains/writing/editor-images.md#chuẩn-bị-ảnh-tại-trình-duyệt-1218)
trong Web Worker để tác giả gõ tiếp. Worker được tải ở ảnh đầu tiên. Bài không có ảnh không tải nó.

| File | Việc |
| --- | --- |
| [container.ts](src/images/container.ts) | Đọc JPEG, PNG, WebP từ byte, không cần pixel. Nhận loại thật, kiểm giới hạn, từ chối ảnh động, lọc metadata. |
| [worker.ts](src/images/worker.ts) | Thử khả năng của trình duyệt, giải mã, xoay, thu nhỏ, mã hóa rồi đọc lại đầu ra. Không gọi mạng. |
| [prepare.ts](src/images/prepare.ts) | Phía trang: tạo Worker ở ảnh đầu tiên, xếp hàng, hủy từng lượt, giữ URL xem trước. |

```ts
const preparer = createImagePreparer(); // một phiên soạn của một chủ
const job = preparer.prepare(file);
const outcome = await job.outcome;      // ready { blob, mime, width, height } | failed { code } | cancelled
job.previewUrl();                       // object URL, thuộc về job
job.release();                          // hủy lượt đang chờ hoặc đang chạy, hay bỏ ảnh đã xong
preparer.dispose();                     // đổi chủ, đổi bài, unmount
```

`outcome` trả đúng một lần và không reject. Chỉ `ready` mới có blob để gửi. Bên gọi không gửi `file` gốc, vì tệp
đó có thể mang vị trí GPS.

- **Một ảnh mỗi lúc.** Hàng chờ nằm ở trang và chỉ giữ tham chiếu tệp. Hủy lượt đang chạy trả `cancelled` ngay, Worker
  đóng bitmap rồi mới nhận ảnh kế, nên hai ảnh không cùng chiếm bộ nhớ. Quá 30 giây thì Worker bị dừng và lượt sau dùng Worker mới.
- **Chiều ảnh không phụ thuộc trình duyệt.** EXIF bị lọc trước khi giải mã, sau đó Worker tự xoay theo giá trị đã đọc.
- **Đầu ra.** WebP chất lượng 0,82, tối đa 1.920 × 1.920 pixel tính theo diện tích. WebP đã vừa và đứng đúng chiều giữ nguyên bitstream.
  Khi trình duyệt không mã hóa được WebP, ảnh trong suốt và ảnh từ PNG ra PNG, ảnh chụp ra JPEG 0,92. `mime` đọc từ byte đầu ra.

| Mã | Khi nào | Gợi ý phục hồi |
| --- | --- | --- |
| `unsupported_type`, `animated` | GIF, SVG, HEIC, tệp khác. APNG, WebP động | Chọn ảnh khác |
| `corrupt`, `codec_failed` | Tệp cụt hoặc sai CRC. Trình duyệt không giải mã hay mã hóa được | Chọn ảnh khác |
| `file_too_large`, `dimensions_too_large`, `output_too_large` | Quá 12 MiB. Cạnh quá 8.192 hoặc quá 25 triệu pixel. Đầu ra quá 12 MiB | Chọn ảnh khác, nêu giới hạn |
| `file_unreadable` | Tệp bị sửa, chuyển chỗ hoặc mất quyền sau khi chọn | Chọn lại tệp |
| `out_of_memory`, `timed_out`, `worker_unavailable` | Thiếu bộ nhớ, quá giờ, không tải được Worker | Thử lại |
| `unsupported_browser` | Thiếu Worker hay OffscreenCanvas, hoặc chế độ riêng tư làm nhiễu canvas | Dùng trình duyệt khác. Chữ vẫn lưu bình thường |

Worker là file riêng `vink-image-worker.js` cạnh `vink-editor.js`, vì Edge phát `worker-src 'self'` và chính sách đó chặn
Worker từ `blob:`. [build.mjs](scripts/build.mjs) dựng hai file trong một lượt. Gói Web, gói Pages và kiểm image đều đòi đủ cả hai.
Gói rollback có trước #1219 không có Worker và vẫn hợp lệ.

### Kiểm và đo

Các lệnh này chạy tay, không cần App hay PostgreSQL. `VINK_CHROME` chỉ tới Chrome khác khi cần. `ios` cần một iOS Simulator đã khởi động.

```sh
node --test apps/vink-web/e2e/image-prepare.test.mjs
VINK_IMAGE_BROWSER=firefox node --test apps/vink-web/e2e/image-prepare.test.mjs
VINK_IMAGE_BROWSER=ios VINK_IOS_DEVICE=<UDID> node --test apps/vink-web/e2e/image-prepare.test.mjs
node apps/vink-web/e2e/image-prepare-burst.mjs anh-1.jpg anh-2.jpg trang-chu.png tranh.png
```

Đo ngày 22/12/2026 trên Linux, Core Ultra 7 155H, Chrome 159 headless, tắt GPU. Bốn ảnh dựng: JPEG 5.712 × 4.284 (6,2 MB), JPEG progressive
4.032 × 3.024 (3,3 MB), trang chữ PNG 1.080 × 6.000, tranh PNG có alpha 2.400 × 2.400. Gõ chữ Việt bằng composition mô phỏng vào
CodeMirror thật, độ trễ tính từ phím tới khung hình kế. Máy yếu là hai nhân, trang chậm đi 4 lần.

| Máy | Cách xử lý | Phím | p50 / p95 / chậm nhất (ms) | Khoảng trống khung hình dài nhất | Tác vụ dài, tổng | Cả bốn ảnh |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Đủ nhân | Không có ảnh | 192 | 21,6 / 36,5 / 38,3 | 34 ms | 0 | |
| | Worker (đã chọn) | 261 | 21,5 / 36,3 / 40,3 | 34 ms | 0 | 3,0 giây |
| | Canvas trên luồng chính | 234 | 22,6 / 79,6 / 210,8 | 133 ms | 1.258 ms trong 4 lượt | 3,0 giây |
| Máy yếu | Không có ảnh | 144 | 28,3 / 42,6 / 102,1 | 34 ms | 0 | |
| | Worker (đã chọn) | 165 | 32,9 / 57,1 / 91,2 | 67 ms | 118 ms trong 3 lượt | 3,4 giây |
| | Canvas trên luồng chính | 149 | 33,6 / 356,7 / 445,2 | 400 ms | 3.252 ms trong 3 lượt | 4,0 giây |

Bộ nhớ của tiến trình trang tăng tối đa 116 MiB trong burst, còn 2 MiB khi xong dù Worker vẫn sống, và về mức đầu sau `dispose`.
Chữ gõ trong mọi lượt giữ nguyên vẹn.

Chất lượng sau khi qua [codec máy chủ](../../../services/vink-media/README.md#chuẩn-hóa-ảnh-tĩnh), PSNR so với ảnh gốc thu nhỏ bằng Lanczos:

| Ảnh | Gửi thẳng gốc | Chrome WebP | Firefox WebP | Dự phòng không có WebP |
| --- | ---: | ---: | ---: | ---: |
| JPEG 24 MP | 35,1 dB | 34,9 dB | 34,5 dB | 33,4 dB (JPEG) |
| JPEG 12 MP | 35,6 dB | 35,4 dB | 35,1 dB | 33,9 dB (JPEG) |
| Trang chữ 1.240 × 1.754, không thu nhỏ | 43,4 dB | 43,4 dB | 43,4 dB | 43,4 dB (PNG) |
| Trang chữ dài, thu còn 814 px | 41,5 dB | 32,5 dB | 32,3 dB | 32,5 dB (PNG) |
| Tranh có alpha | 37,5 dB | 37,3 dB | 37,1 dB | 37,3 dB (PNG) |

Máy chủ giữ nguyên bitstream của mọi WebP trong bảng, nên không có lần nén mất dữ liệu thứ hai. Trang chữ dài thấp hơn vì bộ lọc
thu nhỏ của canvas mềm hơn Lanczos. Chữ và dấu vẫn đọc rõ khi xem ở 100%. Đổi sang `resizeQuality: 'high'` của `createImageBitmap`
cho đúng cùng pixel mà chậm hơn 2,4 lần. Ảnh 24 MP xuất PNG nặng 8,0 MB so với 0,84 MB của JPEG, nên ảnh chụp dự phòng dùng JPEG.

Safari 26.5 trong iOS Simulator không mã hóa được WebP. Trang chữ 1.240 × 1.754 ra PNG 528 KB so với 366 KB của Chrome, trang chữ dài
ra PNG 1,8 MB so với 0,75 MB. Sau codec máy chủ, hai bên ngang nhau: 42,8 và 42,6 dB, 31,7 và 31,0 dB.

Hành trình ba ảnh trong Safari cần App đang chạy có bật nhận ảnh:

```sh
VINK_IOS_DEVICE=<UDID> node apps/vink-web/e2e/image-safari.mjs http://127.0.0.1:3000 target/safari
```

**Giới hạn đã biết.** Chưa đo điện thoại thật và ảnh máy ảnh thật. JPEG bị cắt rồi gắn lại dấu kết thúc vẫn được nhận, phần thiếu hiện màu xám.
JPEG CMYK được trình duyệt chuyển màu, trong khi máy chủ từ chối nếu nhận thẳng.

## Build

Các lệnh build, dev và verify Web kiểm manifest/lock, typecheck TypeScript và chạy corpus
Markdown cùng kiểm transaction của ảnh ở mỗi lượt. Khi cần tạo lại `vink-editor.js` và `vink-image-worker.js`, esbuild bundle vào staging. Xem
[đầu vào và điều kiện tái dùng](../../../docs/engineering/scoped-workflows.md#build-package-web).
Dependency dùng phiên bản pin chính xác. Cập nhật dependency bằng lệnh sau.

```bash
npm install --prefix apps/vink-web/editor --ignore-scripts
```

Bàn viết tải runtime khi mount. Reader chỉ tải theo hành động soạn có định dạng. [Edge](../../../infra/cloudflare/production/worker.mjs) mới phát
`worker-src 'self'`, chưa có chính sách cho script và style. Runtime là file cùng origin, không có inline script
hay `eval`. CodeMirror chèn style bằng constructable stylesheet — khi chọn CSP, cần cho phép điều đó
hoặc truyền nonce qua `EditorView.cspNonce`.

Kiến trúc tách runtime/cầu/handle học từ `editor-runtime` của VOT; không mang worker ngữ nghĩa,
Markdown, outline hay autosave của VOT sang.
