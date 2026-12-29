# Composition Vink — UIS-05

Tầng composition của UI system phục vụ ứng dụng Web và Preview; CMP có thư viện
`patterns` common và consumer mẫu trong preview desktop. Primitive do
[UI system](../README.md) sở hữu. Package này không có API client, DTO nghiệp vụ,
route lookup, session, persistence hoặc fixture production.

```text
provider DTO → apps/vink-web/src/ui/adapters.rs → immutable view facts
  → vink-patterns (Leptos) → vink-ui → semantic tokens
fixture adapter → cùng API vink-patterns (gallery Web)
fixture adapter → :patterns (CMP common) → :ui → semantic tokens
```

Bản Leptos chia theo chủ đề trong `leptos/src`: `author`, `work_card`, `author_work`, `discussion`,
`endorsement`, `save`, `save_slot`, `tags`, `notification`, `timestamp`, `markdown`,
`writing_history`. `lib.rs` chỉ khai báo module và danh sách xuất.

| Composition | Trách nhiệm |
| --- | --- |
| `WorkRow` (CMP) | Hàng bài phẳng `VDR-DESK-TABS@r2`, nhận `WorkSummary`: dữ kiện vắng thì bỏ dòng, số 0 chỉ còn icon, tên đọc giữ số đầy đủ. Nhan đề là liên kết phủ cả hàng, tên tác giả mở hồ sơ. Host định dạng ngày, tính đoạn khớp từ khóa và giữ điều hướng. Web dùng `WorkCardRow` trong app |
| `WorkCard` (Web), `ReaderHeader` | Tiêu đề, tác giả được cấp, thời gian tuyệt đối (Web: device zone sau hydrate, fallback UTC), đích đọc do host cấp |
| `AuthorWorkRow` (Web) | Status/counters/title/scope và href do host cấp; không DTO/fetch/mutation; recipe `screen.desk` có specimen mẫu (#214) |
| `DraftResume`, `DraftMetadata` (CMP) | Mẫu native cũ; bản Web đã bỏ ở #1366 vì không màn nào vẽ |
| `SaveSlot` (Web) | Readout duy nhất của trạng thái lưu, `#save-slot`; nhận `SaveSlotState` và câu hiển thị, im lặng khi câu rỗng nhưng giữ live region. Trang soạn thảo giữ nút lưu, chi tiết và quyền lưu ([#217](../../../docs/domains/writing/unified-save-design.md), [Editor R4](../../../docs/domains/writing/editor-layout.md)). CMP còn `EditorToolbar` mẫu |
| `FeedbackComposer` | Giá trị controlled + `field_mode` (`ReadOnly` giữ node/selection khi khóa; đang gửi vẫn gõ được vào cùng ô); intent độc lập với comments mode; bản `tonal` của Reader đặt `Send` icon + vòng tiến trình tại vị trí leading |
| `FeedbackItem`/`FeedbackThread`, `ParticipantSummary`, `RecentFeedback` (CMP) | Mẫu native: chỉ người được trả về, khử trùng theo key, không suy tổng số; bản Web đã bỏ ở #1366 |
| `DiscussionThread` | Root/neo + một danh sách replies phẳng; desktop `>=1024px` thụt thân/nhánh theo cột tên. Slot Web tùy chọn `CommentEndorsements` render `Ưng` trước `Trả lời` (cụm segmented pill tonal ở root, nút chữ nhỏ ở reply; khi `read_only` ẩn `Trả lời`, hiện nhãn tĩnh `Ưng` không số và giữ Gỡ theo `can_remove`); CMP chưa có các slot R4 này |
| `EndorsementAction` | Ghi nhận văn học (#73) cho một đích: `EndorsementKind::{Work, Comment}` chọn copy “Thấm”/“Ưng” (đổi từ “Hữu ích” ngày 20/11/2026, #359), `EndorsementBlock` thành mô tả truy cập hoặc phản hồi tại nút; nhận `EndorsementFacts` (giá trị đã xác nhận, phase, số đếm của riêng đích) và phát trạng thái mong muốn qua `ToggleAction`. Không giữ `command_key`/order/session, không cộng số lên gốc/tác phẩm, glyph trang trí 20px từ registry: Pen Flight R2 A · Mềm (CHOICE-07) giữ nguyên mọi phase cho “Thấm”; “Ưng” luôn dùng `heart-outline`. Slot cuối riêng cho tiến trình/✓. Web dùng tên cố định và `aria-pressed` theo giá trị đã xác nhận; Thấm/Ưng đã chọn dùng màu primary (#807) |
| `TagSelector`, `TagChip` | Thẻ tác phẩm (#99): nhóm “Dạng bài” (chip chọn một) và “Chủ đề” (một ô combobox: gõ thì gợi ý, phần khớp tô đậm, ↑ ↓ Enter Escape, giữ raw query qua composition, status polite; chip có nút bỏ tên riêng dưới ô). Thẻ ngừng dùng/bị từ chối ghi bằng chữ và “Thay bằng …” khi có kế nhiệm. Nhận `TagFacts`/`TagOptions`/`CatalogFacts` và phát intent; không fetch, không version, không lưu, không giới hạn thay server. Bàn viết (`apps/vink-web/src/pages/work_info.rs`) dùng chế độ compact; gợi ý nổi dưới ô với chuột, nằm trong luồng khi hẹp hoặc màn chạm. #100 dùng lại cho bộ lọc |

`Author.key = None` khi API chưa cấp author ID. Không dùng display name hoặc work ID thay identity;
initials vẫn từ tên thật được cấp, tone trung tính. Không suy profile URL, ảnh, intent, excerpt,
feedback/count hay publication từ draft. `href` được renderer kiểm allow-list.

Leptos nhận `Signal`/callback; CMP nhận `TextFieldValue`/callback để giữ selection/composition.
Consumer giữ request identity, actor/work/revision/session và cách bỏ phản hồi muộn. Web reader
có adapter thật tại `apps/vink-web/src/pages/discussion.rs` và controller `discussion_state.rs`;
production auth chưa có, chỉ LocalFixture có marker host để kiểm ghi cục bộ. Gallery và CMP vẫn
là mẫu, không có acknowledgment để giả thành công. Không thêm provider vào package này.
`FeedbackIntent::Unspecified` không render nhãn intent riêng; nhãn textarea vẫn gọi tên input.
Các intent có tên giữ nhãn ở cả Leptos và CMP. `label()` trả `Option<&str>` ở Rust,
`label` là `String?` ở Kotlin; consumer bỏ phần tử nhãn khi không có giá trị.
`composition.endorsement` dùng cùng 7 scenario ở hai gallery (tác phẩm, gốc, hai phản hồi phẳng;
mỗi đích một action). Reader Web có adapter thật (`apps/vink-web/src/pages/endorsement.rs` + reducer
`endorsement_state.rs` theo session/đích/order, xử lý `409`/replay); production vẫn `401`, chỉ
LocalFixture ghi cục bộ ([runtime](../../../docs/domains/literary-endorsement/implementation.md#web-adapter-wp-04)).
`composition.feedback` dùng cùng scenario IDs `sharing-open`, `sharing-closed`, `discussion-flat`,
`discussion-anchor` ở hai gallery; đây là projection mẫu, không phải proof Rust/Quint hoặc native integration.

Các recipe `screen.explore`, `screen.reader`, `screen.desk`, `screen.editor`, `screen.me`,
`composition.feedback` dùng cùng ID/kịch bản trong catalog và `fixtures/foundation.json` cho
văn bản. Mọi người/nội dung mẫu được ghi nhãn. Native editor chỉ là chrome + controlled text
specimen, không phải CodeMirror hoặc sản phẩm native có backend.

CSS composition ở [leptos/patterns.css](leptos/patterns.css), được build phục vụ cả app và preview;
CSS app chỉ giữ bố cục màn, host CodeMirror và hành vi sticky. Lệnh do
[development guide](../../../docs/engineering/README.md) sở hữu.

Bàn viết Web dựng hàng bằng `AuthorWorkRow`; recipe CMP còn khối viết tiếp ghi rõ là mẫu cũ, không
đại diện Bàn viết native (chưa có).

#224 thêm optional `surface: ActionSurface` vào `EndorsementAction` của hai renderer;
Standard mặc định, chuyển thẳng tới ToggleAction. Không đổi facts, copy, Pen Flight hoặc guard.
Contract trình bày ở [components](../shared/components.md#phân-cấp-hành-động-và-surface-opt-in-224).
