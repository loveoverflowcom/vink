# Discovery theo chữ và thẻ — TAG-PR-06 (#100)

Baseline develop@bc926a8befd4c1ca2a19dece4bee9e782177ca22, 09/11/2026.
Scope UX-01/02, PUB-02/03. [LayoutSpec](tag-discovery-design.md) được xuất trước code.
Không triển khai auth, publish/moderation hoặc app native; không deploy.

## Search R5 #621

[LayoutSpec Search R5](search-design.md#delta-khám-phá-621) mô tả thanh tìm và recovery.
`ExploreModes` và mode hiệu lực cùng đọc một `FollowingAccess`, vì vậy SSR công khai và guest
ẩn Đang theo dõi. Từ #704, URL Following của người chưa đủ quyền hiện Tất cả công khai, không vào guard. [LayoutSpec R1](search-reputation-r1.md)
sở hữu scope Search và gate Xếp hạng. `PublicResults` giữ artwork và link khi chỉ đổi độ tươi,
chỉ cập nhật text của status. `DiscoverySearch` giữ X trong khi q đang áp dụng, kể cả khi buffer
đã sửa thành trống. UI System chỉ nhận một tín hiệu clear tùy chọn từ caller. Bàn viết và Preview
vẫn dùng hành vi mặc định.

Oracle picker của #603 kiểm cả link GET đơn thẻ và các phần tử `input`/`button` không được render.
`verify static repo` ở base nhận nhầm hai literal bên trong assertion là markup production.
Assertion tạo tên tag từ danh sách hai phần tử, vẫn kiểm đủ hai loại. Guard dùng chung giữ phạm vi.

## Bộ lọc Web #603 và #738

[LayoutSpec hiện hành](../../design-system/application-layout.md#4-khám-phá) thay picker nhiều thẻ
của #225/#260/#308/#404/#406. [Bộ lọc hai cấp](tag-discovery-design.md#738--lọc-thẻ-hai-cấp-reader-footer)
giữ Dạng bài và nhánh chủ đề độc lập. Chọn con thay cha trên URL, đổi Dạng bài giữ nhánh.
Mỗi lần chọn giữ từ khóa và bỏ cursor. Escape,
Back và Đóng trả focus về nút mở. Hàng chip lấy nhãn từ kết quả cùng query. Cache, API và URL
cũ vẫn giữ đủ tập AND. Catalog lỗi cho phép thử lại, catalog rỗng vẫn giữ lối gỡ thẻ đang áp dụng.
Trang thẻ xếp BackLink tới Khám phá, H1, SearchBar “Tìm trong thẻ” rồi kết quả. Ở trang đầu
của thẻ hợp lệ rỗng và q rỗng, người đọc có một lối lên Khám phá. Khi có q, xóa thẻ giữ q
và xóa q giữ thẻ. Alias, thẻ không tồn tại, thẻ ngừng dùng và trang phân trang rỗng dùng
recovery riêng của owner dữ liệu.

### Các phiên bản trước #603

**Action surfaces #225 r2 (16/11/2026):** [LayoutSpec](../../design-system/desk-and-discovery-actions.md)
ghi baseline lịch sử của launcher Tonal + FilterList, helper
“Khớp tất cả thẻ · Tối đa 4”, status “Trang này: N tác phẩm”. Giữ native GET/no-JS,
draft-vs-applied selection và Filled-khi-đổi/Tonal-khi-chưa-đổi của Apply đã có từ trước.

**Checkbox-chip #260:** recipe chỉ dành cho `.vk-discovery-option` dùng ba track đối xứng
cho mark/nhãn/end-slot, giữ nhãn đúng tâm và hình học ổn định khi chọn. Hai cột và native
Checkbox/GET được giữ; không đổi primitive Checkbox hay command FilterChip.
LayoutSpec và lựa chọn: [bản tại `97c59f88`](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/domains/discovery/filter-chip-design.md).

**Redesign r1 [#308](https://github.com/loveoverflowcom/vink/issues/308):** từ 760 CSS px, hàng công cụ ghim gồm Lọc thẻ, ô tìm và logo Vink. Trên điện thoại, kính lúp mở màn tìm toàn màn hình. Enter áp dụng từ khóa sau khi kết thúc composition. Xóa từ khóa giữ thẻ đang lọc. Khi quay về danh sách, focus trở về kính lúp và vị trí cuộn được phục hồi. Trước hydration, trang vẫn có form GET.
Danh sách một cột hiển thị tác giả, thẻ đầu tiên nếu có, nhan đề và trích đoạn từ revision đang công khai. Chỉ nhan đề và tên tác giả có đánh dấu từ khóa khớp. Trích đoạn giữ ngắt dòng thơ. Dialog
desktop và sheet mobile dùng cùng danh mục với `<details>` trước hydration. Một lượt đọc theo
scope URL, có thử lại khi lỗi. Danh mục rỗng ẩn nút và form lọc, các thẻ đang áp dụng vẫn gỡ được.
Đóng, Escape và Back bỏ lựa chọn thử. Áp dụng bật khi đã đổi lựa chọn, gửi GET giữ query và đưa
focus về vùng kết quả. Placeholder rỗng căn theo toàn vùng kết quả dưới hàng công cụ.

**Empty artwork #258:** [LayoutSpec R1](../../design-system/empty-state-artwork.md),
[asset/pipeline owner](../../../apps/vink-web/assets/empty/README.md). Composition app-owned
`ui::empty_state::EmptyState` dùng WebP đã pin; bỏ heading “Kết quả” và count 0 hiển thị,
đổi thành đúng một câu result status ở empty. Count của nonempty vẫn là số trang.
`community-stream` giữ tên vùng và focus-visible; unknown/retired tag và empty cursor page
không bị gọi là corpus rỗng. Desk #259 dùng cùng API/CSS/asset; chưa adopt trong #258.

**Quay lại từ Reader #236:** [LayoutSpec](return-position-design.md). Router ghi fragment vào đúng entry
để Back, Forward và mở lại cùng tác phẩm đồng bộ URL. Kết quả đã settle phục hồi hàng hoặc
landmark; list refresh không lấy lại focus. Chạy `verify web --scenario return-position --release`
để kiểm keyboard và 50 vòng. Không dùng view giữ lại hoặc snapshot offset.

## HOW / WHY / TEACH

Native GET ghi q, các tag lặp và cursor opaque vào URL. App giữ riêng buffer đang gõ và URL
đã áp dụng. Chọn thẻ điều hướng ngay tới URL của bộ lọc mới. Trang dùng TagChip, SearchBar và Dialog. Thẻ tác phẩm lấy nhan đề làm tên truy cập của liên kết. Từ [#293](https://github.com/loveoverflowcom/vink/issues/293), thẻ có hai đích ngang cấp, không lồng nhau: liên kết nhan đề phủ cả thẻ để mở Reader, và bút danh có Handle do App cấp mở `/@handle`. DOM đặt heading trước dòng tác giả nên Tab đi nhan đề → bút danh, còn CSS hiển thị dòng tác giả phía trên như r1. Bút danh chưa đối chiếu trong cache hiện nhãn trung tính, không có link. Catalog gọi public read no-store.

SSR gọi PublicReadsAdapter → Vink::discover_works/catalog_tags trong tiến trình, cùng DTO API,
không HTTP tới chính mình hoặc Identity. Trình duyệt gọi /api/v1/works; READ-02 cache key mang
đủ q/tag/cursor qua API v1. Mỗi URL có scope và resource riêng trước khi I/O bắt đầu; thay URL thay ngay scope đang chờ.
Controls có DOM ổn định ngoài các vùng async; chỉ header/chips/kết quả thay khi dữ liệu về. Chữ đang gõ, focus và caret giữ nguyên. Response A không chặn hoặc đổi nhãn/kết quả B. Lỗi refresh cùng scope giữ
last-success có cảnh báo. 404 publication gỡ card khỏi mọi search đang giữ, kể cả unobserved,
và fence các ticket cũ để chúng không hồi sinh card đó.

Ví dụ: tìm mưa → chọn Thơ (URL có q và một tag) → Trang tiếp → mở tác phẩm →
Về Khám phá. Link về mang đủ q, tag, cursor và neo hàng. Nếu từ trang thẻ, from_tag chỉ mang
slug để app xây `/tags/:tagId/:slug` (cũ `/the/:slug` → 301); không có URL return tùy ý. Back/Forward/reload dùng cùng URL.
Khi hàng không còn, landmark kết quả có tên là focus fallback (#258). Đổi q hoặc thẻ bỏ cursor.

Thẻ hiển thị trên card/reader là thẻ active của public snapshot từ provider. `/tags/:tagId/:slug` lấy
nhãn/mô tả/trạng thái từ resolution cùng response discovery, không tự đoán từ slug.
Alias/former name redirect tới slug canonical server cung cấp; thẻ unknown có SSR 404,
retired có lời giải thích và link kế nhiệm chỉ khi server cung cấp. Không dựng tổng số giả;
dòng trạng thái chỉ đếm tác phẩm trên trang.

## Owner và kiểm chứng

- [URL/query](../../../apps/vink-web/src/discovery.rs): serialization once, safe local return, reset cursor.
- [Page glue](../../../apps/vink-web/src/pages/discovery.rs),
  [bộ lọc thẻ](../../../apps/vink-web/src/pages/discovery/filters.rs),
  [kết quả](../../../apps/vink-web/src/pages/discovery/results.rs) và
  [phân trang](../../../apps/vink-web/src/pages/discovery/paging.rs) xử lý liên kết GET, trạng thái chờ, lỗi và focus.
- [SSR adapter](../../../services/vink-app/src/http/ssr.rs): public use cases trong tiến trình.
- [Cache](../../../apps/vink-web/src/public_reads.rs), [store](../../../apps/vink-web/src/freshness.rs):
  scoped snapshots và authority-removal fence.
- [Browser](../../../apps/vink-web/e2e/discovery-smoke.mjs) và fixture
  [SQL publications](../../../apps/vink-web/e2e/fixtures/discovery-publications.sql):
  dữ liệu công khai tổng hợp có nhãn trong database tạm của verify web, không chứng minh author publish.

Pure tests kiểm URL/keys và response đang bay sau removal. Browser main giữ regression editor,
discussion, privacy và READ-02; discoveryReading kiểm GET/no-JS, chọn và thay thẻ, Escape/focus, matrix
320/390/834/1024/1200/1440 sáng/tối chữ100/200, tag detail và cursor lỗi. Phase discovery-corpus
dùng 14 publication tổng hợp để kiểm tìm ngoài trang đầu, hai thẻ AND, trang kế, reader return,
reload và race A/B bằng transport interception có nhãn.

## Evidence của lượt triển khai

| Kiểm tra local | Source đã kiểm | Kết quả và phạm vi |
| --- | --- | --- |
| `cargo xtask verify quick` | `de0696a` | PASS 9 bước: tokens, manifest, fmt, SSR/hydrate/preview clippy, doctest, unit/contracts và repo guards |
| `cargo xtask verify web` | `bfd055f` | PASS đủ 9 bước, PostgreSQL thật và Chrome: SSR/privacy/READ-02, editor/save/conflict/leave/restart/export, draft tags, discovery corpus và endorsement |
| `cargo xtask ui-preview leptos verify` | cây nguồn đã chốt ở `de0696a` | PASS 5 bước, 784 capture, mọi scenario 320/390/834/1024/1440 × text100/200, không lỗi console |
| `public-search` + `discovery-corpus` | `de0696a` | PASS browser thật sau sửa Unicode/heading: matrix 320/390/834/1024/1200/1440 × light/dark × text100/200; GET/no-JS, alias 308, unknown 404, cursor 422, avatar32/44; 14 publication fixture, AND/pagination, reader return, race A/B và focus/caret |
| `cargo xtask build` | `de0696a` | PASS binary và browser bundle |

Không chạy lại toàn bộ `verify web` sau `bfd055f`; hai phase discovery liên quan đã chạy lại
trên `de0696a`, cùng quick/build và preview. Sửa cuối gồm chuẩn hóa NFC/lowercase của URL thẻ,
heading chữ lớn và assertion tương ứng; không đổi persistence/domain/editor.
Ảnh desktop trang thẻ, mobile tối chữ200 và byline preview đã mở kiểm tra trực tiếp.
Log và ảnh của lượt này được giữ ngoài repo trong `evidence/vink-100` của work chat;
`REPORT.md` phân biệt bản đầy đủ trước sửa cuối với ảnh cuối đã chọn. Gallery preview thô đã
được dọn sau khi giữ log/metadata và 3 ảnh chọn lọc; không coi 784 capture là 784 ảnh đã mở.
Máy: macOS arm64, Rust 1.99.1, Node 22.15.0, PostgreSQL 17.11 tạm trên loopback.
Build giảm dung lượng: CARGO_INCREMENTAL=0, CARGO_PROFILE_DEV_DEBUG=0,
CARGO_PROFILE_TEST_DEBUG=0. GitHub CI không đọc/chờ.

OS IME thật, screen reader, thiết bị/virtual keyboard thật và Android/iOS/native service integration: NOT_RUN.
Các lane riêng `verify postgres|discussion|expressions|kani`: NOT_RUN trong lượt UI này;
không thay storage/domain/model. IME trong browser là event simulation, không phải phiên gõ hệ điều hành. Enter khi đang tổ hợp ở ô tìm
do `SearchField` dùng chung giữ (form không còn bản sao riêng); kiểm bằng phím tin cậy sau
`Input.imeSetComposition`, và đã chứng minh đối chứng âm (tắt guard dùng chung thì kiểm tra thất bại).
Catalog rename/retire trực tiếp khi đang mở trang chưa có phiên browser riêng.
Fixture SQL publication không chứng minh auth hoặc quy trình xuất bản production.

## Loading và phục hồi (#624)

Trong Tất cả, `WorkResults` sở hữu Suspense của public list. Trong Đang theo dõi, chỉ `ActiveFeed` có scope thành viên đã xác nhận mới đọc private feed. Ảnh c058 là Dark, thành viên, `/?mode=following`, có mô phỏng `feed-loading`. Ảnh c053 là Light, khách, `/?cursor=khong-hop-le`, manifest ghi `simulation: null`. Cả hai ở 390 × 844, chữ 100%, bật reduced motion, trên `91191186c1ac5ec6f4032dc0292af025eb2c0458`. [Manifest](https://drive.google.com/file/d/1aSRfwKgtDpwg8leGGswwpEBOT0_O6H7J/view).

**LayoutSpec.** Shell → tab → vùng kết quả. Lần đầu vùng trống dùng [khung chờ danh sách](../../design-system/state-and-feedback.md#khung-chờ-danh-sách) ở đúng chỗ hàng đầu tiên, chung cho Tất cả, Đang theo dõi và Xếp hạng. Refresh giữ cây hàng và thêm EdgeProgress ở mép vùng. Append giữ nút và các hàng đã đọc. Recovery dùng bố cục chung của `EmptyState` với glyph Error, heading H2, một alert và liên kết native ở ngoài alert. Cursor hết hạn đưa về đầu cùng điều kiện. Chỉ thêm CTA thứ hai nếu có thể xóa tìm kiếm hoặc bộ lọc để tới một đích khác.

| Vùng và caller Product Web | Loại pending | Áp dụng |
| --- | --- | --- |
| Tất cả, trang thẻ · `pages/discovery/{results,filters}.rs` | Initial, retained refresh, catalog trong sheet | FIX · PendingRead + RefreshProgress. Catalog đóng giữ thông báo phi thị giác. Phân trang công khai qua GET. |
| Đang theo dõi · `discovery/feed{,/browser}.rs` | Kiểm phiên, initial, refresh, append | FIX · PendingRead cho hai read độc lập, EdgeProgress khi refresh. ALREADY_CORRECT · nút tải thêm dùng ActionState, ReadOwner kiểm ticket và PageChain kiểm cursor. |
| Tác giả · `pages/author_discovery.rs` | Tìm, đề xuất, tải thêm | FIX · PendingRead theo vùng. Liên kết GET tải thêm giữ đích SSR, owner chặn request trùng. Danh sách phẳng theo #622. |
| Hồ sơ, quan hệ · `pages/handle.rs`, `profile{,/browser}.rs`, `follow.rs` | Đọc công khai, đọc hồ sơ của mình, danh sách quan hệ | FIX · chỉ báo tại fallback, số đếm quan hệ, lần đọc trạng thái Follow và địa chỉ tác giả. ALREADY_CORRECT · action Follow và retry giữ trạng thái do caller cấp. |
| Đã lưu · `pages/saved_profile/browser/list.rs` | Initial, append, xác minh kết quả từng hàng | FIX · skeleton cũ dùng gate UIS-03 thay hai timeout, nút bỏ lưu giữ vị trí khi hiện MicroArc. ALREADY_CORRECT · ActionState cho tải thêm và đối chiếu. |
| Thông báo · `notifications/{inbox,destinations}.rs` | Initial trang/popover/chi tiết, mark, append | ALREADY_CORRECT · skeleton theo hàng, một status, action pending và ReadFailure của #603. |
| Reader, nhận xét · `pages/{mod,discussion}.rs` | Initial Reader, đọc thảo luận/overlay của mình, tải phản hồi | FIX · PendingRead tại fallback chữ; ALREADY_CORRECT · skeleton nhận xét có gate, nút phản hồi giữ pending. |
| Bàn viết, Editor · `pages/{desk,desk_review,work_info}.rs` | Lần đầu, đổi tab hoặc bộ lọc, mở editor/outline/thẻ/review, reconcile, tải thêm | FIX · vùng chờ cục bộ, khung chờ danh sách khi phạm vi mới chưa có hàng, EdgeProgress khi làm mới hàng đang có và nhãn nút ổn định. ALREADY_CORRECT · giữ skeleton danh sách, save slot theo ACK, conflict, phiên và bảo toàn chữ. |
| Tài khoản · `account/forms{,/email}.rs` | Kiểm cách đăng nhập, mở tùy chọn, gửi biểu mẫu | FIX · chỉ báo cho read. ALREADY_CORRECT · form pending, throttle, outcome không chắc và đối chiếu có copy riêng. |
| Thấm, Ưng, Lưu, Follow · adapters Reader/Profile | Mutation pending | ALREADY_CORRECT · Toggle/Button giữ slot và nhãn, controller giữ identity, receipt và quyền. |
| Kiểm duyệt đang chờ, autosave, công khai, privacy | Trạng thái nghiệp vụ và xác nhận ghi | EXCLUDED · giữ thông điệp bền vững, xử lý lỗi và quyền của caller. Auth icon theo #625. |

Recovery 422 xóa q vẫn giữ tag và trang thẻ; xóa tag vẫn giữ q. Khi lỗi thuộc cursor, URL mới chỉ bỏ cursor. 404 và 503 có trạng thái riêng; retry do caller cấp. Kiểm các đường native với SSR, sau đó chạy browser `discovery` và hành trình member Following trong `password`. Motion cần đo computed style khi đang giữ đúng request.

Trong kết quả tác giả, khách hoặc người chưa lập bút danh có liên kết **Theo dõi** riêng bên cạnh hồ sơ khi phiên đã được xác nhận. Bấm liên kết mở Auth với đích trở về là hồ sơ công khai của tác giả. Back trở về truy vấn. Chỉ phiên có bút danh mới đọc trạng thái quan hệ và có thể gửi lệnh theo dõi.
