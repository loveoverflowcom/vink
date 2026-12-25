# LayoutSpec R1 · Kiểm duyệt tác phẩm cho Moderator (Product Web)

**`DESIGN_PROPOSED` · `NO_APPROVED_REFERENCE` · `NOT_IMPLEMENTED`**

Tài liệu này là Bước 1 (**AC-01**) của [#1298](https://github.com/loveoverflowcom/vink/issues/1298) (issue con của [#747](https://github.com/loveoverflowcom/vink/issues/747)). Đặc tả mô tả lối vào, hàng chờ tác phẩm và màn chi tiết ca trên Product Web cho Moderator có bổ nhiệm toàn Vink còn hiệu lực. Chưa có mã UI nào được viết; **Bước 2 (UI) chờ lời duyệt của chủ sản phẩm cho đúng revision này**.

## 1. Bốn chiều trạng thái và phạm vi

Mốc đối chiếu nguồn: `develop@54c39358e4e51d88041ace6b8859c2eb243ba611` (nhánh `docs/1298-moderator-review-layout`).

| Chiều | Trạng thái hiện hành | Nguồn và phạm vi |
| --- | --- | --- |
| Quyết định sản phẩm | `PRODUCT_CONFIRMED` (phần nền) · nhiều proposal `PENDING` | Đã chốt: Q02, Q05, Mục III và Mục X của [#747](https://github.com/loveoverflowcom/vink/issues/747); [`ADM-01@r3`](../../decisions/proposals/moderation/ADM-01.r3.toml) ([signoff](../../decisions/signoffs/moderation/ADM-01.r3.toml)); `ADM-02@r1`; [`VDR-CANONICAL-URLS@r1`](../../decisions/proposals/platform/VDR-CANONICAL-URLS.r1.toml) ([signoff](../../decisions/signoffs/platform/VDR-CANONICAL-URLS.r1.toml)); N14 của [#1269](https://github.com/loveoverflowcom/vink/issues/1269) (24/12/2026). Còn `PENDING`: [`VDR-COMMUNITY-MODERATION@r1`](../../decisions/proposals/moderation/VDR-COMMUNITY-MODERATION.r1.toml), [`VDR-MODERATION-QUEUE-PAGINATION@r1`](../../decisions/proposals/moderation/VDR-MODERATION-QUEUE-PAGINATION.r1.toml), [`VDR-REVIEW-LEVEL@r1`](../../decisions/proposals/moderation/VDR-REVIEW-LEVEL.r1.toml), [`ADM-03@r2`](../../decisions/proposals/moderation/ADM-03.r2.toml), [`ADM-09@r2`](../../decisions/proposals/moderation/ADM-09.r2.toml). PR này không đổi trạng thái quyết định nào. |
| Thiết kế / Mốc thị giác | `DESIGN_PROPOSED` · `NO_APPROVED_REFERENCE` | Chưa có concept, canvas hay mốc thị giác được duyệt trên Google Drive cho màn này. |
| Triển khai | `NOT_IMPLEMENTED` | Product Web chưa mở route `/moderation`, `/moderation/cases/:id` hay lối vào Kiểm duyệt. Các URL `/kiem-duyet*` cũ tiếp tục trả `404` theo [#555](https://github.com/loveoverflowcom/vink/issues/555). |
| Kiểm chứng | Chỉ kiểm tĩnh tài liệu | Bước 1 chỉ chạy `specification render --check`, `verify static docs` và `verify static repo`. Toàn bộ AC-02…AC-10 đang `NOT_RUN`. |

**Trong phạm vi**

- Lối vào **Kiểm duyệt** cho Moderator còn bổ nhiệm: rail hoặc drawer trên desktop/tablet, trang **Tài khoản** (`/me`) trên mobile (giữ nguyên thanh bốn tab).
- Hàng chờ tác phẩm có phân trang tại `/moderation`.
- Chi tiết ca tác phẩm tại `/moderation/cases/:id`: tên bài, tác giả, nội dung và ảnh của đúng bản đã gửi, ghi chú nội bộ của chính người xem, nhận ca, trả ca, chuyển cấp Admin, duyệt và từ chối.
- Trạng thái biên, lỗi, cạnh tranh phiên bản, mất quyền, đổi tài khoản và mất phản hồi khi ghi.

**Ngoài phạm vi**

- Hàng chờ nhận xét, menu ba chấm ở Reader và Nhận xét, thu hồi bài đang công khai, ẩn và khôi phục nhận xét (thuộc phần còn lại của AC-04 và AC-07 của `#747`).
- Báo cáo nội dung (AC-12 của `#747`) và phân loại phản đối (AC-05 của `#747`).
- Vink Admin, tiếp quản ca, kết luận phản đối, bổ nhiệm Moderator, lịch sử quyết định toàn tác phẩm.
- Đổi quy tắc quyền hoặc hợp đồng API. Thiếu dữ liệu thì ghi rõ ở mục 2, không tự mở rộng API.
- Màn kiểm duyệt trên CMP Mobile.

## 2. Đối chiếu giả định và hợp đồng API hiện hành

Các kiểm tra bên dưới đọc trực tiếp từ nguồn tại `54c39358`:

| Hạng mục | Thực tế trong nguồn | Hệ quả cho LayoutSpec |
| --- | --- | --- |
| Đường dẫn chuẩn | Quy tắc kebab-case tiếng Anh tại [canonical-urls.md](../../architecture/canonical-urls.md): `/moderation` và `/moderation/cases/:id`, không dấu `/` cuối, `noindex, nofollow, no-store`, ngoài sitemap. Các URL `/kiem-duyet*` cũ giữ `404`. | Đề xuất route tĩnh `/moderation` và route động `/moderation/cases/:id`. Khi mở khóa Bước 2 sẽ cập nhật `xtask/src/web_boundary.rs`, `docs/engineering/web-preview-boundary.md`, `infra/cloudflare/production/worker.mjs` (`privateDocument`) và `retiredRoutes` trong `apps/vink-web/e2e/publication-author-smoke.mjs` (giữ ca âm `/kiem-duyet*`). |
| Hàng chờ phân trang ([#205](https://github.com/loveoverflowcom/vink/issues/205)) | `GET /api/v1/moderation/works/queue/page` trả `WorkModerationPage { authority_key, items: Vec<CaseSummary>, next_cursor }` (`services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto:106-110`). Thứ tự **cũ trước** (`created_at, id`), mặc định 50 / tối đa 100 mục mỗi trang (`VDR-MODERATION-QUEUE-PAGINATION@r1`). | Dùng `/moderation/works/queue/page`, không dùng mảng `Link` cũ. Nếu `authority_key` đổi giữa hai trang (kể cả khi HTTP 200), bỏ chuỗi cũ và tải lại từ trang đầu kèm thông báo nhẹ. |
| Khoảng trống của `CaseSummary` | `CaseSummary` (`moderation.proto:86-98`) chỉ có: `id`, `title`, `subject_kind`, `work_id`, `revision_id`, `decision_version`, `origin`, `version`, `state`, `claimed_by`, `created_at_rfc3339`. Trên bề mặt Product (`services/vink-app/src/http/moderation.rs:444-447`), `claimed_by` bị lọc chỉ giữ lại khi chính người xem giữ ca; ca người khác giữ có `state = "claimed"` và `claimed_by = None`. | `CaseSummary` **không có** `author_name` và **không có** số lượng ảnh. Thẻ hàng chờ chỉ hiển thị các trường thật này; không bịa hay gọi N+1 `GET /cases/:id` để lấy tên tác giả/ảnh. Tên tác giả và ảnh chỉ xuất hiện ở màn chi tiết ca. |
| **Lệch giả định về lý do từ chối** | Issue `#1298` giả định *"API cho phép từ chối không kèm lời nhắn"*. Tuy nhiên mã hiện hành **bắt buộc** có lý do khi `verdict = "rejected"`: `CaseRefusal::ReasonRequired` tại `services/vink-app/src/domain/moderation/case.rs:554-556` ánh xạ thành `422 reason_required` (`services/vink-app/src/application/moderation.rs:154`). `DecisionReason::parse` (`services/vink-app/src/domain/moderation.rs:133-145`) yêu cầu **một dòng**, 1–240 ký tự sau trim, không ký tự điều khiển/xuống dòng (`422 validation_failed`). Với `verdict = "approved"`, `reason` là tùy chọn. | Vì `#1298` không cho đổi hợp đồng API, LayoutSpec bám hợp đồng thật: khi chọn **Từ chối**, hiện ô **"Lời nhắn gửi tác giả (lý do theo chính sách)"** (1 dòng, tối đa 240 ký tự, có chữ `"(bắt buộc)"`). Nếu chủ sản phẩm muốn cho phép từ chối không kèm lời nhắn, cần một lát đổi API riêng trước Bước 2. |
| Ghi chú nội bộ (`POST .../note`) | `case.rs:441-461` cho phép người đang giữ ca (`state = "claimed"` và `claimed_by == viewer`) hoặc Admin thêm ghi chú. `InternalNote::parse` (`case.rs:195-206`): 1–2.000 ký tự, cho phép `\n`, cấm ký tự điều khiển khác; mỗi lần lưu tăng `case.version`. Trên Product (`http/moderation.rs:493-496`), `GET` chỉ trả ghi chú do chính người xem tạo (`author_id == actor.principal()`). | Form ghi chú nội bộ chỉ hiển thị khi `state = "claimed"` và chính người xem giữ ca. Khi có xung đột `409` hoặc mất phản hồi, giữ nguyên chữ đã gõ trong ô ghi chú và ô lời nhắn gửi tác giả cho tới khi cùng người xem gửi xong hoặc rời ca. |
| Phạm vi đọc và ca mức Admin (`MOD-15`, `#1283`) | `get_case_detail` (`services/vink-app/src/persistence/moderation.rs:780-818`) trả `404` khi ca không tồn tại, tác giả rút riêng tư/xóa bài, ca đã từ chối/đóng mà bản gửi không công khai, hoặc (sau `#1283`) ca mức `admin`. Khi ca đã duyệt và bản gửi vẫn công khai, `GET` trả `state = "concluded"`. Nếu người xem là tác giả bài, trả `403 recused`. | Product không có endpoint lịch sử quyết định toàn tác phẩm hay tiếp quản ca (`takeover` chỉ có trên Staff). Không hiển thị nút Tiếp quản và không gợi ý ca `404` có phải ca mức `admin` hay không. |
| Quyền mở màn từ phiên hiện có | `CurrentAccount.moderation` (`apps/vink-web/src/contract.rs:850-859`) có hai cờ `{ works: bool, comments: bool }`. Màn này chỉ kiểm `moderation.is_some_and(|m| m.works)` từ kết quả `GET /api/v1/auth/session` đã có. | Người không có quyền (`Anonymous`, `NeedsPrincipal`, `Suspended`, `Unavailable`, member thường, người chỉ giữ ghế Admin không có preset Moderator) không thấy lối vào, không tải closure UI, không gọi moderation API và không phát thêm lượt gọi xác thực. |

**Mã lỗi HTTP kiểm từ `services/vink-app/src/http/error.rs` và `services/vink-app/src/application/moderation.rs:145-160`:**

- `401`: chưa xác thực / hết phiên.
- `403`: `not_authorized`, `recused`, `not_claimant`, `escalated_to_admin`, `appeal_open` (từ `CaseRefusal::AppealOpen`).
- `404`: ca không tồn tại, đã rút/xóa, đã từ chối/đóng không còn phạm vi đọc, hoặc ca mức `admin` sau `#1283`.
- `409`: `already_claimed`, `case_version_stale`, `stale_decision`, `case_closed`, `publication_changed`, `images_not_reviewable`, `appeal_open` (từ kiểm tra sớm trong `conclude_in` tại `persistence/moderation.rs:1448`).
- `422`: `reason_required`, `note_required`, `wrong_subject`, `validation_failed`, cursor/query không hợp lệ.

## 3. So sánh ba hướng cấu trúc

Tất cả các hướng được so trên **cùng mặt bằng**:

- **Vai trò:** Moderator toàn Vink đang còn bổ nhiệm, dùng phiên Product hiện có.
- **Nội dung mẫu `[Mẫu]`:** ca *“Đêm mưa bên bến cũ”* (2 bài thơ nhiều khổ có dấu tiếng Việt + 3 ảnh minh họa, trong đó ảnh 2/3 lỗi tải).
- **Viewport:** `1280 × 720 px` và `390 × 844 px`, sáng/tối, chữ **200%**.
- **Ca khó chung:** Moderator vừa nhận ca, đang soạn dở lời nhắn từ chối và ghi chú nội bộ thì gặp xung đột phiên bản (`409 case_version_stale`) hoặc bị thu hồi bổ nhiệm (`403`).

| Tiêu chí | A · Hai trang, chi tiết hai cột trên desktop (**khuyến nghị**) | B · Hai trang, chi tiết một cột ở mọi cỡ | C · Một màn Master-Detail hai cột |
| --- | --- | --- | --- |
| Cây vùng ngắn | `/moderation` → `/moderation/cases/:id` → `Grid #mod-case-workspace` (`#mod-case-manuscript` \| `#mod-case-sidebar`: `#mod-decision-panel` + `#mod-notes-panel`) | `/moderation` → `/moderation/cases/:id` → `#mod-case-manuscript` → `#mod-decision-panel` → `#mod-notes-panel` | `/moderation` → `Grid` (`#mod-queue-list` trái 320px \| `#mod-case-detail` phải) |
| Nội dung & CTA chính | Cột trái giữ bề rộng đọc `42rem` chuẩn Reader. Cột phải đặt `#mod-decision-panel` (1 CTA chính đổi theo state: `Nhận ca` hoặc `Ghi quyết định`) tách hẳn `#mod-notes-panel`. | Đọc bài toàn chiều rộng `42rem`. CTA nằm sau bài thơ và 3 ảnh. | Vừa thấy danh sách vừa đọc bài. CTA đặt dưới hoặc cuối cột phải. |
| Xuống màn hẹp (`< 1100 px`) & chữ 200% | Tự xếp về 1 cột tuyến tính: **bài đọc trước → xử lý ca → ghi chú nội bộ**. Không cuộn lồng. | Không đổi cấu trúc, luôn 1 cột. | Sụp về danh sách → chi tiết riêng, phải duy trì hai mô hình điều hướng và hai trạng thái focus. |
| Xử lý ca khó chung (`409` / `403` khi đang gõ) | Trên `1280 px`, banner `409` và nút `Đọc lại ca` nằm ngay cạnh bài thơ và form đang gõ — không cần cuộn lên đầu mới thấy xung đột. Khi `403`, xóa trọn trang chi tiết; không có hàng chờ bên cạnh để rò dữ liệu cũ. | Phải cuộn qua 2 bài thơ và 3 ảnh để đi qua lại giữa ảnh lỗi 2/3, thông báo `409` và ô lời nhắn từ chối. | Khi `403` hoặc đổi tài khoản, dễ sót hàng cũ ở cột trái nếu hủy bất đồng bộ lệch nhịp; cột bài bị bó hẹp ở `1280 px` khi chữ 200%. |
| Đánh đổi | Cần một lưới responsive (`≥ 1100 px` ↔ `< 1100 px`), thêm quy tắc giữ thứ tự đọc DOM trước–sau. | Đơn giản CSS nhất, nhưng mỏi tay cuộn khi duyệt bài dài có ảnh. | Duyệt nhanh hơn trên màn rất rộng, nhưng tốn chỗ đọc thơ, phức tạp Back/focus và rủi ro sót dữ liệu cũ. |

**Khuyến nghị Hướng A:**

1. Khớp tự nhiên hai URL chuẩn `/moderation` và `/moderation/cases/:id` (giữ `Back` và lịch sử trình duyệt rõ ràng).
2. Giữ bề rộng đọc `42rem` (`--vk-measure`) của Reader và trần ảnh `672px` của [LayoutSpec ảnh R2](../writing/editor-images-layout.md), tránh ép khổ thơ.
3. Ở desktop (`≥ 1100 px`), người duyệt đối chiếu ảnh/đoạn thơ ngay cạnh lời nhắn gửi tác giả và cảnh báo `409` / `images_not_reviewable`, đồng thời tách **ghi chú nội bộ** thành `Surface` riêng để không nhầm với lời nhắn tác giả.
4. Trên tablet/mobile (`< 1100 px`) và khi chữ 200%, cột tự xếp dọc **bài đọc trước → quyết định → ghi chú nội bộ** để giữ trải nghiệm đọc thơ yên tĩnh.
5. Bác Hướng C vì khó bảo toàn cô lập khi `403`/đổi tài khoản và bóp hẹp cột đọc; bác Hướng B vì gây mất ngữ cảnh khi xử lý bài dài + `409`/ảnh lỗi trên desktop.

## 4. LayoutSpec chi tiết — Hướng A

```text
LayoutSpec: Product Web · Kiểm duyệt tác phẩm cho Moderator R1 (proposed, chờ chủ sản phẩm duyệt AC-01)
Context: Moderator toàn Vink có bổ nhiệm còn hiệu lực (CurrentAccount.moderation.works == true),
  dùng phiên Product hiện có để duyệt hàng chờ tác phẩm, đọc đúng bản gửi (gồm ảnh) và ra quyết định.
  Nội dung minh họa “[Mẫu]”: bài “Đêm mưa bên bến cũ” (2 bài thơ nhiều khổ, 3 ảnh minh họa).
Intent: Điều hướng theo quyền → danh sách hàng chờ phân trang (cũ trước) → trang chi tiết hai cột
  (đọc bản gửi là việc chính, quyết định có đúng một hành động chính, ghi chú nội bộ tách riêng).
  Điều người dùng phải làm được: tìm ca → mở ca → đọc đủ chữ/ảnh bản gửi → nhận ca →
  ghi chú/trả ca/chuyển cấp/duyệt/từ chối → phục hồi an toàn khi xung đột, lỗi mạng hoặc mất quyền.
Sources: develop@54c39358e4e51d88041ace6b8859c2eb243ba611; apps/vink-web/src/{lib,shell,account,
  contract,read_lifecycle,routes,server,split_routes}.rs; apps/vink-web/src/pages/{me,submitted_revision}.rs;
  apps/vink-admin-web/src/moderation/{work_case_page,snapshot,state}.rs;
  services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto;
  services/vink-app/src/{domain/moderation.rs,domain/moderation/case.rs,http/moderation.rs,
  persistence/moderation.rs,application/moderation.rs};
  docs/domains/writing/editor-images-layout.md; docs/design-system/application-layout.md;
  docs/domains/accounts/personal-library.md; packages/ui-system/shared/{tokens.json,components.md,states.md,navigation.md}.
References: không có mốc được duyệt (`NO_APPROVED_REFERENCE`).
  Kế thừa (từ code/spec hiện có): shell NavigationRail / BottomNavigation / AdaptiveScaffold của Product Web,
  token Lavender sáng/tối, Be Vietnam Pro (UI) + Literata (văn đọc), quy tắc ảnh R2 (`editor-images-layout.md`),
  quy tắc trạng thái UIS-03 (`states.md`), mẫu `NotFoundContent` khi không có quyền.
  Được đổi (theo phản hồi duyệt): bố cục thẻ hàng chờ, vị trí khối ghi chú, câu chữ trạng thái và modal xác nhận chuyển cấp.

Shell Entry (trong AdaptiveShell hiện có, không đổi thanh 4 tab mobile)
  NavigationRail #navigation (≥ 760 px) & ShellDialog #navigation-expanded (drawer tablet 760–1099 px)
    NavItem [data-destination="moderation"] (chỉ render khi CurrentAccount.moderation.works == true)
      — icon IconName::VerifiedUserOutline, nhãn “Kiểm duyệt”, href="/moderation", đặt sau “Bàn viết”
  BottomNavigation #bottom-navigation (< 760 px)
    — giữ nguyên 4 tab: Khám phá · Bàn viết · Thông báo · Tài khoản
    — đánh dấu aria-current="page" trên tab Tài khoản khi pathname thuộc /moderation hoặc /moderation/cases/:id
  AccountHub #page-account (route /me)
    Region #me-moderation-entry (chỉ render khi CurrentAccount.moderation.works == true; ẩn tại ≥ 760 px)
      Link #me-moderation-link (href="/moderation", icon IconName::VerifiedUserOutline, nhãn “Kiểm duyệt tác phẩm”,
        dòng phụ “Hàng chờ duyệt tác phẩm toàn Vink”, chevron IconName::ExpandMore)

Screen #moderation-queue — /moderation (trang vỏ riêng tư, browser-read, no-store)
  [Nếu không có quyền: thay toàn bộ bên trong #noi-dung bằng NotFoundContent hiện có, không gửi API kiểm duyệt]
  Column #mod-queue-page (tối đa var(--vk-size-page-column) = 48rem)
    Row #mod-queue-header
      BackLink #mod-queue-back (href="/me", nhãn “Tài khoản”; chỉ hiện khi < 760 px)
      Heading #mod-queue-title (H1, tabindex="-1") — “Kiểm duyệt” + mô tả ngắn “Ca tác phẩm đang chờ duyệt”
      Button #mod-queue-refresh (Outlined, IconName::Refresh) — “Đọc lại” (ẩn khi chưa từng tải xong)
    Region #mod-queue-status (role="status", aria-live="polite") — số ca đã tải, trạng thái đang đọc
    InlineNotice #mod-queue-authority-notice (Tone::Warning, chỉ hiện khi authority_key đổi giữa hai trang)
      — “Quyền hoặc hàng chờ đã thay đổi. Đã tải lại từ đầu.”
    Region #mod-queue-content (ContentRegion, EdgeProgress khi refresh)
      [Đang tải lần đầu] Skeleton (shape thẻ 4 dòng) + nhãn “Đang tải hàng chờ…”
      [Lỗi đọc lần đầu] ReadFailure — thông điệp + nút “Thử lại”
      [Rỗng đã xác nhận: items == [] && next_cursor == None] EmptyState (compact=false)
        — icon IconName::VerifiedUserOutline, “Không có tác phẩm chờ duyệt”,
        — mô tả “Tất cả ca trong phạm vi của bạn đã được xử lý.”
      [Có dữ liệu] List #mod-queue-list (ul, gap var(--vk-space-card-gap) = 8px)
        ListItem #mod-case-{case_id} (Surface nền var(--vk-bg-content), bo var(--vk-radius-card) = 20px)
          Link (href="/moderation/cases/{case_id}", một liên kết chính bao nội dung thẻ)
            Row — nhãn trạng thái (viên: icon + chữ) · nhãn nguồn ca (origin) · thời gian gửi (Timestamp, cũ trước)
            Heading (H2, font Literata) — tiêu đề bản gửi (thiếu thì “Tác phẩm chưa có nhan đề”)
            Text (meta) — “Ca {8 ký tự đầu id} · v{version}”
              [Không hiện tên tác giả hay số ảnh vì CaseSummary chưa có hai trường này]
      Region #mod-queue-footer
        [Còn next_cursor] Button #mod-queue-more (Tonal, hoặc pending khi tải) — “Tải thêm”
        [Lỗi khi tải thêm] InlineNotice (Tone::Error) + nút “Thử lại tải trang sau” (giữ nguyên các ca đã tải)
        [Hết trang && !items.is_empty()] Text #mod-queue-end — “Đã hết danh sách”

Screen #moderation-case — /moderation/cases/:id (trang vỏ riêng tư, browser-read, no-store)
  [Nếu không có quyền hoặc 404: NotFoundContent trung tính; không gợi ý ca mức admin có tồn tại]
  Column #mod-case-page (tối đa var(--vk-measure-wide) = 70rem trên desktop, 100% ở màn hẹp)
    Row #mod-case-bar
      BackLink #mod-case-back (href="/moderation", nhãn “Kiểm duyệt”)
      Button #mod-case-reload (Outlined, IconName::Refresh) — “Đọc lại ca”
    Header #mod-case-header
      Heading #mod-case-title (H1, tabindex="-1", font Literata) — tiêu đề bản gửi
      Text #mod-case-meta — “{author_name} · gửi lúc {Timestamp} · ca {8 ký tự đầu} · v{version}”
      Row #mod-case-badges — viên trạng thái ca (chữ + icon) · viên nguồn ca (origin)
    InlineNotice #mod-case-stale-banner (Tone::Warning, chỉ hiện khi stale hoặc Uncertain)
      — khóa thao tác ghi, giải thích sự việc + nút “Đọc lại ca”

    Grid #mod-case-workspace
      Region #mod-case-manuscript (Surface nền var(--vk-bg-content), radius 20px, measure var(--vk-measure) = 42rem)
        Row #mod-manuscript-head
          Heading #mod-manuscript-title (H2) — “Bản đã gửi”
          Region #mod-view-switch (role="group", nhãn “Cách xem bản gửi”, chỉ khi format == markdown có ảnh)
            Button (aria-pressed) — “Bản đọc” | “Nguồn”
        Text #mod-manuscript-note — “Chỉ hiển thị đúng phiên bản tác giả đã gửi duyệt, không lấy bản nháp hiện tại.”
        Region #mod-manuscript-body (Literata, giữ đúng đoạn văn, ngắt dòng, khổ thơ và chữ có dấu như Reader)
          [Nếu bản gửi có ảnh] Lặp theo thứ tự trong nguồn (quy tắc editor-images-layout.md R2):
            Region #mod-review-image-{index} (tabindex="-1")
              ImageFrame (nền lót var(--vk-picture-matte), giữ tỷ lệ gốc, trần rộng 672px, cao clamp(320px, 65svh, 720px))
              Row — “Ảnh {n}/{total}” · “Mô tả: …” (hoặc “Tác giả chưa viết mô tả”)
              [Khi ảnh lỗi] Text “Chưa tải được ảnh {n}.” + Button (Tonal) “Thử lại ảnh {n}”
              [Khi ảnh đã tải] Button (Text) “Xem lớn” (mở #mod-image-viewer)
        [Nếu document == None] InlineNotice (Tone::Info) — “Bản đã gửi không còn trong phạm vi đọc.”

      Column #mod-case-sidebar
        Surface #mod-decision-panel (tone Low, radius 20px, padding space-5/6)
          Heading #mod-decision-heading (H2) — “Xử lý ca”
          InlineNotice #mod-action-notice (role="status" | "alert", cạnh hành động; kèm nút “Đọc lại ca” khi cần)
          [Nếu ca có ảnh] Region #mod-image-readiness
            Text (role="status") — “Đã tải {ok}/{total} ảnh”
            [Còn ảnh chưa tải] Text “Cần tải đủ ảnh trước khi duyệt.” + Button (Text) “Đến ảnh {n}”
          [state == "queued"]
            Text — “Nhận ca để ghi chú nội bộ, chuyển cấp hoặc đưa ra quyết định.”
            Button #mod-claim (Filled — hành động chính duy nhất) — “Nhận ca”
          [state == "claimed" && claimed_by == viewer]
            RadioGroup #mod-verdict-group (legend “Kết quả cho bản đã gửi”, required)
              Option "approve" — “Duyệt và công khai” (disabled nếu có ảnh chưa tải xong hoặc thiếu manifest)
              Option "reject" — “Từ chối bản đã gửi” (luôn chọn được kể cả khi ảnh lỗi)
            [Hiện khi chọn "reject"] TextField #mod-author-message (Variant Underline hoặc ExternalLabel,
              1 dòng, required, max_length=240, nhãn “Lời nhắn gửi tác giả (bắt buộc)”,
              help “Một dòng, tối đa 240 ký tự. Tác giả thấy lời nhắn này.”)
            Button #mod-conclude (Signal<ButtonVariant>: Filled khi duyệt/chưa chọn, Danger khi từ chối)
              — “Ghi quyết định” (hành động chính duy nhất; disabled khi stale, ảnh chưa đủ nếu chọn duyệt)
            Divider (decorative=true)
            Row #mod-secondary-actions
              Button #mod-release (Text) — “Trả ca”
              Button #mod-escalate (Text, has_popup="dialog") — “Chuyển lên Admin”
          [state == "claimed" && claimed_by == None (ca của người khác)]
            InlineNotice (Tone::Info) — “Một Moderator khác đang giữ ca này. Bạn chỉ xem được bản đã gửi.”
          [state == "escalated"]
            InlineNotice (Tone::Warning) — “Ca đã chuyển lên Admin. Chỉ Admin trên Vink Admin mới xử lý tiếp.”
          [state == "concluded" || state == "closed"]
            InlineNotice (Tone::Info) — “Ca này đã đóng. Không thể thay đổi quyết định từ màn này.”

        Surface #mod-notes-panel (Surface riêng, cách #mod-decision-panel 16px — tách biệt rõ lời nhắn tác giả)
          Heading #mod-notes-heading (H2) — “Ghi chú nội bộ của bạn”
          Text — “Chỉ bạn và Admin thấy ghi chú này. Không bao giờ gửi cho tác giả.”
          List #mod-notes-list (ul) — từng ghi chú của chính người xem + Timestamp; rỗng: “Bạn chưa có ghi chú nào cho ca này.”
          [Chỉ hiện khi state == "claimed" && claimed_by == viewer]
            Form #mod-note-form
              TextArea #mod-note-input (max_length=2000, nhãn “Thêm ghi chú nội bộ”, giữ nguyên chữ khi 409/lỗi mạng)
              Text #mod-note-count — “{len}/2.000”
              Button #mod-note-submit (Outlined, kind=Submit) — “Lưu ghi chú”

        SupportingDetails #mod-case-meta-details (thu gọn mặc định) — “Thông tin kỹ thuật ca”
          DescriptionList — mã ca, mã tác phẩm, mã bản gửi, phiên bản quyết định, phiên bản ca (CAS), content digest

Overlays
  Dialog #mod-escalate-confirm (AlertDialog / Dialog xác nhận)
    — Tiêu đề: “Chuyển ca lên Admin?”
    — Nội dung: “Sau khi chuyển, bạn không thể tự nhận lại hoặc ghi quyết định trên ca này.”
    — Hành động: “Hủy” (Text) · “Chuyển lên Admin” (Danger/Filled)
  Dialog #mod-image-viewer (DialogKind::Large, theo editor-images-layout.md R2)
    — Tiêu đề: “Ảnh {n}/{total}”
    — Nội dung: ảnh lớn trên nền lót var(--vk-picture-matte) + mô tả của tác giả
    — Hành động: “Ảnh trước” · “Ảnh sau” · “Đóng” (Escape đóng, ArrowLeft/ArrowRight đổi ảnh)
```

### Grid Areas cho `#mod-case-workspace`

- **Desktop (`≥ 1100 px`, 2 cột):**
  - Cột 1: `minmax(0, 42rem)` (khớp `--vk-measure` của Reader và trần ảnh `672px`).
  - Cột 2: `minmax(20rem, 24rem)` (khoảng `320–384 px`, đủ rộng cho nhãn nút tiếng Việt, form lý do và ghi chú).
  - Khoảng cách cột: `24px`.
  - Ma trận:
    ```text
    "manuscript sidebar"
    ```
  - `#mod-case-sidebar` dùng `position: sticky; top: 16px` chỉ khi chiều cao vùng sidebar nhỏ hơn viewport (hoặc cuộn tự nhiên theo trang — **không** tạo thanh cuộn lồng bên trong sidebar khi chữ 200%).
- **Tablet và Mobile (`< 1100 px`, 1 cột):**
  - Ma trận:
    ```text
    "manuscript"
    "sidebar"
    ```
  - Đọc trọn bản gửi (hoặc cuộn tới `#mod-decision-panel` bằng một liên kết neo tùy chọn chỉ hiện khi bài dài hơn 1,5 viewport) rồi tới quyết định, ghi chú nội bộ và thông tin kỹ thuật.

### Các thuộc tính bắt buộc của LayoutSpec

- **Hierarchy:** Thứ tự đọc và Tab: `SkipLink` → điều hướng (`#navigation` / `#bottom-navigation`) → `#noi-dung` → back link / tiêu đề trang (H1) → banner xung đột (nếu có) → bản đã gửi (H2) → xử lý ca (H2, một CTA chính) → ghi chú nội bộ (H2) → thông tin kỹ thuật thu gọn. Đọc bài là việc chính; lời nhắn gửi tác giả (`#mod-author-message`) và ghi chú nội bộ (`#mod-note-input`) nằm ở hai `Surface` khác nhau, tiêu đề và mô tả khác nhau.
- **Sizing:** Hàng chờ rộng tối đa `--vk-size-page-column` (`48rem`). Chi tiết ca rộng tối đa `--vk-measure-wide` (`70rem`), cột đọc bài giữ `--vk-measure` (`42rem`). Thẻ hàng chờ dùng `--vk-space-card-gap` (`8px`), bo `--vk-radius-card` (`20px`). Vùng chạm tối thiểu `--vk-size-hit-target` (`44px`, control thường `--vk-density-control-height` `48px`). Không đặt chiều cao cố định cho tiêu đề, khổ thơ, thẻ ca hay ô nhập; tiêu đề dài xuống dòng tự nhiên, mã UUID/digest dùng `overflow-wrap: anywhere`.
- **Responsive:**
  - `≥ 1100 px` (desktop): lối vào ở `#navigation` (rail mở 220px hoặc gọn 96px theo preference); `#me-moderation-entry` ẩn để không trùng điểm vào; chi tiết ca hai cột.
  - `760–1099 px` (tablet): lối vào ở rail 96px và drawer `#navigation-expanded`; `#me-moderation-entry` ẩn; chi tiết ca xếp dọc 1 cột.
  - `< 760 px` (mobile): thanh dưới `#bottom-navigation` giữ nguyên **4 tab** (`Khám phá` · `Bàn viết` · `Thông báo` · `Tài khoản`), đánh dấu `Tài khoản` khi ở `/moderation*`; lối vào nằm trong `/me` (`#me-moderation-entry`), kèm `BackLink` về `/me` ở đầu `/moderation`; chi tiết ca xếp dọc 1 cột.
  - Khi đổi kích thước giữa `760 px` hoặc `1100 px`: **không** remount form đang gõ và không mất trạng thái `choice`, `#mod-author-message` hay `#mod-note-input`.
- **Scroll:** Một vùng cuộn chính ở tài liệu/main. Không tạo cuộn lồng trong `#mod-case-sidebar` hay `#mod-case-manuscript`. Khi mở ca từ hàng chờ và bấm Back, giữ nguyên vị trí cuộn, các trang đã tải và trả focus về thẻ `#mod-case-{id}` nếu ca còn trong danh sách (theo mẫu `profile_return` / `DeskReturn`). Không che control focus sau `#bottom-navigation` (giữ `scroll-padding-bottom` hoặc cơ chế reveal giống `empty_state.rs:17-35`).
- **Overlays:**
  - `#mod-escalate-confirm`: mở từ `#mod-escalate`, focus vào tiêu đề hoặc nút hủy; `Escape` / bấm ngoài / `Hủy` đóng và trả focus về `#mod-escalate`. Đang gửi thì chặn đóng.
  - `#mod-image-viewer`: mở từ nút `Xem lớn` của ảnh `i`; `ArrowLeft` / `ArrowRight` chuyển ảnh (tôn trọng biên mờ nút ở ảnh đầu/cuối); `Escape` / `Đóng` trả focus về đúng nút `Xem lớn` của ảnh đang xem (hoặc ảnh đã mở ban đầu).
- **Themes:** Sáng và tối dùng chung cấu trúc, ánh xạ vai trò token trong `packages/ui-system/shared/tokens.json`: nền trang `--vk-bg-page`, thẻ/surface `--vk-bg-content` / `--vk-surface-container-low`, nền lót ảnh `--vk-picture-matte` (`#fffaff` sáng / `#e3d8ec` tối), trạng thái đang giữ/thông tin `--vk-secondary-container` / `--vk-on-secondary-container`, cảnh báo `--vk-warning-container` / `--vk-on-warning-container`, lỗi/từ chối `--vk-error-container` / `--vk-on-error-container`, focus `--vk-size-focus-ring` (`3px`) màu `--vk-focus-ring`. Mọi trạng thái có **chữ + icon**, không chỉ dựa vào màu. Hỗ trợ `forced-colors: active` (viền hệ thống, giữ rõ vòng focus).
- **States:** Xem đầy đủ ở mục 5.
- **Interaction:**
  - **Nhận/trả/chuyển cấp/lưu ghi chú/ghi quyết định:** trigger → chuyển nút sang `ActionState::pending` (giữ nguyên nhãn và kích thước vùng chạm, chặn bấm đúp) → sau khi API trả `200`, đọc lại chi tiết ca để đồng bộ `version` và trạng thái mới → đặt focus về `#mod-action-notice` (hoặc `#mod-decision-heading` khi nút cũ không còn tồn tại trong DOM, ví dụ sau khi nhận ca xong `#mod-claim` biến mất).
  - **IME tiếng Việt:** `#mod-author-message` và `#mod-note-input` là `<input>` / `<textarea>` DOM native của `vink-ui` (`TextField` / `TextArea`), giữ nguyên node DOM khi re-render, không submit giữa `composition`, kiểm Telex/VNI và NFC/NFD.
  - **Reduced motion (`prefers-reduced-motion`):** mọi chuyển tiếp về `0ms`, vòng lặp tải (`Skeleton`, `LoadingIndicator`, `EdgeProgress`) dừng tĩnh ở khung có nhãn.
- **Accessibility:** Landmarks `nav` (main/rail), `main` (`#noi-dung`). Đúng một H1 mỗi trang (`#mod-queue-title`, `#mod-case-title`). Danh sách hàng chờ và danh sách ghi chú là `<ul>`/`<li>`. RadioGroup có `<fieldset><legend>`. `InlineNotice` lỗi/xung đột dùng `role="alert"` hoặc `aria-live="polite"` tùy mức khẩn (không spam mỗi frame). Nút biểu tượng và nút theo chỉ số ảnh đều có tên truy cập đầy đủ (vd. `"Thử lại ảnh 2"`, `"Xem lớn ảnh 2"`). Không ẩn lý do disabled trong tooltip — luôn hiện chữ bên dưới hoặc ngay cạnh nút.
- **Invariants:**
  - Không cuộn ngang ở `320`, `390`, `768`, `1280 CSS px` tại cả chữ `100%` và `200%` (ghi nhận kết quả riêng cho `100%` và `200%`).
  - Vùng chạm ≥ `44 × 44 CSS px` cho mọi nút, liên kết thẻ và mục điều hướng.
  - Dữ liệu ca, danh sách hàng chờ, ghi chú nội bộ và URL ảnh **không** nằm trong `localStorage`, `sessionStorage`, `IndexedDB`, Service Worker, cache công khai hay HTML SSR.
  - Khách, thành viên thường và người chỉ giữ ghế Admin mở `/moderation` hoặc `/moderation/cases/:id`: hiện `NotFoundContent`, **0** request tới `/api/v1/moderation/*` và **0** lượt gọi xác thực thêm.
  - Ca có ảnh chưa tải đủ: **chỉ** khóa phương án `Duyệt và công khai`; `Từ chối bản đã gửi`, `Trả ca`, `Chuyển lên Admin` và `Thử lại ảnh` vẫn hoạt động.
- **Compare:** Kiểm ở `320`, `390`, `768` và `1280 px`; sáng và tối; chữ `100%` và `200%` báo riêng; đủ các trạng thái ở mục 5; bàn phím (Tab, Enter, Space, Escape, ArrowLeft/Right) + trả focus + một lượt trình đọc màn hình thật.

## 5. Ma trận trạng thái UX, lỗi và cạnh tranh

### 5.1. Mười trạng thái UX bắt buộc

| Trạng thái | Nơi áp dụng | Hiển thị & hành động | Focus & live region |
| --- | --- | --- | --- |
| Đang tải | Hàng chờ / chi tiết ca | Trong khi `Standing::Unknown`: `PendingRead` “Đang kiểm tra phiên…”. Sau khi xác nhận quyền: `Skeleton` đúng hình học + “Đang tải hàng chờ…” / “Đang tải chi tiết ca…”. | Không cướp focus khi dữ liệu về. |
| Rỗng | Hàng chờ | **Chỉ** khi `items.is_empty() && next_cursor.is_none()` (đã xác nhận hết trang). Icon `VerifiedUserOutline`, “Không có tác phẩm chờ duyệt”. Không hiện trạng thái rỗng nếu mới chỉ lỗi hoặc còn `next_cursor`. | Thông báo qua `#mod-queue-status` (`polite`). |
| Lỗi đọc | Hàng chờ / chi tiết ca | Lần đầu lỗi mạng/`5xx`: `ReadFailure` kèm nút `Thử lại`. Lỗi `Tải thêm` trang sau: giữ nguyên các ca đã tải, hiện `InlineNotice` lỗi + `Thử lại tải trang sau`. Cursor `422`: xóa cursor hỏng, nút `Tải lại từ đầu`. | Lỗi đầu trang dùng `role="alert"`; không tự xóa dữ liệu đang hữu ích khi lỗi refresh tạm thời. |
| Hết phiên | Mọi màn | `Anonymous`, `Unavailable` hoặc API trả `401`: gỡ ngay nội dung ca và ghi chú khỏi DOM/bộ nhớ; nếu là mở thẳng URL lúc chưa đăng nhập thì hiện `NotFoundContent` (không login wall để lộ sự tồn tại của trang kiểm duyệt). Nếu hết phiên **khi đang đọc/gõ**: gỡ nội dung ca ngay, hiện thông báo “Phiên đăng nhập đã kết thúc.” kèm liên kết về `/me` (giữ không lộ nội dung bài sau khi mất phiên). | `role="alert"`, focus về thông báo phiên. |
| Không có quyền | Mở thẳng URL | `CurrentAccount.moderation` thiếu hoặc `works == false` (khách, member thường, người chỉ giữ ghế Admin không có preset Moderator): hiện `NotFoundContent` giống hệt route không tồn tại. Không gọi `/api/v1/moderation/*`, không thêm lượt gọi `/auth/session`. | Không gợi ý màn kiểm duyệt có tồn tại. |
| Ca chưa nhận | Chi tiết ca (`queued`) | Bản gửi đọc được đầy đủ. `#mod-decision-panel` có một CTA chính `Nhận ca` (`Filled`). Form ghi chú nội bộ ẩn. | Sau khi nhận thành công, đọc lại ca và focus về `#mod-action-notice` / `#mod-decision-heading`. |
| Ca của mình | Chi tiết ca (`claimed`, `claimed_by == viewer`) | Hiện `RadioGroup` Duyệt / Từ chối, ô lời nhắn gửi tác giả (khi chọn Từ chối), CTA chính `Ghi quyết định`, hai nút phụ `Trả ca` và `Chuyển lên Admin`. Hiện form `#mod-note-form`. | Khi chọn Từ chối, không tự nhảy focus; thông báo bắt buộc hiện ngay dưới ô lời nhắn. |
| Ca của người khác | Chi tiết ca (`claimed`, `claimed_by == None`) | Hiện nhãn “Đang có người giữ” + `InlineNotice` thông tin “Một Moderator khác đang giữ ca này.” Ẩn toàn bộ nút nhận/trả/chuyển cấp/quyết định và form ghi chú. | Vẫn đọc được bản gửi (theo `MOD-15` khi ca đang mở). |
| Đã chuyển cấp | Chi tiết ca (`escalated`) | Hiện nhãn “Đã chuyển cấp Admin” + `InlineNotice` cảnh báo. Khóa mọi thao tác ghi và form ghi chú. | Không có nút Tiếp quản (chỉ có trên Vink Admin). |
| Đã đóng | Chi tiết ca (`concluded`/`closed` hoặc `404`) | Nếu API trả `state = "concluded"` (bản gửi vẫn công khai): khóa mọi nút ghi và form ghi chú, hiện “Ca này đã đóng.” Nếu API trả `404`: gỡ nội dung bản gửi và ghi chú, hiện `NotFoundContent` trung tính. | Không tiết lộ lý do đóng nhạy cảm nếu API trả `404`. |

### 5.2. Tám tình huống lỗi và cạnh tranh

| Tình huống | Phản hồi API / nguồn | Cách giao diện xử lý |
| --- | --- | --- |
| Hai Moderator cùng bấm nhận một ca | `409 already_claimed` | Bật `stale`, hiện `#mod-case-stale-banner`: “Ca đã có người khác nhận. Đọc lại ca để xem trạng thái mới.” Khóa nút ghi tới khi bấm `Đọc lại ca`. |
| Tác giả rút bài, xóa bài hoặc nộp bản mới khi ca đang mở | `409 case_closed`, `409 stale_decision`, `409 publication_changed` hoặc `404` | Với `409`: giữ chữ đang gõ (nếu có), khóa nút ghi, nói rõ bài hoặc ca đã thay đổi, cho `Đọc lại ca`. Với `404` khi tải lại: gỡ nội dung bài/ghi chú và hiện trạng thái không tìm thấy trung tính. |
| Bổ nhiệm bị thu hồi hoặc hết hạn khi đang đọc/ghi | `403` (`not_authorized`…) | Xóa ngay danh sách hàng chờ, nội dung ca, ảnh và ghi chú nội bộ khỏi DOM và bộ nhớ. Gọi làm mới `Session` để cập nhật lại điều hướng (ẩn mục Kiểm duyệt). Hiện `NotFoundContent` hoặc thông báo đã mất quyền mà không giữ lại chữ của bản gửi. |
| Đổi tài khoản trên cùng trình duyệt, phản hồi tài khoản cũ đến muộn | `ReadOwner` / `session.scope()` đổi | Mọi request kiểm duyệt gắn `(scope, seq)` và kiểm lại trước khi ghi signal; phản hồi của tài khoản/phiên cũ bị bỏ hoàn toàn (kể cả khi `200`). Chữ đang gõ bị xóa theo `session::text_survives` khi sang tài khoản khác. |
| Mất phản hồi mạng sau khi bấm Duyệt hoặc Từ chối | `Uncertain` (timeout / network error khi ghi) | **Không** tự gửi lại mù. Giữ nguyên lựa chọn quyết định và chữ đã gõ trong `#mod-author-message` / `#mod-note-input`. Bật `stale`, hiện cảnh báo “Chưa rõ quyết định đã được ghi nhận hay chưa. Hãy đọc lại ca để đối soát trước khi thử lại.” kèm nút `Đọc lại ca`. |
| Ảnh trong bản gửi không tải được khi duyệt | Lỗi tải ảnh phía trình duyệt hoặc `409 images_not_reviewable` từ API | Giữ khung ảnh đúng tỷ lệ, hiện `Chưa tải được ảnh {n}.` và nút `Thử lại ảnh {n}`. Chỉ khóa phương án `Duyệt và công khai` (ghi rõ “Cần tải đủ ảnh trước khi duyệt.”). `Từ chối bản đã gửi`, `Trả ca` và `Chuyển lên Admin` vẫn dùng được. Khi `409 images_not_reviewable` từ server, giữ chữ đã gõ và mời đọc lại/thử lại ảnh. |
| Ca đã chuyển lên Admin hoặc có phản đối đang mở | `403 escalated_to_admin`, `403/409 appeal_open` | Không ghi đè; giữ chữ đã gõ; hiển thị rõ “Ca đã chuyển lên Admin” hoặc “Tác phẩm đang có yêu cầu xem xét lại đang mở, chỉ Admin mới kết luận.” kèm nút `Đọc lại ca`. |
| Ca mức Admin (sau [#1283](https://github.com/loveoverflowcom/vink/issues/1283)) | `404` | Xử lý y hệt ca không tồn tại (`NotFoundContent`). Không có nhãn, thông báo hay bộ đếm nào gợi ý ca đó tồn tại. |

### 5.3. Ranh giới lưu trữ và riêng tư (AC-08)

- Mọi phản hồi `/api/v1/moderation/*` có `Cache-Control: no-store`.
- Route `/moderation` và `/moderation/cases/:id` phát `X-Robots-Tag: noindex, nofollow`, `<meta name="robots" content="noindex, nofollow">` và `Cache-Control: no-store` trên SSR và Edge Worker.
- **Không** lưu danh sách ca, `CaseDetail`, nội dung bản gửi, ghi chú nội bộ, `authority_key` hay cursor vào `localStorage`, `sessionStorage`, `IndexedDB`, Service Worker hay cache công khai. State chỉ sống trong bộ nhớ phiên hiện tại và bị hủy ngay khi đổi `scope`, đăng xuất, thu hồi quyền hoặc rời component.
- Ghi chú nội bộ chỉ hiển thị ghi chú của chính người xem (`author_id == viewer`) và không bao giờ xuất hiện trong luồng tác giả/Reader/HTML công khai.

## 6. Lựa chọn kỹ thuật đề xuất cho Bước 2

| Lựa chọn | Đề xuất | Lý do và bằng chứng tại `54c39358` |
| --- | --- | --- |
| `CHOICE-01` — Mở thẳng URL khi không có quyền | **Phương án A:** trang vỏ riêng tư như `/desk`, `/me/saved`, `/desk/:id/revisions/:revision` | `apps/vink-web/src/server.rs` (`PublicReads`) không nhận phiên người dùng và `infra/cloudflare/production/worker.mjs` phục vụ CSR tĩnh không đọc cookie phiên ở Edge. Phương án A dùng đúng một `GET /api/v1/auth/session` sẵn có, không thêm lượt gọi xác thực, không phụ thuộc SSR có phiên (`no-store`), hiển thị `NotFoundContent` và chặn mọi request kiểm duyệt cho người không có quyền. |
| `CHOICE-PERF-01` — Đóng gói mã màn duyệt | **Phương án A:** tách nhóm `wasm_split` riêng (vd. `moderator_review` trong `apps/vink-web/src/split_routes.rs`) | Nhóm `moderation` hiện có trong `split_routes.rs:103` đang phục vụ `desk_review` của tác giả. Tách riêng `moderator_review` để khách, thành viên thường và cả tác giả không phải Moderator đều không tải byte màn duyệt. Bước 2 vẫn đo release trước/sau theo AC-10 (ngưỡng cảnh báo mềm 25–30 KB Brotli hoặc 3–5% của `#747`). |

## 7. Component, token sẵn có và phần mới đề xuất

- **Tái dùng sẵn có (`vink-ui`, `vink-patterns`, `apps/vink-web`):** `AdaptiveScaffold`, `NavigationRail`, `BottomNavigation`, `NavItem`, `ShellDialog`, `BackLink`, `Heading`, `Text`, `Surface`, `Stack`, `Divider`, `Button` (`Filled`, `Tonal`, `Outlined`, `Text`, `Danger`, `ActionState`), `RadioGroup`, `TextField`, `TextArea`, `InlineNotice`, `StatePanel`, `Dialog` (`DialogKind::Large`), `LoadingIndicator`, `EdgeProgress`, `Skeleton`, `SupportingDetails`, `EmptyState`, `ReadFailure`, `NotFoundContent`, `Timestamp`, `Markdown` (`vink_patterns::markdown::Markdown`), icons `VerifiedUserOutline`, `Refresh`, `ArrowBack`, `ExpandMore`, `Warning`, `Error`, `Check`.
- **Token sẵn có (`packages/ui-system/shared/tokens.json`):** `--vk-bg-page`, `--vk-bg-content`, `--vk-bg-nav`, `--vk-surface-container-low`, `--vk-surface-container-high`, `--vk-primary`, `--vk-primary-container`, `--vk-on-primary-container`, `--vk-secondary-container`, `--vk-on-secondary-container`, `--vk-warning-container`, `--vk-on-warning-container`, `--vk-error-container`, `--vk-on-error-container`, `--vk-picture-matte`, `--vk-focus-ring`, `--vk-size-focus-ring`, `--vk-measure` (`42rem`), `--vk-measure-wide` (`70rem`), `--vk-size-page-column` (`48rem`), `--vk-size-rail-expanded` (`220px`), `--vk-size-rail-compact` (`96px`), `--vk-size-bottom-bar` (`80px`), `--vk-size-hit-target` (`44px`), `--vk-density-control-height` (`48px`), `--vk-space-card-gap` (`8px`), `--vk-radius-card` (`20px`).
- **Phần mới đề xuất ở Bước 2 (chưa tồn tại trong source):**
  - Module Product Web cho Moderator (route, client API, state machine hàng chờ/chi tiết ca dựa trên `ReadOwner`, component xem ảnh bản gửi có đường dẫn Product `/api/v1/moderation/works/cases/{id}/images/{asset}/content`).
  - `Destination::Moderation` trong `apps/vink-web/src/shell.rs` (chỉ thêm vào danh sách rail/drawer khi `CurrentAccount.moderation.works == true`; không thêm vào thanh dưới mobile).
  - Khối `#me-moderation-entry` trong `AccountHub` (`apps/vink-web/src/account.rs`), ẩn tại `≥ 760 px` bằng media query (cùng mẫu `#language-mobile` trong `apps/vink-web/style/vink.css:83-85`).
  - Contract DTO trong `apps/vink-web/src/contract/moderation.rs` cho `WorkModerationPage`, `CaseSummary`, `CaseDetail`, `NoteRecord`, `CaseStatus`, `ConcludeCaseOutcome` (giải mã đối chiếu fixture HTTP của provider).

## 8. Điểm chờ chủ sản phẩm duyệt trước Bước 2

1. **Lý do khi từ chối (lệch giả định trong `#1298`):** API hiện tại bắt buộc lý do 1 dòng (1–240 ký tự) khi từ chối (`case.rs:554-556`). Xác nhận giữ bắt buộc theo API thật (đã đặc tả ở đây), hay mở lát đổi API riêng.
2. **Hướng bố cục chi tiết ca:** Xác nhận **Hướng A** (hai cột trên desktop `≥ 1100 px`, một cột dọc ở `< 1100 px` và 200%) hay chọn **Hướng B** (một cột ở mọi cỡ màn).
3. **Hiển thị lối vào `/me` trên màn rộng (`≥ 760 px`):** Xác nhận ẩn `#me-moderation-entry` ở `≥ 760 px` (vì rail/drawer đã có lối vào, tránh trùng Tab stop) hay hiện ở mọi cỡ màn.
4. **Dữ liệu thẻ hàng chờ:** Xác nhận chỉ hiện các trường thật của `CaseSummary` (tiêu đề, trạng thái, nguồn ca, thời gian gửi, mã ca rút gọn, phiên bản) và xem tên tác giả/ảnh ở màn chi tiết, hay mở lát mở rộng API `CaseSummary` sau.

## 9. Kế hoạch kiểm chứng cho Bước 2 (chưa chạy)

| AC của `#1298` | Phép kiểm dự kiến ở Bước 2 |
| --- | --- |
| AC-02…AC-08 | `./tools/local-budget run -- cargo xtask verify unit web` (unit test cho quyền `CurrentAccount.moderation`, phân trang `authority_key`, state machine 10 trạng thái và 8 ca lỗi/cạnh tranh, không dùng storage). |
| AC-02…AC-09 | `cargo xtask verify web --scenario publication` — thêm ca cho Moderator, thành viên thường, khách và người chỉ giữ ghế Admin; cập nhật `retiredRoutes` cho `/moderation`, giữ ca âm `/kiem-duyet*`. |
| AC-03 | `./tools/local-budget run -- cargo xtask verify static repo` sau khi cập nhật `xtask/src/web_boundary.rs`, `docs/engineering/web-preview-boundary.md`, `docs/architecture/canonical-urls.md` và `infra/cloudflare/production/worker.mjs`. |
| AC-09 | Trình duyệt thật ở `320`, `390`, `768` và `1280 px`; chữ `100%` và `200%` báo riêng; sáng/tối; `forced-colors`; `prefers-reduced-motion`; bàn phím + focus return sau từng hành động; một lượt trình đọc màn hình; IME tiếng Việt. |
| AC-10 | Hai bản build release cùng máy, cùng cấu hình trước và sau thay đổi: WASM Brotli, dung lượng tải, số request cho khách và thành viên thường; giải thích nếu vượt 25–30 KB Brotli hoặc 3–5%. |

Không đánh dấu AC-04 của `#747` chỉ từ `#1298`, vì menu ngữ cảnh ở Reader/Nhận xét và hàng chờ nhận xét vẫn chưa có.
