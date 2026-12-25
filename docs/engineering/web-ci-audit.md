# Chi phí kiểm chứng Web và phân công kiểm thử

**Đề xuất kỹ thuật cho [#1076](https://github.com/loveoverflowcom/vink/issues/1076)**
dựa trên [develop ngày 13/12/2026](https://github.com/loveoverflowcom/vink/tree/e8aa0a79e24416831285b11f210b797b08350935).
Các đường dẫn và số lượng trong bài ứng với SHA này. Tra [bản đồ tính năng](feature-map.md)
và [hợp đồng lệnh](scoped-workflows.md) khi áp dụng cho revision khác.
Không thay đổi sản phẩm hoặc kiến trúc đã duyệt. Tra `cargo xtask decision query
VDR-WEB-PREVIEW-BOUNDARY` cho thấy chưa có current, head r1 còn PENDING.

**Giữ các hành trình trình duyệt. Ưu tiên giảm lượng dữ liệu phải kiểm lại và số
lần chuẩn bị cùng một biến thể.** Một thay đổi CSS có thể tạo tám lượt Web nối
tiếp. Sáu lượt dùng hydrate có thể thử gộp sau khi khóa được phạm vi và cách ly
fixture. Không dùng số lần gọi build để suy ra số lần biên dịch lại.

Ở Desk, lượt đầu mất 998,36 giây kể cả build. Khi ấm, chạy checks mất
211,13 giây và full mất 289,40 giây. Pha trình duyệt và dọn dẹp chiếm hơn
84% ở cả hai lượt ấm. Vì vậy bên cạnh build, cần đo các bước chờ và ghi
bằng chứng của từng hành trình.

**Đối chiếu lại trên [develop@5836d19](https://github.com/loveoverflowcom/vink/commit/5836d1912b5a98b74ac78f69c0f660949ae9d11e).**
Trong khi đo, [#1078](https://github.com/loveoverflowcom/vink/pull/1078) thêm
`writingFocusLayout` trong `editorPhase` và `markdownLivePreviewAndFormatPicker`,
cùng kiểm tra focus khi phục hồi thẻ trong `draftTags`. Giữ các ca này ở
`editor` và `editor-format` để phát hiện mất selection, remount và sai focus.
Diff thay đổi `pages/desk.rs`, CSS, dispatcher và tài liệu, không đổi planner,
artifact graph hoặc số selector. Số đo dưới đây chỉ áp dụng cho SHA trước diff.

Đã chạy `cargo xtask verify changed --base e8aa0a79e24416831285b11f210b797b08350935 --head 5836d1912b5a98b74ac78f69c0f660949ae9d11e --plan --json`
ở checkout sạch mới. Plan `914236b670f799d2` không fallback, chọn chín lệnh
`verify web` gồm tám lệnh chức năng và một cặp release vì có đổi dispatcher.
Đó là kết quả chọn phạm vi, chưa chạy các ca mới.

## Từ diff đến Chrome

Ở [ci.yml](../../.github/workflows/ci.yml), job plan đứng trước các lane độc lập.
[ci.py](../../.github/scripts/ci.py) kiểm cặp commit, schema và phạm vi. `run_lane` chạy
từng `cargo xtask` trong mảng với `check=True`. Lệnh lỗi chặn lệnh sau. Trong một job,
thời gian các lệnh nối tiếp cộng dồn. Giữa các job chạy đồng thời, đường tới
`ci-gate` phụ thuộc job cuối hoàn thành, còn phút runner cộng trên mọi job.

[Selection::commands](../../xtask/src/changed/rules.rs) hợp các scenario mặc định thành
một lệnh, dùng `verify web` khi đủ 18. [CLI](../../xtask/src/cli.rs) cho lặp
`--scenario`, từ chối tên trùng, mặc định `--capture full`. `main` chỉ mở rộng chín
mục đầu của [Scenario::ALL](../../xtask/src/plan.rs), kết quả khử trùng theo catalog.
`web_all` có 25 scenario chức năng. Sau lệnh mặc định là bảy lệnh
`verify web --scenario NAME` riêng cho các opt-in chức năng. Hai phép đo nếu được
chọn dùng chung một lệnh có `--release`.

**Có ba nghĩa khác nhau của full.** Mặc định Web chạy 18. Nhãn `ci:full` nối các
lệnh scoped khác nguyên mảng tham số vào baseline của từng lane, nên có thể chạy
lại Desk sau default. Khi adapter từ chối plan, kể cả khi `unknown` hoặc `fallback`
có giá trị, nó dùng hằng `FULL`. Phần Web ở đó chỉ có `verify web`. Phải phân biệt
điều này với danh sách bảo thủ mà planner local in ra. Đưa các phần chênh lệch vào
test hợp đồng trước khi sửa cách nhóm.

### Fixture và thứ tự chạy

[verify_selected và run_web_checks](../../xtask/src/web.rs) chạy preflight, unit
test cho công cụ đánh giá hình ảnh, lấy [ScratchLock](../../xtask/src/lifecycle.rs),
dựng [artifacts](../../xtask/src/workflow.rs), quét secret, tạo thư mục run,
role runtime và fixture rồi gọi [browser-smoke.mjs](../../apps/vink-web/e2e/browser-smoke.mjs).
Bảng ghi theo **thứ tự chạy mặc định**, kể cả các pha phụ. Cột cuối bổ sung vào
Bundle + App SSR. I là Identity thật có outbox local, W là `vink-worker`.
App mẫu dùng loopback author, không tự chứng minh đăng nhập. Tên phase trùng selector
nếu không ghi khác.

| Selector | Fixture và phase đi qua dispatcher | Bổ sung |
| --- | --- | --- |
| `editor-first-draft` | Hai principal mới, một lần `firstDraftFormat` cho mỗi format | — |
| `reader` | Catalog, bài mẫu, nháp riêng → `readerPhase` rồi `reader-tag-guest` trên App khách trước khi thêm corpus | — |
| `discussion` | Bài mẫu, ghi thật và fixture phản hồi → `discussionPhase`, gồm cả tác giả tự Thấm | — |
| `appearance` | Catalog → `appearance-shell`, trả theme về system | — |
| `desk` | `deskPhase`, context riêng cho empty, phân trang và lỗi qua DraftGate | — |
| `editor-chrome` | Catalog, nháp mới → `editorChrome`, paper, writing, IME và reflow | — |
| `editor` | Reader → Desk, lưu, xung đột, lịch sử, tags → `editorAutosave` | — |
| `editor-format` | Nháp API/UI và catalog → `editorFormatPhase`, mở mất dữ liệu, Markdown, ngân sách và mount | — |
| `storage` | `public-storage`, hai tab và mở lại cùng profile | Chuyển cả Bundle sang perf-probe |
| `discovery` | Seed ngay trước `discovery-corpus` | — |
| `notifications` | App mẫu, CDP giả lập Auth và inbox → `notifications` | Không cần service Notifications |
| Pha phụ Reader | `reader-views` dùng khách và origin tác giả sau vòng primary | — |
| `restart` và pha phụ Desk | `restart-prepare` ghi state, dừng App, `desk-guest` nếu chọn Desk, retire tag, khởi động lại → `after-restart`. Chọn riêng Desk vẫn có guest | — |
| `endorsement` | App tác giả và người đọc có grant, `endorsementAsReader` | — |
| `review` | Reviewer và các origin riêng, `review-withdrawn`, snapshot và Markdown. Chạy trong nhóm fixture | I |
| `auth` | DB mẫu → `auth`, rồi App tắt đăng nhập → `reader-auth-closed` | I |
| `password` | DB password tạo lại → `auth-password`, logout và đổi phiên | I |
| `author-search` | DB password, bút danh trùng, tìm kiếm và theo dõi | I |
| `publication` | DB publication riêng → `publication-author`, rồi `admin-moderation`, `admin-feedback`, `admin-system` có DB và state riêng | Admin, I |

Auth có thể dùng hết hạn mức đăng nhập theo mạng trong DB. Không dùng chung DB đó
với Publication. Khi chọn thêm, hai phép đo chạy sau restart trước endorsement,
các opt-in Identity chạy ở vòng sau fixture theo catalog, bất kể thứ tự cờ.

| Opt-in | Fixture và phân nhánh | Bổ sung hoặc thay thế |
| --- | --- | --- |
| `reputation` | DB password, bật reads, hồ sơ và bảng xếp hạng | W, I, psql |
| `evaluator-message` | Tác giả, verdict local, relay và Gateway, [receiver riêng](../../xtask/src/web/evaluator_message.rs) | W, Notifications, I, psql |
| `taxonomy-playground` | App và [playground](../../apps/vink-preview/leptos/e2e/taxonomy-playground.mjs) | W, Preview, I, psql |
| `perf-baseline` | Khách, catalog, seed Discovery nếu thiếu, corpus 200 bài và 1.000 bình luận | perf-probe |
| `return-position` | Cùng lab, Back/Forward, cursor, focus | perf-probe |
| `standalone` | DB password, proxy CSR gọi serve-api | Chọn riêng dùng Spa + App API + I, ghép thì thêm Spa và I vào SSR |
| `account-deletion` | DB password, phiên thật và fixture xóa tài khoản | I |
| `collections` | DB publication, admin seat, proxy CSR và SSR | Spa, I |
| `moderator-review` | DB publication, evaluator tạm dừng, hai Moderator, proxy CSR và SSR | Spa, I |
| `admin-analytics` | Hai DB/state, `admin-analytics` rồi `admin-analytics-off` | Admin, W, I, psql |

### Công việc vật lý lặp lại

- Với tám lệnh chức năng thuần Web có tám lượt preflight, oracle, lock, scan và
  khởi tạo run. Theo từng plan có bảy Bundle SSR (một perf-probe, sáu hydrate),
  hai Spa, bảy App mặc định, một App API, tám Identity, bốn Worker, hai Admin,
  một Preview và một Notifications. Đây là số yêu cầu build. Cargo có thể trả fresh.
  Ngay trong một plan, các nhánh chọn W cùng gọi `push`, nên ghép cờ chưa đảm bảo
  W chỉ build một lần.
- [build.rs](../../xtask/src/build.rs) gọi Cargo riêng cho từng bin. [App](../../services/vink-app/Cargo.toml)
  mặc định `legacy-ssr`, API và Worker bỏ default. [Web](../../apps/vink-web/Cargo.toml)
  vừa là rlib cho SSR vừa phát cdylib wasm32, dùng chung UI, patterns, auth,
  read-lifecycle và policy. `perf-probe` bật hydrate, CSR có feature riêng,
  split CSR có bước kiểm budget. Không suy từ tên crate sang khả năng dùng lại
  file. Release chạy binary release và [profile wasm-release](../../Cargo.toml).
- [DAG](../../xtask/src/web_dag.rs) và [Package](../../xtask/src/web_assets.rs)
  đã tách token, kiểm boundary, Cargo JSON, raw WASM, bindgen, editor JS,
  Tailwind và static. `record_rust_wasm` đọc cả file để hash và tìm
  `package.json`, rồi băm inventory và môi trường. Khi Cargo fresh và cùng key
  nhưng bytes khác, nó loại đúng output lỗi và thử dựng lại. `publish` kiểm stage
  và inventory, đổi package và rollback nếu không đổi được manifest. Cùng đường
  dẫn raw WASM theo profile có thể bị variant sau thay thế. Cần tính chi phí
  xác thực cả khi cache hit.
## Ai bắt được lỗi nào?

Đường dẫn dưới đây tính từ gốc repo. Dùng các tiền tố
[E](../../apps/vink-web/e2e/) cho module Chrome, [W](../../apps/vink-web/src/)
cho Rust Web, [P](../../services/vink-app/tests/postgres/) cho integration App.
Mỗi dòng đối chiếu assertion cụ thể. Trừ các lệnh ghi trong phần đo, đây là kết quả
đọc mã nguồn. Tên method ở cột đầu là điểm gọi trong sản phẩm.

| Luồng và caller | Điều Chrome bắt được | Phép kiểm tầng dưới và giới hạn | Quyết định |
| --- | --- | --- | --- |
| OTP · `W/api/auth.rs` → `request_sign_in_code`, `complete_sign_in` | `E/auth-smoke.mjs::authWeb` đọc outbox, kiểm cookie Secure/HttpOnly, giữ mã nhập và phiên ẩn danh khi bị 422, challenge đóng sau nhiều lần sai | `W/contract.rs::decodes_auth_fixtures_and_an_empty_success_body` chỉ kiểm wire. [email_code.rs](../../services/vink-identity/tests/postgres/email_code.rs) `codes_are_one_time_bound_to_their_handle_and_attempt_limited` kiểm bốn lần sai, lần năm đóng, bí mật khác và mã đã dùng | Giữ luồng thật và cookie. Để Identity sở hữu số lần chính xác. Thử phản hồi 422 muộn sau khi đổi địa chỉ |
| Phiên · `W/pages/desk/works.rs::DeskWorks` | `E/auth-password-smoke.mjs::passwordAuth` giữ 401 thật, tab cũ không được khôi phục dữ liệu riêng | [identity.rs](../../xtask/src/identity.rs) `verify_live` chạy `identity-rpc` qua `contract` và `callers`, `staff-session` và `password-cutover` có nhánh riêng. Không có tab hay focus | Giữ hàng rào giữa tab. Không coi đăng nhập để seed là một assertion OTP |
| Editor · `W/pages/desk.rs::save_request` | `E/browser-smoke.mjs::editorPhase` kiểm conflict, Back và focus. `E/editor-autosave.mjs::editorAutosave` giữ ACK, sửa tiếp, kiểm version 4 và nguyên khổ thơ | `W/desk_state.rs::late_acknowledgement_does_not_mark_newer_text_saved` kiểm ticket. `P/drafts.rs::protobuf_draft_saves_once_and_reloads_exact_source` kiểm version và bytes | Giữ debounce, CDP IME, DOM và reload. Unit không phát hiện editor gửi nhầm buffer |
| Desk · `DeskWorks` | `E/draft-pagination-smoke.mjs::draftPagination` duyệt 250 ID, lỗi trang sau vẫn giữ hàng cũ, retry cùng cursor và nối một lần | `P/drafts.rs::draft_paging_searches_all_owned_titles_with_exact_order_and_ties` kiểm tìm và khóa sắp xếp. `draft_cursor_never_supplies_authority_and_http_preserves_legacy_privacy` kiểm quyền | Giữ retry và thứ tự render. Chỉ cân nhắc giảm vòng duyệt sau khi thử lỗi bỏ hàng, trùng trang và sort lại trong lúc chờ |
| Reader · `W/pages/mod.rs` → `work_view::track_publication_visit` | `E/work-views-smoke.mjs::workViewsE2E` kiểm SSR không lộ số riêng, prefetch, cookie thật, ngưỡng, mất ACK và tác giả đọc lại | `W/work_view.rs::retry_plan_reuses_event_id_bounds_attempts_and_stops_on_done_or_4xx` kiểm retry. `P/work_view_intake.rs::http_view_intake_drives_guest_member_dedup_retry_privacy_and_author_readback` kiểm dedup, self và privacy. [ssr_boundary.rs](../../services/vink-app/tests/ssr_boundary.rs) `reader_async_waits_for_secondary_before_committing_headers` dùng port thử | Giữ hydrate, navigation và visibility. DB không điều khiển vòng đời tab |
| Discussion · `W/pages/discussion.rs::submit` | `E/browser-smoke.mjs::discussionReadingAndWrites` làm rớt ACK sau ghi, kiểm trạng thái chưa rõ kết quả, focus nút khôi phục và reflow | `W/discussion_state.rs::d2t_03_lost_ack_replays_original_key_body_target_after_close`, `P/discussion.rs::concurrent_retries_with_one_key_create_exactly_one_comment` và [proofs.rs](../../services/vink-app/src/domain/discussion/proofs.rs) `moderation_decisions_are_version_bound_and_removal_is_terminal` kiểm ba lỗi khác nhau | Giữ cả retry UI và tranh chấp DB. Cố ý đổi key khi gửi lại để kiểm sức bắt lỗi |
| Thấm · `W/pages/endorsement.rs::send` và [set_work_endorsement](../../services/vink-app/src/http/api.rs) | `E/endorsement-smoke.mjs::endorsementAsAuthor` kiểm SSR chưa biết trạng thái, lý do truy cập được, click không gửi PUT, rồi chủ động PUT để kiểm 403, `self_endorsement`, `no-store` | `P/endorsement.rs::the_http_api_keeps_every_endorsement_outcome_distinct` cũng PUT chính tác phẩm, kiểm 403 và code. Assertion tại nhánh này bỏ qua headers. [Kani](../../services/vink-app/src/domain/endorsement/proofs.rs) `endorsement_eligibility_and_scoped_private_removal_fail_closed` không quan sát HTTP | **Trùng một phần**. Giữ cả hai. Thử mất riêng header và sai principal ở process thật trước khi đề xuất gộp PUT |
| Xuất bản · `W/pages/publication.rs::PublicationPanel` → `capture_snapshot`, `request_public` | `E/publication-author-smoke.mjs::publicationAuthor` kiểm số POST và bản pending. `E/review-withdrawn-smoke.mjs::reviewWithdrawnPage` kiểm đường khiếu nại | `P/publication.rs::test_publication_state_and_snapshot_capture_lifecycle`, `P/work_moderation.rs::stale_claim_or_pause_before_finish_changes_nothing` kiểm lease cũ không xuất bản. [replay](../../services/vink-app/src/domain/publication/replay.rs) `quint_publication_author_inputs_and_admitted_decision_effects_replay_through_production` kiểm chuyển trạng thái | Giữ snapshot bất biến, quyền staff, Reader SSR và quyết định tới muộn. Mock verdict không chứng minh provider thật |
| Danh tiếng · `W/pages/reputation/board.rs::RankingBoard`, `load` | `E/reputation-smoke.mjs::reputation` kiểm focus, tương phản, tooltip không che điều hướng và search không gọi reputation | `P/reputation_http.rs::profile_board_privacy_status_pagination_and_visibility` so fixture, guest/member, cờ tắt và phân trang. [Kani](../../services/vink-app/src/domain/reputation/proofs.rs) `credit_machine_bounds_hold_for_every_sequence` kiểm giới hạn máy trạng thái | Giữ Worker và giao diện. Đo riêng thời gian projection, request và chờ DOM khi tái hiện timeout |
| Thông báo · `W/notifications/browser.rs::refresh_count`, `load` | `E/notifications-smoke.mjs::notifications` kiểm dừng đọc khi tab ẩn và loại dữ liệu sai scope qua CDP. `E/evaluator-message.mjs::evaluatorMessage` đi qua relay thật | `P/notification_gateway.rs::the_badge_is_fresh_stale_or_unavailable_and_never_a_false_zero` phân biệt count cũ và 503. [ung.rs](../../services/vink-notifications/tests/postgres/ung.rs) `an_older_ung_event_never_overrides_a_newer_one_and_late_events_never_signal` kiểm thứ tự | Giữ mock để điều khiển race, giữ service thật để bắt lỗi wiring và phân quyền |
| Thành phần · `E/browser-smoke.mjs::editorChrome`, `appearanceShellPhase` và host Preview | `E/visual-evidence.test.mjs` AC-01 từ chối PNG hỏng, AC-03 phân biệt AX name với textContent. [expressionPilot](../../apps/vink-preview/leptos/e2e/expressions-smoke.mjs) kiểm 16 ảnh tĩnh và không nạp engine trước tương tác | [VietnameseImeReplayTest](../../apps/vink-preview/cmp/src/desktopTest/kotlin/vink/ui/preview/VietnameseImeReplayTest.kt) `telexAndVniFramesComposeThenCommitInBothUnicodeForms` kiểm composition và selection trong Compose. [Expressions](../../packages/expressions/src/tests.rs) `quint_inputs_replay_through_the_real_policy` và [proofs](../../packages/expressions/src/proofs.rs) `stale_callback_and_motion_guards` kiểm policy | Giữ từng renderer và ảnh thật. Có thể chạy unit oracle một lần cho cùng snapshot. Replay không chứng minh bàn phím hệ điều hành |

[Quick và PostgreSQL](../../xtask/src/verify.rs) có giao thực với
[API](../../xtask/src/api_verify.rs). Quick chạy test workspace lib/bins,
doctest App, SSR boundary và clippy theo target. API contract lọc lại unit
provider/consumer. API pg lọc `--test postgres` theo miền, ví dụ auth gồm
`principal::`, `abuse::`, `account_deletion::` và Identity, còn `pg all` không
bao gồm Store. PG full chạy Store, App, Identity, Notifications rồi build
`--bins` ba package service để kiểm config, provision và recovery. [Store](../../packages/store-postgres/tests/postgres.rs)
`fresh_database_migrates_once_and_reruns_as_a_no_op` kiểm tính lặp của migration.
Việc Web migrate để mở App không có cùng điều kiện lỗi. Lifecycle còn chạy
[email_code_end_to_end](../../xtask/src/identity/email_code.rs) qua binary thật.
Không cộng ca này vào `identity-rpc` chỉ vì cùng dùng Identity.

`subsumed` đã gộp contract vào Quick và PG owner vào PG full khi đồng thời
được chọn. Chỉ gộp thêm các filter khi danh sách **test đã chạy**, feature,
quyền, fixture, chế độ ignored và kết quả trùng. API live dùng process
thật, gồm cả `notifications-gateway` và `notifications-web-push`.
[Discussion](../../xtask/src/discussion.rs) và [Expressions](../../xtask/src/expressions.rs)
còn kiểm sinh vector và replay. [Kani](../../xtask/src/kani.rs) đối chiếu
số proof. Bỏ cả lane vì bắt gặp cùng tên test trong Quick sẽ mất các kiểm tra này.
## Đối chứng local

Mọi phép đo chạy từ gốc checkout sạch tại `e8aa0a79e24416831285b11f210b797b08350935`,
trừ các diff tổng hợp ghi dưới đây. Chỉ ghi scratch trong `target/` và clone tạm.
Ubuntu 26.04.1 x86_64, Core Ultra 7 155H, 22 CPU logic, RAM 22 GiB, swap 511 MiB,
khoảng 151 GiB đĩa trống lúc đầu. Rust và Cargo 1.100.1, wasm32-unknown-unknown,
wasm-bindgen 0.2.130, Node 24.24.0, npm 11.21.3, Chrome 159.0.8154.58, PostgreSQL
18.7 tạm trên loopback có xác thực. CI dùng Ubuntu 24.04 và PG 17.11. Không
suy thời gian của runner từ máy này. Dùng 6 Cargo jobs cho Web trên Linux.
Cache registry và npm của máy được giữ, không xóa target sẵn có.

### Diff và phân lane

Trong clone tạm, mỗi dòng là một commit con riêng thêm một dòng trắng vào đúng
path hoặc tạo path lạ. Checkout sạch từng head rồi chạy `cargo xtask verify changed
--base BASE_SHA --head HEAD_SHA --plan --json`. Đưa JSON vào `ci.lane_commands`
local. Cả sáu plan thành công, các test được liệt kê vẫn là NOT_RUN. Khi thử
trỏ head khác checkout, planner trả fallback vì không có đồ thị đúng revision.
Không dùng kết quả đó để suy phạm vi của diff.

| Đường dẫn | Lane theo adapter | Phần Web |
| --- | --- | --- |
| `docs/engineering/README.md` | Quick | Không, chỉ `verify static docs` |
| `apps/vink-web/style/vink.css` | Quick, Web | 8 lệnh, kèm static repo và tokens ở Quick |
| `apps/vink-web/src/split_routes.rs` | Quick, PostgreSQL, Web | 8 lệnh, PG App và kiểm consumer SSR/API |
| `packages/read-lifecycle/src/lib.rs` | Quick, Discussion, PostgreSQL, Web | `verify admin` rồi 8 lệnh |
| `packages/ui-system/leptos/src/lib.rs` | Quick, PostgreSQL, Web, UI Preview | `verify admin` rồi 8 lệnh, Preview riêng |
| `unmapped-1076/new.rs` | Adapter từ chối, rơi về chín lane baseline | Local có cả Admin, 8 lệnh và cặp release. CI chỉ còn Web mặc định ở lane này |

Thứ tự tám lệnh trong fixture CSS là default → account-deletion → admin-analytics
→ collections → evaluator-message → reputation → standalone → taxonomy-playground.
Đã kiểm bằng `cargo xtask verify web --scenario desk --plan` và
`target/debug/xtask verify web [--scenario NAME]... --plan` cho default, từng
opt-in chức năng và sáu opt-in hydrate cùng lúc. Plan ghép ra
`Bundle, App, Admin, Spa, Worker, Worker, Worker, Preview, Worker, Notifications, Identity`.
Việc gộp thật các ca Identity này chưa được đo.

- PASS `python3 -B -m unittest discover -s .github/scripts` (8 test).
- PASS `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 cargo test --locked -p xtask`
  ở gốc clone tạm đã trả về SHA gốc (209 unit, 4 integration, 2 ignored).
  Chạy riêng `cargo test --locked -p xtask FILTER -- --ignored` với từng filter
  `real_bindgen_reuses_then_rebuilds_for_dirty_wasm_and_profile` và
  `scratch_lock_serializes_runs_and_releases_on_drop` đều PASS một test,
  lần lượt với bindgen thật và cluster tạm. Đây là fixture nhỏ.
- [Test planner](../../xtask/src/changed/tests.rs) có `web_merge_uses_canonical_order_and_full_lane_names`
  và `negative_controls_show_the_oracle_detects_dropped_dependency_facts`.
  Package có `fresh_cargo_output_with_changed_bytes_rebuilds_just_the_damaged_wasm`
  và `manifest_errors_roll_back_an_existing_or_first_package`.

- PASS ở clone tạm, `CARGO_BUILD_JOBS=2 cargo xtask verify postgres identity
  --filter codes_are_one_time_bound_to_their_handle_and_attempt_limited`.
  Cluster 18.7 thứ hai, 1 test chạy, 52 bị lọc. Hai đối chứng âm
  `cargo xtask verify unit xtask --filter FILTER` với `audit1076_no_matching_test`
  và `real_bindgen_reuses_then_rebuilds_for_dirty_wasm_and_profile` đều trả
  exit 1 đúng dự kiến (không khớp và chỉ khớp ignored).
- Gọi `ci.with_full_baseline` với mọi lane rỗng trừ Web có một lệnh Desk,
  kết quả giữ cả `verify web` và `verify web --scenario desk`. Hai lệnh còn
  khác biến thể WASM do Storage. Không loại bằng so sánh tên scenario.

### Tách biên dịch khỏi kiểm tra byte

Đơn vị dưới đây là giây. Dùng GNU time `/usr/bin/time -f '%e %U %S %M'` trên
lệnh cha. CPU là user + sys cộng dồn của cây lệnh được chờ, không gồm server
PostgreSQL khởi động riêng. RSS là mức cao nhất được báo cho một tiến trình
(KiB), không phải tổng RAM của mọi process cùng lúc. Không cộng thời gian bước
con vào tổng wall lần nữa.

- Target mới, dev mặc định. `cargo xtask verify web --scenario desk --plan`
  mất 55,91 giây kể cả bootstrap. Lệnh `cargo xtask verify web --scenario desk
  --capture checks` bắt đầu khi bootstrap chưa xong, có chờ Cargo. Lần này
  **FAIL do chủ động ngắt** khi bắt đầu bindgen, 568,97 wall, 708,92 CPU,
  RSS 9.133.072 KiB. Prerequisites và visual oracle PASS, App và Chrome NOT_RUN.
  Có tải đồng thời từ clone thử planner hai jobs và áp lực I/O khi link.
- Riêng Cargo WASM hydrate dev báo 7m00s, 3 fresh và 264 rebuilt. Bước
  `rust-wasm` gồm cả Cargo mất 536,608 giây. Phần sau Cargo xấp xỉ **117 giây**.
  Raw WASM 3.314.133.818 byte, SHA-256 bắt đầu bằng `5155105c8989`.
- Đo lại ngoài runner để tách chi phí, không sửa source. Trong scratch, dùng
  `rustc --edition 2024 -g` với rlib dev của sha2 0.11.3 và memchr, chép nguyên
  `digest_and_check_bindgen_manifest`, `walk_tree_digest`, `digest` và helper từ
  `web_assets.rs`. Chạy một lần theo thứ tự sau với `Instant` quanh từng bước,
  dùng cùng raw WASM và các file/thư mục trong `RUST_WASM_SPEC`, đối chiếu hai
  digest bằng nhau. Đọc, băm và tìm chuỗi mất **110,456**. Duyệt và băm 183
  input mất **0,099**, chưa tính serialize inventory và key môi trường. Đọc và
  băm lại bằng `digest` với buffer 64 KiB mất **58,070**. Tổng 168,62 wall,
  135,43 CPU, 2.824 KiB RSS. Có bootstrap lượt kế tiếp chạy đồng thời. Trạng
  thái page cache, thứ tự và buffer khác nhau, không lấy hiệu số làm giá của
  `memmem`. Ưu tiên giảm kích thước file phải đọc. Không kết luận riêng SHA-256
  gây ra 39,8 giây ở runner lịch sử.

### Cùng selector với cấu hình tiết kiệm đĩa

Giữ toolchain và target của clone mới, chuyển sang cấu hình tương ứng với
[low-disk](local-resource-budget.md) trước khi gọi Cargo. Đặt `CI=true` như
nhánh chạy Chrome headless của repo cho App loopback. Bốn biến sau được giữ
cho cả lượt đầu và các lượt ấm.

```sh
export CARGO_BUILD_JOBS=6 CI=true
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false
export CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_TEST_INCREMENTAL=false
cargo xtask verify web --scenario desk --capture checks
cargo xtask verify web --scenario desk --capture checks
cargo xtask verify web --scenario desk --capture full
```

Lượt đầu lạnh theo variant, không phải cold toàn máy. Có 14 Cargo unit fresh
và 253 rebuilt, hydrate dev. Raw còn 197.732.774 byte. Đo lại cùng phép thử
scratch cho digest `f473c6dc1078…` được 4,561 giây đọc + băm + tìm chuỗi,
0,075 giây cho 183 input và 3,523 giây đọc + băm lại. Tổng 8,17 wall,
8,15 CPU, RSS 2.860 KiB. Kích thước file giảm khoảng 16,8 lần. Hai biến
profile thay đổi cùng lúc, thứ tự cache và tải nền khác nhau. Cần thử từng
biến riêng để quy nguyên nhân. Lượt đầu có đo scratch, test ở clone tạm và
tải Cargo khác trên máy dùng chung.

Thời gian dưới đây lấy từ summary của xtask, dòng Finished của Cargo và GNU
time. Để ước lượng fixture và Chrome, đọc log mỗi 50 ms và ghi thời điểm có
dòng `Web run evidence`, `browser smoke --phase desk`, `desk-guest`.
Khoảng cuối tính đến khi lệnh thoát, gồm cả dừng process và cleanup. Đây là
thời gian quan sát, có thể lệch do buffering hoặc I/O.

| Lượt Desk | Wall | CPU | RSS KiB | Bundle | Cargo App | Chuẩn bị fixture | Desk | Khách + dọn |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Đầu, checks | 998,36 | 1293,69 | 5173320 | 283,87 | 411,28 | 26,43 | 215,13 | 4,23 |
| Ấm, checks | 211,13 | 57,41 | 281020 | 24,73 | 0,60 | 3,42 | 175,00 | 4,30 |
| Ấm, full | 289,40 | 96,73 | 287276 | 40,77 | 0,65 | 1,96 | 238,70 | 4,45 |

Các bước **nằm trong** thời gian Bundle, tính bằng giây. Cả ba lượt có cùng
prefix digest package `40ac6a19cf6d`, đều quét 69 file và chạy 11 test oracle.

| Lượt | Boundary | Rust WASM gồm Cargo | Cargo WASM | Bindgen | Editor JS | Tailwind |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Đầu, checks | 3,661 | 237,579 | ~230 | 22,993 | 11,140 | 7,211 |
| Ấm, checks | 4,077 | 5,493 | 0,70 | 0,646 | 4,809 | 8,577 |
| Ấm, full | 3,222 | 27,976 | 11,32 | 0,658 | 4,300 | 3,368 |

Hai lượt ấm đều báo 267 fresh, 0 rebuilt. `editor_js` vẫn gọi
[build.mjs --check](../../apps/vink-web/editor/scripts/build.mjs) kiểm kiểu
và corpus Markdown trước khi `generated_file` xét HIT. Tailwind vẫn xác định
dependency qua [probe](../../xtask/src/tailwind_inputs.mjs). Các timer này
gồm kiểm cài đặt, đầu vào và đầu ra, không tách riêng chi phí npm. Bundle
ấm đã lệch 16,04 giây trước Chrome. Chỉ dùng các cặp cùng profile để đánh
giá capture và tách pha browser khỏi thời gian build.

**PASS cả ba lần cho Desk và Desk khách.** Từng log có 2.011 dòng `ok` từ
Chrome. Hai lượt checks không tạo PNG. Lượt full tạo 445 PNG cho Desk và 6
cho khách, tổng 34.184.136 byte. Đối chiếu bằng Python trên hai `contexts.json`
với toàn bộ PNG cùng thư mục, tập tên trùng, chữ ký PNG, kích thước IHDR và
SHA-256 khớp, trạng thái CAPTURED, đúng source SHA sạch. Không chấm chất lượng
thị giác thủ công. Sau cùng truy vấn `pg_database` và `pg_roles` không còn
tên bắt đầu bằng `vink_verify_web`. Đã dừng cluster tạm.

- Lượt đầu, Bundle và App chiếm khoảng 70% wall. Khi ấm, từ lúc gọi Chrome
  đến hết lệnh chiếm 179,30/211,13 giây ở checks và 243,15/289,40 ở full.
  Chênh lệch phần này là **63,85 giây**, nhỏ hơn chênh lệch toàn lệnh 78,27
  giây. Đó là một cặp đo tuần tự trên máy dùng chung, chưa cô lập chi phí PNG.
  Trong `Page.capture`, mỗi lần chụp còn đọc và ghi lại toàn bộ manifest và
  ghi summary. File context chính kết thúc ở 5.350.487 byte. Tách timer CDP,
  decode, kiểm pixel, serialize và ghi file trước khi quy nguyên nhân.
- Ba lượt nối tiếp dùng 1.498,89 giây wall và 1.447,83 giây CPU được ghi nhận.
  Hai lượt ấm cộng 65,50 giây cho Bundle. Không cộng RSS cực đại của hai lượt.
  Không coi tổng local là chi phí runner. Chưa đo đỉnh RAM đồng thời của mọi
  process trình duyệt và DB.
- **NOT_RUN** cho Web toàn bộ, các opt-in thực thi chung, profile release,
  các lane API trọn vẹn, Kani, Quint, Preview/CMP và chạy song song. Để đo
  tiếp, dùng cùng setup và `--capture full` với từng `--scenario account-deletion`,
  `--scenario reputation`, rồi cả hai cờ trong một lệnh. Cần thêm psql, I, W
  và đối chứng cách ly ở phần kế hoạch.

### Đọc số liệu theo loại thay đổi

Theo số liệu chủ repo cung cấp trong [issue](https://github.com/loveoverflowcom/vink/issues/1076),
hai job ngày 12/12 UTC kéo dài 35m13s và 56m04s, **đều FAIL**. Không mở lại
Actions, không coi đây là hai lần benchmark hoàn chỉnh.

1. Ở run `49010407906`, browser và fixture chiếm 22m10s trong 35m13s quan sát
   được (khoảng 63%), sau đó là selected artifacts 11m47s (33%), còn lại
   1m16s. Editor Chrome khoảng 213s, Desk 170s, Password 161s. Ngay cả giả sử
   bỏ được toàn bộ build, thời gian đã quan sát ngoài build vẫn là 23m26s.
   Vì thế phải đo cả hành trình và thời gian chờ fixture.
2. Với nhiều lệnh như run `48995947702`, tổng các bundle khoảng 14,6 phút.
   Có lượt Cargo 267 fresh, 0 rebuilt, 0,11 giây nhưng receipt Rust WASM
   khoảng 39,8 giây. Đây là một mẫu cần phân rã. Post-step lưu cache bị
   bỏ qua khi lỗi theo ghi nhận của owner. Phân biệt rust-cache từng job
   với manifest của package trong `target/.xtask-web`. Không thấy bước
   phân phối binary đã kiểm giữa PostgreSQL, Web và Preview trong workflow.
3. Theo thứ tự ưu tiên sửa, giảm việc xác minh lặp trước vì ít rủi ro mất
   khả năng phát hiện lỗi. Xếp hạng chi phí cho lượt chạy đủ 25 scenario
   vẫn còn mở. Không ngoại suy CPU, RAM hoặc phút runner từ thời gian một
   job dừng sớm.

## Quyết định và thứ tự sửa

**CHOICE-01 A · Giữ toàn bộ E2E.** Chưa có ca nào chứng minh cùng caller,
fixture, lỗi âm và điều kiện quan sát trên toàn hành trình. B chỉ mở lại cho từng
assertion có đối chứng như PUT tự Thấm. C chưa an toàn vì một diff CSS đang kích
hoạt 25 scenario và fallback của adapter không bảo toàn mọi opt-in.

**CHOICE-02 A · Gộp công việc có cùng đầu vào trong xtask.** Thử nghiệm đầu tiên
là gom sáu opt-in hydrate trong một snapshot, giữ mỗi fixture độc lập. Không ghép
với default có Storage, standalone API-only hoặc phép đo release. Sáu cờ cùng lúc
hiện đổi thứ tự sang catalog và còn bốn Worker trong plan. Giữ thứ tự lệnh gốc
cho đến khi chứng minh đổi thứ tự an toàn. Nếu không tái lập được cùng tập kết quả
thì chạy tách như cũ. Dùng C để đo và giảm chi phí kiểm bytes trong từng variant.
Hoãn B vì chưa có số liệu truyền, giải nén và xác minh package qua các runner,
cũng chưa chứng minh binary có cùng feature. Không tách crate khi mới có thời
gian build tổng, chưa đo đường găng từng crate và số consumer phải biên dịch lại.

**CHOICE-03 A · Chạy tuần tự và giữ capture đầy đủ trên CI.** Giữ `checks` cho
phản hồi local có selector rõ, báo PNG và pixel là NOT_RUN. Shard có thể giảm
wall nhưng nhân bản setup, process, RAM và phút runner. Lock hiện dùng chung
cluster, một số DB/role có tên cố định và các pha chia sẻ state. Chỉ thử B sau
khi đo thấy browser còn chi phối, có hai môi trường thật sự cô lập và đo cả chi
phí tổng. Không đổi timeout để che assertion lỗi.

### Các PR tiếp theo

Theo [#496](https://github.com/loveoverflowcom/vink/issues/496), mỗi bước có
thể hoàn tác riêng. Mục tiêu bên dưới dùng để quyết định có tiếp tục, chưa phải
mức tăng tốc đạt được.

1. **Khóa phạm vi và phân rã thời gian** · [#497](https://github.com/loveoverflowcom/vink/issues/497)
   và [#726](https://github.com/loveoverflowcom/vink/issues/726).
   Thêm kiểm hợp đồng giữa `changed/rules.rs`, `ci.py` và `ci-gate`. Chốt
   baseline tối thiểu và phần phải giữ thêm khi có plan hợp lệ. Đo trong
   `process.rs`, `web_assets.rs` và `web.rs` theo variant, build/link, digest,
   inventory, publish, scan, seed, Chrome, PNG và cleanup. Đo ít nhất ba cặp warm
   đảo thứ tự, một cold riêng, cùng SHA và toolchain. Báo median, khoảng dao động,
   CPU, RAM cộng theo mẫu và dung lượng. Tái hiện riêng lỗi AX #714 và timeout
   Reputation, giữ nguyên assertion. Không dùng lượt dừng sớm để tính mức giảm.
2. **Giảm chi phí mỗi lượt** · [#502](https://github.com/loveoverflowcom/vink/issues/502),
   dựa trên DAG đã có của [#500](https://github.com/loveoverflowcom/vink/issues/500).
   A/B thông tin debug của dev wasm32 và chi phí kiểm tra từng byte, đổi từng biến.
   So cùng profile khi thử tối ưu hash và kiểm digest giống nhau. Khi đổi profile,
   dùng key khác, so export, tính năng chẩn đoán, hành vi browser, ảnh và AX.
   Giữ thay đổi nếu trung vị thời gian xác thực giảm ít nhất 20% và không tăng chi phí
   tổng. Giữ chế độ có symbol để điều tra lỗi. Không cache theo mtime.
3. **Gộp có điều kiện** · [#499](https://github.com/loveoverflowcom/vink/issues/499)
   và #726, mở rộng kết quả [#501](https://github.com/loveoverflowcom/vink/issues/501).
   Thử trước `account-deletion` và `reputation` qua `native_auth_scratch` sau
   bước 1. So chạy riêng, ghép và đảo thứ tự fixture. Chỉ mở sang sáu opt-in nếu
   từng pha khởi tạo lại dữ liệu và lỗi vẫn quy được về đúng selector. Trong
   `plan.rs` và `workflow.rs` loại yêu cầu build trùng hệt theo variant trước
   khi thực thi. Trần cấu trúc cho diff CSS là 8 → 3 lượt Web và 4 → 1 yêu cầu
   build Worker, vẫn đủ 25 scenario. Không nhân tỉ lệ đó với thời gian CI.
   Kỳ vọng giảm cả wall và CPU phần setup, chưa biết peak RSS. Chấp nhận khi
   tổng thời gian lẫn CPU giảm ngoài nhiễu, RAM trong ngân sách và không mất
   kết quả. CI chỉ chuyển tiếp lệnh do xtask sở hữu.
4. **Xử lý phần còn tốn kém** · [#498](https://github.com/loveoverflowcom/vink/issues/498)
   và #499. Nếu browser vẫn đứng đầu, đo từng hành trình Editor Chrome, Desk,
   Password. Kiểm tra thời gian chờ điều kiện, số lần tạo corpus và chụp cùng
   cảnh trước khi giảm assertion. Nếu shard có triển vọng, thử tối đa hai shard
   độc lập, cộng phút runner kể cả truyền file và hủy giữa chừng. Chỉ đề xuất
   chuyển test sau khi cùng mutation bị bắt ở cả hai tầng. Cập nhật
   [hướng dẫn](scoped-workflows.md) theo [#503](https://github.com/loveoverflowcom/vink/issues/503)
   khi hợp đồng thay đổi. #500, #501 và #503 là nguồn kế thừa đã đóng.

### Điều kiện bác bỏ một tối ưu

- **Planner** — So tập selector, phase, fixture, profile, mode capture, lý do và
  assertion ID trước/sau. Thử docs, CSS, route, shared, rename/delete, unknown,
  SHA sai, dirty, plan hỏng, không có output và `ci:full` kèm scoped.
  Không trả danh sách rỗng khi thiếu dữ liệu. Lỗi planner vẫn làm gate thất bại.
  Phân biệt bỏ qua có chủ đích và job đã chọn nhưng bị skip/cancel.
- **Artifact** — Thử sửa byte giữ mtime, thêm/xóa input chưa track, đổi lockfile,
  toolchain, target, flags, prefix, feature, profile, biến loader, thiếu snippet,
  sai hash raw, symlink, package dở và hủy lúc publish. Bắt buộc rebuild hoặc
  fail rõ, rollback manifest, giữ scan secret và kiểm boundary. Đặc biệt thử
  sửa `packages/read-lifecycle` và `packages/web-auth`. Hai dependency trực tiếp
  này không nằm trong `RUST_WASM_SPEC.input_dirs` ở SHA khảo sát. Cargo vẫn
  kiểm dependency, không lấy riêng key đó để bỏ Cargo hoặc phân phối binary.
- **Cô lập** — Giữ quyền tối thiểu, tách URL migrate/runtime, giới hạn auth,
  DB/role, advisory lock, socket, port, outbox, profile Chrome, thư mục state
  và ảnh. Thử chạy lại sau lỗi, hủy giữa seed, server chết và hai lượt cạnh
  tranh. Kiểm không đọc được dữ liệu chéo, không còn process hay role mồ côi.
  Một số `DROP` và `terminate` trong `web.rs` hiện bỏ qua kết quả. Phải tiêm
  lỗi cleanup, báo riêng và từ chối PASS trước khi cho dùng chung hoặc chia shard.
- **Kết quả** — So test được chọn với test thực chạy. Filter khớp 0, toàn ignored,
  thiếu replay/proof, thiếu output, lỗi worker và hủy phải hiện đúng trạng thái.
  Lỗi ở giữa chặn phần sau với NOT_RUN. So cả trên PostgreSQL thật, Identity,
  Gateway, Chrome SSR/hydrate và CSR. Thử PNG rỗng/sai viewport, thiếu target,
  AX name sai, modal mất focus, IME, stale ACK và retry khác key. Lưu context
  theo run và kiểm lại ảnh. Không thay bằng fixture Preview hay cache HIT.
