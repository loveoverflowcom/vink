# Ấn (Reputation V1) — registry triển khai và bàn giao

## Bàn giao Web R1 (29/11/2026)

[LayoutSpec Search và Xếp hạng](../discovery/search-reputation-r1.md) ghi P1=B,
P2=A và gate mặc định tắt. PR 01 (#676/#677) sở hữu Search và điều hướng. PR 02
([#678](https://github.com/loveoverflowcom/vink/issues/678)) sở hữu điểm hồ sơ,
bảng và điểm hiển thị additive trong cùng generation Growth. Worker lưu thêm
`rating_micros` cho ứng viên Growth kỳ mở. Kỳ đóng giữ biểu diễn lịch sử. Trạng thái hiện
hành của hợp đồng đọc và gate hiệu năng giữ theo registry bên dưới.

Epic [#600](https://github.com/loveoverflowcom/vink/issues/600). Yêu cầu: [PRD §19](../../product/requirements.md#19-điểm-vink-reputation-v1)
REP-01..14. Đặc tả: [miền](specification.md), [SR-01](scoring-research.md),
[Hợp đồng API](../../../services/vink-app/contracts/http/v1/reputation.md).

## 1. Bốn chiều trạng thái

| Chiều | Trạng thái hiện tại |
| --- | --- |
| Sản phẩm | [VDR-REPUTATION@r1](../../decisions/proposals/reputation/VDR-REPUTATION.r1.toml) Q01..Q44 `PRODUCT_CONFIRMED` — [signoff](../../decisions/signoffs/reputation/VDR-REPUTATION.r1.toml) ngày 28/11/2026, SHA-256 `2c009b7ca218269251edc6bf363914e5c1d4123cbfd49c18f4820231ba0cc3ee`. |
| Kiến trúc | [VDR-REPUTATION-CONTRACT@r1](../../decisions/proposals/reputation/VDR-REPUTATION-CONTRACT.r1.toml) K1..K9 `PROVISIONAL` — [signoff](../../decisions/signoffs/reputation/VDR-REPUTATION-CONTRACT.r1.toml), SHA-256 `7d60f8ae7ed146e033ce8ed352feaf6ac1798fd041693692500a2277231b0963`. Mỗi lát chứng minh lựa chọn của mình; chưa `Accepted`. |
| Triển khai | `core` từ #644: `services/vink-app/src/domain/reputation` (công thức fixed-point, entitlement/anchor, máy Q41, lịch, maturity, gate bảng). Outbox nguồn (#645): migration `20261208000000_reputation_outbox`, producer Thấm/Ưng, trigger marker, `vink-app reputation status|activate|deactivate`. Projection (#646): consumer `vink-worker`, entitlement/ledger/profile, maturity, `vink-app reputation backfill|reconcile|correct`. Thống kê kỳ (#647): worker dựng snapshot và dọn lịch sử. API đọc #648 dùng projection và snapshot. Người nhận chỉ là thành viên (#1295, [mục 4g](#4g-người-nhận-là-thành-viên-1295)). |
| Bằng chứng | SR-01 tổng hợp, unit/golden/Quint/Kani cho pure core (mục 4). PostgreSQL S05 và đo worker 10.000 hồ sơ ở [mục 4d](#4d-thống-kê-kỳ-s05-647). HTTP và qualification tải hỗn hợp ở mục 4f. |

<!-- vdr: active VDR-REPUTATION@r1 -->
<!-- vdr: active VDR-REPUTATION-CONTRACT@r1 -->

Không công khai runtime trước bằng chứng privacy/performance của S06 ([#648](https://github.com/loveoverflowcom/vink/issues/648)).

## 2. Audit nguồn — develop@b69f34bc (28/11/2026)

| Nguồn | Hiện trạng | Hệ quả cho Reputation |
| --- | --- | --- |
| Ghi Thấm/Ưng — `persistence/endorsement.rs` `set_endorsement` | Một transaction: publication `FOR SHARE` → thread → comment → principal (`require_active`) → advisory lock theo command key → dòng endorsement `FOR UPDATE` → activation Notifications. Ghi `work_endorsements`/`comment_endorsements` (`selected`, `version`, `accepted_order`, `updated_at = now()`) và `endorsement_receipts` (`created_at = now()`). | S03 ghi outbox ở cuối transaction này khi `version` đổi; thời điểm accepted là `now()` của transaction, trùng receipt. Không đổi thứ tự khóa. |
| Receipt endorsement | Append-only, khóa `(actor_id, command_key)`, có `committed_version/order`; no-op cũng có receipt (order tăng, version giữ). Không có sequence toàn cục. | Không dùng receipt làm cursor. Q32: chỉ version đổi là chuyển trạng thái; receipt là bằng chứng backfill. |
| DEL-05 — `persistence/account_deletion.rs` `purge_principal` | `UPDATE` trực tiếp `selected = false`, `version + 1`, `accepted_order + 1`, `updated_at = clock_timestamp()` cho mọi Thấm/Ưng của actor; **không ghi receipt**; phát retraction Notifications. | Sự kiện trung tính terminal riêng, ghi cùng transaction purge; không suy ra từ receipt. |
| Publication — `publications`, `work_publications` | Con trỏ revision công khai hiện hành; `audience`, `lifecycle` (`active`/`author_deleted`/`removed`), `hidden_revision_id`, `generation`. Thấm chỉ ghi được trên revision hiện hành công khai. | Event trung tính khi con trỏ, audience, lifecycle hoặc hidden revision đổi. Revision bị thay thế vẫn là anchor (Q19). |
| Nhận xét — `comments` | `review` (`pending`/`approved`/`rejected`) và `removal` (`author`/`moderation`, terminal). Ưng chỉ nhận được khi tác phẩm công khai và nhận xét đã duyệt, còn hiện diện. | Event trung tính khi `review` hoặc `removal` đổi, và khi tác phẩm đổi trạng thái công khai. |
| Standing — `principal_suspensions`, `principal::require_active` | Một dòng active = đình chỉ toàn bộ; mọi request mất authority. Không có loại hạn chế một phần. | Người nhận bị đình chỉ: ẩn khỏi đầu ra công khai (Q08). Actor bị đình chỉ: tương tác cũ giữ nguyên (Q14). |
| Tuổi principal | `principals.created_at timestamptz NOT NULL DEFAULT now()`, ghi khi tạo principal (`persistence/provisioning.rs`, `dev_seed.rs`). | Nguồn Q30 có sẵn trong App, không cần Identity. Principal cũ có `created_at` lúc tạo dòng. |
| Xóa người nhận — `account_deletions` | Fence vĩnh viễn theo `principal_id`, purge hồ sơ. | Purge projection/index/cache cá nhân, loại khỏi mọi kỳ (Q21). |
| Notifications — `notification_events` | Producer Thấm (#346) và Ưng (#365) qua activation gate, retention và relay sang service riêng. | Không phải authority: có thể tắt, không phủ lifecycle, retention khác. |
| Outbox thảo luận — `discussion_events/deliveries` | Mẫu claim/lease/retry trong `vink-worker`. | Tham khảo mẫu claim; không dùng chung bảng. |
| Worker — `bin/vink-worker.rs` | Các loop được giám sát và pass dọn dẹp mỗi giờ. | S04/S05 thêm consumer, maturity, snapshot/expiry vào cùng tiến trình. |
| Đọc hồ sơ — `http/profile.rs` | Hồ sơ tác giả công khai. | Sau khi xác định handle, Web đọc Ấn và hạng từ route riêng trong `http/reputation.rs`. Hạng dùng lại bảng Rating tuần qua `persistence/reputation_read.rs`. Phép đo tải S06 chưa bao gồm lượt đọc bảng trên hồ sơ. |

## 3. Lát triển khai

| Lát | Issue | Phạm vi | Gate |
| --- | --- | --- | --- |
| REP-S01 | [PR #601](https://github.com/loveoverflowcom/vink/pull/601) | SSOT, SR-01, audit nguồn, hai proposal + signoff | Xong khi #601 merge |
| REP-S02 | [#644](https://github.com/loveoverflowcom/vink/issues/644) | `domain::reputation`: công thức fixed-point, entitlement/anchor, eligibility, máy Q41, lịch, golden vectors, Quint + replay, Kani | `core`; không I/O |
| REP-S03 | [#645](https://github.com/loveoverflowcom/vink/issues/645) | Migration, outbox Reputation ghi cùng transaction ở mọi nguồn trong mục 2, công tắc activation | `persistence-api` (outbox) |
| REP-S04 | [#646](https://github.com/loveoverflowcom/vink/issues/646) | Consumer `vink-worker`, projection hiện hành, maturity Q42, backfill Q33, correction CLI Q38, rebuild/reconcile | `worker-provider` (projection) |
| REP-S05 | [#647](https://github.com/loveoverflowcom/vink/issues/647) | Credit tuần/tháng, Top Rating/Top Growth, snapshot/dự phòng/rebuild, retention/expiry | S04 merged |
| Recovery | [#665](https://github.com/loveoverflowcom/vink/issues/665) | Phục hồi I/C từ nguồn, checkpoint và coverage từng lịch | PostgreSQL scratch, CLI operator |
| REP-S06 | [#648](https://github.com/loveoverflowcom/vink/issues/648) | HTTP đọc, privacy/cache/cursor, qualification PG + HTTP, benchmark, runbook | Backend trong [#672](https://github.com/loveoverflowcom/vink/pull/672), mặc định tắt; gate công khai AC-07 còn mở (mục 4f) |

Phụ thuộc tuần tự S01 → S02 → S03 → S04 → S05 → S06. Design, Leptos Web và CMP thuộc epic khác.

## 4. Bằng chứng S01

| Lệnh / kịch bản | Kết quả | Boundary |
| --- | --- | --- |
| `cargo xtask decision validate` | PASS (ghi SHA nguồn trong PR) | Registry |
| `cargo xtask decision propose VDR-REPUTATION new …`, `… VDR-REPUTATION-CONTRACT new …` | SHA-256 `2c009b7c…`, `7d60f8ae…` | Registry |
| `cargo xtask decision signoff VDR-REPUTATION@r1 …`, `… VDR-REPUTATION-CONTRACT@r1 …` | `PRODUCT_CONFIRMED`, `PROVISIONAL`; `current: true` | Registry |
| `python3 -I services/vink-app/bench/reputation-sr01/qualify.py` (hai lần) | Cùng output; 0 sai lệch f64 trên 10^6 cặp; khoảng cách micro nhỏ nhất 4,8 × 10^-7 | Tổng hợp, không phải code Rust |

Không chạy Quint, Kani, PostgreSQL, HTTP hay benchmark trong S01; chúng thuộc S02..S06.

## 4a. Pure core S02 (#644)

| Owner | Quy tắc |
| --- | --- |
| `domain/reputation/formula.rs` | `score_v1`: ln nguyên fixed-point 96 bit (atanh), trường hợp R nguyên tính chính xác; `ComponentCount` [0, 2^40), `ScoreMicros::display`, `GrowthTenths::of` checked. |
| `domain/reputation/calendar.rs` | Tuần thứ Hai / tháng lịch UTC+07:00, [start, end), `first_full_period` (Q33), `maturity_threshold` (Q30). |
| `domain/reputation/credit.rs` | Máy Q41 `Unstarted/Unseen/Active/WithdrawnPending(p)/Burned`, khởi động lười tại kỳ đầy đủ đầu tiên (baseline), kẹp kỳ đơn điệu. |
| `domain/reputation/entitlement.rs` | `apply(record, cause, facts, periods)`: so effective đã lưu với facts đọc lại; Community/Neutral/Terminal/Maturity → delta hiện hành và hai bước credit. Caller áp maturity trước sự kiện sau ngưỡng của cùng actor. |
| `domain/reputation/board.rs` | `rating_admits`, `qualify_growth` (≥ 3 actor net dương, gom theo actor), `RatingKey`/`GrowthKey`. |

[Đọc bảng theo yêu cầu và nguồn kiểm chứng](README.md#bang-chung).

Bộ sinh golden phải xử lý chính xác lũy thừa của 11: Decimal 60 chữ số cho f(1 610 500) = 4,999…9 và làm
`floor` hụt một micro; đường Rust và `qualify.py` đều tính các điểm này bằng số nguyên.

## 4b. Outbox nguồn S03 (#645)

| Nguồn | Cách ghi | Nội dung |
| --- | --- | --- |
| Thấm/Ưng — `persistence/endorsement.rs` | Rust, cuối transaction, chỉ khi version đổi; khóa cuối là `reputation_activation` FOR KEY SHARE | `tham`/`ung`: actor, người nhận, anchor, selected/version/order, `accepted_at = now()` (trùng receipt), ngữ cảnh as-of: work public, hidden revision, comment public |
| `publications` (INSERT/UPDATE/DELETE), `work_publications` (audience, lifecycle, pointer, hidden) | Trigger AFTER ROW | `work`: work public, hidden revision as-of |
| `comments` (review/removal) | Trigger AFTER ROW | `comment`: approved và còn hiện diện |
| `principal_suspensions`, `account_deletions` | Trigger AFTER ROW | `principal`: đình chỉ toàn bộ, đã xóa (DEL-05 terminal, purge người nhận) |

Trigger chạy sau khi câu lệnh đã khóa dòng, nên marker được đánh số sau mọi giao dịch Thấm/Ưng đang giữ dòng
đó FOR SHARE: với giao dịch xung đột, thứ tự `id` là thứ tự commit. Purge DEL-05 không phát event cho từng
endorsement; marker `principal_deleted` đến sau các endorsement đang chạy của actor vì xóa tài khoản khóa dòng
principal trước. Activation tắt → không ghi gì; bật/tắt có audit trong `reputation_activation_changes`.
Rollback: `migrations-rollback/20261208000000_reputation_outbox.down.sql` từ chối khi đang bật hoặc còn event.

| Lệnh | Kết quả | Boundary |
| --- | --- | --- |
| `cargo check -p vink-app --tests`, `cargo clippy -p vink-app --lib --bins --tests -- -D warnings` | PASS | compile/lint |
| `cargo xtask verify postgres` (gồm `tests/postgres/reputation_outbox.rs`, 7 test), `verify quick` | NOT_RUN: dừng theo yêu cầu chủ sản phẩm, chờ verify lại | PostgreSQL |
| Đo overhead ghi Thấm trước/sau (AC-07 #645) | NOT_RUN | scratch DB |

## 4c. Projection S04 (#646)

Migration `20261209000000_reputation_projection`: `reputation_readiness`, facts as-of (`reputation_work_facts`,
`reputation_comment_facts`, `reputation_principal_facts`), `reputation_anchors` (Thấm theo revision, có fence
order), `reputation_entitlements` (hai máy Q41), `reputation_profiles` (I, C, `score_micros`), `reputation_ledger`
(net mỗi entitlement mỗi kỳ ∈ {−1, 0, 1}) và `reputation_corrections` (append-only).

| Owner | Hành vi |
| --- | --- |
| `persistence/reputation_projection.rs` `consume_batch` | Khóa advisory một batch, event theo `id`, áp `entitlement::apply`, xóa event trong cùng transaction; maturity trước sự kiện sau ngưỡng của actor và quét actor bị giữ. |
| `backfill` | REPEATABLE READ khi producer đang bật: facts, anchor, entitlement, profile; xóa event mà snapshot đã phản ánh; đặt `ready_at` và kỳ đầy đủ đầu tiên. Từ chối khi chưa bật hoặc đã sẵn sàng. |
| `reconcile` | Đếm lại I/C từ entitlement hiệu lực, báo lệch, `fix` ghi lại. |
| `correct` | Phạm vi `impact|contribution:<actor>:<target>` hoặc `pair:<actor>:<recipient>` tại lúc apply; retire (Terminal), xóa ledger của entitlement (viết lại lịch sử), audit, idempotent theo key; số nguồn không đổi. |
| `reputation_worker.rs` | Vòng lặp trong `vink-worker`, `VINK_WORKER_REPUTATION=disabled` để dừng. |

Thứ tự vận hành: `vink-app reputation activate <note>` → `vink-app reputation backfill dry-run` → `… apply`
→ worker tự áp event; `vink-app reputation reconcile check` định kỳ. Tắt khẩn: `deactivate` (producer) và
`VINK_WORKER_REPUTATION=disabled` (consumer). Runbook cửa đọc ở mục 4f.

Maturity chạy theo thời điểm nguồn. Trước marker đổi khả năng đọc, worker áp các maturity đến hạn
khi facts cũ còn hiệu lực. Một lượt quét tối đa 100 actor; marker còn trong hàng đợi khi cần lượt kế.
Quét nền lấy mốc nhỏ nhất của các event còn nợ. Phục hồi sau tắt producer được mô tả ở §4e.

| Lệnh | Kết quả | Boundary |
| --- | --- | --- |
| `cargo clippy -p vink-app --lib --bins --tests -- -D warnings`, `cargo check -p vink-app --tests` | PASS | compile/lint |
| `cargo xtask verify postgres` (gồm `tests/postgres/reputation_projection.rs`, 6 test), `verify quick` | NOT_RUN: dừng theo yêu cầu chủ sản phẩm, chờ verify lại | PostgreSQL |

## 4d. Thống kê kỳ S05 (#647)

Worker thử dựng bảng mỗi 30 giây. Kỳ mở lấy điểm hiện hành từ projection và credit từ ledger.
Sau 5 phút hoặc khi quyền thay đổi, worker tạo generation mới. Kỳ đóng chờ 10 phút sau ranh
giới và chờ xử lý các event, maturity trước ranh giới đó. Log delta có thời điểm accepted
cho phép trừ ngược I/C của toàn quần thể về cuối kỳ. Với DB đã backfill trước migration
S05, kỳ đủ coverage bắt đầu từ ranh giới tuần/tháng đầu tiên sau khi cài migration.

Worker lưu 100 hạng và 50 dự phòng. Đình chỉ, gỡ đình chỉ, thay đổi trạng thái hồ sơ, xóa
người nhận hoặc correction làm hết hiệu lực generation cũ ngay trong transaction nguồn.
Worker dựng lại cả quần thể theo quyền hiện hành. Hết hạn theo lịch Việt Nam sau 52 tuần
hoặc 12 tháng đã đóng. Mỗi lượt dọn có giới hạn số dòng.

Khi nâng từ S04, dừng worker S04 trước khi migrate, rồi khởi động worker S05. Producer đang
bật tiếp tục ghi outbox trong lúc chuyển phiên bản. Worker cũ không ghi delta log. Mốc đầu của
từng lịch là boundary đầy đủ đầu tiên tại hoặc sau cả readiness và `history_from`.
`reputation_statistics_coverage.history_until` ghi lần producer dừng sau backfill. Bật lại
producer vẫn cần khôi phục coverage trước khi công bố kỳ giao hoặc nằm sau khoảng thiếu.
Nếu S04 đã sẵn sàng nhưng thiếu bằng chứng thứ tự các lần tắt cũ, migration giữ mốc tắt sớm nhất.

Khi thứ tự authority tiến nhưng timestamp lùi qua boundary và làm đổi credit hoặc điểm,
`reputation_period_gaps` ghi các kỳ còn retention có kết quả chưa xác định trên từng lịch.
Reader S06 cần kiểm coverage, gap, `stale`, visibility của generation và quyền hiện hành
trước limit/cursor. Kỳ thiếu chứng cứ trả `incomplete`. DEL-05 của actor giữ credit lịch sử
khi được phép nhưng loại actor khỏi ngưỡng Q43. Xóa người nhận, correction hoặc reconcile
sửa drift vô hiệu hóa bảng chịu ảnh hưởng. Sau khi backout Recovery theo §4e, rollback S05 khi worker dừng và producer đã tắt, theo
thứ tự `20261210010000` rồi `20261210000000`.

### Số đo worker trên PostgreSQL scratch

Ngày 29/11/2026, Mac mini arm64, macOS 15.6, PostgreSQL 17.11, build test không tối ưu tại
`fc10596b74b4471002ec412651418958bf2b91e0`. Fixture `tests/postgres/reputation_statistics.rs`
của `vink-app` seed projection cho 10.000 hồ sơ. Mỗi hồ sơ có một Impact cũ và ba actor net
dương trong tuần/tháng đang mở. Dữ liệu gồm 30.000 dòng delta và 60.000 dòng ledger. Trên cụm
scratch này, dung lượng các bảng gồm cả index lần lượt là 7.241.728 và 14.376.960 byte.

| Phép đo | Quan sát |
| --- | --- |
| Scheduler mặc định của tiến trình `vink-worker` | Growth tuần, generation 1 và 2, `as_of` 02:40:10.717989 và 02:45:22.299854 UTC. Chênh 311,582 giây. Mỗi generation có 10.000 ứng viên, lưu 150 hàng. |
| Thời gian bên trong lượt refresh | Chốt 2 kỳ và dựng snapshot cho tuần/tháng 221 ms. Dựng lại 1 tuần đã chốt 75 ms. Dựng snapshot kế tiếp cho tuần/tháng 169 ms. |
| Hàng đợi của consumer | Từ accepted tới khi một kết nối khác quan sát được marker đã áp dụng, tối đa 594 ms cho marker chờ lúc worker khởi động/chốt kỳ và 57 ms cho marker chèn trong truy vấn dựng lại. |

Tái lập với một `DATABASE_URL` PostgreSQL scratch cho SQLx. Test chạy binary thật theo đồng hồ
thật, đợi hai generation và ghi JSON thời gian của worker. Số liệu là một lần chạy với
read model tổng hợp. #648 phụ trách p95 của producer, WAL và tải hỗn hợp qua HTTP.

```sh
./tools/local-budget run --low-disk -- cargo test -p vink-app --test postgres measure_statistics_worker -- --ignored --nocapture
```

## 4e. Phục hồi sau gián đoạn producer (#665)

Khi đã backfill, lần tắt đầu tiên ghi epoch và mốc thiếu vào cùng transaction cutover.
Một writer bắt đầu trước lúc tắt và hoàn tất khi producer đã tắt có thể kéo mốc về thời điểm
transaction của nó. Worker xử lý tiếp nợ của epoch trước cùng các maturity tới mốc này. Event
của epoch mới chờ checkpoint. Lệnh `vink-app reputation coverage` liệt kê kỳ mở và 52 tuần,
12 tháng đã đóng theo lịch Việt Nam. `current incomplete since` cho biết projection còn thiếu.

| Bằng chứng của kỳ | Kết quả sau phục hồi |
| --- | --- |
| Kỳ nằm trọn trong lịch sử đã biết trước gián đoạn, trong retention | Giữ ledger Q41. Delta bù tại checkpoint cho phép dựng lại Rating đúng `as_of` cuối kỳ. DEL-05 và correction vẫn có hiệu lực. |
| Kỳ giao từ mốc thiếu đến snapshot nguồn | `incomplete` cho lịch bị ảnh hưởng. Mốc đầu tính cả timestamp sớm của event còn nợ. Mốc cuối là snapshot phục hồi, có thể muộn hơn lần bật lại producer. |
| Kỳ đầy đủ sau checkpoint | `covered` khi lịch đã qua Q33 và kỳ có đủ bằng chứng. Nếu một entitlement còn mơ hồ phát sinh chuyển trạng thái có thể đổi credit, worker ghi gap cho kỳ của lịch tương ứng. |
| S05 đã có gap khi nâng schema | Thiếu fence epoch và bằng chứng về writer cũ. Phục hồi dùng readiness làm cận bảo thủ cho phần lịch sử chưa chứng minh. |

**Quy trình operator**

1. Sao lưu App DB theo quy trình hiện hành. Dừng worker phiên bản cũ trước khi migrate.
   Khi producer đã tắt rồi bật lại, chạy `vink-app reputation status` và `vink-app reputation coverage`.
   Giữ cửa sổ từ lúc bật lại đến checkpoint ngắn để giảm số kỳ cần giữ ở trạng thái thiếu.
2. Chạy `vink-app reputation recover dry-run`. Khi lệnh báo còn nợ trước lúc tắt, để worker
   chạy rồi thử lại. Khi khóa projection đang bận, có thể dừng riêng worker Reputation sau khi
   đã xử lý nợ. Dry-run thực hiện cùng phép dựng rồi rollback toàn bộ. Đọc epoch, mốc thiếu,
   snapshot, số event phản ánh, số thay đổi I/C và số profile sửa.
3. Chạy `vink-app reputation recover apply`. Lệnh dùng một snapshot REPEATABLE READ, cùng khóa
   advisory với worker/correction, và giữ khóa chia sẻ trên activation. PostgreSQL 17 giới hạn
   chờ khóa 3 giây và transaction 120 giây. Phép dựng xử lý theo tập trong PostgreSQL và đếm
   profile theo trang 256 dòng. Cách làm này tránh lưu thêm bản sao đầy đủ của projection và ledger.
   Khi transaction lỗi, lần sau bắt đầu từ checkpoint đã commit. Với dữ liệu vượt cửa sổ thời
   gian, giữ gate đóng và diễn tập trên bản restore trước khi chọn cửa sổ hoặc cách dựng khác.
4. Khởi động lại worker nếu đã dừng, chạy `reconcile check` và `coverage`. Sau mất kết nối lúc
   commit, đọc checkpoint và chạy lại `recover apply` nếu cần. Cùng gap chỉ được chốt một lần.
   Event commit sau snapshot vẫn được worker áp theo thứ tự nguồn, kể cả khi có ID thấp hơn
   hàng đã phản ánh. Nếu timestamp đi ngược qua checkpoint, worker đánh dấu từng kỳ chịu ảnh hưởng.
   Correction mới đợi phục hồi xong mới xác định tập entitlement.
5. Để quay lại S05, dừng worker, tắt producer, giữ bản sao lưu rồi chạy
   `20261211000000_reputation_recovery.down.sql` bằng role migration trong một transaction.
   Script giữ mốc thiếu sớm nhất cho reader S05. Muốn quay lại dữ liệu trước apply, restore
   bản backup nhất quán vào DB biệt lập, kiểm snapshot, outbox, correction, ledger và I/C
   trước khi chọn thủ tục chuyển đổi của hệ thống.

Recovery giữ các entitlement terminal. Đối với máy credit còn đủ bằng chứng, no-op tăng order
vẫn giữ credit khi version được biên nhận xác nhận. ON đầu tiên còn trong outbox có thể replay
khi version, ngữ cảnh tại nguồn, receipt và tuổi actor chứng minh được. Với chuyển trạng thái
bị bỏ lỡ, phép dựng lấy lại I/C theo nguồn hiện hành và lưu riêng mức bất định tuần/tháng.
API kiểm coverage của từng lịch, nợ event/maturity trước `as_of`, trạng thái stale,
version, visibility, quyền hiện hành và retention trước khi trả trang đầu hoặc trang có cursor.

## 4f. API đọc và vận hành S06 (#648)

Cửa đọc độc lập với producer và worker. Tất cả profile mặc định `VINK_REPUTATION_READS=disabled`. App hiện hành đọc điểm bằng một câu SQL; trang bảng đọc snapshot/coverage/quyền trong một transaction. `application::reputation` sở hữu DTO, `domain::reputation::board` sở hữu loại bảng, `persistence::reputation_read` sở hữu SQL, `http::reputation` sở hữu route và mã trạng thái. [Hợp đồng API](../../../services/vink-app/contracts/http/v1/reputation.md)

1. Giữ cờ đọc đóng trong suốt cutover. Sao lưu, dừng worker cũ, áp migration bằng migrator và khởi động worker tương thích. Migration bổ sung chỉ mục deadline maturity, đánh dấu các snapshot cũ cần refresh. Kiểm tra role runtime và tình trạng schema theo quy trình App.
2. Trên môi trường được duyệt, chạy `vink-app reputation activate <note>`, rồi `backfill dry-run`, `backfill apply`, `status`, `coverage` và `reconcile check` (cùng tiền tố `vink-app reputation`). Giữ producer chạy trong lúc worker đuổi kịp. Kỳ một phần chờ ranh giới đầy đủ của từng lịch. Với producer gián đoạn, làm theo mục 4e.
3. Với drift, kiểm kết quả `reconcile check` trước khi dùng `reconcile fix`. Với correction có thẩm quyền, dùng `correct dry-run <key> <scope> <note>` rồi `correct apply` cùng khóa/phạm vi sau khi đối chiếu kết quả. Worker dựng lại kỳ stale; kiểm `coverage` và đọc lại bằng cursor mới. Sau lỗi commit không rõ kết quả, kiểm audit/checkpoint trước khi retry.
4. Chỉ mở cửa đọc sau khi chủ vận hành chấp thuận bằng chứng privacy và performance trên workload thích hợp. Diễn tập cục bộ bật cờ App và khởi động lại tiến trình đọc. Dừng khẩn bằng cách đặt lại cờ `disabled` trên mọi App và khởi động lại. Giữ producer/worker chạy nếu chỉ cần ngừng đọc. Khi bắt buộc dừng producer, ghi note và áp dụng quy trình recovery.
5. Khi lùi riêng schema S06 trên bản restore, tắt cửa đọc, dừng worker và chạy `20261212000000_reputation_read.down.sql` trong một transaction bằng migrator. Triển khai lại migration để tái lập chỉ mục trước khi chạy binary S06.

Qualification dùng PostgreSQL scratch và dữ liệu tổng hợp trên loopback. `cargo xtask verify postgres app --filter reputation` kiểm router, recovery và nguồn. `cargo test -p vink-app --test postgres reputation_load -- --ignored --nocapture` đo hai writer Thấm, hồ sơ và bảng trên 10k/100k tác giả. Phép đo producer riêng dùng tám vòng xen kẽ, 100 lượt warmup và 1.000 lượt ghi kèm 1.000 lượt đọc hồ sơ mỗi vòng; worker dừng. Phép đo tải hỗn hợp chạy worker theo batch 64 mỗi 20 ms, có sampler riêng, ghi WAL của cluster và mẫu đợi khóa. Fixture fan-out dùng 2.000 entitlement hiệu lực của một tác phẩm; một HTTP unlike đồng thời và marker kế tiếp. Chạy qua `tools/local-budget run --low-disk`. Bằng chứng và trạng thái gate theo [#648](https://github.com/loveoverflowcom/vink/issues/648). Mức 1 triệu chưa đo; 100k là giới hạn của lượt này.

Trên Mac mini tại `81cd5994`, p95 ghi Thấm (µs) ở đối chứng riêng là 1.193 → 1.216 (+1,93%). Khi worker và API đọc cùng chạy, ở 10k là 1.991 → 2.596 (+30,39%), ở 100k là 1.986 → 2.528 (+27,29%). Cả hai tải hỗn hợp đều vượt ngân sách +5%. Một marker thu hồi tác phẩm có 2.000 entitlement hiệu lực mất 848 ms xử lý, lượt ghi đồng thời mất 2.747 µs và marker kế tiếp được quan sát sau 826 ms. Giữ gate hiệu năng mở. Các số đo dùng fixture cục bộ và cỡ mẫu mô tả ở trên.

### Chẩn đoán p95 theo producer, worker và API đọc

[Runner đối chứng](../../../services/vink-app/bench/reputation-http/matrix.py) cấp database SQLx mới cho từng phép đo. Đặt `VINK_TEST_DATABASE_URL` trỏ tới PostgreSQL 17 scratch trên loopback, bật `shared_preload_libraries=pg_stat_statements`, `track_io_timing=on` và `track_wal_io_timing=on`. Chạy từ checkout. Thư mục cha của output phải tồn tại. Mỗi lệnh tạo một thư mục con mới ngoài checkout.

```sh
python3 services/vink-app/bench/reputation-http/matrix.py --authors 10000 --runtime multi --schedule closed --output ../evidence/closed10
python3 services/vink-app/bench/reputation-http/matrix.py --authors 10000 --runtime multi --schedule replay --output ../evidence/replay10
```

Thay `10000` bằng `100000` để xác nhận ở quy mô lớn hơn. `single` dùng executor một luồng của SQLx. `multi` dùng bốn luồng trong cùng tiến trình thử. App và worker triển khai dùng hai tiến trình riêng. Với `replay`, runner lưu thời điểm gửi từng request của một lượt OFF vào `arrivals.json`. Dùng `--arrivals <file>` để phát lại chính trace đó ở revision sau.

Mỗi block có OFF, chỉ producer, producer + worker, producer + đọc và cả ba. Năm block xoay mỗi cấu hình qua năm vị trí. Mỗi cell có hai actor ghi Thấm vào cùng tác phẩm và ba luồng đọc qua TCP. Mỗi luồng hoàn tất 20 request warmup rồi 200 request đo, mỗi luồng chỉ có một request đang chờ. Các lượt có producer bắt đầu đo sau khi đã áp hết 40 event warmup. Khi bật đọc, hai trong ba luồng hồ sơ chuyển sang điểm và bảng. Worker dùng batch 64 và khoảng nghỉ 20 ms như benchmark hỗn hợp ban đầu.

Log lưu thời điểm gửi và thời gian chờ response cho từng request. Với replay, so cả thời điểm gửi thực tế lẫn thời điểm hoàn tất với lịch dự kiến. Khi một request kéo dài, request kế tiếp của cùng actor phải đợi. Theo dõi p95 từng block và p95 gộp, CPU, WAL, số call/thời gian/block I/O theo SQL, trạng thái chờ lấy mẫu và thời gian áp hết event. Cell tắt worker để lại đúng 400 event khi producer bật. Cell bật worker phải áp đủ cả 400.

Tại runtime `a71681c7`, bảng sau ghi p95 của thao tác Thấm qua năm block tải liên tục (µs).

| Tác giả | OFF | Producer | Producer + worker | Producer + đọc | Cả ba | Cả ba so với OFF |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 10k | 1.586 | 1.702 | 1.836 | 1.837 | 1.901 | +19,86% |
| 100k | 1.608 | 1.640 | 1.826 | 1.891 | 1.974 | +22,76% |

Mỗi ô có 2.000 lượt ghi. Trước tối ưu, cùng ma trận đo +21,16% ở 10k và +24,73% ở 100k. Tại 100k với cả ba thành phần, trung vị số lượt SQL giảm 15.794 → 14.788, WAL 1.288.272 → 1.236.032 byte, CPU lấy mẫu của tiến trình thử và backend kết nối 1,08 → 1,00 s. p95 của riêng lượt ghi khi bật là 1.952 → 1.974 µs. Các thống kê cho thấy phần việc SQL giảm. Nguồn của phần trễ còn lại vẫn cần đo thêm ở từng request. Tất cả cell bật worker đã áp đủ 400 event. Cell 100k đầy đủ sau tối ưu mất tối đa 246 ms từ khi tải gửi kết thúc tới lúc worker xác nhận hết event.

Trace 10k dùng lại đúng lịch phát trước/sau tối ưu. Sau tối ưu, p95 thời gian từ lúc gửi đến nhận xong response tăng 4,75% khi gộp mẫu. Bốn trong năm cặp block vượt +5%. Ở 100k, replay đo 1.524 → 1.892 µs (+24,15%) và cả năm cặp đều vượt +5%. Tải phát thực khác nhau dù mỗi cell hoàn tất đủ 400 ghi và 600 đọc. Tại 10k, trace đặt 1.888 ghi/s, trung vị thực phát OFF/đầy đủ là 1.779/1.564 ghi/s. p50/p95 phát trễ là 8,414/28,150 ms và 22,508/44,311 ms. p95 từ lịch tới nhận xong là 28,898/45,197 ms. Tại 100k, mục tiêu 1.873 ghi/s, thực phát 1.842/1.540 ghi/s. p50/p95 phát trễ là 3,649/7,712 ms và 24,182/46,711 ms. p95 từ lịch tới nhận xong là 8,494/47,565 ms. Khi tắt instrumentation SQL/I/O và chạy lại đúng harness cũ, p95 producer riêng tăng 2,36%, còn mixed tăng 32,48% ở 10k và 31,24% ở 100k. Gate tải hỗn hợp còn mở. Bước kỹ thuật tiếp theo là đo thời gian chờ lấy connection, thời gian gửi/nhận từng câu SQL trong một request và chi phí scan roster theo trang trước khi quyết định gộp thêm các bước đọc hoặc thay đổi cách áp batch.

### Thời gian lấy kết nối và từng câu SQL ở request ghi

Trên PostgreSQL scratch 17, chạy lại cùng ma trận 10k, bốn luồng Tokio, lịch liên tục. Đặt `VINK_BENCH_WRITE_TIMING=1` cho một lượt riêng để ghi thời gian SQLx vào bộ nhớ trong từng PUT đo. Xuất dữ liệu sau khi worker đã xử lý xong. Chạy lại cùng lệnh khi bỏ biến môi trường để đo p95 của đường ghi bình thường.

```sh
VINK_BENCH_WRITE_TIMING=1 python3 services/vink-app/bench/reputation-http/matrix.py --authors 10000 --runtime multi --schedule closed --output ../evidence/trace10
python3 -B services/vink-app/bench/reputation-http/write_report.py ../evidence/trace10
```

Trên runtime `b5e23e27`, mỗi cấu hình có 2.000 PUT. p95 acquire (gồm cả kiểm tra kết nối của SQLx) từ 73,5 µs ở OFF lên 80,1 µs khi chạy đủ producer, worker và API đọc. Pool App dùng tối đa 7/10 kết nối, mọi PUT ở hai cấu hình bắt đầu khi còn kết nối rảnh. p95 tổng thời gian các câu SQL trong cùng PUT từ 1.333,3 lên 1.661,9 µs. Trong 20 PUT chậm nhất mỗi cell, thời gian HTTP trung bình tăng 435,1 µs, gồm 11,6 µs acquire, 333,1 µs SQL, 69,9 µs còn lại ở server và 20,5 µs ở ngoài middleware. Trong phần SQL, INSERT outbox tăng 89,8 µs. Subscriber của tiến trình nhận sự kiện SQLx, chỉ ghi số liệu cho PUT có mã ghép mẫu. Thời gian SQLx gồm thời gian PostgreSQL thực thi, truyền và đợi executor. Mẫu này chưa tách được ba phần đó.

Ở lượt đối chứng tắt probe, p95 ghi OFF/đầy đủ là 1.716/1.894 µs (+10,37%), từng cặp block lần lượt +22,10%, +19,20%, +22,29%, −15,18%, +22,18%. Trung vị tốc độ phát thực là 1.896/1.535 lượt ghi/s. Một thử nghiệm chỉ chuyển trang yêu cầu từ PostgreSQL về App sau khi vẫn kiểm toàn bộ roster đã giảm p95 HTTP bảng từ 1.212 xuống 1.111 µs. Trong cùng thử nghiệm, p95 ghi OFF/đầy đủ là 1.580/1.882 µs (+19,11%), cả năm cặp vượt +5%, tốc độ thực 1.835/1.589 lượt ghi/s. Mỗi 200 lần đọc roster vẫn chạm khoảng 60.800 buffer cache, thời gian thực thi SQL trung bình mỗi cell từ 29,36 lên 30,28 ms. Đã bỏ thử nghiệm này. Lượt 100k mới là `NOT_RUN`. Bằng chứng 100k ở lượt trước và quyết định AC-07 vẫn giữ theo SHA đã đo. Hướng cần chủ sở hữu quyết định là giảm số lượt SQL trong giao dịch nguồn hoặc thiết kế lại cách áp batch của worker với phép đo đồng thời chi phí nguồn, độ trễ và recovery.

### Worker theo batch và gate công khai

Worker giữ tối đa một profile đang thay đổi. Mỗi delta vẫn được kiểm tra giới hạn theo thứ tự event, journal và credit tuần/tháng ghi ngay. Đổi người nhận hoặc xóa sẽ chốt profile trước khi tiếp tục. Worker lưu thời điểm accepted nhỏ nhất trong các chuyển trạng thái có hiệu ứng, cùng cờ độc lập cho snapshot mở khi neutral/terminal và cờ dựng lại toàn bộ kỳ đóng khi standing thay đổi. Worker áp hợp các kỳ stale, chốt profile và ACK trong một transaction dưới cùng khóa với refresh. Recovery chốt trước pha đối soát nguồn; correction vẫn xóa lịch sử của đúng entitlement. Hai fixture PostgreSQL đối chiếu batch với từng commit, gây lỗi tại ACK rồi retry, và kiểm xóa người nhận ngay trong batch.

Đối chứng mới dùng cùng runner ở trên, runtime bốn luồng, lịch liên tục, năm block trên mỗi corpus. Trước là `df328030`, sau là `acb62c70`. OFF và đầy đủ có cùng số luồng và số request gửi; tốc độ hoàn thành quyết định lần phát kế tiếp. Bảng ghi p95 service HTTP theo µs, tốc độ phát thực trung vị theo lượt ghi/giây, tổng lượt SQL quan sát bằng pg_stat_statements và WAL toàn scratch trong cell đầy đủ. Hai cột cuối về độ trễ dùng tuổi event lớn nhất lấy mẫu và thời gian drain lớn nhất (ms).

| Corpus · SHA | p95 ghi OFF → đầy đủ | Chênh | Phát thực OFF → đầy đủ | Lượt SQL | WAL, byte | Tuổi / drain, ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 10k · `df328030` | 1.612 → 1.937 | +20,16% | 1.807 → 1.537 | 14.790 | 1.236.320 | 186 / 205,5 |
| 10k · `acb62c70` | 1.576 → 1.927 | +22,27% | 1.839 → 1.561 | 14.004 | 1.120.304 | 141 / 163,2 |
| 100k · `df328030` | 1.586 → 1.935 | +22,01% | 1.836 → 1.578 | 14.788 | 1.237.048 | 198 / 209,3 |
| 100k · `acb62c70` | 1.668 → 1.942 | +16,43% | 1.844 → 1.562 | 14.004 | 1.120.800 | 143 / 163,6 |

10k giảm 9,38% WAL và 786 lượt SQL/cell; 100k giảm 9,40% WAL và 784 lượt SQL/cell. Ở 10k, 400 chuyển trạng thái còn 8 lượt lấy và 8 lượt ghi profile, 8 lượt đánh dấu kỳ và đủ 400 lượt ghi journal. Ở 100k, 400 chuyển trạng thái còn 8 lượt lấy và 8 lượt ghi profile, 8 lượt đánh dấu kỳ và đủ 400 lượt ghi journal. Mọi cell đầy đủ áp hết 400 event.

Đối chứng hiện hành cho AC-07 trên Mac mini và PostgreSQL 17.11 dùng base `14a984217dffebad19b73740f151906d3dcf8eee` và worker sửa tại `c7803c8f39a8f9945a4c5e2223b39616ed58500a`. Hai writer Thấm và ba reader HTTP qua TCP dùng cùng lịch mục tiêu 1.000 lượt ghi/giây, năm cặp OFF/ON đảo thứ tự, 400 ghi và 600 đọc đo mỗi cell. Độ trễ HTTP tính từ phát thực, độ trễ theo lịch tính cả thời gian chờ phát. Các giá trị độ trễ trong bảng tính bằng µs.

| Corpus | Base p95 ghi OFF → ON | Worker sửa p95 ghi OFF → ON | Phát thực bản sửa, ghi/s OFF → ON | Worker sửa p95 từ lịch tới hoàn tất OFF → ON |
| --- | ---: | ---: | ---: | ---: |
| 10k | 1930 → 2265 (+17,36%) | 2921 → 3211 (+9,93%) | 998 → 999 | 58098 → 202399 |
| 100k | 2029 → 2793 (+37,65%) | 1500 → 3019 (+101,27%) | 998 → 999 | 3146 → 68191 |

Sau khi bỏ UPDATE khi dữ kiện tác phẩm đã khớp, WAL của riêng câu UPSERT work facts giảm từ 48.800 byte xuống 432–594 byte trong các cell ON đã đo. Worker vẫn áp đủ 400 event đo ở mỗi cell ON và hàng đợi về 0. Tốc độ từ lượt phát đầu đến cuối có thể che thời gian dồn lịch giữa cửa sổ, nên vẫn đối chiếu độ trễ từ lịch tới hoàn tất và từng cặp. P95 ghi vượt ngưỡng nghiên cứu +5% ở cả hai corpus. AC-07 còn mở và rollout OFF. Quyết định mở public cần người có thẩm quyền chốt ngân sách trên workload đại diện. Tải hỗn hợp dùng App router với worker cùng tiến trình test, pool độc lập. Đo tách tiến trình ở mục dưới; production vẫn chưa đo.

### Đo App và `vink-worker` tách tiến trình (R1)

Runtime `38a6a1ba`, binary debug, PostgreSQL 17.11 trong container (`shared_buffers` 128 MB, fsync bật)
trên máy Linux 22 CPU có fsync WAL khoảng 5,7 ms. `VINK_BENCH_WORKER=process` khởi động binary
`vink-worker` thật với cấu hình mặc định production (batch 200, poll 500 ms–10 s). Ba cấu hình xoay
qua năm vòng: OFF, producer + worker (đọc tắt) và đầy đủ (producer + worker + đọc). Hai luồng ghi
Thấm và ba luồng đọc qua TCP. Lịch cố định là 50 lượt ghi/s cho mỗi luồng, 500 request mỗi luồng;
máy này không giữ được lịch 1.000 lượt ghi/s vì mỗi commit chờ fsync. Lịch đóng chạy 300 request
mỗi luồng. Trên Linux, `tools/local-budget` không hỗ trợ; chạy runner trong một systemd scope giới hạn
RAM (`systemd-run --user --scope -p MemoryMax=9G`, `CARGO_BUILD_JOBS=4`) với `--launcher direct`:

```bash
python3 services/vink-app/bench/reputation-http/matrix.py --authors 10000 --runtime multi --schedule fixed --interval-us 40000 --requests 500 --worker process --arms off,worker,all --launcher direct --output ../evidence/fixed50-10000
python3 services/vink-app/bench/reputation-http/matrix.py --authors 10000 --runtime multi --schedule closed --requests 300 --worker process --arms off,worker,all --launcher direct --output ../evidence/closed-10000
```

| Corpus · lịch | p95 ghi OFF / worker / đầy đủ (µs) | Chênh p95 từng vòng, đầy đủ | WAL/cell OFF → đầy đủ | CPU worker | Tuổi event lớn nhất / drain (ms) |
| --- | ---: | --- | ---: | ---: | ---: |
| 10k · cố định | 24.847 / 21.318 / 21.705 | −9,7; −13,9; −9,0; −9,6; −29,3% | 1,30 → 3,02 MB | 2,8 s / 1.000 event | 1.120 / 517 |
| 10k · đóng | 19.102 / 17.719 / 18.553 | −3,2; −0,6; −4,1; +5,6; −6,2% | 0,72 → 1,73 MB | 1,2 s / 600 event | 476 / 33 |
| 100k · cố định | 21.611 / 19.636 / 23.085 | +32,6; −10,0; +73,7; −37,0; −1,8% | 1,14 → 2,85 MB | 2,8 s / 1.000 event | 979 / 388 |
| 100k · đóng | 14.394 / 12.507 / 13.622 | −1,2; +13,5; +16,2; −30,8; −16,3% | 0,72 → 1,73 MB | 1,1 s / 600 event | 753 / 177 |

Ở các cell có worker, hàng đợi về 0 và không ghi nhận deadlock. Harness của lượt đo này suy số
event đã áp từ số ghi dự kiến khi hàng đợi về 0. Bản sửa sau review xác nhận số event từ log batch
đã commit của worker. Trên máy fsync chậm này, độ trễ ghi do fsync
quyết định và nhiễu giữa các vòng lớn hơn chi phí producer, nên không phát hiện overhead p95 ổn định;
kết quả này không chứng minh ngưỡng +5% trên máy fsync nhanh, nơi Mac mini đo +10–30% ở các mục trên.
Chi phí chắc chắn là khoảng 1,7 KB WAL thêm cho mỗi Thấm (WAL tăng khoảng 2,4 lần trong tải chỉ có
Thấm) và khoảng 2–3 ms CPU worker cho mỗi event. Mức 1M chưa đo: runner đã cho phép, nhưng lượt này
dừng ở 100k vì ngân sách RAM và thời gian của máy dùng chung.

Độ tươi khi worker rảnh: sau 25 giây yên tĩnh, một Thấm làm API điểm của tác giả trả `503` trong
561, 3.936, 1.254 và 10.456 ms ở bốn lượt đo, theo nhịp giãn poll tối đa 10 s. Event `work`,
`comment` hoặc `principal` đang chờ làm lượt đọc hồ sơ đủ quyền và bảng có độ phủ trả `503` trong cùng khoảng.
Worker rảnh ghi khoảng 768 byte WAL/phút nên rút nhịp poll tối đa là rẻ. Chưa đổi vì chưa có mục tiêu độ tươi
được duyệt. Runbook kích hoạt và diễn tập: [activation.md](activation.md).

## 4g. Người nhận là thành viên (#1295)

Migration `20270111000000_reputation_member_recipients` tạo view `reputation_eligible_recipients` gồm các
principal có `kind = 'member'`. Loại tài khoản cố định từ lúc tạo nên một người nhận không đổi nhóm về sau.

| Đường | Cách áp dụng |
| --- | --- |
| Phát điểm | Thấm trên bài bot không ghi event `tham`. Marker của bài bot vẫn được ghi |
| Worker | Bỏ event Thấm hoặc Ưng có người nhận ngoài view, gồm event do binary cũ để lại trong hàng đợi |
| Backfill, phục hồi | Chỉ dựng anchor và entitlement cho người nhận trong view. Fact của bài bot vẫn được nạp |
| Đối soát | Chỉ so và sửa hồ sơ của người nhận trong view |
| Bảng, hạng và điểm | `reputation_visible_handles` lấy người nhận từ view này. Handle bot trả `403 forbidden` khi cửa đọc đã sẵn sàng |

Dừng worker cũ trước khi migrate. Migration và phục hồi cùng dọn điểm, sổ cái, entitlement, anchor và dòng bảng
của bot dưới khóa projection. Khi migration xóa dòng bảng, `visibility` tăng để tránh trả thứ hạng bị khuyết.
Kỳ chưa dựng lại trả `409 incomplete`. Mỗi lượt worker dựng lại tối đa 10 kỳ đã đóng cho mỗi lịch, nên có thể
cần nhiều lượt. Việc tạo, đổi handle, đình chỉ hay mở lại bot không làm mất hiệu lực bảng của thành viên.
Khi còn marker chờ xử lý, cửa đọc vẫn áp dụng quy tắc `503 unavailable` chung.
Lùi schema bằng `20270111000000_reputation_member_recipients.down.sql`, trước các migration Ấn cũ hơn và trước
`20270110000000_principal_kind`. PostgreSQL từ chối lùi khi đã có bot.

## 5. Acceptance của epic theo lát

| AC (#600) | Lát chịu trách nhiệm |
| --- | --- |
| AC-01 Shape/SSOT | S01 |
| AC-02 Pure Domain, AC-12 máy credit | S02 |
| AC-03 Nguồn, AC-04 PostgreSQL | S03 |
| AC-05 Worker/recovery, AC-13 correction | S04 và Recovery |
| AC-11 kỳ, AC-14 top/snapshot | S05 |
| AC-06 Privacy, AC-07 API, AC-08 cô lập, AC-09 hiệu năng, AC-10 bàn giao | S06 (AC-06/08 kiểm thêm ở mỗi lát chạm nguồn) |

## 6. Còn mở

- Kỹ thuật, chọn theo bằng chứng ở từng lát: tên bảng/cột, lease outbox, checkpoint, nhịp snapshot và refill,
  index/cursor, số đo WAL/khóa/độ trễ (mục tiêu nghiên cứu p95 ghi nguồn tăng ≤ 5%, độ trễ worker < 2 phút,
  không phải SLA).
- Sản phẩm: sửa nhận xét hoãn tới COM-10/LVE-FR-04. Ngưỡng 3 actor và 7 ngày là heuristic.
