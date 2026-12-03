# Phân loại V2 — lọc khám phá cha–con và chip con theo revision (#737)

**Ngày:** 01/12/2026. **Nguồn:** [#737](https://github.com/loveoverflowcom/vink/issues/737) (PR 03/06 của
[Epic #734](https://github.com/loveoverflowcom/vink/issues/734)), baseline `origin/develop@dfd2fe09` (sau #736).
Luật thuần thuộc [Phân loại V2](taxonomy-v2.md), lưu trữ và ghi đè thuộc [catalog V2](taxonomy-v2-catalog.md).
Route và field thuộc [hợp đồng HTTP v1](../../../services/vink-app/contracts/http/v1/README.md#public-discovery-tag-pr-04).
Yêu cầu: [TAG-FR-14](README.md#tag-fr-14), [TAG-FR-15](README.md#tag-fr-15).

## 1. Trạng thái theo bốn chiều

| Chiều | Trạng thái |
| --- | --- |
| Hướng sản phẩm | Q12, Q19, Q21–Q24 của Epic #734 là căn cứ giao việc. `USER-11@r2`, `D-15@r2` vẫn **PENDING** signoff; merge PR này không ký revision nào |
| Kiến trúc | Lựa chọn ở mục 4 là lựa chọn triển khai của lát, có điều kiện xem lại |
| Triển khai | Đọc công khai theo revision đang phục vụ (list, card, feed Đang theo dõi, `/publication`, `/reader`), lọc cha/con trong SQL, trường `child_tags`. Web dùng các đọc này ở #738 ([LayoutSpec](tag-discovery-design.md)). Worker mock/manual ghi shadow riêng cho Playground (#739) |
| Bằng chứng | Unit thuần, store giả, PostgreSQL thật qua router production (hai kết nối, oracle độc lập), fixture provider và decoder Web, benchmark 20 000 tác phẩm (mục 7). [#790](https://github.com/loveoverflowcom/vink/pull/790) ghi bằng chứng tích hợp App/PostgreSQL/Chrome. p95 production chưa đo |

## 2. Owner

| Trách nhiệm | File |
| --- | --- |
| Ngữ nghĩa lọc và rút gọn cha + con của nó | [`domain/discovery.rs`](../../../services/vink-app/src/domain/discovery.rs) `filter_tags` |
| Phép chiếu từ nguồn đã đọc, chip con, cây phân giải | [`domain/taxonomy/enrichment.rs`](../../../services/vink-app/src/domain/taxonomy/enrichment.rs) `classify_sources`, `child_chips`, `resolution_tree` |
| Dựng card/publication từ facts của một snapshot | [`application/discovery.rs`](../../../services/vink-app/src/application/discovery.rs) `summaries`, `shown_children` |
| SQL tìm, mở rộng bộ lọc, đọc ghi đè và catalog theo lô | [`persistence/discovery.rs`](../../../services/vink-app/src/persistence/discovery.rs) `DISCOVERY_SEARCH_SQL`, `filter_slots`, `project_cards`; [`persistence/taxonomy/overrides.rs`](../../../services/vink-app/src/persistence/taxonomy/overrides.rs) `public_overrides`; [`persistence/taxonomy/mod.rs`](../../../services/vink-app/src/persistence/taxonomy/mod.rs) `resolution_catalog` |
| Hợp đồng | [`http/contract.rs`](../../../services/vink-app/src/http/contract.rs) `WorkCard::child_tags`, `Publication::child_tags`; fixture `works.search.children.json`, `publication.children.json` |
| Test | [`enrichment_tests.rs`](../../../services/vink-app/src/domain/taxonomy/enrichment_tests.rs), [`discovery/tests.rs`](../../../services/vink-app/src/domain/discovery/tests.rs), [`discovery_tests.rs`](../../../services/vink-app/src/application/discovery_tests.rs), [`tests/postgres/discovery_v2.rs`](../../../services/vink-app/tests/postgres/discovery_v2.rs), benchmark [`discovery_measure.rs`](../../../services/vink-app/tests/postgres/discovery_measure.rs) |

## 3. Đọc gì, theo revision nào

Mỗi lần đọc là một snapshot `REPEATABLE READ, READ ONLY`. Quyền đọc là phép join qua
`readable_work_publications` (pointer → revision của chính tác phẩm, trừ tác phẩm ẩn, gỡ, xóa và tài khoản đã
xóa). Trong cùng snapshot đó:

- **Phần tác giả**: snapshot metadata bind trong hàng publication. `tags` giữ nguyên hợp đồng V1 (dạng bài
  trước, thứ tự tác giả, ẩn thẻ retired, thẻ merged hiện bằng danh tính cuối chuỗi).
- **Ghi đè Admin**: chỉ của `publications.revision_id` đang phục vụ. R2 chờ duyệt hoặc bị bác không lẫn vào R1
  (Q19); đổi pointer làm list, card và Reader cùng đổi. Công khai lại cùng R1 sau khi ẩn giữ ghi đè của R1 vì
  ghi đè gắn với revision.
- **Nguồn AI**: worker #739 ghi vào shadow Playground theo revision, epoch và generation.
  Phép chiếu công khai dùng tập AI rỗng, kể cả khi Playground đã có kết quả.
- **Phép chiếu**: `classify_sources(tác giả, AI = ∅, ghi đè, cây)`; con hiệu lực = canonical(thêm) −
  canonical(loại), chỉ con đang hoạt động; loại thắng khi merge làm hai hàng đụng nhau. `child_tags` là tối đa
  ba con theo `catalog_order`; mọi con hiệu lực vẫn lọc được.

Số câu lệnh mỗi lần đọc cố định, không theo số card: snapshot slots, ghi đè, catalog (một CTE trên `tags` theo
`merged_into` và `parent_id`); lọc theo thẻ thêm một câu mở rộng bộ lọc. Card và publication dùng chung `project_cards`/`summaries`; feed Đang theo dõi
nhận `child_tags` qua `WorkCard`, hồ sơ tác giả giữ hợp đồng `ProfileWork` riêng.

## 4. Lọc trong SQL

1. `filter_tags` phân giải slug (canonical, alias, former, merged → đích) thành danh tính canonical; slug lạ
   hoặc retired trả `200` rỗng có lý do, không tìm. Một gốc cùng con của chính nó rút về con, nên hai URL là một
   tìm kiếm và dùng chung cursor; hai con cùng gốc vẫn là hai điều kiện.
2. `filter_slots` (một câu CTE trên `tags`) chỉ trả các danh tính cần nêu tên: nhóm merge của chính bộ lọc
   cho slot tác giả, và với gốc, các con **đang hoạt động** là đích của merge cùng mọi danh tính đã gộp vào
   chúng, kèm con canonical. Con retired không bao giờ là hạt giống, nên không làm tác phẩm khớp (Q22).
3. `DISCOVERY_SEARCH_SQL` có bốn slot (`MAX_FILTER_TAGS`), mỗi slot là OR của ba tập con không tương quan:
   - snapshot bind có slot tác giả thuộc nhóm của bộ lọc;
   - revision có `add` một con chỉ có một danh tính: với gốc, tìm ngay trong câu lệnh qua `tags.parent_id`,
     `status = 'active'` và không có nguồn merge; với con, chính nó. Khóa `(revision_id, tag_id)` của bảng ghi
     đè bảo đảm không `exclude` nào của cùng revision chạm được nhóm một danh tính;
   - với nhóm merge nhiều danh tính (hiếm): cặp `(revision, con canonical)` của `add` EXCEPT của `exclude`,
     để loại thắng khi merge làm hai hàng đụng nhau.

   Mỗi tập được tính một lần cho cả câu lệnh (index, hash join), rồi dò băm theo từng hàng ứng viên của index
   thứ tự. Điều kiện nằm trong `WHERE`, không phải join, nên một tác phẩm khớp qua nhiều đường vẫn là một hàng
   trước `LIMIT`. Slot không dùng truyền `NULL`, kế hoạch tùy biến (`force_custom_plan`) gấp nó thành `TRUE`.
   Câu lệnh không mang mảng cả nhánh: một gốc 2 000 con vẫn chỉ truyền vài ID.

Không có CTE đệ quy trong câu tìm; đệ quy chỉ chạy trên bảng `tags` nhỏ để phân giải chuỗi merge.

## 5. Lựa chọn của lát

| # | Câu hỏi | Chọn | Bị loại và lý do | Xem lại khi |
| --- | --- | --- | --- | --- |
| 1 | Read model (CHOICE-01 của issue) | Join lúc đọc trên bảng nguồn có index sẵn (`work_metadata_snapshot_tags_tag_idx`, khóa chính `revision_tag_overrides`) | Bảng projection membership theo revision: thêm ghi/WAL ở mọi pointer, ghi đè, merge; cần job rebuild và rào quyền đọc riêng mà số đo chưa đòi | p95 trên corpus chuẩn vượt ngân sách, hoặc nguồn AI làm tập ghi đè lớn hơn nhiều |
| 2 | Hình dạng câu tìm | Bốn slot cố định, mỗi slot ba tập con không tương quan | `NOT EXISTS` tương quan cho phép loại (bản nháp đầu): đo được 306 ms p50 ở cha 2 000 con vì quét lại ánh xạ mỗi hàng `add`; đếm `count(DISTINCT filter)` tương quan: tính lại mỗi hàng ứng viên; truyền cả nhánh thành mảng: thêm ~4 ms lập kế hoạch và ~2 000 hàng mỗi request; SQL sinh động theo số bộ lọc: nhiều văn bản lệnh, khó `EXPLAIN` đúng câu | Trần bộ lọc đổi |
| 3 | Phân giải merge cho lọc | Con một danh tính tìm trong câu lệnh qua `parent_id`; chỉ nhóm merge nhiều danh tính được mở rộng ở `filter_slots`, cùng snapshot | Gọi `tag_canonical()` từng hàng ghi đè: đệ quy mỗi hàng; cột canonical vật chất hóa: ghi khuếch đại khi merge nối tiếp (đã loại ở #736 CHOICE-1) | Nguồn AI (#739): `exclude` của Admin có thể nêu cùng ID với kết quả AI, nên nhánh một danh tính cũng phải kiểm loại |
| 4 | Trường chip | `child_tags` cộng thêm, vắng khi rỗng | Mảng rỗng luôn có: đổi byte và ETag của mọi card V1; nhét con vào `tags`: client V1 hiển thị con như lựa chọn tác giả | — |
| 5 | Cha + con của nó | Rút về con ở domain (cùng scope cursor) | Giữ hai điều kiện: cùng kết quả nhưng hai scope, cursor của URL này bị `422` ở URL kia | — |
| 6 | Index mới | Không thêm | `revision_tag_overrides (tag_id)`: kế hoạch đo được quét tuần tự 9 206 hàng ghi đè trong ~1 ms rồi hash join với con của gốc; tập slot tác giả dùng lại `work_metadata_snapshot_tags_tag_idx` hoặc quét tuần tự khi tập lớn | Bảng ghi đè hoặc AI tăng một bậc độ lớn |

## 6. AC → bằng chứng

"Unit" là test thuần/store giả, "PG" là PostgreSQL thật qua router production.

| AC | Oracle | Loại | Gap |
| --- | --- | --- | --- |
| AC-01 | `parents_match_directly_or_through_children_and_every_work_appears_once`: W1 khớp Gia đình qua ba đường, W2 chỉ gốc, W3 chỉ con ngoài gốc tác giả, W4 private, W5 không snapshot/nhãn, W2/W8 cùng thời điểm; direct, đích merge, slug merged (`redirect`), con, cha + con, hai anh em, Form + `q` + tag, alias, retired, trang 2/3; mọi thẻ đơn và mọi cặp so với mô hình độc lập trong test. Unit `a_root_with_its_own_child_narrows…` | PG + unit | — |
| AC-02 | `only_the_served_revision_classifies_and_pointer_moves_switch_list_and_reader` (R1/R2, pointer đi và về), `interleaved_writers_are_seen_whole_and_validators_never_hide_a_change` (kết nối thứ hai giữ transaction rút pointer và xóa tài khoản chưa commit; `If-None-Match` cũ → `200`, không `304`; exclude/clear/add) | PG | Ẩn/xóa tác phẩm dùng cùng view `readable_work_publications` đã có test ở `conditional_reads`; không lặp lại ở đây |
| AC-03 | `cursors_continue_across_aliases_and_restart_after_a_merge_changes_the_scope` (alias tiếp tục, cha + con dùng cursor của con, cursor V1 không lọc tiếp tục, merge đổi danh tính → `422 cursor` rồi trang đầu đủ); `author_tags_keep_their_field_and_child_chips_are_three_in_catalog_order` (sáu con Admin, ba chip, cả sáu lọc được, decoder Web V1 đọc list và publication); fixture provider và Web | PG + unit | Thứ hạng/tie-break giữ nguyên `published_at DESC, work_id ASC` (test W2/W8); không có Top 100 |
| AC-04 | Mục 7: p50/p95 HTTP, số câu lệnh mỗi request và thời gian từng câu (pg_stat_statements), `EXPLAIN (ANALYZE, BUFFERS)` trước/sau trên cùng corpus | Đo | Hồi quy 2–13 ms p50 ở bộ lọc có con, ghi ở mục 7; máy dev, container PostgreSQL 17.11, một lần chạy mỗi phía; không đo WAL vì không có ghi khuếch đại; p95 production chờ #740 |
| AC-05 | Join lúc đọc: không có projection để rebuild; chạy lại cùng truy vấn trả cùng tập (test AC-01), kết quả được kiểm trực tiếp với mô hình từ nguồn. Ghi đè của tác phẩm bị xóa đã bị `erase_work_overrides` (#736) dọn và view loại tác phẩm trước mọi join | PG + tài liệu | Restore/purge của ghi đè đã có test ở #736 (`a_dump_restores…`, `erasing_a_work…`) |

## 7. Số đo

Lệnh: `cargo test --release -p vink-app --test postgres discovery_measurement -- --ignored --nocapture`, cùng
corpus cho trước/sau (Linux x86_64, PostgreSQL 17.11 container, mặc định trừ `max_connections=300` và
`pg_stat_statements`): 20 000 tác phẩm, 2 008 thẻ (Gia đình có 2 000 con), 9 206 ghi đè. Mỗi dòng: 30 request
HTTP qua router production sau một lượt làm nóng; "câu lệnh" là số câu một request gửi. Bảng đầy đủ và kế hoạch
nằm ở mô tả PR. Trước: câu #98 không đọc ghi đè (thẻ con không khớp tác phẩm nào).

| Hình dạng | Trước p50/p95 ms | Sau p50/p95 ms | Tác phẩm trước → sau | Câu lệnh trước → sau |
| --- | --- | --- | --- | --- |
| Trang đầu (12) | 9,78/11,40 | 8,99/13,59 | 12 → 12 | 5 → 6 |
| Trang đầu (24) | 10,18/11,40 | 9,41/11,85 | 24 → 24 | 5 → 6 |
| Cursor giữa danh sách | 10,53/12,62 | 9,55/12,27 | 12 → 12 | 5 → 6 |
| `q=mua` | 10,14/11,48 | 12,13/13,75 | 12 → 12 | 6 → 7 |
| `q=khong co` (không khớp, quét hết) | 306,06/337,15 | 308,49/321,82 | 0 → 0 | 4 → 4 |
| `tag=thơ+mùa` | 22,75/26,18 | 27,18/31,09 | 12 → 12 | 7 → 9 |
| `tag=gia-đình` (cha 2 000 con) | 15,26/19,34 | 24,16/25,89 | 12 → 12 | 7 → 9 |
| `tag=gia-đình`, `limit=24` | 17,14/20,26 | 24,92/26,50 | 24 → 24 | 7 → 9 |
| `tag=mùa` (một con hiếm) | 17,76/21,39 | 22,07/23,78 | 12 → 12 | 7 → 9 |
| `tag=mưa-phùn` (con hiếm) | 12,51/13,80 | 14,49/15,88 | 0 → 12 | 6 → 10 |
| `tag=nhánh-7` (một con trong 2 000) | 13,24/14,71 | 16,75/20,00 | 0 → 3 | 6 → 10 |
| `tag=đô-thị` (không tác phẩm nào) | 13,30/14,29 | 13,83/14,96 | 0 → 0 | 5 → 6 |
| `q=hoi uc&tag=ký-ức` | 21,18/23,89 | 25,38/27,10 | 12 → 12 | 8 → 10 |
| `tag=thơ+gia-đình+tuổi-thơ` | 23,61/25,10 | 36,19/39,03 | 0 → 0 | 6 → 7 |

Kế hoạch (`EXPLAIN (ANALYZE, BUFFERS)`) của câu tìm cho `tag=gia-đình`: trước 9,3 ms thực thi (semi-join
`GROUP BY` trên 11 112 slot), sau 12,7 ms (cùng tập slot cộng tập con một danh tính 5 000 revision qua hash
join `revision_tag_overrides` × `tags`). Mọi câu lệnh khác của request dưới 0,5 ms (pg_stat_statements).
Không có ghi nên không đo WAL.

**Đánh giá.** Trang không lọc và bộ lọc không có con nằm trong độ nhiễu. Bộ lọc có con chậm hơn 2–9 ms p50,
ba bộ lọc AND chậm hơn 13 ms: phần việc mới là tập con hiệu lực (tỉ lệ với số ghi đè khớp, không theo số tác
phẩm), hai câu lệnh cố định (mở rộng bộ lọc, ghi đè của trang) và kế hoạch cho bốn slot. Bản nháp đầu dùng
`NOT EXISTS` tương quan đo được 306 ms ở cha rộng và đã được thay (mục 5). Đây là một lần chạy trên máy dev
dùng chung. [#790](https://github.com/loveoverflowcom/vink/pull/790) ghi phép đối chiếu trên cây tích hợp,
cùng corpus và môi trường cho hai phía. p95 production chưa đo. Ngưỡng xem lại CHOICE-1 là p95 thật của
cha rộng vượt ngân sách trang Khám phá.

## 8. Phần còn mở

- Duyệt thiết kế và kiểm IME/screen reader hệ điều hành theo [#738](https://github.com/loveoverflowcom/vink/issues/738).
- Provider thật và bất kỳ thay đổi phép chiếu công khai nào cần căn cứ, qualification và quyết định riêng
  theo [Epic #734](https://github.com/loveoverflowcom/vink/issues/734). `REAL_AI=NOT_RUN`, phép chiếu AI công khai OFF.
- p95 production tại trang Khám phá vẫn cần đo khi có môi trường phù hợp.
