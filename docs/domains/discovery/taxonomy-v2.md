# Phân loại V2 — cây chủ đề và nguồn AI/Admin theo revision

**Ngày:** 01/12/2026. **Nguồn:** [Epic #734](https://github.com/loveoverflowcom/vink/issues/734), Decision
Register Q01–Q25 và các trường hợp biên của Epic; lát [#735](https://github.com/loveoverflowcom/vink/issues/735)
(PR 01/06). Baseline `origin/develop@5b184c88bfc94767677b769e398d7b89032928da`. Yêu cầu có ID ở
[README miền](README.md#tag-fr-11), luật V1 vẫn ở [quyết định TAG-PR-01](taxonomy.md), requirement →
hàm → test ở [registry](taxonomy-core.md#v2-735).

Độc giả tìm được một bài qua chủ đề chi tiết ngay cả khi tác giả chỉ chọn một chủ đề rộng. Tác giả
chọn **Ký ức**. Admin gắn **Tình mẹ** thuộc **Gia đình** trên đúng revision đang công khai.
Lọc **Gia đình** trả bài đúng một lần, lọc **Ký ức** vẫn trả bài, Bàn viết vẫn chỉ ghi **Ký ức**. Tác
giả gửi bài được khi bỏ trống thẻ hoặc khi dịch vụ phân loại ngừng. Kết quả worker mock/manual
nằm trong shadow của Playground. Phép chiếu AI công khai đang OFF. Catalog của ví dụ chỉ dùng
để minh họa.

## 1. Trạng thái theo bốn chiều

| Chiều | Trạng thái tại lát này |
| --- | --- |
| Hướng sản phẩm | Epic #734 là căn cứ giao việc: Q01–Q15 từ baseline người dùng đồng thuận, Q16–Q25 chốt theo ủy nhiệm ngày 01/12/2026. Registry: `USER-11@r2` **PENDING**; `USER-11@r1` (D-17, hashtag) vẫn là current `PRODUCT_CONFIRMED` cho tới signoff đúng revision/SHA-256 |
| Kiến trúc | `D-15@r2` **PENDING**; `D-15@r1` vẫn là current `DESIGN_PROPOSED`. Disposition `O-13@r2` và `PRODUCT-DECISIONS-20261110-CHOICE-04@r2` **PENDING**; r1 vẫn là current (`OPEN`, `DESIGN_PROPOSED`) |
| Triển khai | **Sáu lát (#735–#740) đã tích hợp trên `develop` (`REAL_AI=NOT_RUN`, `PUBLIC_AI_PROJECTION=OFF`).** `core` (#735): [`tree`](../../../services/vink-app/src/domain/taxonomy/tree.rs), [`enrichment`](../../../services/vink-app/src/domain/taxonomy/enrichment.rs), luật chủ đề gốc trong [`assignment`](../../../services/vink-app/src/domain/taxonomy/assignment.rs). #736: schema PostgreSQL, catalog có giới hạn, CLI quản trị cây và ghi đè theo revision ([catalog V2](taxonomy-v2-catalog.md)). #737: lọc cha/con và `child_tags` theo revision đang phục vụ ([khám phá V2](taxonomy-v2-discovery.md)). #738: sheet hai cấp, deep link con và footer Reader trên Web ([LayoutSpec](tag-discovery-design.md#738--lọc-thẻ-hai-cấp-reader-footer)). #739: nền worker mock/manual và [Playground nội bộ](taxonomy-playground.md). #740 / [#790](https://github.com/loveoverflowcom/vink/pull/790): tối ưu đọc sheet, bổ sung restore oracle và tích hợp qualification. Luna thật chờ qualification riêng. |
| Bằng chứng | [Core và bảng sự thật](taxonomy-core.md#v2-735), [PostgreSQL và CLI](taxonomy-v2-catalog.md#9-bằng-chứng-phiên), [Search HTTP và số đo SQL](taxonomy-v2-discovery.md#6-ac--bằng-chứng), [Web](tag-discovery-design.md#số-đo-ac-05) và [worker mock/manual](taxonomy-playground.md#nghiệm-thu). [#790](https://github.com/loveoverflowcom/vink/pull/790) ghi kết quả trên cây tích hợp theo từng AC; các gate còn mở riêng: duyệt design r1 và kiểm IME/screen reader hệ điều hành (#738), p95 production, signoff bốn proposal r2 và Luna thật (`REAL_AI=NOT_RUN`). |

Hai hướng không cùng là đích triển khai: mọi tài liệu hiện hành chỉ dẫn hướng V2; HTG-01..06 và
[đặc tả hashtag](hashtags.md) là lịch sử có đích thay. Merge PR không phải signoff. Khi chủ sản phẩm
ký `USER-11@r2`, `D-15@r2`, `O-13@r2` và `CHOICE-04@r2` theo [quy trình](../../decisions/README.md#ghi-signoff-của-chủ-sản-phẩm),
`cargo xtask decision refs` sẽ báo các marker `active` r1 trong [hashtags.md](hashtags.md) và
[taxonomy.md](taxonomy.md) cần chuyển; chỉ lúc đó mới đổi marker.

```bash
cargo xtask decision query USER-11 --history
cargo xtask decision diff USER-11@r1 USER-11@r2
cargo xtask decision diff D-15@r1 D-15@r2
```

## 2. Thuật ngữ

| Thuật ngữ | Nghĩa | Type |
| --- | --- | --- |
| Chủ đề gốc | Chủ đề không có cha; tác giả chọn tối đa ba | `TagLevel::Root` |
| Chủ đề con | Chủ đề có đúng một cha là gốc canonical; chỉ AI và Admin gắn | `TagLevel::Child`, `TagFacts.parent` |
| Cha suy ra | Gốc đang hoạt động của một con hiệu lực; chỉ phục vụ khám phá | `Classification::parents` |
| Nguồn tác giả | Dạng bài và gốc trong snapshot metadata đang bind | `WorkTags`, `MetadataSnapshot` |
| Tập AI | Kết quả AI hợp lệ gần nhất của một revision, 0–5 con | `RevisionClassification::ai` |
| Ghi đè Admin | Thêm hoặc loại một con trên một revision | `Override`, `OverrideKind::{Add, Exclude, Clear}` |
| Nhóm canonical | Mọi ID phân giải về cùng một danh tính sau merge | `CatalogTree::resolve` |
| Generation | Thế hệ job AI đang được phép ghi; mỗi generation ghi một lần | `EnrichmentGeneration` |
| Version ghi đè | CAS của ghi đè Admin, độc lập với generation | `OverrideVersion` |
| Merged | Danh tính đã gộp: phân giải theo đích, vẫn giữ slug, snapshot, audit | `TagState::Merged` |

## 3. Luật của core

**Cây (TAG-FR-11, TAG-INV-10).** Dạng bài phẳng. Chủ đề là gốc hoặc con của đúng một gốc. Khi nạp,
`CatalogTree::restore` từ chối: dạng bài có cha, dạng bài làm cha, tự trỏ, cha không tồn tại, cha là
con (cấp ba), hai chủ đề trỏ nhau, một con hai cha, con đang hoạt động dưới gốc đã ngừng dùng, gốc
đã gộp còn con, merge sai hình dạng, vòng merge và kế nhiệm khác facet. `TreeChange::Add` chỉ thêm
con dưới gốc đang hoạt động. Không có thao tác chuyển cha. Nâng cấp V1 (`TreeNode::lift`) giữ dạng
bài và biến mọi chủ đề thành gốc. Slug của mọi cấp dùng chung namespace của catalog V1.

**Vòng đời (TAG-FR-06, TAG-FR-12).** `Active`, `Retired { successor }`, `Merged { into }`. Merge chỉ
nhận nguồn và đích đang hoạt động, cùng facet và cùng cấp; hai con phải cùng cha; gốc nguồn có bất
kỳ hàng con nào (kể cả đã ngừng dùng hay đã gộp) bị chặn; đích gốc có con vẫn nhận một gốc trống.
`resolve` đi theo chuỗi merge về một đích; ngừng dùng đích làm mọi đường cũ trả `Retired`. Retire chặn
khi còn con đang hoạt động và không bao giờ phân giải sang kế nhiệm.

**Tác giả (TAG-FR-02, TAG-INV-03).** `decide_tag_change` nhận 0–1 dạng bài và 0–3 gốc, giữ thứ tự,
từ chối con bằng `TagRefusal::ChildTheme`. Thứ tự kiểm từng thẻ: không có trong catalog → sai facet →
là con → đã ngừng dùng. Validation gửi duyệt giữ nguyên; `#` trong nội dung Default/Markdown là chữ.

**AI (TAG-FR-13).** `decide_ai_result`: khác revision → `InvalidFacts`; generation khác generation
đang mở hoặc generation đó đã ghi → `Stale`; timeout, lỗi provider, phản hồi sai → `Kept`; quá 10 ID
thô → `Kept(TooManyRefs)`; mỗi ID phải phân giải về một con đang hoạt động, nếu không cả phản hồi bị
coi là sai; khử trùng sau canonical; quá năm con → `Kept(TooManyChildren)`; còn lại thay trọn tập AI.
Kết quả rỗng hợp lệ xóa tập AI. Rerun mở generation kế và giữ tập AI cùng mọi ghi đè.

**Admin (TAG-FR-13).** `decide_override`: quyền phân loại → revision → version → ID phải là con
(gốc, dạng bài, ID lạ bị từ chối) → không thêm mới con đã ngừng dùng. Lệnh quyết định cả nhóm
canonical của ID: mọi ghi đè cũ trong nhóm được thay bằng một ghi đè mới, hoặc bị gỡ với `clear`.
Admin không bị trần năm. Mọi lệnh được chấp nhận tăng version, kể cả lệnh trùng trạng thái.

**Chiếu (TAG-FR-14, TAG-FR-15).** `classify` trả dạng bài và gốc của tác giả (canonical, thứ tự tác
giả, ẩn thẻ đã ngừng dùng), con hiệu lực = canonical(AI ∪ thêm) − canonical(loại) chỉ gồm con đang
hoạt động, và cha suy ra. Loại thắng khi merge làm thêm và loại đụng cùng đích. `AiVisibility::Withheld`
rút phần AI và giữ phần tác giả, Admin. `matches(filter)` là ngữ nghĩa Q12 cho SQL của #737.
`Classification` không mang nguồn, nên độc giả không thể thấy badge nguồn từ phép chiếu này.

**Cô lập (TAG-FR-08, TAG-FR-09, TAG-INV-09).** Không hàm nào của lát nhận hay trả `WorkTags` để ghi,
`MetadataVersion`, `MetadataDigest`, `ContentHash` hay publication pointer. Mọi quyết định nhận
`RevisionId` và từ chối facts của revision khác; revision mới bắt đầu bằng `RevisionClassification::new`.

## 4. Truy vết Q01–Q25

Cột “Kiểm ở PR 01” ghi test thuần trong `domain::taxonomy::{tree_tests, enrichment_tests}`
(`t::`, `e::`), test V1 (`d::`) hoặc `a::` (`application::taxonomy_tests`). “—” nghĩa là lát này
không có hàm cho quyết định đó.

| Q | Quyết định | Owner | Kiểm ở PR 01 | Lát còn lại |
| --- | --- | --- | --- | --- |
| Q01 | Catalog chung thay hashtag; `#` là chữ | `USER-11@r2`; HTG-01..06 → lịch sử | `t::submission_rules_still_accept_hash_characters…`, `e::classification_never_moves…` | #738 không thêm hashtag |
| Q02 | Dạng bài độc lập; chủ đề tối đa hai cấp | TAG-FR-11 | `t::restore_refuses_every_unlawful_placement`, `t::children_are_added_only_under_an_active_root` | #736 schema |
| Q03 | Một cha gốc canonical; cấm nhiều cha, cấp ba, tự trỏ, vòng | TAG-FR-11, TAG-INV-10 | `t::restore_refuses…` (đủ các ca) | #736 ràng buộc SQL |
| Q04 | Chỉ quyền catalog mới quản trị mục chuẩn; CLI có audit | TAG-FR-01, TAG-INV-08 | `d::catalog_authority_version…first`; `e::admin_add…` (`NotAuthorized`) | #736 quyền, CLI, audit |
| Q05 | Tác giả 0–1 dạng bài, 0–3 gốc; gửi duyệt giữ validation | TAG-FR-02, TAG-INV-03 | `t::authors_choose_root_themes_only…`, `t::submission_rules…` | #738 Bàn viết |
| Q06 | AI 0–5 con, phân biệt sau canonical, thay trọn tập | TAG-FR-13 | `e::ai_success_replaces_the_whole_set…` | #739 |
| Q07 | AI chọn con của gốc tác giả chưa chọn; giữ lựa chọn tác giả | TAG-FR-13, TAG-UC-11 | `e::ai_may_pick_a_child_of_a_root…` | #739 |
| Q08 | AI chỉ chọn ID được phép; tạo mục là quản trị | TAG-FR-13, TAG-FR-01 | `e::failures_invalid_answers…` (`NotAllowed`) | #739 catalog gửi provider |
| Q09 | Admin thêm/loại/bỏ ghi đè một con trên đúng revision | TAG-FR-13, TAG-UC-12 | `e::admin_add_exclude_and_clear…` | #736 CLI, audit |
| Q10 | Generation cho job; version riêng cho Admin; rerun không đè Admin | `D-15@r2`, TAG-INV-09 | `e::failures…` (`Stale`, ghi một lần), `e::admin_add…` (exclude qua rerun) | #736 lưu trữ, #739 worker |
| Q11 | Lỗi phân loại không đổi moderation/xuất bản | TAG-FR-09 | `e::failures…` (`Kept`; không type xuất bản nào trong chữ ký) | #739 tách khỏi transaction moderation |
| Q12 | Lọc cha = trực tiếp ∪ qua con; một lần; lọc con chỉ con | TAG-FR-14 | `e::ai_may_pick…`, `e::projection_matches_the_set_rule_exhaustively` | #737 SQL |
| Q13 | Không đổi nội dung, hash, RevisionId, metadata tác giả, pointer, Thấm, Reputation | TAG-FR-08/09, TAG-INV-09 | `e::classification_never_moves…` (Default + Markdown) | #737/#740 đọc thật |
| Q14 | Chỉ lượt công khai mới hoặc revision operator yêu cầu | TAG-FR-13 | — | #739 |
| Q15 | App, worker, PostgreSQL, API, Leptos hiện có; một catalog | `D-15@r2` | Cấu trúc: không crate/service mới | Mọi lát |
| Q16 | Tác giả chỉ chọn gốc, ở API và Bàn viết | TAG-FR-02 | `t::authors_choose…` (`ChildTheme`), `a::refusals_stay_distinct…` (ánh xạ) | #738 trình chọn |
| Q17 | Trần năm chỉ cho AI; Admin thêm thẻ thứ sáu | TAG-FR-13 | `e::admin_add…` (sáu con) | #736/#737 danh sách có giới hạn |
| Q18 | Loại có hiệu lực qua rerun; `clear` về AI | TAG-FR-13 | `e::admin_add…`, `e::truth_table…` | #736 |
| Q19 | Revision mới có tập riêng; R1 giữ của R1 | TAG-FR-13, TAG-INV-09 | `e::a_new_revision_starts_empty…` | #737 đọc theo binding |
| Q20 | Đổi tên giữ ID, slug cũ, alias | TAG-FR-05 | `t::catalog_children_share_the_slug_namespace…`, `d::renaming_keeps_identity…` | #737 URL |
| Q21 | Merge hợp nhất phân giải, giữ truy vết | TAG-FR-12 | `t::merges_need…`, `t::merge_chains…`, `e::a_merge_collision…` | #736 CLI, #737 cursor |
| Q22 | Retire chặn gắn mới, ẩn công khai, successor là gợi ý | TAG-FR-06 | `t::retire_is_blocked…`, `e::retiring_or_merging_an_attached_child…` | #736/#737 |
| Q23 | Lọc tập đủ quyền trước sắp xếp/phân trang; giữ thứ tự | TAG-FR-14 | — | #737 |
| Q24 | Nhãn canonical, không badge nguồn | TAG-FR-15 | Cấu trúc: `Classification` không có trường nguồn | #737/#738 |
| Q25 | Hoãn AI gợi ý mục mới và hàng chờ | TAG-FR-01 | — (core không có đường đề xuất) | Ngoài phạm vi |

## 5. Disposition HTG-01..06

ID và phát biểu gốc được giữ trong [TOML](domain-specification.toml) để link `#htg-0N` vẫn dùng được;
README hiện dòng “Lịch sử từ 01/12/2026” trước phát biểu.

| ID | Disposition | Đích thay |
| --- | --- | --- |
| HTG-01 | Mất mục tiêu parser, liên kết hashtag và `hashtag=` | [TAG-FR-14](README.md#tag-fr-14) |
| HTG-02 | Mất mục tiêu: không còn hệ thứ hai cạnh catalog | [TAG-FR-01](README.md#tag-fr-01) |
| HTG-03 | Nghĩa Unicode chuyển cho mọi cấp, mọi nguồn | [TAG-FR-03](README.md#tag-fr-03) |
| HTG-04 | Quyền đọc và nguồn theo revision | [TAG-FR-14](README.md#tag-fr-14), [TAG-INV-09](README.md#tag-inv-09) |
| HTG-05 | Đồng bộ khi đổi quyền, xóa, revision mới | [TAG-FR-14](README.md#tag-fr-14), [TAG-INV-09](README.md#tag-inv-09) |
| HTG-06 | Mất mục tiêu UI/search hashtag và trần 10 (`O-13@r2`) | [TAG-FR-13](README.md#tag-fr-13), [TAG-FR-14](README.md#tag-fr-14) |

## 6. Rà soát tham chiếu

Chuỗi đã rà trên toàn checkout: `D-17`, `USER-11`, `CHOICE-04`, `O-13`, `HTG-`, `hashtag`. “Đã sửa”
là nguồn đọc hiện hành nay chỉ dẫn V2; “lịch sử” giữ nguyên bytes hoặc câu chữ kèm ngữ cảnh.

| Nơi | Phân loại | Xử lý |
| --- | --- | --- |
| [TOML discovery](domain-specification.toml), [README sinh](README.md) | Hiện hành | UX-02, TAG-FR/UC/INV cập nhật; TAG-FR-11..15, TAG-UC-11..13, TAG-INV-09/10 mới; HTG-01..06 có `replaced` |
| [hashtags.md](hashtags.md) | Lịch sử | Đặc tả D-17 giữ nguyên dưới banner; marker `active` r1 làm điểm kiểm khi signoff |
| [taxonomy.md](taxonomy.md), [taxonomy-core.md](taxonomy-core.md) | Hiện hành | Ghi chú 10/11 thành lịch sử; registry thêm mục V2 |
| [PRD §13/§14/§14.5](../../product/requirements.md#13-phân-loại-tác-phẩm-tag), [vision](../../product/vision.md) | Hiện hành | Ngữ cảnh V2; tiêu đề §14.5 giữ nguyên để anchor cũ dùng được |
| [DecisionDelta](../../product/product-decision-history.md), bundle `decision-delta-20261110.toml` | Lịch sử | Không sửa; SHA-256 bundle không đổi |
| [Kho quyết định](../../decisions/README.md), [registry-coverage](../../decisions/registry-coverage.md), [product-decision-coverage](../../decisions/product-decision-coverage.md), [sổ D/ADR](../../architecture/decision-log.md) | Hiện hành | Current/head và disposition |
| [Bản đồ tài liệu](../../README.md), [feature map](../../engineering/feature-map.md), [engineering](../../engineering/README.md), [technology stack](../../architecture/technology-stack.md) | Hiện hành / lịch sử | Liên kết V2; ghi chú 10/11 của stack giữ làm lịch sử kèm câu thay |
| [Publication TOML](../publication/domain-specification.toml) PUB-04, PUB-07; [author-authority](../publication/author-authority.md); [publication-moderation](../moderation/publication-moderation.md) | Hiện hành | “hashtag” trong danh sách phân phối đổi thành lọc chủ đề; nghĩa xóa/ẩn không đổi |
| [`tombstone.qnt`](../../../services/vink-app/behavior/publication/tombstone.qnt) dòng 20 | Comment lịch sử | Giữ: liệt kê listing của 10/11, không ảnh hưởng model |
| READ-01/02 (`READ-0N-CHOICE-04`), LVE, discussion, notifications, social graph, work views, Tailwind | Khác ID | `CHOICE-04` của lát khác; không liên quan |
| Skill [vink-shape](../../../.agents/skills/vink-shape/references/domain-lenses.md), [vink-ui-design](../../../.agents/skills/vink-ui-design/SKILL.md) | Hiện hành | Hướng dẫn tra V2 thay hashtag |
| `xtask/src/decision/{legacy,decision_log,tests}.rs`, [bảng đường dẫn cũ](../../references/documentation-paths.md) | Mã nhập lịch sử | Giữ để migrate/dry-run tái tạo đúng bundle |

## 7. Bất biến giao cho các lát sau

| Bất biến | Lát | Ranh giới bằng chứng |
| --- | --- | --- |
| Cột cha, trạng thái merged, nâng cấp V1 giữ ID/slug/slot/digest/URL; ràng buộc SQL cho cây, merge, retire; CAS và ghi đè Admin từng revision; audit | #736 ([đã triển khai](taxonomy-v2-catalog.md)) | PostgreSQL, CLI |
| Lọc cha/con/`q`/nhiều tag AND, mỗi work một lần, keyset `published_at DESC, work_id ASC`, `422 cursor` khi tập canonical đổi, quyền đọc từng trang, ETag/cache READ-01/02 | #737 ([đã triển khai](taxonomy-v2-discovery.md)) | PostgreSQL, HTTP, đo SQL |
| Sheet/chip cha–con, footer Reader ≤ 3 chip con, deep link, trình chọn chỉ dạng bài/gốc, mã lỗi riêng cho chủ đề con | #738 ([đã triển khai](tag-discovery-design.md#738--lọc-thẻ-hai-cấp-reader-footer)) | Browser, SSR/hydrate; design r1 và IME/screen reader hệ điều hành theo dõi riêng |
| Worker và provider, epoch khi công khai lại cùng R1, kiểm pointer/quyền/generation/catalog trước gửi và trước ghi, kill switch | [#739 · Playground](taxonomy-playground.md) (đã triển khai trên scratch) | Worker mock/manual, PostgreSQL, Chrome; gate Luna thật PENDING (`REAL_AI=NOT_RUN`, `PUBLIC_AI_PROJECTION=OFF`) |
| E2E, rollback/restore, hiệu năng và SSOT cuối | [#740](https://github.com/loveoverflowcom/vink/issues/740) / [#790](https://github.com/loveoverflowcom/vink/pull/790) | Toàn hệ deterministic đã nghiệm thu; gate Luna thật, signoff r2, IME/screen reader hệ điều hành và p95 production là gate riêng |

## 8. Lựa chọn của lát

| Lựa chọn | Phương án được chọn | Phương án bị loại |
| --- | --- | --- |
| Đặt luật V2 | Mô hình thuần mới (`tree`, `enrichment`) cạnh hợp đồng V1; chỉ thêm `parent` vào `CatalogTag`/`TagFacts` (adapter V1 truyền gốc) | Thêm `Merged` vào `TagStatus` và biến thể vào `CatalogChange` ngay: buộc PR 01 chọn cột DB, mã audit và mã HTTP thuộc #736/#737 |
| Phản hồi AI có một ID không hợp lệ | Cả phản hồi bị coi là sai, giữ tập cũ | Bỏ riêng ID sai: biến một phản hồi lệch hợp đồng thành kết quả “thành công” một phần |
| Ghi một lần mỗi generation | Kết quả đến sau cùng generation là `Stale` | Cho ghi lại: một lần thử cũ đến muộn có thể thay kết quả mới hơn của cùng job |
| Lệnh Admin sau merge | Thay mọi ghi đè trong nhóm canonical | Giữ từng hàng theo ID gốc: cùng một chủ đề có hai ý định trái nhau mãi mãi |
| Chủ đề con gửi tới API tác giả trước #738 | `wrong_facet` ở `themes` | Lỗi `500`; hoặc mã mới khi chưa đổi hợp đồng |
| Thứ tự con trong phép chiếu | Theo danh tính (tập) | Theo thứ tự nguồn: hai tập bằng nhau so sánh khác nhau; Reader sắp theo catalog ở #738 |

## 9. Ngoài phạm vi

Hashtag tự do và theo dõi, Mood/Setting/Style/Atmosphere, catalog do AI đề xuất, trending, related
works, cá nhân hóa, vector DB, Studio UI, backfill hàng loạt, Top 100 tác phẩm. Không seed các nhóm
chủ đề minh họa.
