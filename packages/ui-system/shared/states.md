# Contract trạng thái, phản hồi và chuyển động (UIS-03)

**Trạng thái:** UIS-03/06 ([#21](https://github.com/loveoverflowcom/vink/issues/21)) — NEW. Đã triển khai ở cả
hai renderer, đăng ký trong cả hai preview với trạng thái `implemented-unverified`. UIS-05 (#23)
đã dùng notice/panel/dialog ở các màn Web; qualification rộng hơn thuộc #24. Coordinator overlay toàn app (một dialog
mở tại một thời điểm, Back đóng lớp phủ trước, trả focus) là `OverlayLayer` của UIS-04 (#22), contract ở
[navigation.md](navigation.md).

UIS-05: Web `Dialog.title` là signal để bước xác nhận của `LeaveGuard` đổi tiêu đề mà không
remount; `focus_title` dùng cho preview dài. Delta #208
chuyển quyền sở hữu gutter (`--vk-overlay-gutter`), scroll (`overflow-y: auto; overscroll-behavior: contain;
scroll-padding-block: var(--vk-size-hit-target)`), `context: Signal<String>` và opt-in `secondary_actions`
về `Dialog` (`vink-ui`), bỏ divider và page CSS override khỏi app. Trả focus dùng prevent-scroll. Sự kiện `close`
xếp hàng từ lần đóng trước không dismiss dialog đang mở lại: kiểm trạng thái DOM hiện tại
trước khi phát `on_dismiss`. App vẫn sở hữu chữ, scroll, quyết định lưu/rời và request identity.

Thư viện **trình bày** trạng thái có chủ nguồn; nó không phân loại lỗi nghiệp vụ, không fetch,
không lên lịch retry, không logout, không điều hướng, không xóa chữ và không quyết định quyền.
`EditorSession` (`apps/vink-web/src/desk_state.rs`) vẫn là authority của editor; `CreateState`
(`draft_list.rs`) vẫn quyết định create không chắc chắn; `ApiError::from_response` (`contract.rs`)
và `LoadError` (`api.rs`) vẫn phân loại phản hồi HTTP. Adapter của app chiếu các nguồn đó vào
kiểu dưới đây.

## Các trục, không một enum phẳng

| Trục | Kiểu | Owner của giá trị | Ghi chú |
| --- | --- | --- | --- |
| Nội dung đang có | `Content`: `Absent` · `Empty(EmptyKind)` · `Present { low, partial }` | Resource/list của caller | `low`: ít nội dung thật; `partial`: một phần không tải được |
| Pha yêu cầu | `Phase`: `Idle` · `Loading { slow }` · `Failed(ProblemKind)` · `Cancelled` | Resource/action của caller | `slow` đến từ `LoadingGate`, không phải timeout |
| Khả dụng hành động | `ActionState` (UIS-02): `Enabled` · `Disabled { reason }` · `Pending { status }` | Caller | Nút pending giữ nhãn + vùng chạm; `LoadingView` thay icon đầu, hoặc đứng ở slot `status` khi nút không có icon |
| Kiểm hợp lệ | `FormSummary` + `error` của field (UIS-02) | Validator của caller | Giữ chữ thô; summary link tới field |
| Tương tác | `ActionPhase`: `Idle` · `Dirty` · `Pending` · `Confirmed` · `Failed(ProblemKind)` · `Cancelled` · `Uncertain` | Reducer có ticket của caller (vd. `EditorSession`) | `Confirmed` chỉ sau ack của ticket hiện hành |
| Thông báo | `NoticeSpec { placement, tone, announce, dismiss }` | Chính sách dưới đây | Vị trí theo tác động |

`EmptyKind`: `FirstUse` (chưa có gì, mời bắt đầu) · `NoResults` (bộ lọc/tìm không khớp, có
`ClearFilter`). `FirstUse` mặc định hiện bút. Trên Web, vùng không mời viết đặt `first_use_icon` theo nội dung nó chứa. End-of-list không phải empty: `ListEnd` hiển thị “Đã hết danh sách” dưới nội dung.

## Tổ hợp hợp lệ của vùng nội dung (`RegionState::layout`)

`RegionState { content, phase }` → `RegionLayout { body, progress, notice }` hoặc `Unlawful`.
`body`: `Skeleton` · `Panel(PanelKind)` · `Content`. `progress`: `EdgeProgress` trên vùng.
`notice`: `Slow` · `Refresh(kind)` · `Partial` · `LowContent`.

| content \ phase | `Idle` | `Loading { slow }` | `Failed(k)` | `Cancelled` |
| --- | --- | --- | --- | --- |
| `Absent` | ✗ chưa yêu cầu thì caller phải bắt đầu tải | `Skeleton` (+ `Slow`) | `Panel(Error(k))` | `Panel(Cancelled)` trung tính |
| `Empty(e)` | `Panel(Empty(e))` | `Panel(Empty(e))` + progress (+ `Slow`) | `Panel(Empty(e))` + `Refresh(k)` | `Panel(Empty(e))` |
| `Present { low, partial }` | `Content` (+ `Partial` > `LowContent`) | `Content` + progress (+ `Slow`) | `Content` + `Refresh(k)` | `Content` (+ `Partial`/`LowContent`) |

Ngoại lệ ✗ (`Unlawful`):

- `Failed(Validation | Conflict | Uncertain)` ở vùng tải: đó là lỗi của tác vụ ghi, trình bày cạnh
  field/hành động, không thay nội dung.
- `Empty`/`Present` + `Failed(Forbidden | NotFound | AuthRequired)`: dữ liệu đó không còn được phép
  hiển thị; caller bỏ dữ liệu rồi chiếu `Absent` + lỗi. `SessionExpired` có bằng chứng thì giữ dữ
  liệu (đã hiển thị cho chính người đó) và thêm banner.
- `Present { low: true }` chỉ khi có nội dung thật; không nhân bản spotlight/feed để lấp chỗ.

Refresh giữ nội dung, focus và vị trí cuộn: `Content` vẫn mount, chỉ thêm progress và
`aria-busy`; lỗi refresh là notice, không xóa trang. Huỷ không thành lỗi đỏ.

## Hình học ổn định khi tải, làm mới và ghi

Delta 05/12/2026 ([#860](https://github.com/loveoverflowcom/vink/issues/860)), áp dụng cho mọi màn
Product Web. Bảng trên nói vùng hiện gì; mục này nói vùng đó **không được xê dịch** ra sao.

- **Bốn loại thay đổi.** Nội dung đến lần đầu, làm mới giữ nội dung, hành động cục bộ
  (pending → ACK/lỗi/uncertain) và thay đổi có chủ ý (thêm/bớt mục thật, authority đổi). Chỉ loại
  cuối được phép đẩy phần còn lại của trang.
- **Tiêu chí đo.** Ở cùng viewport, theme và cỡ chữ, các mốc ổn định (nút đang bấm, nhóm chứa nó,
  heading và ô soạn của vùng kế tiếp) lệch không quá 1 CSS px qua: pending → kết quả của một hành
  động, refresh giữ nội dung, retry sau lỗi đọc, placeholder → nội dung đầu tiên khi owner đã biết
  hình học. Đo bằng `getBoundingClientRect` trước/trong/sau và kiểm DOM identity ở shell hoặc control
  đã mount. Placeholder nhường chỗ cho control thật trong cùng shell. Ghi các entry
  `layout-shift` (kể cả `hadRecentInput`) khi trình duyệt hỗ trợ. CLS ≤ 0,1 chỉ là ngân sách tổng,
  không thay cho đo theo mốc.
- **Cách giữ.** Shell của vùng mount ổn định; chỉ báo nằm trong slot đã dành (slot `status` của nút,
  slot dấu/MicroArc của ToggleAction, dòng phản hồi dùng chung dưới nhóm hành động). Khi owner đã biết
  hình học nhưng chưa mount được control thật, dùng placeholder cùng hình học, ẩn với trợ năng,
  không tên, không focus (vd. `ActionPairPlaceholder`). Retry sau lỗi đọc giữ cùng thẻ lỗi và nút
  pending. Khi kết quả thay thẻ, chỉ chuyển focus nếu nút vẫn đang giữ focus.
- **Không làm.** Không đặt chiều cao cố định cho nội dung, không trì hoãn nhân tạo, không giấu lỗi,
  không thay cả trang bằng spinner cho hành động cục bộ, không tạo framework tải/cache mới.
- **Ngoại lệ.** Authority thắng hình học: nội dung bị ẩn, rút, xóa, mất quyền hoặc revision đổi theo
  READ-02 được bỏ ngay dù trang dịch chuyển. Dòng phản hồi thứ hai, nút đối soát và chữ lớn
  được reflow tự nhiên, không cắt chữ.
- **Owner hiện hành.** Cặp Thấm · Lưu và placeholder: `packages/ui-system/patterns/leptos`
  (`ActionPair`, `ActionPairPlaceholder`, `patterns.css`). Chân Reader: `apps/vink-web/src/pages/mod.rs`.
  Retry Nhận xét: `apps/vink-web/src/pages/discussion.rs`. Các vùng còn lại giữ owner trong
  [Làm mới và phục hồi trên Product Web](../../../docs/engineering/product-web-refresh.md).

## Vấn đề (Problem) và hành động phục hồi

`Problem { kind, title, message, code, actions }` là **phép chiếu an toàn**: tiêu đề/thông điệp đã
bản địa hóa do caller cấp, `DiagnosticCode` ổn định (`[a-z0-9][a-z0-9._-]{0,63}`; chuỗi khác bị bỏ,
không hiển thị), danh sách `RecoveryAction { intent, label }`. Không có trường payload: stack trace,
token, phản hồi thô của backend không có chỗ để đi vào. Chữ render như text, không HTML.

| `ProblemKind` | Ví dụ nguồn (app) | Intent cho phép | Ghi chú copy |
| --- | --- | --- | --- |
| `Validation` | 422 `Invalid { field }` | — (sửa field) | Nói field nào, giữ chữ |
| `Conflict` | 409 `version_conflict` | `Reconcile`, `Export`, `Return` | Không tự ghi đè |
| `RateLimited` | 429, kèm `Retry-After` khi server biết lúc thử lại | `Retry`, `Return` | Retry do caller có chính sách |
| `Timeout` | client hết thời gian | `Retry`, `Export`, `Return` | Với ghi: dùng `Uncertain` |
| `Network` | `ApiError::Network` khi đọc | `Retry`, `Export`, `Return` | Không suy “offline” từ `navigator.onLine` |
| `Unavailable` | 503, `LoadError::Unavailable` | `Retry`, `Export`, `Return` | |
| `Uncertain` | create/save không biết đã ghi chưa (`CreateState::Uncertain`) | `Reconcile`, `Export`, `Return` | **Không** `Retry`: kiểm lại trước khi gửi lại có chủ ý |
| `Unknown` | `Unexpected { status }` khi đọc | `Retry`, `Export`, `Return` | Không hứa “đã thất bại chắc chắn” |
| `AuthRequired` | chưa đăng nhập, nội dung riêng | `Reauthenticate`, `Return` | Không login wall cho nội dung public; không có auth → caller **không** cấp `Reauthenticate` |
| `SessionExpired` | phiên hết hạn **có bằng chứng** (không suy từ 401 đơn lẻ) | `Reauthenticate`, `Export`, `Return` | Giữ chữ; không tự reload |
| `Forbidden` | 403 | `Return` | Không lộ tên/nội dung nháp |
| `NotFound` | 404, `LoadError::NotFound` | `Return` | Gồm “không còn khả dụng” |

`ClearFilter` chỉ thuộc `Empty(NoResults)`, `Start` (bắt đầu viết/khám phá) chỉ thuộc `Empty(FirstUse)`;
`PanelContent::empty` từ chối intent khác (`PanelError`), `PanelContent::cancelled` chỉ có `Retry`. `Problem::with_action` từ chối intent không cho phép
(`IntentNotAllowed`) thay vì hiển thị nút sai. Intent là callback của caller: thư viện chỉ báo
`on_recover(intent)` một lần mỗi kích hoạt.

## Chính sách vị trí và thông báo

| Placement | Khi | Announce | Dismiss |
| --- | --- | --- | --- |
| `Field` | `Validation` của một field | `Off` (đã liên kết `aria-describedby`; summary nhận focus khi gửi) | Khi caller sửa |
| `Inline` | lỗi/ghi chú cạnh vùng có dữ liệu, `Conflict`, `Uncertain`, slow | `Polite` | `Manual` hoặc khi trạng thái đổi |
| `Region` | vùng không có dữ liệu: lỗi, truy cập, empty | `Polite` | Khi trạng thái đổi |
| `Banner` | ảnh hưởng cả trang: `SessionExpired` khi đọc | `Assertive` chỉ cho `SessionExpired`; còn lại `Polite` | `Manual` |
| `Snackbar` | xác nhận ngắn không cần quyết định (Đã lưu, Đã dừng) | `Polite` | `Auto` chỉ khi không có action; có action thì `Manual` |
| `Dialog` | cần quyết định: xác nhận phá hủy, `SessionExpired` lúc đang viết | `Off` (focus vào dialog đọc tiêu đề) | Theo `DismissPolicy` |

`placement_for(kind, has_data, writing)` cài bảng trên; `NoticeSpec::new` từ chối tổ hợp sai:
`Snackbar` không mang tone `Error`/`Warning`, `Auto` chỉ cho `Snackbar`, `Assertive` không dùng cho
`Snackbar`/`Field`/`Dialog`. Blocker (lỗi editor, conflict, session-expired, uncertain) không bao giờ
chỉ nằm trong snackbar tự biến mất. Live region chỉ đổi chữ khi thông điệp đổi (không announce mỗi
frame/dấu chấm tải, không lặp sau recomposition). Lỗi/retry không tự chuyển focus khi người dùng còn
đang nhập, trừ: gửi form lỗi → focus summary; mở dialog → focus vào dialog.

## Chuyển động và tải

| Purpose | Component | Khi | Giảm chuyển động | Không hoạt động |
| --- | --- | --- | --- | --- |
| SurfacePulse (Web dùng Shimmer) | `Skeleton` / `LoadingView` | Nội dung lần đầu (`Absent` + `Loading`) | Khối tĩnh | Dừng hiệu ứng |
| MicroArc | `LoadingView` (Web), `VinkLoadingIndicator` (CMP) | Hành động pending (slot `status` của Button), giữ nhãn và vùng chạm | Cung tĩnh + nhãn | Dừng quay |
| EdgeProgress | `EdgeProgress` | Refresh/tìm kiếm đang bay; `Determinate(v)` chỉ khi caller có tiến độ thật | Thanh tĩnh + nhãn | Dừng trượt |

- Vòng lặp (`duration.pulse`, `duration.loop`) dừng bằng `loop.iterations: 0`, **không** chạy với
  duration 0. Chuyển tiếp hữu hạn (`duration.short/medium`) về 0ms khi giảm chuyển động.
- `LoadingGate` (thuần, đồng hồ do adapter tiêm): chỉ hiện chỉ báo sau `duration.loading-delay`
  (300ms), đã hiện thì giữ tối thiểu `duration.loading-min-visible` (500ms) để không nháy; báo `slow`
  sau `duration.slow-notice` (8000ms) — đó là gợi ý UX “vẫn đang tải”, không tuyên bố timeout/lỗi.
  View không tự đặt timer mạng; adapter (Leptos `use_loading_gate`, CMP `rememberLoadingGate`) hỏi
  `next_change` rồi hẹn một lần.
- **Activity** do host tiêm và cộng dồn như giảm chuyển động (vùng ngoài không hoạt động thì bên
  trong không chạy lại): Leptos `MotionActivity { active: Signal<bool> }` (`provide_motion_activity`),
  adapter `document_visibility()` (Page Visibility API); CMP `VinkMotionActivity(active) { … }`
  (`LocalMotionActive`), host map lifecycle: desktop preview khi cửa sổ thu nhỏ/ẩn; Android
  diagnostic `onResume`/`onPause`, iOS diagnostic `applicationDidBecomeActive`/`WillResignActive`
  (UIS-06, chỉ diagnostic host; chưa có native product app).
  Không hoạt động (tab ẩn, nền, offscreen) → không
  vòng lặp nào chạy. Unmount/dispose → animation mất cùng node. Component con không tự chạy timer:
  Web dùng CSS animation, CMP `rememberInfiniteTransition` chỉ khi `loopsRun && active`.
- Shared role định nghĩa ý nghĩa; easing/hình dạng theo nền tảng, không ép giống pixel.

## LayoutSpec (anatomy, ID vùng ổn định)

```text
StatePanel #state-panel        — Symbol(icon, ẩn với AT) → Heading → Explanation → Primary recovery
                                 → Secondary actions → Code ("Mã: …", chữ nhỏ); căn trái, measure đọc.
                                 Primary = typed action đầu (Filled); không có typed action thì Web
                                 tô Primary cho link Standalone đứng đầu slot (GET chạy trước hydrate),
                                 CMP caller truyền VinkButton Filled
InlineNotice #inline-notice    — Icon + Title? + Message (không cắt, xuống dòng) + Action?; tone bằng icon + chữ
Banner #banner                 — như InlineNotice, rộng hết vùng chứa, đầu trang/vùng; không che control
Skeleton #skeleton             — cùng geometry/thứ tự đọc nội dung thật (dòng tiêu đề, meta, đoạn);
                                 danh sách lặp hình theo `rows` từ mép trên, rộng hết vùng, mờ dần về cuối (Web);
                                 trang trí aria-hidden; nhãn "Đang tải …" nằm ở ContentRegion
ContentRegion #region          — Notice? → Body (Skeleton | StatePanel | Content giữ mount); EdgeProgress? phủ mép trên,
                                 không chiếm chỗ (Web `absolute`, CMP lớp trên trong Box)
                                 aria-busy khi tải; một nhãn trạng thái cho cả vùng
LoadingView #micro-arc         — vòng 16–48 theo LoadingSize; trong Button: aria-hidden, nhãn ở note
EdgeProgress #edge-progress    — thanh 4px ở mép trên vùng; role=progressbar, valuenow chỉ khi determinate
StatusBadge #status            — Icon/arc + Label; tone từ ActionPhase, không chỉ bằng màu
ListEnd #list-end              — Divider + "Đã hết danh sách"; không phải CTA, không announce
Snackbar #toast                — một dòng ngắn + tối đa một action + nút đóng; đáy vùng, không che focus
Dialog #dialog                 — Title → Context(on-surface-variant) → Content slot → Actions → [SecondaryActions]
                                 (divider-free: title–context `space-3`, trước actions và giữa nhóm `space-4`;
                                  safe action trước trong DOM; một CTA Filled chính; Sheet: cùng anatomy, neo đáy ở màn hẹp)
FormSummary (UIS-02)           — dùng làm FieldErrorSummary; không tạo bản thứ hai
```

Mỗi state: hẹp (<760px) — panel/notice xếp dọc, action xuống dòng, sheet neo đáy; Sáng/Tối — mọi
màu là role (`error-container`, `warning-container`, `info-container`, `success-container`,
`inverse-surface` cho snackbar); chữ 200% — không cắt, control cao thêm; focus — vòng focus UIS-01,
dialog trap + trả focus. Quyền phục hồi luôn từ caller.

## Props, sự kiện và khác biệt nền tảng

Tên dùng chung; Leptos không tiền tố (`StatePanel`), CMP tiền tố `Vink` (`VinkStatePanel`).

| Component | Props chính | Sự kiện | Không sở hữu / khác biệt nền tảng |
| --- | --- | --- | --- |
| `ContentRegion` | `state: RegionState`, `label` (vd. "Danh sách tác phẩm"), `panel: PanelContent?`, `notices: RegionNotices` (copy), `skeleton: SkeletonShape`, `content` slot; Web: `rows?` khi vùng là danh sách; CMP: `pending: PendingRecovery?`, `resultFocus: FocusRequester?` | `on_recover(intent)` | Fetch, cache, scroll restore khi đổi route. Web chưa có `pending`: trang giữ thẻ lỗi/nút thử lại (#860) |
| `StatePanel` | `content: PanelContent` (`from_problem`, `empty`, `cancelled`), `heading: HeadingLevel`; optional caller action slot (`children` Web / `actions` CMP); CMP `pending: PendingRecovery?` | `on_recover(intent)` ×1; slot giữ callback/link của caller | Phân loại lỗi |
| `InlineNotice` / `Banner` | `tone: Tone`, `title?`, `message`, `action: RecoveryAction?`, `announce: Announce`; dismiss tùy chọn | `on_recover`, `on_dismiss` | Tự ẩn |
| `Skeleton` | `shape: SkeletonShape` (`Text { lines }`, `Card`, `WorkRow`, `Byline`; số hàng do Web `LoadingView.rows` hoặc CMP `WorkRow(rows)` giữ; Web thêm `Ranked`) | — | Nhãn (ở `ContentRegion`) |
| `LoadingView` (Web) / `VinkLoadingIndicator` (CMP) | `label?` (rỗng = trang trí), `size`; Web: `variant` (Arc, Shimmer, Edge), `tone` | — | Tiến độ giả |
| `EdgeProgress` | `progress: Progress` (`Indeterminate` / `Determinate(0..=1)`), `label` | — | Ước lượng phần trăm |
| `StatusBadge` | `phase: ActionPhase`, `label` | — | Tự đổi phase |
| `ListEnd` | `label` (mặc định "Đã hết danh sách") | — | Tải thêm |
| `Snackbar` | `message: Option<SnackbarMessage { text, action? }>` (controlled) | `on_action`, `on_dismiss` | Hẹn giờ: adapter `use_snackbar_timeout` / `rememberSnackbarTimeout` |
| `Dialog` | `open`, `title`, `context?` (Web nhận `Signal<String>`; `context_subject?` in đậm ngay sau `context`, cùng mô tả truy cập, chưa có ở CMP), `role: DialogRole` (Dialog/AlertDialog), `kind: DialogKind` (Dialog/Sheet), `dismiss: DismissPolicy` (Explicit/EscapeOnly/EscapeAndOutside), content + `actions` + optional `secondary_actions` slot; Web `id`, `header_action?`, `described_by?` (id của phần tử con mô tả hộp thoại, chỉ dùng khi không có `context`), `icon?` + `icon_tone` (`DialogIconTone` Neutral/Danger: ô icon trang trí `aria-hidden` trên tiêu đề, chưa có ở CMP) | `on_dismiss(DismissReason)` | Mở/đóng (controlled), coordinator (UIS-04). Web: `<dialog>` + `showModal()` (inert ngoài, Escape → `cancel`), tự cuộn với `scroll-padding-block`, lưu/trả focus; `@container vk-overlay (max-width: 24rem)` xếp action 100%; CMP: `Dialog` window + `DialogProperties`, `FocusRequester`, `secondaryActions?` |

### ConfirmDialog

Web `ConfirmDialog { id, open, title, consequence?, described_by?, confirm_label, cancel_label, tone, cancel_variant, icon?, state,
dismiss, cancel_id?, confirm_id?, on_confirm, on_cancel, children? }` (#1369) là `Dialog` với một câu hỏi và hai nút.
Vai trò luôn là `AlertDialog`; nút hủy đứng trước và nhận focus, trừ khi nội dung dài hơn scrollport thì focus ở tiêu đề
như `Dialog`. Nút hủy kiểu Text trừ khi thiết kế của miền chọn
kiểu khác qua `cancel_variant`; `ConfirmTone::Danger` đổi nút xác
nhận và ô icon sang Danger; `tone` và `icon` nhận giá trị hoặc signal. Khi `state` pending, hai nút khóa và Escape hay bấm ngoài không đóng; `Disabled` chỉ khóa
nút xác nhận. Nơi gọi đóng hộp hoặc chuyển sang pending trong `on_confirm`. Luồng nhiều bước (xóa bài, rời
trang khi còn chữ) giữ `Dialog` riêng. CMP ghép `VinkDialog` với hai nút. `described_by` trỏ tới id của một phần tử
trong `children` để trình đọc màn hình đọc phần đó sau câu hỏi, ví dụ nhãn Bot khi bỏ theo dõi. `consequence` được ưu tiên.

Nút phá hủy trong `AlertDialog`: focus ban đầu vào lựa chọn an toàn (`initial_focus` = an toàn, mặc
định phần tử đầu của actions). Trên Web, khi nội dung dài hơn scrollport, mặc định focus tiêu đề
(`tabindex=-1`) và mở ở đầu nội dung để câu hỏi không bị cuộn khỏi vùng nhìn; Tab vẫn tới hành động
an toàn trước hành động phá hủy. `[autofocus]` do caller chỉ định (gồm `focus_title`) được ưu tiên;
caller chịu trách nhiệm đặt nó ở vùng mở đầu. Không thay chính sách `initialFocus` của CMP.
`DismissPolicy::Explicit` chặn Escape và bấm ngoài (dialog cần
quyết định); `EscapeOnly` mặc định; `EscapeAndOutside` cho thông tin.

## Kịch bản preview (playground)

Cả hai preview có `state.playground` với đồng hồ cố định (bắt đầu ở `fixture::CLOCK`, chỉ tiến khi
bấm), nút bước, input giữ chữ và nhật ký sự kiện. Reducer có ticket của preview kiểm double-click và
ack muộn (unit test ở đúng preview), không thay `EditorSession`.

| Recipe | Chuỗi | Phải giữ |
| --- | --- | --- |
| `loading-ready` | Absent+Loading → (300ms) skeleton → Present | Không nháy chỉ báo cho tải nhanh |
| `loading-empty` | → Empty(FirstUse) | Không nhầm lỗi với empty |
| `loading-error-retry` | → Failed(Network) → Retry → Present | Retry là intent của caller |
| `refresh-partial` | Present → refresh → Partial | Nội dung, focus, cuộn còn nguyên |
| `pending-cancel` | Pending → Cancelled | Không lỗi đỏ, nhãn nút không đổi |
| `submit-uncertain` | Pending → Uncertain → Reconcile → gửi lại có chủ ý | Không tự replay POST, chữ còn |
| `save-conflict` | Dirty → Pending → Conflict | Chữ còn, không báo saved |
| `session-expired` | Đang viết → SessionExpired dialog | Chữ còn, không nút đăng nhập giả, không reload |

Vectors chung (lawful combinations, intent, placement, `LoadingGate`) ở
[fixtures/states.json](fixtures/states.json), sinh vào hai renderer và test ở cả hai.

## Ghi chú cho caller (adoption #23)

- Chiếu `LoadError::{NotFound, Unavailable}` → `Absent + Failed(NotFound | Unavailable)`; `ApiError`
  của GET → `Unavailable`/`Network`/`Unknown`; 401 chỉ thành `SessionExpired` khi authority xác nhận.
  Ghi chú 02/11/2026 “chưa có auth” đã cũ: từ Auth Web (10/11/2026) Desk chiếu 401 thành
  `AuthRequired`; chỉ khi deployment mở đăng nhập (`api::sign_in_open`) caller thêm link
  “Đăng nhập ở mục Tôi” tới `/toi`, không cấp intent `Reauthenticate`; nơi đăng nhập đóng thì
  không có nút đăng nhập ([Auth Web](../../../docs/domains/accounts/web-authentication.md)).
- `CreateState::Uncertain` → `ActionPhase::Uncertain` + `Problem(Uncertain)` với `Reconcile`; chỉ
  `Reconciled` mới cho gửi lại có chủ ý. `SaveStatus` của `EditorSession` → `ActionPhase`
  (`Saved` → `Confirmed`, `Conflict` → `Failed(Conflict)`).
- Pilot nhỏ trong UIS-03: `Button` pending của thư viện hiện vòng quay trong slot `status`.
  Không màn nào của app đổi sang component mới trong PR này.

## CMP theme và trạng thái đọc (#1055)

`VinkTheme` đưa vào `MaterialTheme` một `MotionScheme` sinh từ token: effects = `duration.short` +
`ease.emphasized`, spatial = `duration.medium` + `ease.spatial`, “fast” dùng short, “slow” dùng
medium; giảm chuyển động thì mọi slot là `snap`. Cả 15 slot chữ và 15 slot emphasized của Material
trỏ tới một vai trò Vink (`MaterialTypeRoles`); emphasized lặp vai trò gốc vì chưa có token nhấn mạnh.
Đây là API stable của Material3 1.13.0, không opt-in Expressive experimental (LoadingIndicator,
MaterialShapes). `VinkButton` Enabled dùng `ButtonShapes` để đổi từ viên thuốc (nhãn một dòng)
hoặc `radius.xl` (nhiều dòng) sang `radius.md` khi nhấn. Giảm chuyển động vẫn thấy ngay hình
nhấn, Pending/Disabled không đổi hình.

`VinkContentRegion` CMP vẽ EdgeProgress phủ mép trên như Web: bắt đầu hay kết thúc làm mới không
xê dịch thân bài (trước đây đẩy xuống 16dp). Thử lại sau lỗi đọc: caller truyền
`PendingRecovery(intent, status)` khi đã phát intent; khi `Absent` + `Loading` và `problem` có intent
đó, vùng giữ đúng thẻ lỗi thay cho skeleton, nút thành Pending (giữ node, focus, nhãn và chữ trạng
thái), lỗi lần nữa vẫn giữ nút. Khi nội dung thay thẻ, `resultFocus` chỉ nhận focus nếu focus còn ở
thẻ; người dùng đã chuyển focus đi thì không bị kéo lại. Caller vẫn sở hữu request, ticket và
quyết định hiển thị. Leptos `ContentRegion` chưa có `pending`; trang Web giữ cùng chính sách ở
caller (#860). Kiểm ở `ReaderStateTest` (desktop JVM).

## CMP dialog interaction foundation (12/11/2026)

`VinkDialog.closeReason` (mặc định Dismiss) dùng `CloseReason.focusReturn`; Navigate không request
trigger, target không attach thì thử optional `mainFocus`. Caller giữ open và policy. Entrance
fade/spatial không quyết định đóng; unmount ngay khi open=false, callback window cũ bị vô hiệu.
Panel cuộn, Sheet consume inset của window riêng và vẫn không kéo để đóng. Android Back dùng
adapter trong dialog window; không suy predictive Back từ Key.Back. Leptos Dialog chưa có API
closeReason; Web navigation giữ owner cũ. [Contract và giới hạn](../../../docs/design-system/interaction-foundation.md).

## Empty artwork CMP diagnostic #261

`screen.explore` và `screen.desk` dùng lại catalog `empty`/`no-results` (Khám phá mở `no-results` trong màn Tìm), có
controlled search và composition private của diagnostic host. Artwork chỉ thuộc hai scenario
fresh-empty đó; loading/error/auth/forbidden/pending/retained không đổi thành empty. CTA chỉ
clear query hoặc ghi sample editor intent. `state.empty` và state policy chung giữ nguyên.
[LayoutSpec/copy/decode boundary](../../../docs/design-system/native-empty-state-artwork.md).
