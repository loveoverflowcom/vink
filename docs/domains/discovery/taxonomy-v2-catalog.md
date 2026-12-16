# Phân loại V2 — catalog PostgreSQL và ghi đè theo revision (#736)

**Ngày:** 01/12/2026. **Nguồn:** [#736](https://github.com/loveoverflowcom/vink/issues/736) (PR 02/06 của
[Epic #734](https://github.com/loveoverflowcom/vink/issues/734)), baseline `origin/develop@e1d671a7` (sau #735).
Luật thuần thuộc [Phân loại V2](taxonomy-v2.md) và [registry](taxonomy-core.md#v2-735); tài liệu này ghi
cách lưu, khóa, tra cứu, vận hành và bằng chứng của lát. Route và field thuộc
[hợp đồng HTTP v1](../../../services/vink-app/contracts/http/v1/README.md#work-tags-tag-pr-03).

## 1. Trạng thái theo bốn chiều

| Chiều | Trạng thái |
| --- | --- |
| Hướng sản phẩm | Q01–Q25 của Epic #734 là căn cứ giao việc. `USER-11@r2`, `D-15@r2`, `O-13@r2`, `PRODUCT-DECISIONS-20261110-CHOICE-04@r2` vẫn **PENDING** signoff; merge PR này không ký revision nào |
| Kiến trúc | Các lựa chọn ở mục 3 là lựa chọn triển khai của lát, có điều kiện xem lại; chưa phải decision record được ký |
| Triển khai | Migration cộng thêm, adapter PostgreSQL, use case catalog và ghi đè, HTTP cộng thêm, CLI `vink-app tag`. Không public projection (#737), UI (#738), worker/AI (#739) |
| Bằng chứng | Unit thuần, store giả, PostgreSQL thật (hai kết nối, SQL trực tiếp), binary CLI thật, pg_dump/pg_restore và benchmark ở mục 9. Chưa chạy production, browser hay CI |

## 2. Owner

| Trách nhiệm | File |
| --- | --- |
| Schema: cây, merged, guard version/audit, guard chủ đề gốc của tác giả, bảng ghi đè, khóa tìm kiếm | [`migrations/20261217000000_taxonomy_v2_catalog.sql`](../../../services/vink-app/migrations/20261217000000_taxonomy_v2_catalog.sql) |
| Luật thuần: `TagStatus::Merged`, `CatalogChange::{Create{parent}, Merge}`, luật cây dùng chung (`admit_placement`, `admit_merge`, `admit_retire`), phạm vi/thứ tự/cursor danh sách | [`domain/taxonomy/catalog.rs`](../../../services/vink-app/src/domain/taxonomy/catalog.rs), [`tree.rs`](../../../services/vink-app/src/domain/taxonomy/tree.rs), [`listing.rs`](../../../services/vink-app/src/domain/taxonomy/listing.rs), [`assignment.rs`](../../../services/vink-app/src/domain/taxonomy/assignment.rs), [`enrichment.rs`](../../../services/vink-app/src/domain/taxonomy/enrichment.rs) |
| Use case: đọc catalog có giới hạn, quản trị catalog; ghi đè theo revision và `ClassificationAuthority` | [`application/catalog.rs`](../../../services/vink-app/src/application/catalog.rs), [`application/classification.rs`](../../../services/vink-app/src/application/classification.rs) |
| Adapter, tách theo owner thật | [`persistence/taxonomy/`](../../../services/vink-app/src/persistence/taxonomy/mod.rs): `assignment` (thẻ tác giả, không đổi byte), `catalog` (quản trị + audit), `query` (đọc có giới hạn), `overrides` (ghi đè + xóa theo tác phẩm) |
| HTTP cộng thêm | [`http/api.rs`](../../../services/vink-app/src/http/api.rs), [`http/contract.rs`](../../../services/vink-app/src/http/contract.rs), fixture `tags.list.children.json`, `tag.resolve.child.json` |
| CLI operator | [`src/cli/tag.rs`](../../../services/vink-app/src/cli/tag.rs) (thuộc binary `vink-app`) |
| Test | [`catalog_v2_tests.rs`](../../../services/vink-app/src/domain/taxonomy/catalog_v2_tests.rs), [`catalog_tests.rs`](../../../services/vink-app/src/application/catalog_tests.rs), [`tests/postgres/taxonomy_v2.rs`](../../../services/vink-app/tests/postgres/taxonomy_v2.rs), benchmark [`taxonomy_bench.rs`](../../../services/vink-app/tests/postgres/taxonomy_bench.rs) |

## 3. Lựa chọn của lát

| # | Câu hỏi | Chọn | Bị loại và lý do | Xem lại khi |
| --- | --- | --- | --- | --- |
| 1 | Biểu diễn merge | `tags.status = 'merged'` + `merged_into` (FK cùng facet), một hàng là vòng đời một danh tính; `successor_id` vẫn chỉ là gợi ý của retire | Bảng `tag_merges` riêng: status phải đồng bộ với bảng khác, binary V1 đọc nguồn như `active` và gắn được; bảng ánh xạ canonical vật chất hóa: ghi khuếch đại khi merge nối tiếp, phải rebuild; `UPDATE` snapshot/assignment/audit sang đích: phá bất biến lịch sử, tốn WAL | Có caller đo thấy phân giải chuỗi đắt (khi đó thêm ánh xạ dẫn xuất tái lập từ `tags`) |
| 2 | Nguồn ghi đè Admin | Ba bảng riêng theo revision: `revision_tag_override_heads` (version), `revision_tag_overrides` (hiện hành), `revision_tag_override_changes` (lịch sử); AI (#739) sẽ có bảng riêng | Một bảng gán thẻ chung có cột `source`: quyền ghi, vòng đời, version của từng nguồn dính vào nhau | — |
| 3 | Khóa của lệnh ghi đè | Tiền tố khóa publication (`publications` → `work_publications` → `works`, FOR SHARE) rồi `tag_catalog FOR SHARE`, rồi head FOR UPDATE | Khóa từng hàng thẻ theo chuỗi merge: phải biết trước nút nào bị chạm; advisory lock: mọi writer khác phải nhớ giao thức; SERIALIZABLE: chỉ phát hiện khi mọi bên cùng mức | Đo thấy lệnh catalog chờ ghi đè đáng kể |
| 4 | Tra cứu catalog | Khóa tìm kiếm `GENERATED … STORED` từ hàm SQL `tag_search_key(slug)`; lọc, xếp hạng, `LIMIT` và keyset trong PostgreSQL; `rank_matches`/`catalog_order` của Rust là đặc tả, test đối chiếu từng kết quả | Cột do Rust ghi: dữ liệu V1 cần backfill bằng Rust, migration không chạy được Rust; `pg_trgm`: extension mới; giữ nạp toàn catalog: không hợp với hàng nghìn tên | Quét `tag_names` cho tiền tố giữa từ vượt ngân sách (mục 9): thêm bảng/index đầu từ |
| 5 | Mở ghi V2 | Không thêm cờ DB. Schema tự chặn writer cũ phá bất biến; runbook quy định thứ tự (mục 7) | Cờ `v2_writes` trong DB: trạng thái điều khiển thứ hai, cần audit riêng, không có consumer ngoài cửa sổ rollout | Có nhiều writer V2 ngoài CLI |
| 6 | Mất ACK, retry | CAS version + đọc lại (như #97 CHOICE-03 A): lệnh gửi lại cùng version là `Conflict`, không ghi, không audit lần hai | Command key + receipt: biết chính xác lệnh nào commit nhưng thêm bảng, retention; operator cần trạng thái hiện tại | Có thao tác hàng loạt cần chứng từ chính xác |
| 7 | Audit và quyền | Mỗi bước version (catalog hoặc ghi đè) có đúng một hàng audit cùng transaction; ghi `authority = operator` và `database_role = session_user` (credential, không phải người); ghi đè cần lý do một dòng 1–200 ký tự, bị xóa khi xóa tác phẩm | Ghi tên người trong audit: gán một người cho role dùng chung | Có authority theo người (D-05): thêm biến thể authority đọc grant FOR SHARE trong cùng transaction |
| 8 | Hợp đồng HTTP | Chỉ thêm: tham số `parent`, `cursor`; trường `next_cursor`, `parent`. Mặc định giữ V1 = dạng bài + gốc | Đổi nghĩa `truncated` hay trả con trong danh sách mặc định: client V1 hiển thị và gắn con như gốc | — |

## 4. Schema: database giữ gì, core giữ gì

| Bất biến | Database (cả SQL trực tiếp và binary cũ) | Core |
| --- | --- | --- |
| Form không có cha; cha là chủ đề; không tự trỏ | CHECK `tags_parent_is_theme`, `tags_parent_not_self`; FK `(parent_id, facet) → tags (id, facet)` | `admit_placement` |
| Không cấp ba, không chuyển cha | Trigger `guard_tag_placement` (cha phải là gốc lúc chèn); `guard_tag_update` cấm đổi `parent_id` (gốc mãi là gốc) | `admit_placement`, `CatalogTree::restore` |
| Con active cần cha active; cha merged không có con; retire cha còn con active bị chặn | Constraint trigger hoãn `tags_tree_checked` | `admit_retire`, `TreeIntegrity` |
| Merge: nguồn ≠ đích, cùng facet, cùng cấp/cùng cha, đích active, nguồn chưa từng có con; merged là terminal, tên bị đóng băng | FK `tags_merged_same_facet_fkey`, CHECK, `tags_tree_checked`, `guard_tag_update`, `guard_tag_name_write` | `admit_merge` |
| Mọi hàng `tags`/`tag_names` thuộc một bước version có audit nêu đúng thẻ đó; audit mô tả đúng thay đổi | `tags_versioned`, `tag_names_versioned` (so `xmin` của `tag_catalog` và audit với transaction hiện tại); `tag_catalog_changes_writes_match` | `decide_catalog_change` |
| Slot tác giả chỉ giữ chủ đề gốc | Trigger `work_draft_tags_root_theme`, `work_metadata_snapshot_tags_root_theme` (không kiểm status: thẻ retired tác giả đã có vẫn được xóa-chèn lại) | `TagRefusal::ChildTheme` |
| Ghi đè chỉ gắn con; `add` cần con active; mọi hàng ghi đè thuộc một bước version có lịch sử mô tả đúng nhóm canonical; lịch sử bất biến | `guard_override_row` (FOR SHARE trên thẻ), `revision_tag_overrides_versioned/removed`, `revision_tag_override_heads_audited`, `revision_tag_override_changes_consistent`, `guard_override_history` | `decide_override` |
| Phân giải canonical | Hàm `tag_canonical(id)` (đệ quy theo `merged_into`) | `CatalogTree::resolve` |

Mọi writer catalog phải bước hàng `tag_catalog` duy nhất, nên các writer (kể cả SQL trực tiếp) được tuần tự
hóa sau một khóa hàng; constraint trigger hoãn chạy lúc commit trên trạng thái đã commit cộng của chính
transaction. Một bước version thực hiện trong savepoint mang id của subtransaction và bị từ chối (đóng an
toàn); CLI không dùng savepoint.

## 5. Khóa, thứ tự và lỗi

| Transaction | Thứ tự khóa |
| --- | --- |
| Lưu thẻ nháp (không đổi) | principal FOR UPDATE → work FOR SHARE → thẻ được chọn FOR SHARE → metadata FOR UPDATE |
| Đổi catalog | `tag_catalog` FOR UPDATE → chủ thể FOR NO KEY UPDATE → kế nhiệm, cha, đích merge FOR SHARE → slug được claim FOR NO KEY UPDATE; đếm con của chủ thể không khóa (chỉ writer catalog, đã tuần tự hóa, thay đổi chúng) |
| Ghi đè | `publications` → `work_publications` → `works` FOR SHARE → kiểm `readable_work_publications.revision_id = revision` → `tag_catalog` FOR SHARE → `INSERT` head nếu vắng → head FOR UPDATE → quyết định → ghi |
| Publication, moderation, xóa tác phẩm/tài khoản (không đổi) | `publications` FOR UPDATE → `work_publications` FOR UPDATE → `works` FOR SHARE → principal … |

**Vì sao không có vòng.** Đổi catalog không khóa publication, work, nháp hay ghi đè. Lưu nháp không chạm
`tag_catalog`. Ghi đè lấy tiền tố publication cùng thứ tự với writer publication (chế độ yếu hơn), rồi mới chờ
`tag_catalog`, thứ mà đổi catalog lấy đầu tiên; writer catalog không bao giờ chờ khóa publication. Trigger
`guard_override_row` lấy FOR SHARE trên thẻ sau khi đã giữ `tag_catalog` FOR SHARE, nên không có writer
catalog nào đang giữ hàng thẻ. Không có lời gọi mạng trong các transaction.

**Đổi pointer, rút bài, xóa giữa lúc đọc và commit.** Ghi đè đọc pointer dưới khóa tiền tố: một lần đổi
pointer/rút/xóa đã bắt đầu thì ghi đè chờ rồi thấy trạng thái mới (`NotReadable`, không ghi gì); một ghi đè đã
giữ tiền tố thì lần đổi pointer chờ ghi đè commit. Revision khác ID bắt đầu trống dù trùng hash (Q19).

**Ánh xạ lỗi.** Xung đột version: `Conflict` (exit 2), đọc lại rồi quyết định lại; không tự thử lại. Vi phạm
constraint/trigger hay dữ liệu không qua `restore`: `Integrity` → `Internal` (exit 1); toàn bộ transaction
rollback, gồm hàng, audit và version. Lỗi kết nối: `Unavailable` (`503`, exit 1).

## 6. Tra cứu có giới hạn

- **Danh sách** (`GET /tags`): mặc định dạng bài + gốc đang hoạt động, `facet` lọc thêm; `parent=<slug>`
  phân giải (canonical, alias, former, merged) về một gốc đang hoạt động rồi liệt kê con đang hoạt động của nó.
  Thứ tự `catalog_order`: facet, khóa gập dấu, slug, ID, so bằng byte (`COLLATE "C"`). Mỗi trang ≤ 200,
  `LIMIT 201` để biết còn; `next_cursor` là vị trí cuối (facet, slug, ID) gắn với phạm vi. Bốn câu SQL tĩnh
  (phạm vi × trang đầu/trang sau) để mỗi câu khớp index một phần và keyset là điều kiện index.
- **Gợi ý**: một câu SQL chọn tên tốt nhất của mỗi thẻ canonical (`DISTINCT ON`), rồi xếp theo `rank_matches`:
  hạng (exact/folded/prefix), nhãn trước alias, khóa gập dấu, slug, ID. Hòa giữa hai alias của cùng thẻ chọn
  slug nhỏ hơn theo byte (trước đây phụ thuộc collation của database).
- **Slug**: đọc hàng slug, thẻ, các hàng trên chuỗi merge (CTE đệ quy), gợi ý kế nhiệm và cha của danh tính
  cuối, trong một snapshot. Slug của thẻ merged trả `redirect` về đích đang hoạt động, hoặc `retired` (gợi ý
  của chính đích) khi đích đã ngừng; con mang `parent`.
- **Thẻ công khai của tác giả** (card/Reader hiện có): thẻ merged hiện bằng danh tính cuối chuỗi đang hoạt
  động, một lần; chuỗi kết thúc ở thẻ retired thì ẩn. Lọc khám phá theo cả nhóm canonical:
  [#737](taxonomy-v2-discovery.md).

## 7. Runbook vận hành

Lệnh dùng `DATABASE_URL` (credential runtime), in ID/slug/nhãn, không bao giờ in văn bản tác phẩm.

```bash
vink-app tag create-child <catalog-version> <root-uuid> <nhãn>
vink-app tag merge <catalog-version> <source-uuid> <target-uuid>
vink-app tag overrides <work-uuid> <revision-uuid>
vink-app tag override add <override-version> <work-uuid> <revision-uuid> <child-uuid> <lý do>
```

`override exclude|clear` cùng cú pháp. `overrides` in `revision … readable|not-readable`, `override version`,
mỗi ghi đè hiện hành (`override<TAB>tag<TAB>add|exclude<TAB>version<TAB>nhóm canonical`) và lịch sử
(`change<TAB>version<TAB>thời điểm<TAB>loại<TAB>tag<TAB>nhóm<TAB>changed|unchanged<TAB>authority<TAB>role<TAB>lý do`).
Dòng `tag` của `tag list` thêm hai cột cuối (cha, đích merge); `tag history` thêm hai cột cuối (cha, đích).
Mã thoát như #97: `0` đã commit, `2` input sai/bị từ chối/xung đột (không ghi gì), `1` lỗi runtime (không
biết đã ghi chưa: chạy `tag list`/`tag overrides` để đối soát; gửi lại cùng version chỉ nhận `Conflict`).

**Preflight inventory** (trước migrate, bằng credential operator; giữ kết quả để so sau):

```sql
SELECT version FROM tag_catalog;
SELECT facet, status, count(*) FROM tags GROUP BY 1, 2 ORDER BY 1, 2;
SELECT kind, count(*) FROM tag_names GROUP BY 1 ORDER BY 1;
SELECT count(*) FROM work_draft_tags;
SELECT count(*), count(*) FILTER (WHERE metadata_snapshot_id IS NOT NULL) FROM publications;
SELECT count(*) FROM work_metadata_snapshots;
```

**Thứ tự triển khai rolling.**

1. Backup theo owner ([runbook PostgreSQL](../../../services/postgres/README.md#backup-và-restore-theo-owner)).
   Ghi phiên bản hai binary, điểm khôi phục và nguồn receipt xóa. Đưa App/worker cũ ra khỏi luồng phục vụ trước
   khi migrate trên cùng database và dự kiến khoảng dừng cho lần chuyển.
2. `vink-app migrate` bằng binary mới. Migration cộng thêm, một transaction; ghi lại `tags` và `tag_names`
   một lần (cột khóa tìm kiếm STORED) dưới khóa `ACCESS EXCLUSIVE`. Chạy lại preflight: mọi số đếm như trước,
   `SELECT count(*) FROM tags WHERE parent_id IS NOT NULL OR status = 'merged'` = 0.
3. Chỉ đưa instance App mới vào luồng khi `/health/ready` xác nhận schema current và recovery fence mở.
   Kiểm client V1 trên App mới. Kiểm worker đã sẵn sàng trước khi phục vụ tải thực.
4. Xác nhận inventory rồi mở ghi V2 (`create-child`, `merge`, `override …`).

**Readiness của binary V1.** Ngay sau migration, binary V1 thấy version ngoài manifest và trả
`503` với schema `diverged`. Pool phục vụ kiểm schema ở lần mở và lần lấy lại connection, kể cả
khi catalog vẫn chỉ chứa hàng V1. Trigger của schema V2 tiếp tục bảo vệ bất biến khi kiểm SQL trực tiếp.
Client V1 gọi App V2 vẫn dùng được hợp đồng đọc/ghi V1.

**Backout sau khi migrate.** Giữ schema và dữ liệu V2, rồi roll forward với binary hiểu schema hiện hành.
Nếu cần quay về V1, chuẩn bị bản restore V1 ở database tách biệt và đối soát nguồn receipt xóa cùng điểm
khôi phục trước khi phục vụ. Khi thiếu căn cứ khôi phục, giữ fence đóng. Các quy tắc kiểm history và recovery
áp dụng cả trước và sau lần ghi dữ liệu V2 đầu tiên.

**Backup/restore.** `pg_dump`/`pg_restore` tạo trigger sau khi nạp dữ liệu, nên dữ liệu V2 khôi phục nguyên
vẹn và guard chạy lại cho mọi ghi sau đó; `tag_canonical` tái lập ánh xạ canonical từ `tags`. Ghi đè của tác
phẩm đã xóa không còn trong bản sao lưu sau thời điểm xóa; một bản sao lưu cũ hơn được khôi phục theo
[recovery fence](../publication/implementation.md) của App, và revision không đọc được thì không nhận ghi đè.

**Phục hồi thao tác nhầm.** Tạo con nhầm: `retire`. Merge nhầm: terminal (không có unmerge); cần quyết định
sản phẩm. Ghi đè nhầm: `override clear` trên đúng nhóm. Không có SQL tay nào là đường phục hồi.

## 8. AC → bằng chứng

Kết quả chạy ở mục 9. "Unit" là test thuần/store giả, "PG" là PostgreSQL thật qua use case hoặc router
production, "SQL" là câu lệnh trực tiếp bỏ qua Rust, "binary" là `vink-app tag` thật.

| AC | Oracle | Loại | Gap |
| --- | --- | --- | --- |
| AC-01 | `upgrading_a_v1_catalog_keeps_every_id_slug_slot_version_and_digest` (250 thẻ, alias, former, retired có kế nhiệm, nháp có thẻ retired, snapshot bind và không bind; so từng hàng trước/sau, digest, đọc lại qua V2, ghi V2 bước version thật); `an_empty_catalog_is_a_valid_state_for_every_read` | PG + SQL | Dữ liệu V1 dựng bằng SQL có nhãn fixture (binary V2 không chạy được code V1) |
| AC-02 | `tree_and_merge_rules_hold_in_sql_without_rust`, `concurrent_operators_on_one_catalog_version_commit_once`, `renamed_and_chained_merges_resolve_every_old_slug_even_after_the_end_retires` (gồm chuỗi 40 merge), `search_keys_and_rankings_match_the_rust_core`; unit `catalog_v2_tests`, `tree_changes_run_the_core_rules_and_map_tree_refusals` | PG + SQL + unit | — |
| AC-03 | `overrides_change_one_child_per_command_with_an_audit_and_touch_nothing_else` (6 Admin add, exclude, clear, cùng trạng thái, từ chối không ghi, pointer/hash/digest/nháp không đổi), `a_merge_collision_keeps_both_rows_until_a_new_command_decides_the_group`, `a_retry_after_a_lost_acknowledgement_conflicts_and_never_audits_twice` (binary), `pointer_and_readability_changes_before_commit_write_nothing` (hai kết nối, cả hai thứ tự), `catalog_changes_overrides_and_pointer_moves_interleave_without_deadlock`, `overrides_cannot_be_written_or_rewritten_by_direct_sql`, `erasing_a_work_removes_its_overrides_and_reasons_and_refuses_new_ones` | PG + SQL + binary | Authority theo người chưa có (D-05); audit quy về credential |
| AC-04 | `v1_routes_never_offer_a_child_as_a_root_and_v2_reaches_every_child` (router production, 206 con qua nhiều trang, alias làm parent, deep link, 404/422), `a_failure_inside_a_change_rolls_back_rows_audit_and_version` (fault injection), fixture provider `catalog_reads_match_fixtures` | PG + unit | Web #738 dùng `parent` cho trang đầu của nhánh và phân giải slug để ghim con ngoài trang. Hợp đồng API giữ `next_cursor` cho client phân trang. |
| AC-05 | Mục 7; `a_dump_restores_the_canonical_map_and_overrides_and_keeps_erasures` (pg_dump/pg_restore thật); `upgrade_keeps_existing_untagged_works_readable_without_backfill` (schema cũ + binary mới) | PG, HTTP và CLI | [#790](https://github.com/loveoverflowcom/vink/pull/790) kiểm binary V1 và hai App V2 trên cùng PostgreSQL scratch. Binary V1 báo `diverged` sau migrate và khi restart. Bản restore cũ được áp receipt xóa trước khi phục vụ. Production chưa chạy. |

## 9. Bằng chứng phiên

Lệnh, SHA, số ca và kết quả của lần chạy nằm ở mô tả PR của lát (lịch sử nghiệm thu thuộc PR, không
thuộc tài liệu này). Dưới đây là số đo dùng để chọn CHOICE-4, chạy ngày 01/12/2026 trên macOS arm64,
PostgreSQL 17.11 (Homebrew, cluster tạm, mặc định), binary debug, cùng fixture lớn dần trong một database:
2 dạng bài, ~10% gốc, con phân bố lệch (một phần ba dưới gốc đầu), mỗi thẻ thứ ba có alias. "Before" là
đường #97 dựng lại nguyên trạng (nạp mọi thẻ đang hoạt động và alias trong một snapshot, xếp bằng Rust);
"after" là `CatalogReadStore` hiện hành. 30 lượt mỗi ô; số hàng "after" là hàng quét theo
`EXPLAIN (ANALYZE, BUFFERS)`.

| Thẻ | Tên | Thao tác | Before median/p95 ms | Hàng chuyển (before) | After median/p95 ms | Hàng quét (after) |
| --- | --- | --- | --- | --- | --- | --- |
| 200 | 267 | list `facet=theme` | 4,69/5,58 | 267 | 0,43/0,59 | 200 |
| 200 | 267 | suggest `an` | 5,36/5,43 | 267 | 0,34/0,38 | 467 |
| 2 000 | 2 667 | list `facet=theme` | 50,82/53,08 | 2 667 | 3,92/4,01 | 200 |
| 2 000 | 2 667 | suggest `t` | 55,89/56,10 | 2 667 | 2,07/2,68 | 987 |
| 2 000 | 2 667 | suggest `tình mẹ` | 54,23/57,70 | 2 667 | 0,55/0,66 | 2 668 |
| 20 000 | 26 667 | list `facet=theme` | 559,75/562,79 | 26 667 | 3,84/3,97 | 201 |
| 20 000 | 26 667 | suggest `t` | 974,58/1 002,43 | 26 667 | 4,73/5,43 | 987 |
| 20 000 | 26 667 | suggest `tình mẹ` | 874,85/911,61 | 26 667 | 3,28/3,42 | 26 668 |
| 20 000 | 26 667 | suggest `sông` | 909,26/943,88 | 26 667 | 3,75/3,99 | 28 669 |

Danh sách đọc đúng một trang qua index một phần. Gợi ý không còn chuyển cả catalog sang Rust nhưng vẫn quét
`tag_names` khi truy vấn cần tiền tố giữa từ (dòng `tình mẹ`, `sông`): đó là điều kiện xem lại của CHOICE-4.
Đây là số đo một máy dev, không phải p95 production.

## 10. Còn lại cho lát sau

- #737 ([đã triển khai](taxonomy-v2-discovery.md)): public projection (con hiệu lực, cha suy ra, lọc theo nhóm
  canonical, cursor `422` khi tập canonical đổi), đọc ghi đè của revision đang bind.
- #738 ([đã triển khai](tag-discovery-design.md#738--lọc-thẻ-hai-cấp-reader-footer)): Web dùng `parent`, `next_cursor`, deep link con; duyệt design r1 và kiểm IME/screen reader hệ điều hành là gate riêng.
- #739 ([đã triển khai trên scratch](taxonomy-playground.md)): nguồn AI (bảng riêng), generation, kill switch; `decide_override` đã nhận trạng thái không có AI. `REAL_AI=NOT_RUN`, `PUBLIC_AI_PROJECTION=OFF`.
