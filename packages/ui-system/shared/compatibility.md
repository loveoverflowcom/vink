# Compatibility và nguồn authoring

Các component dùng [ranh giới UI và định dạng](../README.md#ranh-giới-ui-định-dạng-và-nghiệp-vụ). API Kotlin và runtime native có phạm vi kiểm chứng riêng.

Token source hiện hành 0.10.0, catalog 0.14.0, API admission map 0.7.0. Package nội bộ chưa phát
hành registry.

Hộp xác nhận đổi theo câu hỏi: `Dialog` (Leptos) nhận `icon`, `icon_tone` và `ConfirmDialog` nhận `tone`, `icon` là giá trị
hoặc signal. `ConfirmDialog` bỏ `autofocus` ở nút hủy: hộp vừa khung nhìn vẫn mở ở nút hủy, hộp phải cuộn mở ở tiêu đề. Nơi gọi cũ
không đổi. Component CMP, token và catalog không đổi.

Mô tả hộp thoại (#1290): `Dialog` và `ConfirmDialog` (Leptos) thêm prop optional `described_by`, trỏ `aria-describedby`
tới một phần tử con khi không có `context` hoặc `consequence`. Nơi gọi cũ không đổi. Component CMP, token và catalog không đổi.

Biểu tượng khi trống (#1444): `StatePanel` và `ContentRegion` (Leptos) thêm prop optional `first_use_icon`, chỉ
đổi hình của `Empty(FirstUse)`; thiếu prop thì vẫn là bút. Danh mục thêm `group`, `balance`, `flag-outline`
(Material Icons đã pin) cho cả Leptos và CMP. Component CMP, token và catalog không đổi.

Hàng bài phẳng CMP (#1347): `:patterns` bỏ `WorkCard`, thêm `WorkRow` với `WorkSummary`, `WorkStats` và `markMatches`; `:ui`
thêm `SkeletonShape.WorkRow(rows)`. `VinkAvatar` giữ chữ tắt ở giữa khi cỡ chữ hệ thống lớn, hình ở 100% không đổi. Chỉ mẫu và
kiểm thử trong repo gọi `WorkCard`, đã chuyển. Leptos, token và catalog không đổi.

Component dùng chung (#1369, catalog 0.14.0): Web thêm `Tabs`/`TabItem`, `LinkButton` và `ConfirmDialog`;
ba entry `action.tabs`, `action.link-button`, `state.confirm-dialog` có CMP `unsupported`. Đổi phá vỡ, chỉ
ở Leptos và mọi nơi gọi trong repo đã chuyển: `Button` bỏ `role`, `selected`, `tab_index` (dùng `Tabs`);
`ButtonVariant::classes` không còn công khai (dùng `LinkButton`). Token không đổi.

Spike IME (#1056, catalog 0.13.0): `composition.interaction` thêm kịch bản `ime` (vùng thơ, dòng đo
composition và dạng Unicode). Chỉ thêm kịch bản diagnostic; không đổi component, token hay API.
[Ma trận và kết luận](../../../docs/design-system/vietnamese-ime.md).

Mobile Reader (#1055, token 0.9.1): patch thêm cặp contrast `primary` trên `primary-container`
(≥3:1, thanh EdgeProgress trên track); không đổi giá trị hay role. CMP thêm `PendingRecovery`,
`VinkStatePanel.pending`, `VinkContentRegion.pending/resultFocus` (optional, callsite cũ giữ hành vi),
`VinkMotion.material` và `MotionScheme`/typography đủ slot trong `VinkTheme`. EdgeProgress của
region CMP không còn chiếm chỗ; nút Enabled đổi hình khi nhấn. Leptos không đổi API.

CSP Admin: `Surface`, `Stack`, `Grid` và `Avatar` (Leptos) không còn render `style=` inline; giá trị
đi qua `data-*` và rule trong `vink-ui.css`. Props giữ nguyên; `Space`, `Radius`, `Align`, `GridMin`
thêm `id()` (giá trị thuộc tính), `var()`/`css()` giữ nguyên. CSS app muốn đổi biến `--vk-ui-*` của
primitive giờ cạnh tranh theo specificity thay vì luôn thua `style=`.

Hộp thoại xác thực lại của Admin thêm prop Web `Dialog { context_subject? }`: chữ in đậm ngay sau
`context`, trong cùng phần mô tả truy cập. Chỉ thêm API; Dialog không truyền prop này render như cũ.
CMP `VinkDialog` chưa có. Không đổi token hay catalog.

Bộ sưu tập R4 (#1019) thêm icon `delete-outline` (Material Icons đã pin trong `icons.json`, sinh
`IconName::DeleteOutline` ở Leptos và CMP) và prop Web `Dialog { icon?, icon_tone }` với
`DialogIconTone::{Neutral, Danger}`: ô icon trang trí `aria-hidden` trên tiêu đề, không đổi tên
hay mô tả truy cập của Dialog. Chỉ thêm API; Dialog không truyền `icon` render như cũ. CMP
`VinkDialog` chưa có ô icon. Không đổi token hay catalog.

Bộ sưu tập R4 (#983) thêm token `size.avatar-list` (36 px, token 0.9.0), `AvatarSize::List` và
`AvatarKind::Collection` ở cả Leptos và CMP, cùng kịch bản `identity.avatar/collection` (catalog
0.12.0). Minor: Author/Account giữ hình tròn và fallback người; caller cũ không đổi.

Bộ sưu tập R4 (#982) thêm primitive Web `Menu`/`MenuItem` và entry `action.menu` (catalog 0.11.0,
CMP `unsupported`). Chỉ thêm API; không đổi `IconButton`, `Dialog` hay caller hiện có. Caller Bộ
sưu tập chuyển sang Menu ở lát 8 và 9 của #981.

TAG-PR-05 (#99) thêm entry `composition.tag-selector` (catalog 0.7.0, 9 kịch bản giống nhau ở hai
gallery) và composition `TagSelector`/`TagChip` trong `vink-patterns` (Leptos `src/tags.rs`, CMP
`Tags.kt`; admission map 0.3.0). Chỉ ghép primitive hiện có (`FilterChip`, `SearchField`, `Button`,
`IconButton`, `SupportingDetails`; CMP thay disclosure bằng nút Text vì chưa có support API); không
thêm token, primitive hay đổi API cũ. Facts DTO-free, consumer giữ request, version và lưu.

LVE #73 (UI System) thêm role recipe `action.toggle.content`, `action.toggle.selected-container`,
`action.toggle.selected-content` (alias của `on-surface-variant`, `secondary-container`,
`on-secondary-container`; ba cặp contrast mới), primitive `ToggleAction`/`VinkToggleAction` với
vectors `toggle-contract-v1` (`fixtures/toggle.json` → `toggle_vectors.rs`/`VinkToggleVectors.kt`)
và composition `EndorsementAction` ở patterns. Minor: không đổi giá trị hay API hiện có; mọi callsite
cũ giữ nguyên. Catalog thêm `action.toggle-action` và `composition.endorsement`.

PR-01 Quiet Lavender thêm `FieldVariant::{ExternalLabel,FloatingTonal}` ở cả hai renderer;
`ExternalLabel` mặc định giữ callsite. CMP short fields mặc định đổi từ Material outlined label
sang nhãn ngoài; muốn nhãn nổi dùng `FloatingTonal`. Textarea luôn nhãn ngoài. Giữ toàn bộ
TextFieldValue/native input và API form/editor. `TextKind::Password`/reveal là bổ sung Leptos;
CMP không đổi renderer hoặc luồng xác thực. Field disabled thiếu helper có lý do trung tính.
Chip idle tonal, focus actions/fields một perimeter; Text button chừa status slot cả khi enabled.
Catalog 0.5.3 đăng ký `external-label` trong entry hiện có, token source vẫn 0.4.0.

D2T-03 bổ sung `DiscussionThread` ở Leptos/CMP và bốn scenario trong entry
`composition.feedback`. `FeedbackComposer.comments_closed`/`commentsClosed` optional giữ
callsite cũ; sửa lỗi Sharing ẩn input. Intent không quyết định quyền bình luận. Pattern chỉ
nhận view facts, consumer giữ transport/authority; CMP chưa có service consumer/native app.

UI-REVIEW-17 F3 đổi `FeedbackIntent::label()` thành `Option<&str>` ở Leptos và
`FeedbackIntent.label` thành `String?` ở CMP: `Unspecified` không thêm nhãn intent
hoặc phần tử rỗng; nhãn textarea vẫn có. Ba intent có tên giữ nguyên nhãn. Mọi
consumer trong repository dùng renderer đã cập nhật; token, catalog và DTO không đổi.

UI-REPAIR-06/07 bổ sung slot thao tác optional cho `StatePanel`: Leptos `children`,
CMP `actions`. Typed recovery giữ thứ tự trước slot, caller vẫn sở hữu link/disabled/
effect; mọi callsite cũ giữ hành vi khi bỏ slot. Không đổi token, catalog ID hay DTO.
Web dùng slot để link SSR thật và create/reconcile không bị tách khỏi panel.

| Bề mặt giữ tương thích | Owner duy nhất | Consumer và điều kiện gỡ |
| --- | --- | --- |
| `--vk-font-ui`, `--vk-font-reading` | `font.ui`, `font.reading` trong tokens.json | Web brand/document/CodeMirror; chỉ gỡ khi mọi consumer đã đổi sang `--vk-type-*-font` và browser regression giữ typography/IME |
| `--vk-text-reading`, `--vk-leading-reading` | `text.reading`, `leading.reading` | Document/CodeMirror; typed reading role tham chiếu cùng nguồn, không có giá trị thứ hai; gỡ sau migration editor được kiểm |
| `--vk-shadow` | `shadow.raised.css` | App Tôi overlay; gỡ sau đổi consumer và mở ảnh/focus test |
| `--vk-ui-bar-height`, tooltip tọa độ | Renderer đo DOM, runtime geometry | Không là semantic token; không sinh từ JSON, không gỡ khi vẫn có measured inset |
| 15px save status và near-zero finite motion fallback | Feature CSS, exact exceptions ở api-coverage.json | App giữ EditorSession/chrome; điều kiện gỡ nằm trong từng record |

UIS-06 thay literal 13/14/16/22px và weight 600 bằng token đang có cùng giá trị; giữ page layout,
CodeMirror host, Enso assets và provenance. Không đổi expected ảnh. `vk-feed-end` không còn caller
trong source/template/dynamic selector: ListEnd do UI renderer giữ, rule cũ được gỡ.

Các snapshot thiết kế/bằng chứng UIS-01–05 vẫn là lịch sử theo SHA. UIS-06 cũng nới vùng nhãn compact rail trong padding để giữ từ tiếng Việt ở chữ 200%;
không đổi rail 96px hay font scale. Không sửa lịch sử để gắn PASS mới. Xem [extension recipe](../EXTENDING.md) trước thay contract.

Pen Flight R2 (#73, 10/11/2026) thêm `IconName::PenFlight`/`IconName.PenFlight` từ
`icons.json`, provenance Vink-owned tách khỏi Material Apache-2.0; generator kiểm hash SVG R2
nguyên bản. EndorsementAction dùng slot icon hiện có ở hai renderer; không đổi props,
token values, toggle-contract-v1, state/counter/authority.

Interaction foundation (12/11/2026): CMP thêm optional inputModifier, IME action/callback và
Dialog closeReason/mainFocus; giữ default Next/Default/Search, DismissPolicy và TextFieldValue.
Callsite dùng named options/trailing actions giữ nguyên; không publish binary ABI. VinkMotion
thêm effects/spatial dùng token cũ, không đổi token version. Catalog native recipe và giới hạn
Web/native ở [contract/evidence](../../../docs/design-system/interaction-foundation.md).

Action surfaces (#224, 16/11/2026): token 0.6.0 thêm hai neutral aliases; catalog 0.9.0
thêm paired specimens, API map 0.5.0. `ActionSurface` là prop/parameter opt-in cuối của
CMP và optional của Leptos, Standard mặc định. Tooltip wrapper chuyển tiếp prop. Caller cũ
không cần migration; Button variants và toggle-contract-v1 không đổi. Chưa publish binary ABI.
Không sửa app pages, Dialog/Appearance/editor; consumer #225/#226 chọn opt-in sau.

Consumer #225 thêm glyph `FilterList` từ Material Icons filled 24px tại commit pin hiện hành;
hash SVG upstream nằm trong `icons.json`, generator sinh `IconName::FilterList`/`IconName.FilterList`.
Không đổi token, default primitive, props hoặc glyph cũ. Web dùng slot leading của Button và
surface Tonal của TooltipIconButton đã có từ #224; CMP chỉ nhận registry sinh chung, không có
consumer product mới.

Auth Web R2 (#327/#328): token 0.7.0 bổ sung hai kích thước tiêu đề
`text.auth-heading` và `text.auth-dialog-heading`, giữ nguyên kích thước đã duyệt trong Tôi
và Reader. Không đổi thang chữ chung, component, catalog, API hay giao diện CMP.

Redesign R4.2 (#402–#404, 23/11/2026): token 0.8.0 chỉ thêm, không đổi giá trị cũ: alias nền
`color.bg-page` (Sáng = `surface-container`, Tối = `surface`), `color.bg-nav` (= `bg-page`),
`color.bg-content` (= `surface-container-low`), `color.bg-inset` (= `surface-container-high`);
`radius.control-56/48/40` = 16/14/12, `radius.card` 20 + `space.card-gap` 8; `type.page-title`
(Be Vietnam Pro 600, 24/1.3) + `text.page-title-narrow` 22, `text.rail-label` 12 (nhãn rail thu
gọn); `size.page-column` 48rem,
`size.gutter-narrow` 16 px. Không thêm màu tonal. Leptos: `IconButton` thêm prop tùy chọn
`expanded` (`aria-expanded`); recipe CSS `.vk-ui-type-page-title`, biến opt-in
`--vk-ui-control-radius`/`--vk-ui-search-radius` (mặc định giữ pill nên caller cũ không đổi
hình). Rail và thanh dưới đổi nền sang `bg-nav`, mục rail bo `control-56`, indicator dọc bo
`control-40`, tiện ích đang mở là viền 2 px `primary` thay vì nền đích chọn, tooltip toggle đặt
bên phải nút. CMP chỉ nhận token sinh chung (`VinkTokens.kt`), chưa có consumer mới; không
publish binary ABI.

Underline Field System (#920, PR 1/2): Leptos bổ sung opt-in `FieldVariant::Underline`,
`SearchVariant::Underline` và `SelectVariant::Underline` với nhãn ngoài phía trên và vạch đáy trên
nền trong suốt; caller cũ giữ nguyên mặc định (`ExternalLabel` / `Field` / `Standard`) nên không đổi
Product Web hay Auth #848. Catalog bổ sung scenario `underline` cho `field.text-field`,
`field.text-area`, `field.search-field` và `field.select`; CMP chưa mở rollout native trong PR1.

Tinh gọn UI System (#1364, 27/12/2026), Leptos: hai crate chỉ còn đường dẫn gốc cho component; module
nội bộ thành riêng tư, trừ bảy module nêu ở [README Leptos](../leptos/README.md). Bỏ `DraftResume`,
`DraftRow`, `DraftMetadata`, `FeedbackThread`, `FeedbackItem`, `ParticipantSummary`, `RecentFeedback` và
`EditorToolbar` của `vink-patterns` vì không màn nào vẽ; trạng thái lưu của trang soạn thảo thành
`SaveSlot`. Component Kotlin không đổi. API ô nhập (#1367): `SearchVariant::Bar` thành component `SearchBar`;
`LoadingIndicator`/`IndicatorSize` thành `LoadingView`/`LoadingSize` (`Small` là `Md`, `Medium` là `Lg`);
bỏ `TextField.on_focus` và `name`, `max_length`, `autocomplete`, `on_focus` của `TextArea` vì không
nơi nào dùng. DOM giữ nguyên.
