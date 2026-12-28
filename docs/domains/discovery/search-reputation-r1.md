# LayoutSpec R1 · Tìm kiếm và xếp hạng tác giả

Layout `DESIGN_PROPOSED`. [#676](https://github.com/loveoverflowcom/vink/issues/676) và
[#677](https://github.com/loveoverflowcom/vink/issues/677) đi cùng PR 01. PR 02
[#678](https://github.com/loveoverflowcom/vink/issues/678) nối dữ liệu bảng và hồ sơ.
[Design Handoff R1](https://drive.google.com/drive/folders/183iI-Qu7oKU3vzLttlzHOS1w_9k149Yp) ·
[Index và bản đồ artboard](https://drive.google.com/file/d/1iNgD2QJQXy3YhOzLpkldpQ5epRv4S-Ho/view).
Đối chiếu Main, Search A/B, tác giả, tác phẩm, desktop, bảng sáng/tối, mobile A/B,
chữ 200%, trạng thái bảng và hồ sơ qua HTML nguồn. R1 ghi mốc `develop@6bbc0f7a`.
Code đối chiếu tại `47e8d96c1f198a590cf148b6fea31a559766c476`. Canvas Claude riêng tư
và ảnh R5/R5.1 cũ chưa được đối chiếu. Ngày 30/11/2026, chủ sản phẩm duyệt
hướng phân cấp và tinh gọn bảng trong [#705](https://github.com/loveoverflowcom/vink/issues/705)
sau khi xem ảnh Web. Hướng đã duyệt áp dụng cho các vùng bên dưới; artboard R1
vẫn là mốc đối chiếu bố cục, chưa có signoff cho revision hoặc digest cụ thể.

## Quyết định có hiệu lực

| Mục | Chọn | Chi tiết |
| --- | --- | --- |
| Điều hướng Khám phá | Tất cả / Đang theo dõi / Xếp hạng | Theo dõi vẫn cần feed bật và phiên đủ quyền. Xếp hạng chỉ dành cho tác giả và theo cờ đọc Reputation, mặc định tắt. Tìm và gợi ý tác giả nằm trong Search. |
| Search | Tất cả / Tác phẩm / Tác giả | CHOICE-02 B của #676 đặt nhóm tác phẩm trước theo hành trình đọc. Mỗi nhóm giữ thứ tự từ nguồn. [#713](https://github.com/loveoverflowcom/vink/issues/713) bỏ link ở tiêu đề và chỉ cho xem thêm ở cuối nhóm khi còn kết quả. |
| P1=B (29/11) | Đánh giá cao có một bảng hiện hành | R1 cập nhật hàng chọn kỳ trong các artboard Rating cũ. Đang lên có Tuần này / Tháng này theo kỳ đang mở UTC+07. Bảng không có chip kỳ, giờ cập nhật hoặc bộ chọn lịch sử. |
| P2=A (29/11) | Hồ sơ giữ khối Ấn khi lỗi tạm thời | Thông báo gọn và Thử lại chỉ đọc điểm. Disabled, forbidden, not found, deleted ẩn toàn khối, kể cả sau retry. |
| CHOICE-01 B của #676, delta #705 (30/11) | Hai ô metric lớn | Hai ô cùng chiều rộng ở desktop, cao tối thiểu 72 CSS px, bo theo token 20 ở ô thường và 28 ở ô được chọn. Ô được chọn dùng primary-container và chữ đậm. Đánh giá cao dùng huy chương từ registry, Đang lên dùng trending-up. Khi thiếu chiều ngang, xếp hai ô theo hàng dọc. |

P1/P2 do chủ sản phẩm chốt trong issue ngày 29/11. Bản LayoutSpec ghi lại nghiệp vụ
và điều chỉnh artboard theo delta. Layout tiếp tục `DESIGN_PROPOSED`.
Hợp đồng backend [REP V1](../reputation/specification.md) giữ luật xếp, eligibility,
công thức, retention, endpoint lịch sử. Top tác phẩm [#679](https://github.com/loveoverflowcom/vink/issues/679)
nằm ngoài hai PR này.

Delta [#720](https://github.com/loveoverflowcom/vink/issues/720) ngày 30/11: tên người dùng là Ấn; tooltip giải thích Thấm và Ưng theo thao tác, không thay công thức hay gate. Thiết kế card gọn là `DESIGN_PROPOSED`; #709 tiếp tục sở hữu trợ giúp trên lựa chọn bảng.

## Layout và tương tác

```text
Khám phá
  Header: logo Vink · H1 · nút tìm
  Chế độ Khám phá: Tất cả | Đang theo dõi (gated) | Xếp hạng (gated)
  Khi tìm kiếm: Search dock thay header và hàng chế độ: Back · SearchField Bar (q, X, nút tìm)
    Phạm vi tìm kiếm duy nhất: Tất cả | Tác phẩm | Tác giả (✓ ở phạm vi đang chọn)
    Thẻ tác phẩm đang áp dụng và lối sửa/xóa khi phạm vi có tác phẩm
  Tất cả trong Search với q
    Tác phẩm → WorkCard · Xem thêm tác phẩm nếu còn kết quả
    Tác giả → avatar / tên / @handle / Follow · Xem thêm tác giả nếu còn kết quả
    Tải và lỗi (có retry) của từng nhóm hiển thị riêng
    Cả hai nguồn xác nhận không khớp → Không tìm thấy kết quả · Thử một từ khóa khác.
  Tác phẩm → trang riêng, giữ bộ lọc và cursor tác phẩm
  Tác giả → trang riêng, cursor tác giả; q rỗng → Tác giả đề xuất
  Xếp hạng
    Hai ô Đánh giá cao / Đang lên · trợ giúp ngắn gần nhóm chọn
    Bộ chọn kỳ trung tính Tuần này / Tháng này chỉ ở Đang lên
    Bảng phẳng → hạng, danh tính, Ấn (+ Tăng trưởng trong Đang lên)
Hồ sơ
  Danh tính & hành động hiện hành
  Ấn · giá trị · nhãn “Ấn” mở trợ giúp · Hạng #n dẫn tới Xếp hạng (chỉ khi top 100)
  Tác phẩm công khai độc lập
```

- Delta #717: browse giữ header, brand và hàng chế độ; Search thay chúng bằng dock rộng
  cùng trục nội dung, không giữ launcher hay hàng browse khi tìm. Shell giữ rail/bottom bar
  theo host và target 48/56 CSS px. Nhóm link URL có nhãn nav riêng và `aria-current`. Phạm vi dùng chip
  theo [delta #1250](#delta-1250-25122026--ấn-để-tìm), khác thanh chế độ gạch dưới. Khi thiếu chỗ, nhóm xuống hàng, không giữ nhãn một dòng
  bằng cách co chữ. Trên Compact, dock dùng Back và X, bottom bar ẩn khi mở. Tablet
  và desktop giữ shell đang có. Màu sáng/tối dùng token on-surface/primary-container
  cùng dấu hiệu chọn bằng chữ và hình học. Forced colors giữ focus/selection.
- Trong Search, giữ một q và nguồn dữ liệu độc lập. Tất cả hiển thị tối đa bốn
  hàng từ đầu mỗi nguồn. Link cuối nhóm xuất hiện khi có hàng chưa hiển thị
  hoặc nguồn trả cursor tiếp. Link mở trang đầu của phạm vi đầy đủ, giữ q/ngữ cảnh
  như chip và để pagination của trang đó tiếp nối. Không hiện dòng đếm kỹ thuật
  trên giao diện Search. Một query miss đã xác nhận dùng artwork NoResults,
  tiêu đề theo phạm vi và “Thử một từ khóa khác.” Khi hai nguồn cùng rỗng hiện
  một trạng thái chung. Với một nhóm rỗng, tiếp tục hiển thị phần còn lại. Kết
  quả đã tải, lỗi, thẻ không khả dụng và trang cursor rỗng có nghĩa và phục hồi
  riêng. X trong ô tìm là thao tác xóa q. Khi q rỗng ở phạm vi Tất cả, dock giữ feed tác phẩm
  hoặc Đang theo dõi đang duyệt và không đọc nguồn tác giả. Tab Tác giả vẫn
  đề xuất khi q rỗng, giữ người chưa có bài và phân biệt người trùng bút danh bằng
  handle. Hàng tóm tắt giữ bút danh tối đa hai dòng và handle một dòng, với tên
  truy cập đầy đủ. Search nhận danh tính tối thiểu cùng Follow riêng theo phiên.
  Hợp đồng tìm tác giả hiện không cấp cờ có tác phẩm, nên dòng ghi chú trong R1 chỉ dùng
  khi nguồn sẵn có, không đọc thêm hồ sơ để suy ra. Search không hiện Ấn.
- Native GET và điều hướng hydrate cùng dùng URL. `search=all|works|authors`
  ổn định qua reload và Back/Forward. `mode=authors` cũ mở phạm vi Tác giả. URL
  `q` cũ giữ kết quả tác phẩm. Chuyển phạm vi tìm theo chữ đang có trong ô, giữ tag, bỏ cursor (#1250). Provider tác giả
  chỉ nhận q/cursor của mình; thẻ chỉ lọc tác phẩm, kể cả trong Tất cả, và không
  hiển thị như bộ lọc tác giả. Query đã gửi sống ở URL và chữ đang gõ sống ở ô nhập.
  Enter trong composition giữ chữ Việt. Submit ngoài composition đưa focus tới
  kết quả nếu người dùng chưa chuyển focus/caret. Back/Escape trong dock trả focus
  nút tìm. Reader trở về đúng URL công khai và anchor. Hai resource URL-keyed
  chỉ tồn tại khi phạm vi cần chúng, reuse resource và fallback của từng nguồn.
- Bảng Đang lên có bộ chọn kỳ dạng segmented phụ, nền trung tính ở lựa chọn
  hiện hành, chữ đậm và target tối thiểu 44 CSS px. Hai tầng giữ link URL và
  `aria-current` riêng. Theo delta [#709](https://github.com/loveoverflowcom/vink/issues/709),
  mỗi link metric mang tooltip riêng khi hover hoặc focus; không có nút trợ giúp
  riêng hay tab stop phụ. Chạm link vẫn điều hướng một lần. Đánh giá cao không có hàng kỳ.
- Danh sách tác giả dùng hàng nền nhẹ bo 20, cách nhau 8 CSS px ở cỡ chữ mặc định.
  Avatar 40 CSS px và cột Hạng đủ cho 100. Danh tính dùng toàn bộ tên trong nhãn
  link; ở mức mặc định tên dài tối đa hai dòng khi đủ chỗ. Header desktop hiện
  một lần, cột số căn phải cùng trục và dùng tabular numerals. Đánh giá cao nhấn
  Ấn. Đang lên giữ Ấn trung tính và nhấn Tăng trưởng bằng chữ đậm,
  tone success, dấu +, icon lên và một chữ số thập phân tiếng Việt. Ở vùng hẹp,
  nhãn từng chỉ số hiện cùng giá trị, theo thứ tự hạng → danh tính → chỉ số.
  Các nhãn ngữ nghĩa vẫn hiện diện ở mọi độ rộng.
- Bảng tải gần cuối, 20/trang và tối đa 100. Spinner chung có nhãn trợ năng, với
  giảm chuyển động theo token. Khi tải trang sau, giữ hàng và focus. Lỗi trang
  sau có retry ở cuối. `stale_cursor` bỏ cả generation và bắt đầu lại. Loading,
  rỗng thật, incomplete, unavailable, disabled và hết bảng có nghĩa riêng. Link
  Xếp hạng ẩn khi cờ tắt; URL trực tiếp khi tắt quy về nội dung Khám phá.
- Hồ sơ và score đọc độc lập. Resolve alias đến canonical trước đọc điểm. Chỉ
  render 1.000 nếu API trả điểm đó. Khi lỗi tạm thời, giữ kết quả gần nhất nếu có và hiện Thử lại.
  Không hiển thị dòng `as_of` riêng trong card; field vẫn thuộc HTTP contract. Quy tắc bỏ giờ áp dụng với bảng.

Bố cục hồ sơ hiện hành theo [R7 (#805)](../social-graph/social-profile-design.md#profile):
Ấn và [Hạng](../reputation/specification.md#hạng-trên-hồ-sơ-tác-giả) dùng chung header với các chỉ số theo dõi. Quy tắc đọc điểm độc lập và xử lý từng trạng thái ở trên vẫn áp dụng.

## Đọc dữ liệu #678

- Dùng một route mặc định cho Rating, `/api/v1/reputation/boards/rating/week`.
  Hai lịch chịu cùng readiness, authority, coverage và generation guard trong
  [read owner](../../../services/vink-app/src/persistence/reputation_read.rs).
  Coverage bắt đầu từ kỳ đầy đủ đầu tiên, nên cửa sổ tuần ngắn hơn và chờ biên
  thường ít hơn; ngày lịch cụ thể có thể hai lịch về cùng lúc. Tôn trọng incomplete
  và unavailable. Không fan-out Rating, fallback sang tháng, hay trộn snapshot.
- Growth dùng `growth/week` và `growth/month` tương ứng. Cả ba view chỉ gửi
  cursor opaque và giữ scope metric/lịch/generation. UI không gửi `period`
  lịch sử. API backend giữ cả bốn tổ hợp.
- Worker chụp điểm của chính ứng viên Growth trong transaction repeatable-read dựng
  generation mở. Điểm absent của generation mở cũ trả unavailable cho đến lượt
  refresh. Kỳ đóng chỉ trả điểm có bằng chứng tại thời điểm chụp. Adapter đọc danh
  tính công khai qua join hữu hạn cùng truy vấn kiểm standing, deletion và handle.
  [Hợp đồng đọc](../../../services/vink-app/contracts/http/v1/reputation.md).
- Shell SSR trả HTML no-store. Sau hydrate hoặc mount CSR, vùng đang mở đọc riêng
  API no-store. Endpoint trả biên cuối kỳ để trình duyệt làm mới khi qua biên;
  cursor chỉ tiếp nối generation đã đọc. Retry của hồ sơ chỉ đọc điểm.
- `VINK_REPUTATION_READS` mặc định tắt. SSR chuyển cờ đọc qua context. Shell CSR
  tĩnh chỉ hiện link khi nhận hint triển khai `VINK_SPA_REPUTATION_READS=enabled`.
  Cả cấu hình build và API mặc định tắt. [Gate #648](https://github.com/loveoverflowcom/vink/issues/648)
  vẫn mở về hiệu năng. PR 01 chỉ dựng URL và điều hướng. Profile, bảng, read
  frontend, snapshot và contract additive thuộc #678. Reader/Search không đọc REP.

## Đối chiếu

Dùng Preview Leptos `composition.discovery-reputation` với fixture đã gắn nhãn,
và route Web thật cho Search. Đối chiếu 320/390 CSS px, tablet và desktop,
light/dark, ở 100% và 200% chữ. Hai mức phải giữ nhãn/đích focus, không cuộn ngang
hay cắt dấu. Ở 200% cho phép reflow và tăng chiều cao. Kiểm keyboard, focus-visible,
reduced motion, Enter/IME, nút tìm, chip khi chưa Enter, Back/Forward, retry và thứ tự nhóm. Kiểm browser fixture
ghi riêng với SSR/CSR thật, request count và số đo build, hydration hoặc mạng.

## Delta #1250 (25/12/2026) — Ấn để tìm

[#1250](https://github.com/loveoverflowcom/vink/issues/1250), phần A và B. Giữ cách ấn Enter mới tìm. Layout `DESIGN_PROPOSED`.

- **Một từ khóa cho mọi cách tìm.** Enter, nút kính lúp và ba chip phạm vi (kể cả chip đang chọn) đều tìm
  theo chữ đang có trong ô. Ô đã xóa trống thì chip tìm với từ khóa trống. Link của chip mang sẵn chữ đó nên
  mở tab mới cũng cho cùng kết quả. Trên điện thoại, khi vào Search từ Khám phá, cả ba cách thay entry hiện tại
  trong history và Back về Khám phá. Các trường hợp khác thêm entry mới.
- **Đang ghép dấu.** Bấm chip hoặc kính lúp thì ô nhả focus để bộ gõ chốt từ, rồi mới tìm. Nếu bộ gõ chưa chốt,
  giữ nguyên chữ và kết quả đang xem.
- **Nút tìm ở mép phải.** Khi có chữ, thứ tự là X rồi kính lúp, target 48 CSS px, tên “Tìm kiếm”, hiện ở mọi bề rộng.
  Trước và sau hydrate là cùng một nút. Khi ô trống, nút giữ chỗ và bấm vào chỉ đưa focus về ô. Chỗ của nút Back được
  giữ từ lần vẽ đầu để ô nhập không dịch khi hydrate. Trang thẻ giữ kính lúp bên trái.
- **Chip đang chọn** dùng kiểu `.vk-discovery-option`: dấu ✓, nền `primary`, chữ `on-primary`, không gạch chân.
  Chỗ của dấu ✓ được chia đều hai bên khi chưa chọn, nên đổi phạm vi không đổi bề rộng hay vị trí chip.
  Forced colors giữ viền và màu hệ thống của mục chọn.
- **Khoảng cách nhóm.** Ở Tất cả, nhóm Tác giả cách nhóm Tác phẩm 24 CSS px (`space-6`). Tiêu đề cách hàng đầu
  của nhóm 8 CSS px (`space-2`), nhỏ hơn khoảng giữa hai nhóm cả khi đo tới nội dung đầu tiên của hàng. Giữ avatar 44 và hàng tối thiểu 68 CSS px.
- **Đổi từ khóa trong cùng phạm vi (phần B).** Khi thay một từ khóa đã gửi bằng từ khóa khác, từng nhóm
  còn hàng giữ nguyên danh sách và dấu khớp cũ trong lúc chờ. Làm mờ nhẹ, đặt `aria-busy` và `inert` cho nhóm
  đó, loại hàng cũ khỏi cây trợ năng. Một thanh `RefreshProgress` ở đầu vùng kết quả dùng chung ngưỡng
  300 ms. Focus khi gửi đến vùng kết quả nếu đích thường lệ đang bị khóa. Phản hồi không lấy lại focus từ ô nhập.
- **Mỗi nguồn trả lời riêng.** Nhóm đã xong thay bằng kết quả mới hoặc lỗi kèm “Thử lại” khi có thể thử lại.
  Không để phản hồi cũ thay thế kết quả mới. Chỉ báo rỗng chung khi cả hai nguồn của cùng truy vấn xác nhận rỗng.
- **Giới hạn giữ hàng.** Lần tìm đầu, đổi loại kết quả, đổi bộ lọc, điều hướng cursor hoặc nhóm chưa có hàng
  vẫn dùng khung chờ hiện có sau 300 ms. Không giữ hàng cũ qua thay đổi phiên, quyền hoặc phạm vi dữ liệu công khai.
  Xóa từ khóa trở về nội dung tương ứng của phạm vi. Tải thêm và làm mới cùng truy vấn giữ quy tắc riêng.

## Delta #804 (03/12/2026) — Search pagination & Ranking R2 (`PRODUCT_DIRECTION_CONFIRMED`)

Chủ sản phẩm chốt hướng thiết kế R2 ngày 03/12/2026 trong [#804](https://github.com/loveoverflowcom/vink/issues/804)
(phê duyệt hướng trực quan/UX; không phải pixel signoff). Giữ nguyên route, hợp đồng API/DB,
mặc định `Rating` khi thiếu `board`, và REP-05.

- **Search nối tiếp (CHOICE-01 B):** Bỏ CTA thường trực “Về trang đầu” trên trang Search Tác phẩm và
  Tác giả hợp lệ có kết quả (kể cả khi mở deep link có `cursor` hoặc quay lại từ Reader/Hồ sơ).
  Sau hydrate, “Tải thêm tác phẩm” / “Tải thêm tác giả” nối tiếp kết quả tại chỗ theo `ReadOwner` +
  `PageChain` (giới hạn tối đa 4 trang trong phiên hydrate rồi rơi về link GET native giữ `q`/`tag`/`cursor`
  và ngữ cảnh từng hàng tới Reader). Lỗi tạm thời giữ kết quả đã tải và thử lại tại nút tiếp nối;
  “Về trang đầu” chỉ hiện khi phục hồi trang rỗng sau `cursor` hoặc lỗi `RestartCursor` (422/stale).
- **Ngữ cảnh Xếp hạng khi cuộn (CHOICE-02 A):**
  - Đầu trang dùng H1 “Khám phá”, hàng chế độ có “Tất cả” (`/`) và “Xếp hạng”, rồi metric và kỳ.
    Khi nhóm metric/kỳ rời vùng nhìn, cùng header hiển thị “Xếp hạng · Đánh giá cao” hoặc
    “Xếp hạng · Đang lên · Tuần này/Tháng này”, bên cạnh link native “Tất cả” (`/`).
  - 320 × 320 CSS px và chữ 200% vẫn nhận biết được bảng ở giữa và cuối danh sách. Nhãn ngữ cảnh
    xuống dòng, link giữ target tối thiểu 48 CSS px. Khi cuộn, header chỉ giữ nội dung định hướng
    và giữ nút Tìm ở kích thước thường khi viewport đủ cao. Khối ngữ cảnh không đẩy hàng trong flow
    khi xuất hiện. Khi cuộn trở lại đầu lúc link có focus, giữ link đến khi focus rời đi.
  - Kiểm cùng dữ liệu ở đầu, giữa và hạng cuối, đo vùng header và hit test trên link lẫn hàng bên dưới.
    Ở 320 × 320/200%, phần nhìn thấy của header tối đa một phần ba chiều cao viewport. So với dải
    cuối bảng của #812, lựa chọn này cho phép đổi mode tại vị trí đang xem, với một vùng dính
    có giới hạn diện tích. Các ô metric và bộ chọn kỳ giữ vị trí trong flow.
  - Trên Xếp hạng ở màn dưới 760 CSS px, cao tối đa 360 CSS px và chữ 150%/200%, thanh điều hướng
    mobile đi theo flow sau nội dung. Nhãn và link gốc vẫn đầy đủ. Vùng đọc chỉ có ngữ cảnh Xếp hạng
    dính khi cuộn, để thao tác với hàng tác giả mà không bị hai thanh che.
- **Hướng trực quan R2 Xếp hạng (CHOICE-03 B, CHOICE-04, CHOICE-05 A):**
  - Đặt **Đang lên trước Đánh giá cao** trong DOM, thứ tự Tab và hiển thị ở cả Product Web lẫn Preview
    (không đổi mặc định URL `/?mode=ranking` -> Rating).
  - Hai ô metric dùng cùng kích thước/bo góc (`min-block-size: 60px`, `radius-lg` 20 px, gap `space-3` 12 px),
    nền tonal dịu hơn baseline và không viền tím nặng khi chọn/hover (giữ `:focus-visible` và `forced-colors`).
    Khi màn hình thấp (cao tối đa 720px) và nhóm hẹp (tối đa 23em), giữ hai ô cạnh nhau,
    cách nhau tối đa 8px. Căn giữa biểu tượng và nhãn trong mỗi ô, đệm dọc 8px và ngang 6px
    để chữ 200% ở 320px vẫn đủ chỗ cho hai dòng.
  - Căn mép trái nhãn “Tất cả” theo mép trái logo ở đầu hàng Khám phá (giữ target ≥ 48 px,
    không ảnh hưởng `.vk-profile-modes`).
  - Bộ chọn kỳ “Tuần này / Tháng này” (chỉ hiện ở Đang lên) dùng capsule tonal bo tròn liền mép (`radius-full`,
    nền `surface-container-high`, viền trong suốt, mục chọn dùng `primary` và chữ `on-primary`), kèm đúng một nút `TooltipIconButton`
    (`InfoOutline`, REP-05: “Điểm ghi nhận từ Thấm và Ưng trong kỳ đang xem, không phải mức tăng của Ấn hay phần trăm.”)
    ở mép phải hàng kỳ. Giữ vùng bấm tối thiểu 44px và `aria-current`. Trong chế độ màu bắt buộc,
    hiện viền nhóm và đường bao mục chọn. Không thêm nút trợ giúp trong nhóm hai ô metric.
  - Khi tải đầu hoặc đọc lại từ đầu, hiện [khung chờ danh sách](../../design-system/state-and-feedback.md#khung-chờ-danh-sách)
    hình `Ranked` ngay dưới nhóm điều khiển, rộng bằng bảng. Các trạng thái chưa có hàng khác căn giữa theo cả hai
    trục trong phần còn lại: thông báo rỗng, chưa đầy đủ, chưa mở hoặc lỗi, không có lề đoạn mặc định. Khi thiếu dữ liệu kỳ,
    dùng hình lịch và “Chưa đủ dữ liệu để xếp hạng tuần này” hoặc “Chưa đủ dữ liệu để xếp hạng tháng này”.
    Không hiện nút thử lại. Chỉ gợi ý kỳ khác ở Đang lên. Vòng nguyệt quế dành cho bảng rỗng đã tải thành công.
    Khi có lỗi tải tạm thời, đặt nút
    “Thử lại” dưới thông báo trên cùng trục giữa. Màn hình thấp cho phép cuộn tới trạng thái.
  - Khi đã có hàng, giữ danh sách tại chỗ. Vòng tải thêm 24px hoặc lỗi tải thêm kèm nút
    thử lại nằm giữa chân bảng. Cả ba bảng kết thúc ngay sau hàng cuối khi hết dữ liệu,
    kể cả bảng chỉ có một tác giả. Không hiện lời kết hay dành chỗ cho chân bảng. Tôn trọng cài đặt giảm chuyển động.
  - Bỏ dòng chữ hiển thị “Hạng · Tác giả” ở header bảng (giữ số thứ hạng từng hàng, nhãn `Hạng` ẩn, `dt` và cột
    căn phải `Ấn` / `Tăng trưởng`). Hàng tác giả nền tonal rất nhẹ gần nền trang (`min-block-size: 56px`,
    padding dọc `8px`, lề đầu `12px` và lề cuối `16px`, gap hàng `4px`, bo `12px`). Số hạng căn giữa
    cột `2.8ch`, với khoảng cách đến mép đầu hàng và đến avatar bằng nhau. Hai cột số dùng `5.5em`/`6.5em`.
  - Trong Đang lên, `Ấn` dùng vai trò phụ (`on-surface-variant`, weight thường) và `Tăng trưởng` nhấn bằng
    tone `success`, weight đậm, dấu `+`, không lặp icon `TrendingUp` ở từng hàng. Trong Đánh giá cao, `Ấn` giữ weight nhấn.
