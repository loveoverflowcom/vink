# Khám phá và trang thẻ — LayoutSpec TAG-PR-06

Ngày 09/11/2026. Baseline develop@bc926a8befd4c1ca2a19dece4bee9e782177ca22, checkout sạch.
Nguồn: issue #100; Desktop R1.3 và ảnh R1.4 trong thư mục Drive
https://drive.google.com/drive/folders/1XVA17VWB8JxFcZWNsuoie7a7yELddet_.
Ảnh Khám phá R1.4 đã mở trước code; thông tin và số liệu mẫu không đi vào sản phẩm.
UX-01/02, PUB-02/03. Thiết kế được agent chọn trong phạm vi triển khai; không đổi quyết định nghiệp vụ.

## Lựa chọn

Khám phá kế thừa hướng R1.4 đã chọn: danh sách bên trái, bộ lọc bên phải.
Trang thẻ chưa có mẫu desktop riêng: A đặt tên/mô tả trên đầu danh sách; B đặt thông tin
ở cột phụ. Cùng ca khó: thẻ ngừng dùng, có từ khóa nhưng không có bài công khai.
Chọn A để thông tin định danh/trạng thái luôn đứng trước kết quả, kể cả màn hẹp/chữ 200%;
B dành nhiều chỗ cho danh sách nhưng trạng thái dễ bị bỏ qua khi cột phụ xuống cuối.
Không tạo số lượng thẻ hoặc tổng số tác phẩm khi contract không cung cấp.

Phân trang chọn link Trang tiếp và Về trang đầu: API chỉ có cursor tiến, không có cursor lùi.
Back/Forward của trình duyệt vẫn đi đúng các trang URL đã ghé. Không dựng Trang trước giả
hoặc giữ một danh sách tích lũy không giới hạn. (Từ delta [#804](search-reputation-r1.md#delta-804-03122026--search-pagination--ranking-r2-product_direction_confirmed),
khi đã hydrate Search nối tiếp bằng “Tải thêm tác phẩm” giới hạn 4 trang rồi fallback sang GET;
“Về trang đầu” chỉ giữ cho phục hồi cursor lỗi hoặc trang rỗng sau cursor.)

## Cây được chọn (xuất trước code)

~~~text
Screen #explore — khách tìm trong toàn thư viện công khai
  Region #explore-heading — Khám phá, lời dẫn ngắn
  Grid #discovery-layout
    Column #discovery-main
      Region #public-search — SearchField Bar R5.1, native GET
      Region #applied-filters — thẻ đã áp dụng, từng link gỡ giữ q
      Region #community-stream — heading Kết quả / Tác phẩm mới
        Region #public-collection — trạng thái refresh độc lập
        Region #public-results — tác phẩm → title toàn hàng
          WorkByline — avatar chữ 32px, tên riêng dòng, ngày, nhãn thẻ
        Region #public-pagination — Trang tiếp / Về trang đầu
    Region #tag-dock — Dạng bài, Chủ đề, Áp dụng
  Overlay #tag-picker — cùng bản chọn thử khi bộ lọc thu gọn

Screen #tag-detail — /tags/:tagId/:slug (cũ /the/:slug → 301), cùng giao diện danh sách
  Region #tag-context — Về Khám phá, tên chuẩn, mô tả
  Region #tag-status — không tồn tại / ngừng dùng / kế nhiệm nếu server cung cấp
  Region #public-search — Tìm trong thẻ, GET giữ tag định danh
  Region #community-stream — kết quả + phân trang như trên

Screen #reader — /w/:id/:slug (cũ /tac-pham/:id → 301)
  Region #reader-return — cùng q/tag/cursor/trang thẻ + neo tác phẩm
  Region #reader-header — title → WorkByline avatar 44px → link thẻ
  Region #reader-body — tối đa 42rem, giữ nguyên văn bản/khổ thơ
  Region #reader-actions — EndorsementAction và discussion hiện hành
~~~

## Geometry, tokens và trạng thái

Danh sách co giãn; bộ lọc 20rem, khe space-6. Dock ở min-width:1200px và khi cột chính
còn đủ rộng; container tối thiểu 48rem thu gọn khi tăng chữ. Dưới breakpoint dùng Dialog hiện có,
ở màn nhỏ dùng sheet. Logo chuyển sang hàng riêng dưới 760px hoặc container 40rem để giữ nguyên từ trong heading khi chữ lớn. SSR/no-JS vẫn có details và form GET truy cập được.
Mỗi form có q và các tag lặp; đổi q/thẻ reset cursor. Chọn checkbox chưa áp dụng không
thay URL/kết quả. Áp dụng đóng dialog và focus heading kết quả. Escape trả focus về Thẻ.
Bản chọn thử dùng chung giữa dock/dialog; chuyển bề rộng không xóa lựa chọn.

Quiet Lavender hiện hành: surface-container-low cho filter; primary/on-primary cho selected;
outline chỉ dùng phân cách/focus có nghĩa. Chip có slot dấu ✓ cố định, không nhảy nhãn.
Thẻ áp dụng dùng TagChip #99; checkbox của bộ lọc khác cardinality bản nháp nên không
dùng TagSelector (1 dạng + 3 chủ đề) để áp đặt luật chưa có lên discovery (tối đa 4, AND).

Controls có DOM ổn định khi kết quả đang tải; response không thay ô tìm đang gõ hoặc caret.
Loading, thư viện rỗng, không khớp, query/cursor không hợp lệ, backend lỗi, thẻ không tồn tại
và ngừng dùng tách riêng. Lỗi backend không thành số 0. Cache scoped theo q/tag/cursor/schema;
response cũ không gắn vào nhãn bộ lọc mới. Same-query refresh lỗi giữ snapshot có cảnh báo.
404 publication loại card khỏi mọi snapshot đang giữ trong tab.

## Đối chiếu cần chạy

320/390/834/1024/1440px, sáng/tối, chữ100/200, nhãn tiếng Việt dài và reduced motion.
Chụp và mở ảnh trước/sau cùng ca; kiểm riêng keyboard, focus, Apply, IME Enter, GET/no-JS,
reload/Back/Forward, trang kế, reader return, alias/retired/404/503 và race.
Ảnh mẫu Drive không chứng minh app; phiên screen reader/IME hệ điều hành cần ghi riêng.

## #192 · Nhịp đọc và byline ở chữ lớn

LayoutSpec r2, UX-01/02, chọn trong phạm vi triển khai. Mốc so sánh là Web ở
`a677b0d4b5c53104ae03961a2d24c73d1d9f2ec5` với seed PostgreSQL tổng hợp.
Ảnh QA `09ebede` là bằng chứng lịch sử, mức duyệt chưa rõ. Fidelity `NO_APPROVED_REFERENCE`.

~~~text
Screen #reader
  #reader-return → #reader-freshness khi có thông báo
  #reader-header → Bản công khai → H1 → WorkByline
  Thẻ tác phẩm khi có → .vk-document → đánh giá và thảo luận
Screen #explore
  #explore-heading → thương hiệu, H1, mô tả
  #public-search → #applied-filters
  #community-stream → tiêu đề, trạng thái, danh sách WorkCard, phân trang
~~~

- **Nhịp trang.** Đến 759 CSS px, giới hạn khoảng đệm dọc của header và danh sách
  bằng giá trị token ở chữ 100%. Reader bỏ hộp thẻ rỗng khỏi bố cục mobile.
  Khoảng cách từ đáy header đến văn bản của bài không thẻ là 24 CSS px, dung sai 1 px.
  Khi có thẻ, khoảng cách gồm tối đa 24 px trước nhóm thẻ, chiều cao nhóm và 16 px sau nhóm.
- **Byline.** Ở bề rộng byline ≤14 rem (224 CSS px ở chữ 100%, 448 px ở 200%),
  avatar lên hàng riêng để tên và ngày dùng hết bề rộng, dung sai 1 px. Cách này
  thêm một hàng avatar nhưng tăng chỗ xuống dòng cho tên lẫn ngày.
  Ở vùng rộng, avatar đứng cạnh hai dòng thông tin. Kích thước avatar Feed là 32 px,
  Reader là 44 px. Tiêu đề, tên và ngày dùng vai trò chữ hiện hành, cho phép xuống dòng.
- **Tương tác.** Thứ tự đọc theo cây, thanh điều hướng mobile dùng độ cao shell đo được.
  Tìm kiếm giữ focus/caret và xử lý composition theo hợp đồng sẵn có. Mỗi hàng
  kết quả là link đến Reader. Back và link quay về phục hồi vị trí và focus theo ngữ cảnh URL.
  Hai theme dùng cùng bố cục và cuộn dọc theo trang.
- **Lỗi Khám phá.** Hai link khôi phục trực tiếp của stream đứng riêng dòng trên
  mobile. Mỗi link giữ toàn bộ nhãn và có khoảng cách dọc với link trước.

Với fixture 320×800 chữ 200%, dòng đầu Reader và thẻ đầu Khám phá cần lên ít nhất
48 CSS px, đo bằng Range cho dòng chữ và border box cho thẻ, với dung sai 1 px.
Ở 390×844 chữ 200%, cùng bài Reader cũng cần đạt mốc giảm 48 px.
Bề rộng văn bản desktop và cỡ chữ tính toán giữ theo baseline cùng môi trường
với dung sai 1 px. So thêm bài có thẻ, thông báo refresh, tên NFC/NFD dài, trạng thái
rỗng/lỗi và viewport cao 480 px. Bài hoặc thẻ dài có thể bắt đầu dưới viewport đầu.

Các assertion hẹp nằm trong [discovery smoke](../../../apps/vink-web/e2e/discovery-smoke.mjs)
(`public-search`). Kết quả 320×800/200% trên Chrome 157, DPR 1, document clientWidth
305 px: khoảng cách header → văn bản 112 → 24 px, dòng đầu 683,94 → 498,75 px;
Khám phá có stream 764,31 → 708,31 px, thẻ đầu 993,88 → 925,88 px, cột tên/ngày
169 → 249 px, chiều cao thẻ 627,31 → 435,75 px. Các tọa độ theo viewport tại scrollY 0.

## #738 · Lọc thẻ hai cấp, Reader footer

LayoutSpec r3 cho Taxonomy V2 (Epic #734, PR 04/06), UX-01/02, TAG-UC, READ-01/02, Q05/Q12/Q16/Q19–Q24.
Baseline: `FilterForm` ở `develop@cb48f43d`, [return-position-design.md](return-position-design.md)
và footer Reader #711/PR #727. **Thiết kế trực quan là đề xuất r1, chưa có bằng chứng duyệt**:
[thư mục Drive “Taxonomy V2 — #738 — Đề xuất”](https://drive.google.com/drive/folders/1GCxOVb-sq6HnzYFfCjTGVMD_PFu_d-CD),
[00_HANDOFF](https://drive.google.com/file/d/1JTQ_9l7M9-FHpvkEVfd2kCRDNpvnPNVI/view),
[nguồn canvas zip](https://drive.google.com/file/d/1ZQ0yR6jDscIIrJ7bhKWhUQjUSlJJ4PwI/view),
canvas Claude Design `claude.ai/artifact/GrsXknaVRrmJy8zXiaeTkR` (riêng tư). Fidelity `PROPOSED_REFERENCE`.

~~~text
Overlay #tag-picker (Dialog sheet) · Region #tag-dock (no-JS, details)
  #{id}-tag-form
    .vk-discovery-legacy — chỉ URL V1 không theo dạng một Dạng bài + một nhánh
    #{id}-tag-limit (alert) — lựa chọn vượt 4 thẻ, URL giữ nguyên
    Fieldset Dạng bài — link GET, thay Dạng bài, giữ nhánh và q
    Fieldset Chủ đề — link GET gốc; gốc thu hẹp có data-path (tonal + viền primary, ✓)
      #{id}-tag-branch (group, label “Trong <cha>”) — chỉ khi nhánh có con/đang tải/lỗi
        “Bỏ lọc <cha>” · “Tất cả” · con đang chọn ngoài trang đầu · các con (≤200 trang đầu)
    .vk-discovery-sheet-footer — “Xóa lọc” khi không trùng “Bỏ lọc <cha>”
Region #applied-filters — “Gia đình › Tình mẹ”; × bỏ cả nhánh
Screen #reader footer — thẻ tác giả rồi tối đa 3 chủ đề con, khử trùng, không badge nguồn
Search Tất cả — nhóm Tác giả ghi “Bộ lọc thẻ chỉ áp dụng cho tác phẩm.”
~~~

**Trạng thái và điều hướng.** URL giữ đúng điều kiện thực: chọn cha `tag=cha`, chọn con
`tag=con` (không cộng cha suy ra), mọi lựa chọn bỏ `cursor`. Chọn lại cha hoặc “Tất cả” bỏ riêng
con; đổi cha bỏ nhánh cũ; Dạng bài và nhánh độc lập, `q` luôn giữ. URL V1 nhiều chủ đề, thẻ
ngừng dùng hoặc không tồn tại được giữ nguyên dưới dạng AND: lựa chọn chỉ cộng thêm, vượt 4 thẻ
báo ngay tại lựa chọn (no-JS: link tới URL server từ chối 422 với đường phục hồi sẵn có).
Phân loại lấy từ provider: trang catalog gốc, `GET /api/v1/tags/slugs/{slug}` cho thẻ ngoài
trang đó (deep link con ngoài 200), rồi một trang `GET /api/v1/tags?parent=` của nhánh đang chọn.
Không tải nhánh khi chưa chọn, không tải toàn catalog. SSR đọc cùng chuỗi qua port nên no-JS có
link cha/con. Hydrate dùng lại dữ liệu đã serialize. Sheet dùng lại trang nhánh thành công gần
nhất và thẻ con canonical đã tải khi đổi Dạng bài trong cùng nhánh. Lần mở đầu lấy dữ liệu sẵn
của trang. Mở lại đọc catalog, thẻ đang chọn và nhánh hiện hành từ App, kể cả khi URL giữ nguyên.
Slug chưa biết, nhánh mới và nhánh được thử lại đều được đọc từ App. Search và Reader tiếp tục
dựa vào lần đọc hiện hành của App.

**Focus.** Mở sheet focus tiêu đề. Cha có con: sheet giữ mở (sheet gắn theo chế độ Khám phá,
không theo URL), focus nhóm “Trong <cha>” sau khi nhánh của đúng URL đó tải xong; cha không con
đóng sheet như Dạng bài. “Tất cả” focus chính nó. Con, Dạng bài, “Bỏ lọc”, “Xóa lọc” đóng sheet
và focus `#community-stream`. Escape/Đóng trả focus nút mở. Trong Search, lựa chọn giữ entry
lịch sử của picker; đóng sau khi đã chọn cha thay entry tại chỗ, không Back qua lựa chọn.
Reader → Back giữ nguyên hợp đồng #236.

**Chip.** Pill `radius-full`, nhãn căn giữa, ✓ chỉ chiếm chỗ khi chọn (thay quy ước “slot ✓ cố
định” ở trên), nhấn morph về `radius-control-40`, tắt chuyển động khi reduced motion. Forced
colors: viền ButtonText, chọn dùng Highlight, gốc thu hẹp viền Highlight 2px. Hệ quả đo được:
khi chọn, chip rộng thêm phần ✓; ở 320px chữ 200% nhãn “Tản văn” xuống dòng (cao 83 → 134 px),
các chip khác giữ kích thước.

**Lệch so với design đề xuất.** “Xem thêm chủ đề con” chưa làm: nhánh hơn 200 con hiện ghi chú
và giữ con đang chọn ngay sau “Tất cả”. Không có trạng thái riêng “Đang tải chủ đề con”: mỗi URL
vẽ sheet một lần khi catalog, phân giải và nhánh đều xong (SSR có sẵn nhánh), nên trong lúc đổi
cha sheet giữ nội dung trước rồi đổi một lần, không nháy skeleton. Lỗi vượt giới hạn hiện một thông báo ở đầu form thay vì
dưới từng fieldset. Thẻ áp dụng giữ TagChip #99, thêm ngữ cảnh cha phía trước.

**Đối chiếu còn mở.** Chưa chụp Product Web để so với canvas; chưa đo tương phản viền primary
trên tonal; screen reader/IME hệ điều hành cần phiên riêng.

### Số đo AC-05

Lab ngày 02/12/2026 trên Mac arm64 dùng chung, Chrome 158.0.8127.91, PostgreSQL 17.11 scratch.
Baseline `develop@5f11b294`, sau là `3538d9c1` (#755; lượt đo chạy trên cây giống hệt
`896d94b0`). Bundle và thời gian lấy từ `cargo xtask verify web --scenario perf-baseline
--release` (khách, 1280 × 900, 10 cold). Chạy ba block tuần tự: sau → baseline → sau.

| Tệp (byte) | Baseline thô | Sau thô | Baseline brotli q11 | Sau brotli q11 | Δ brotli |
| --- | ---: | ---: | ---: | ---: | ---: |
| `vink_bg.wasm` | 10.823.759 | 10.892.780 | 2.104.101 | 2.118.479 | +14.378 (+0,68%) |
| `vink.css` | 227.458 | 230.129 | 29.382 | 29.594 | +212 (+0,72%) |
| `vink.js` | 112.563 | 112.563 | 13.044 | 13.004 | −40 |
| `vink-editor.js` | 374.528 | 374.528 | 108.867 | 108.867 | 0 |

HTML cold của Khám phá tăng 329 byte (dữ liệu sheet đã serialize cho hydrate). Median cold (ms,
range trong ngoặc): hydrated 56,2 (46,9–207,2) / **45,4** (43,7–120,9) / 44,2 (41,4–120,7);
first content 16,4 / **12,7** / 13,8; TTFB 7,1 / **4,7** / 5,9 (thứ tự sau → baseline → sau).
Block sau thứ hai trùng baseline, block đầu lệch theo nhiễu máy; không thấy hồi quy hydrate
vượt độ nhiễu. Mười mẫu mỗi block, không dùng p95 làm gate.

Request theo bước (ledger [`discovery-taxonomy-ledger.mjs`](../../../apps/vink-web/e2e/discovery-taxonomy-ledger.mjs),
`verify web --scenario discovery`, chỉ ghi loại path). Cùng kịch bản chạy trên baseline và sau:

| Bước | Baseline | Sau |
| --- | --- | --- |
| Mở Khám phá (document mới) | 0 đọc thẻ phía client | 0 đọc thẻ phía client |
| Mở sheet | 0 | 0 |
| Chọn “Gia đình” | catalog 1, works 1 | nhánh 1, works 1 |
| Chọn “Tình mẹ” | — (không có con) | phân giải slug 1, nhánh 1, works 1 |
| Chọn “Thơ” khi đang ở con | catalog 1, works 1 | phân giải slug 1, nhánh 1, works 1 |
| Deep link con (document mới) | — | 0 đọc thẻ phía client |

Đây là baseline của #756. [#790](https://github.com/loveoverflowcom/vink/pull/790) (#740) đã xử lý hai lượt đọc lặp khi đổi Dạng bài từ URL đang chọn con: cache nhánh chỉ dùng trong lần mở sheet hiện hành, mở lại đọc catalog/slug/nhánh hiện hành từ App, còn [`discovery-taxonomy-ledger.mjs`](../../../apps/vink-web/e2e/discovery-taxonomy-ledger.mjs) khẳng định mỗi lần đổi nhánh/Dạng bài chỉ phát 1 `works` ở cả SSR/hydrate và CSR. Số đo R14 trên cùng tập hợp bài: WASM Brotli 2.185.013 → 2.182.895 byte, median hydrate 50,65 → 49,80 ms.
