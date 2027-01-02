# Chi phí kiểm chứng Web và phân công kiểm thử

**Đề xuất kỹ thuật cho [#1076](https://github.com/loveoverflowcom/vink/issues/1076).** Khảo sát tại
`e8aa0a79`, 13/12/2026. Hợp đồng lệnh hiện hành ở [scoped-workflows](scoped-workflows.md).

| Hướng | Trạng thái |
| --- | --- |
| Gộp opt-in hydrate, tắt debug info trên CI | Đã làm ([#1082](https://github.com/loveoverflowcom/vink/pull/1082)) |
| Bỏ Kani và macOS khỏi CI | Đã làm ([#1158](https://github.com/loveoverflowcom/vink/pull/1158)) |
| PR chạy bộ lõi và phần được sửa, `develop` chạy đủ | Đã làm, xem [CHOICE-04](#choice-04) |
| Khóa phạm vi, phân rã thời gian | [#497](https://github.com/loveoverflowcom/vink/issues/497), [#726](https://github.com/loveoverflowcom/vink/issues/726) |
| Giảm chi phí mỗi lượt, giảm phần trình duyệt | [#502](https://github.com/loveoverflowcom/vink/issues/502), [#498](https://github.com/loveoverflowcom/vink/issues/498), [#499](https://github.com/loveoverflowcom/vink/issues/499) |

Số đo, phân rã lane và kế hoạch từng PR: [bản tại `97c59f88`](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/engineering/web-ci-audit.md#đối-chứng-local).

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
| Editor · `W/pages/desk/saving.rs::save_request` | `E/browser-smoke.mjs::editorPhase` kiểm conflict, Back và focus. `E/editor-autosave.mjs::editorAutosave` giữ ACK, sửa tiếp, kiểm version 4 và nguyên khổ thơ | `W/desk_state.rs::late_acknowledgement_does_not_mark_newer_text_saved` kiểm ticket. `P/drafts.rs::protobuf_draft_saves_once_and_reloads_exact_source` kiểm version và bytes | Giữ debounce, CDP IME, DOM và reload. Unit không phát hiện editor gửi nhầm buffer |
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
## Quyết định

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

<a id="choice-04"></a>

**CHOICE-04 · PR chờ bộ lõi, `develop` chạy đủ.** Chủ sản phẩm chọn ngày 29/12/2026: chấp nhận một số
lỗi Web chỉ lộ ra sau khi merge để PR có kết quả sớm. Lựa chọn này đổi thời điểm chạy. Mọi E2E vẫn còn
(CHOICE-01), mỗi job vẫn chạy tuần tự với capture đầy đủ (CHOICE-03).

Số đo trên 200 run CI từ 25 đến 29/12/2026:

- Job `web` xanh có trung vị 60 phút, dài nhất 94 phút, và là job lâu nhất ở cả 43 run xanh được so.
- 27 trong 32 PR đã merge khi CI của chúng chưa xong.
- Trong 31 lượt `web` đỏ, 17 lượt đỏ ở pha thuộc bộ lõi. Không lượt nào đỏ ở nhóm opt-in, `standalone`
  hoặc `--release`. Sau mốc đó, [run của #1438](https://github.com/loveoverflowcom/vink/actions/runs/52459251812)
  đỏ ở ngân sách bundle trong nhóm `--release`, nên `develop` phải chạy nhóm này.

Phát lại 21 PR gần nhất có chọn Web qua planner và cộng trung vị từng pha, thời gian job `web` ước tính
giảm từ 65 xuống 28 phút. Đây là ước tính, chưa phải số đo trên runner. Xem lại lựa chọn khi `develop`
thường xuyên đỏ ở scenario đã hoãn: thêm scenario đó vào `PR_CORE` hoặc `WEB_AREAS` trong
[rules.rs](../../xtask/src/changed/rules.rs).

## Điều kiện bác bỏ một tối ưu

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
