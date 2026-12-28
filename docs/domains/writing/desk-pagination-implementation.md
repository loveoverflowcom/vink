# Bàn viết: tìm toàn bộ nháp và phân trang (#201)

**Consumer hiện hành sau #221/#222:** Web đọc `/api/v1/author/works`, giữ paging 24/240 nhưng đã bỏ resume/Recent/1. `/drafts` giữ compatibility; mô tả Viết tiếp ở evidence #201 bên dưới là lịch sử. [Owner hiện tại](author-feedback-implementation.md). Lựa chọn kỹ thuật được ghi để review tại [VDR-DESK-PAGINATION@r1](../../decisions/proposals/discovery/VDR-DESK-PAGINATION.r1.toml), **PENDING**, không signoff mới.

Từ #214, consumer Bàn viết dùng [author-work read-model](author-feedback-implementation.md) để gồm cả
tác phẩm không có draft và trạng thái/counters công khai. API `/drafts` và bằng chứng lịch sử
#201 dưới đây giữ nguyên phạm vi; không dùng chúng thay bằng chứng #214.

Owner yêu cầu: [UX-03, WR-01/03](../../product/requirements.md),
[issue #201](https://github.com/loveoverflowcom/vink/issues/201),
[contract API](../../../services/vink-app/contracts/http/v1/README.md#danh-sách-nháp-riêng-201).
Base khảo sát `ebbde221583360b3b059b00aca696ad68b0595f8`, sau #210/#200.
Registry được query lại tại `4ae44ab` bằng `cargo xtask decision query READ-02-CHOICE-01`: snapshot
`f2f2e49cf0c079e71729722841b8e2f50b5d714dc8a87f209700dd47c0e4c1a8`;
`READ-02-CHOICE-01@r1` vẫn `DESIGN_PROPOSED`, chỉ áp public reads; source
`docs/domains/public-reading/read-freshness.md:49` tại import `630e80a9`.

## Phạm vi và trạng thái

Luật sản phẩm giữ nguyên nháp riêng, create/save/version/CAS và lost-ACK recovery.
Issue cho phép chọn kỹ thuật trong scope; đây không phải signoff hoặc ADR `Accepted`.
Mức triển khai hiện tại: `core` + `persistence-api` + `web`; consumer dùng coordinator
[#212/#202](https://github.com/loveoverflowcom/vink/pull/212), merge `73fdbe0` trên develop
được tích hợp bằng `c45fee3`. UI gửi query/sort/limit/cursor rõ ràng, không lọc local. Không native/offline write,
không full-text search, không đưa nháp vào public cache.

## Lựa chọn và owners

| Choice | Chọn và lý do | Đánh đổi / kiểm |
| --- | --- | --- |
| CHOICE-01 | A: cùng `/drafts`, giữ `drafts`, thêm `next_cursor` tùy chọn; không tham số giữ Recent/100 | Fixture cũ + trang mới, cả old/new decoder; reject field lạ/lặp, cursor scope và no-store |
| CHOICE-02 | A: `working_drafts.desk_title_key` generated/stored do PostgreSQL duy trì | Rewrite/backfill bảng một lần; tính key lúc ghi, không mỗi lần đọc. Chưa thêm index riêng; số đo bên dưới |
| CHOICE-03 | B: Tải thêm, phần hiển thị tối đa 10 trang × 24; Xem phần tiếp theo khi còn cursor | [LayoutSpec](desk-pagination-design.md); dùng PageChain/ReadOwner đã merge từ #202, không dựng coordinator song song |

- Domain: [draft_query.rs](../../../services/vink-app/src/domain/draft_query.rs) sở hữu giới hạn,
  gập khóa, Recent/Title và cursor v1 bound principal/query/sort/limit.
- Application: [drafts.rs](../../../services/vink-app/src/application/drafts.rs) xác thực actor
  trước store; port `DraftStore::search_drafts`. `list_drafts` cũ gọi cùng use case mặc định.
- Adapter: [drafts.rs](../../../services/vink-app/src/persistence/drafts.rs) chỉ một SQL statement
  lấy summary, order/filter trước limit+1. `work_id` phá hòa; Title dùng `COLLATE "C"` như
  thứ tự chuỗi Rust, không phụ thuộc locale database. Không `OFFSET` hoặc N+1 từ application.
- Migration [20261120000000](../../../services/vink-app/migrations/20261120000000_draft_search.sql)
  dùng NFD + bảng translate sinh từ toolchain/`unicode-normalization` đang pin. Chín canonical
  decomposition mới hơn PostgreSQL 17 có supplement; test so mọi scalar bị biến đổi với Rust.
  Không dùng `vink_search_key` của public discovery vì nó bỏ dấu câu và tìm prefix từ.
  [Generator](../../../services/vink-app/examples/draft_search_migration.rs) tái tạo SQL;
  nâng Unicode phải kiểm parity và viết migration mới, không sửa migration đã áp dụng.
- HTTP: [decoder](../../../services/vink-app/src/http/drafts.rs) giới hạn URL và decode nghiêm;
  request trace chỉ ghi method/path, không query có tiêu đề/cursor. Không thay create/save.

## Consumer Web

[DeskWorks](../../../apps/vink-web/src/pages/desk/works.rs) tách input đang gõ khỏi query đã submit;
scope gồm session-generation/query/sort/limit. Ticket cũ bị bỏ cả A→B→A. Mọi request đi qua
transport `no-store`; chỉ summary nằm trong memory của route, không SSR/public cache/storage.
Delta [#213](https://github.com/loveoverflowcom/vink/issues/213): head và append mỗi intent chỉ một GET
page 24; bỏ resume và Recent/1. First-use dựa trên head không lọc thành công rỗng; query miss
không suy corpus rỗng. Search giữ node cả khi empty/loading/error; create không dựa vào resume.
Không tải body theo card. Session đổi xóa dữ liệu cũ, còn lỗi tạm thời giữ kết quả cùng scope.

Delta #259: hai empty slots dùng `ui::empty_state::{EmptyArtwork, EmptyState}` đã nhập ở #258;
`FirstDraft` chỉ cho successful unfiltered empty head không continuation, `NoResults` cho tìm
không khớp. Không fork asset/CSS/pipeline. Giữ result status, create owner/uncertainty, input,
privacy và error/stale panels; PageChain vẫn từ chối empty page có continuation. Xem
[LayoutSpec](desk-empty-state.md). Không đổi lifecycle/Quint/API/SQL.

[AuthorWorkPages](../../../apps/vink-web/src/author_works/paging.rs) là adapter DTO cho `accept_page`,
không sở hữu transport hoặc coordinator khác; [`AuthorWorkReads`](../../../apps/vink-web/src/author_works/read_state.rs)
giữ trạng thái đọc, lỗi refresh/append và quyền của scope trong cùng một commit. Tối đa 10 trang × 24 mục trong một phần;
“Xem phần tiếp theo” chỉ thay phần cũ sau khi trang kế tiếp được chấp nhận. Cursor/data cùng
commit, failed page không tiến cursor; duplicate/loop/oversize yêu cầu tải lại. Refresh hợp lệ
thay toàn chain và bỏ tail, giữ input node/selection; anchor theo work ID được giữ nếu còn
ở head mới. Mục di chuyển hoặc bị loại khỏi head không có snapshot/anchor xuyên mọi trang.

[LayoutSpec](desk-pagination-design.md) giữ R6/Quiet Lavender và shared primitives.
Create/save/CAS/leave guard/editor không đổi; create uncertain chỉ được mở lại bởi GET thành
công và intent tạo thêm rõ ràng. Unit adapter kiểm bound, invalid page, head supersedes append
và scope/session A→B→A. Khi nút Tải thêm đang giữ focus bị thay bởi Tải lại từ đầu,
focus chuyển tới nút phục hồi sau render; không chuyển nếu người dùng đã sang ô khác.

## Bằng chứng

Query plan, bằng chứng local, đối chiếu acceptance #201 và review UI:
[bản tại `97c59f88`](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/domains/writing/desk-pagination-implementation.md#query-plan-experiment).
