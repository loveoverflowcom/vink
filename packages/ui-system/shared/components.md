# Contract component nền (UIS-02)

Action surfaces #224 có proposal kỹ thuật [VDR-ACTION-SURFACES@r1](../../../docs/decisions/proposals/ui-system/VDR-ACTION-SURFACES.r1.toml) **PENDING**, với căn cứ tại `6e07806`. Primitive đã có ở hai renderer; adoption Web #225 được triển khai sau đó trong #244, giữ trạng thái thiết kế và visual evidence riêng.

**Trạng thái:** UIS-02/06 ([#20](https://github.com/loveoverflowcom/vink/issues/20)) — đã triển khai ở
cả hai renderer, đăng ký trong cả hai preview với trạng thái `implemented-unverified`. UIS-05 (#23)
đã đưa các component vào năm màn Web và composition CMP mẫu; qualification rộng hơn thuộc #24. Đây là contract ngữ
nghĩa dùng chung: Leptos (`vink-ui`) và CMP (`:ui`) giữ **cùng tên, props, sự kiện, owner và trạng
thái không hỗ trợ**, không cần cùng DOM/cây Compose.

Trên Leptos Web, truy từ các contract này đến caller, tên/trạng thái mà Chrome tính và phép kiểm tại [bản đồ Semantic UI](../../../docs/engineering/web-semantics.md).

UIS-05 bổ sung seam cho consumer thật, không đổi owner dữ liệu: Web `Link.href` nhận
`Signal<String>` (chuỗi tĩnh vẫn dùng được), URL không hợp lệ thành anchor không có href;
`TextField` có `name`, `max_length`, `TextKind::Search` và `input_ref` để form GET
SSR và editor dùng cùng primitive mà giữ focus/giới hạn 200. `Button.button_ref` là điểm trả
focus của host; vẫn một target và chặn activation khi disabled/pending.

Trên Web, `Button.menu_item` dùng trong menu đã quản lý focus bằng phím mũi tên. Nút mang `tabindex="-1"` và `role="menuitem"`. Khi có `pressed`, nút nhận `role="menuitemradio"` và `aria-checked`. Nút bên ngoài menu giữ `aria-pressed` và thứ tự Tab thông thường.

Biểu tượng mặc định dùng nét viền, kể cả trong nút có nền màu và sau khi xác nhận
Lưu, Thấm, Ưng hoặc Theo dõi. Chỉ mục đang chọn trên thanh điều hướng dưới hoặc bên
dùng bản tô đặc khi có cặp tương ứng trong [danh mục](icons.json). Trạng thái hiện hành
vẫn có nền, màu, kiểu chữ và `current`/`selected`. Avatar và logo giữ nguyên.
Xem [quy tắc và cách nghiệm thu biểu tượng](../../../docs/design-system/README.md#biểu-tượng).

## Inventory Web của #603

| Component | Owner và consumer |
| --- | --- |
| `BackLink` | Leptos. Link native tới parent cho Account, Profile, quan hệ, quyết định và trang thẻ. ArrowBack, target 48 CSS px, focus ring. `show_destination` giữ nhãn trên mobile. |
| `EmptyState`, `ReadFailure` | Product Web. Trang, vùng hoặc compact. ReadFailure nhận thông điệp và callback thử lại. Biến thể inline giữ các hàng đã tải. |
| `NotFoundContent`, `ExploreRecovery` | Product Web. Route cung cấp href. SVG Explore trang trí đứng trước tên đích trong cùng link tonal. |
| `DiscoveryFilters` | Product Web. Catalog động và link GET một thẻ trong Dialog/Sheet hoặc details trước hydration. |

[LayoutSpec recovery](../../../docs/domains/notifications/design.md) · [LayoutSpec filter](../../../docs/design-system/application-layout.md#4-khám-phá).

## Nguyên tắc chung

- **Controlled:** giá trị đến từ caller (`Signal`/tham số), component chỉ phát intent qua callback.
  Không HTTP, storage, route, session, profile lookup hay validation nghiệp vụ trong primitive.
- **Một target tương tác, một lần dispatch:** mỗi component có đúng một phần tử/node nhận tương tác;
  mỗi kích hoạt gọi callback đúng một lần; `Disabled`/`Pending` gọi **không** lần nào.
- **Typed variant + slot:** biến thể là enum (`ButtonVariant`, `AvatarSize`…), không nhận class/style
  tự do. Chỉ có biến thể đã có consumer/kịch bản; không có `UniversalComponent`.
- **ID do caller cấp** cho field và action có ghi chú (`id`); ID con suy ra cố định (`{id}-label`,
  `{id}-help`, `{id}-error`, `{id}-note`) nên SSR/hydration không lệch. Trùng ID là lỗi của caller;
  preview kiểm không có ID trùng.
- **Không chỉ bằng màu:** bắt buộc có chữ "(bắt buộc)", lỗi có icon + chữ, chọn có dấu/trạng thái.
- **Kích thước chạm:** Web control thường 48px (`density.control-height`), mật độ gọn 44px (= sàn
  `size.hit-target` đã công bố). CMP luôn ≥48dp (Material `minimumInteractiveComponentSize`).
  Avatar/icon trang trí nhỏ hơn target được; không phóng mọi glyph thành 48.
- **CSS có scope:** class `vk-ui-*`, không selector tag toàn cục, không chạm CodeMirror hay `vk-*` của app.
- **Không `style=` inline:** Vink Admin chạy CSP `style-src 'self'`, trình duyệt bỏ thuộc tính
  `style`. Giá trị layout và tông đi qua `data-*` (`data-padding`, `data-radius`, `data-gap`,
  `data-align`, `data-wrap`, `data-min`, `data-tone`) và `vink-ui.css` ánh xạ về token.

## LayoutSpec (anatomy, ID vùng ổn định)

```text
Text #text                     — role (TypeRole) độc lập với thẻ; tone (TextTone)
Heading #heading               — level h1–h6 độc lập với role hiển thị
Surface #surface               — tone nền + radius + padding (Space); slot #content
Container #container           — measure: Reading (--vk-measure) | Wide (--vk-measure-wide) | Full
Stack #stack                   — Column|Row, gap (Space), align, wrap
Grid #grid                     — cột tự động ≥ GridMin (sm|md), gap; tự xuống một cột ở màn hẹp
Divider #divider               — <hr> có nghĩa | trang trí (aria-hidden)

Button #action
  Control #control             — <button type=button|submit> / Material Button; một target
    Slot #leading              — Icon trang trí (tùy chọn); Web thay bằng MicroArc khi pending
    Label #label               — chữ luôn đọc được, không đổi khi pending
    Slot #status               — MicroArc sau nhãn khi nút không có leading
  Note #note                   — lý do disabled; trạng thái pending ở Web chỉ cho trình đọc màn hình (id `{id}-note`)
IconButton #action             — Icon + label bắt buộc (accessible name), pressed tùy chọn
Link #link                     — <a href> thật; Web Standalone có thể có leading; NewTab báo "(mở tab mới)"
LinkButton #link               — (Web) <a href> thật mang dáng Button: Icon trước? → Label → Icon sau?
FilterChip #chip               — toggle (aria-pressed / selected), dấu ✓ khi chọn; (Web) icon tùy chọn khi chưa chọn

Field #field
  Label #label                 — Web: <label for> phía trên; CMP: slot `label` của Material (nổi lên,
                                 không biến mất như placeholder); "(bắt buộc)" bằng chữ
  Control #control             — input | textarea | search | select (native trước)
    Slot #leading / #trailing  — icon tìm, nút xóa (SearchField)
  Help #help                   — gợi ý (id `{id}-help`)
  Error #error                 — icon + chữ khi error khác rỗng (id `{id}-error`)
Choice (Checkbox | Switch) #choice — <label> bọc input + chữ: một target, một handler
RadioGroup #group              — <fieldset><legend> + các Radio; help/error như Field; Web Segmented: hàng nút nối, radio id {id}-{value}; Tiles: thẻ nối liền, mỗi thẻ có câu giải thích
FormSummary #summary           — tóm tắt lỗi do caller cấp, link tới `#{field-id}`

Icon #icon                     — SVG/vector từ registry; trang trí (ẩn) | có nhãn
Avatar #avatar                 — Image (khi Ready và tải được) trên Initials | Neutral
AvatarGroup #group             — tối đa N avatar + "+K" chỉ khi biết tổng; một nhãn nhóm
AuthorByline #byline           — Avatar (ẩn với AT) · Name (đậm, link chỉ khi href đã xác minh) · Meta
BotBadge #bot-label            — smart_toy (ẩn với AT) · Bot (chữ tĩnh sau tên, ngoài link, không focus)
ImageFrame #frame              — tỉ lệ cố định; Image | Fallback trung tính (không spinner)
```

[BotBadge D1](../../../docs/domains/accounts/bot-label-design.md) dùng nền tertiary-container,
chữ on-tertiary-container và type.bot-badge. Viên xuống dòng nguyên khối, cỡ dòng tác giả
hoặc hồ sơ. Chỉ hiện với tên được phép đọc và loại Bot đã xác nhận. Không có hành động, trạng
thái chờ hay lỗi riêng. Khi xung đột với Moderator chỉ hiện Bot.

Màn hẹp (<760px, cùng ngưỡng shell): Stack Row được `wrap`, Grid về một cột, Avatar dùng kích thước
`-narrow`, byline xuống dòng nhưng tên vẫn trước metadata. Chữ 200%: rem/sp tăng theo, không cắt;
control giữ chiều cao tối thiểu nhưng được cao thêm. Sáng/Tối: mọi màu là role, resolve theo scope.

## Quiet Lavender R1 — Shared Controls (PR-01)

Trong CMP, `FieldVariant.Writing` đặt tiêu đề và nội dung lên cùng mặt giấy,
giữ nhãn, focus và lỗi. Nhan đề dài tự xuống dòng để đọc. Mẫu chuẩn hóa dấu
xuống dòng được dán sau khi bộ gõ kết thúc tổ hợp. `VinkThemePicker` dùng
nhóm chọn một, chuyển thành cột khi không đủ chỗ cho ba nhãn. Mặt trời, mặt trăng
và thiết bị lần lượt đứng trước “Sáng”, “Tối” và “Hệ thống”. Dấu kiểm thay
biểu tượng của mục đang chọn. Trình đọc màn hình đọc nhãn và trạng thái chọn.

`TextField` / `VinkTextField` thêm `variant: FieldVariant`:
`ExternalLabel` (mặc định) và `FloatingTonal`. `FloatingTonal` là short field một dòng;
PR-02 dùng `variant=FieldVariant::FloatingTonal` cho `draft-title` và giữ nguyên `id`, `name`,
`max_length`, `input_ref`, callback và value. `TextArea` Web thêm `variant` opt-in cho recipe multiline Nhận xét R3.1 (#134), tái dùng native field/composition owner; mặc định và CMP giữ nhãn ngoài;
`TextKind::Password` của Leptos dùng một input native `type=password`, không render giá trị vào HTML.
`reveal_password` thêm nút icon `type=button`, tên “Hiện mật khẩu” và `aria-pressed`, không đổi node
hay chỗ dành cho nút khi bật/tắt. Host chọn autocomplete và giữ secret trong form; CMP chưa có mode này.
`SearchField` giữ anatomy nhãn ngoài. Thanh tìm của Search R3 (#90) là component riêng trên Web,
`SearchBar` (#1367), với `compact_placeholder`, `clear_href`, `leading` và `submit_at_end`.
Bar dùng cùng native `text_control`, một kính lúp `type=submit`, nhãn thật intrinsic và
clear trong một tonal shell; caller sở hữu form/URL/query. `clear_href` là fallback link thật
khi không JS, hydrated clear phát raw empty + callback rồi focus input; modifier click giữ
nghĩa link. Không có name thì không serialize query riêng vào form. Enter đang composition
luôn chặn native submit (kể cả Safari keyCode229). CMP giữ API/hình học hiện có;
Bar là Web-only, chưa tuyên bố parity/native qualification.
Opt-in `submit_at_end` (#1250) đặt kính lúp sau clear, ở cuối Bar. Khi ô trống, nút giữ chỗ và bấm vào chỉ
đưa focus về ô, còn Enter vẫn submit. Mặc định giữ kính lúp ở đầu. Trên Web, `SearchField` và `SearchBar` có
`enterkeyhint="search"` và `spellcheck="false"`.

Surface R5.1 (#90) thay phần label của Web Bar: native label visually-hidden, placeholder
và query cùng một dòng; chỉ kính lúp/input/conditional clear trong shell. Scope ngắn ở
help ngoài shell. ExternalLabel mặc định và các field khác không đổi. WorkCard/DraftRow
dùng tonal surface và gap thay rules; ListEnd bỏ pseudo rules. [Delta hiện hành](../../../docs/domains/discovery/search-design.md).

Trên Web, dùng `PlainTooltip` thay cho `title` trên nút và liên kết. Tooltip bổ sung kết quả
thao tác, phím tắt thực sự dùng được trong trạng thái hiện tại hoặc giá trị đầy đủ.
Bỏ tooltip chỉ lặp chữ đang hiện hay tên biểu tượng. Nút chỉ có biểu tượng vẫn cần tên
truy cập. Lý do bị chặn, lỗi và cảnh báo phải có lời giải thích độc lập với tooltip.

`PlainTooltip { id, text, children }` chứa chữ thuần. Trigger giữ tên riêng và chỉ tham chiếu
ID bằng `aria-describedby` khi mô tả bổ sung thông tin cho tên truy cập. Chuỗi rỗng ẩn
tooltip theo trạng thái mà vẫn giữ nguyên trigger. Hover/focus duy trì (focus tự cuộn được đặt lại vị trí; Escape không tự mở lại), tooltip chỉ nhận pointer sau khi đã đặt đúng vị trí để không chặn click action. Pointer
có thể đi vào tooltip, Escape đóng tooltip mà không chuyển focus hoặc đóng panel cha.
`TooltipIconButton { id, icon, label, tooltip?, surface?, state?, pressed?, on_press?, prefer_above?, fallback_dialog? }` ghép
IconButton cùng tooltip `{id}-tooltip`; disabled/pending vẫn chặn action và giữ note. `prefer_above` chỉ ưu tiên phía trên khi đủ chỗ; mặc định giữ placement hiện hành. `fallback_dialog` là opt-in: khi không đủ chỗ đặt tooltip tránh trigger, focus không mở hộp; kích hoạt mới mở Dialog, Escape/Đóng trả focus, và chỉ một description hiện trong accessibility tree.
`SupportingDetails { id, summary, compact?, children }` dùng native details/summary
trong flow; compact chỉ ẩn chữ summary bằng visually-hidden. Native toggle, keyboard,
focus và no-JS giữ nguyên; không áp Escape/focus-return của overlay. Essential warning,
blocker và unsaved state không được đưa vào detail tùy chọn. Rail giữ exception tooltip
ngoài scroll containment. Leptos preview và Desk refresh dùng owner này; CMP chưa có
support API/parity, không có native qualification từ Web checks.

Web `Menu<T> { id, label, items: Vec<MenuItem<T>>, on_select, icon?, surface? }` (#982) là menu
button neo vào nút ⋮: trigger `{id}-trigger` có `aria-haspopup="menu"`, `aria-expanded`,
`aria-controls`; list `role="menu"` được đặt dưới trigger, căn mép cuối, tự lật lên khi phía dưới
(trừ thanh điều hướng đáy đang hiện) thiếu chỗ và không tràn ngang. Enter/Space/click/ArrowDown mở
ở mục đầu, ArrowUp mở ở mục cuối; mũi tên, Home/End di chuyển vòng; Escape đóng và trả focus về
trigger mà không đóng Dialog cha; Tab hoặc bấm ngoài thì đóng. `MenuItem` có `key` ổn định, nhãn,
icon tùy chọn, `danger`, `disabled` (vẫn focus được, không phát intent) và `separated`. Chọn mục
bật thì đóng menu, trả focus về trigger rồi mới phát intent typed, nên Dialog do caller mở vẫn
trả focus về trigger. Vị trí đi qua CSSOM và `data-side`/`data-placed`, không có `style=` (CSP Admin).
CMP chưa có counterpart (`unsupported`).

Web `Tabs<K> { label, items: Vec<TabItem<K>>, selected, on_select, id?, class? }` (#1369) là hàng tab
cho panel trong cùng một trang, không dùng cho điều hướng route. `K` là kiểu của nơi gọi, nên tab gõ sai
không biên dịch. Cả hàng có một điểm Tab; mũi tên trái/phải đi vòng, Home/End về hai đầu, và chuyển
focus cũng là chọn. Phím kèm Alt, Ctrl hoặc Meta để lại cho trình duyệt. `TabItem` nối tab với panel
qua `aria-controls`; nơi gọi đặt `role="tabpanel"` và `aria-labelledby`. Nhãn và số đếm là signal nên
số đổi mà không mất focus; số chưa biết thì không hiện, khác với 0. `TabItem::icon` thêm icon trang trí
trước nhãn. `class` giữ dáng riêng của màn
(gạch chân, viên, phân đoạn). CMP chưa có counterpart (`unsupported`).

Web `LinkButton { href, variant, target, leading?, leading_size, trailing? }` (#1369) dùng khi hành động
là một lần chuyển trang. Nó giữ quy tắc địa chỉ và báo mở tab mới của `Link`, không có disabled hay
pending. Nơi gọi đặt `id`, `aria-*` và `data-*` bằng `attr:`. App và patterns không mượn class
`vk-ui-button` cho thẻ khác: guard trong `verify static repo` chặn.

Web `ConfirmDialog` (#1369) ghép `Dialog` và hai `Button` thành một `alertdialog`. Nút hủy nhận focus
trước; nội dung dài hơn khung nhìn thì focus ở tiêu đề. `tone` và `icon` nhận signal, nên một hộp đổi theo câu hỏi
mà không cần CSS riêng (ba hộp xác nhận của Admin). Với thao tác cục bộ, nơi gọi đóng hộp ngay trong callback. Với lệnh gửi đi, nơi gọi chuyển
`state` sang pending, giữ hộp mở và khóa cả hai nút, Escape và bấm ngoài đến khi có kết quả.
Xem [props, focus và chính sách đóng](states.md#confirmdialog) và mẫu `state.confirm-dialog`.
CMP ghép `VinkDialog` và hai nút của host.

Cây floating Web: `Field → Control [Input + Label] → Help/Error`. `TextField` và
`VinkTextField` nhận `leading` tùy chọn từ icon catalog. Icon trang trí nằm trong control,
để lại đủ chỗ cho chữ và giữ nhãn native làm tên truy cập. Input và label dùng hai hàng
intrinsic để nhãn dài tiếng Việt reflow ở 200%; empty blur đặt nhãn giữa shell, focus/filled/
restored/autofill đặt nhãn trên hàng chữ. CSS đọc giá trị DOM (`:placeholder-shown`, `:autofill`),
không remount hoặc thay input khi label đổi. Label thật có `for`, helper/error có
`aria-describedby`. CMP giữ Material3 `TextField` và `TextFieldValue`; `FloatingTonal` dùng slot
label native; nhãn ngoài là text hiện hữu, được đưa vào semantics text của cùng field, không
thay label bằng contentDescription. Field disabled thiếu help được giải thích “Tính năng chưa
khả dụng.”; caller có thể cung cấp lý do cụ thể hơn.

Idle tonal không outline trang trí. Floating shell Web sở hữu một outline inset; field nhãn ngoài,
search, Select và textarea để input sở hữu. Focus 2px, error 1px, error+focus 2px màu error;
không shadow vẽ viền. Nút trailing chỉ vẽ focus của chính nó. Actions/chips dùng một focus 2px
flush; Outlined vẫn có API riêng. CMP tắt cả bốn indicator Material, một border trên native
TextField là perimeter duy nhất. Chỉ focus của text control kích hoạt perimeter, không dùng
focus-within của parent cho trailing action. Forced-colors được thêm stroke hệ thống và giữ
focus; không có chuyển động nhãn custom. [Auth Web R6](../../../docs/domains/accounts/password-authentication-design.md)
dùng nhãn cố định và đường đáy trên nền trong suốt cho khách và bước bút danh. Recipe mặc định giữ
nguyên cho TextField, TextArea, Select và SearchField.

Chip idle dùng SurfaceContainer, selected dùng SecondaryContainer + check/pressed; slot check
được giữ để toggle không dịch hàng. Filled/Tonal/Text/Outlined/Danger/DangerTonal/DangerText và action guards giữ nguyên;
khi pending, bề rộng của mọi variant giữ nguyên. Tonal dành cho hành động phụ, Filled cho
hành động chính, `DangerText` cho cảnh báo bước đầu phá hủy, `DangerTonal` (chỉ Web) khi bước đầu đó cần
trọn hình nút, ví dụ đứng riêng một hàng, và `Danger` đặc chỉ cho xác nhận phá hủy cuối;
Web `Button.variant` nhận `Signal<ButtonVariant>` để đổi cấp mà không remount nút.

Quyết định CHOICE-01: Material3 TextField + indicator transparent + border có điều kiện, giữ
native IME/caret/label và không xây BasicTextField mới. CHOICE-02: floating shell / input nhãn ngoài
sở hữu perimeter theo đúng painted target; không dùng parent focus-within. CHOICE-03: giữ
RadioGroup generic native; inventory chỉ có appearance cần icon/label/check, recipe app thuộc PR-03.
Không thay token vì role màu/spacing/radius hiện có đủ; catalog thêm scenario `external-label`
và sinh lại bằng `cargo xtask ui-tokens`.

## ToggleAction — hành động bật/tắt đã xác nhận (LVE #73)

**Trạng thái:** token 0.5.0, catalog 0.6.0 (`action.toggle-action`), vectors
`toggle-contract-v1` ở [fixtures/toggle.json](fixtures/toggle.json); đã triển khai ở Leptos
(`vink_ui::toggle`) và CMP (`VinkToggle.kt`), `implemented-unverified`. Consumer đầu tiên là
`EndorsementAction` của [patterns](../patterns/README.md); màn app đầu tiên là reader Web
(tác phẩm + từng bình luận, qua adapter LVE của `vink-web`).
Primitive chung cho mọi tín hiệu bật/tắt có owner xác nhận (ghi nhận, sau này lưu/reaction nếu
được chấp nhận), không biết endpoint, actor, `command_key` hay `expected_order`.

```text
ToggleAction #toggle
  Control #control             — một <button>/node clickable; tên truy cập theo giá trị đã xác nhận
    Slot #glyph                — icon registry tùy chọn, giữ nguyên ở mọi trạng thái (EndorsementAction dùng Pen Flight R2 A)
    Label #label               — chữ hiển thị cố định ở mọi trạng thái
    Count #count               — số (nhóm “1.234”) | “–” khi không có số liệu | không render khi Hidden
    Slot #mark                 — ô 20px cuối nút giữ sẵn như status slot của Button: MicroArc khi
                                 pending · dấu ✓ khi owner xác nhận Bật; nhãn không dịch
  Feedback #feedback           — live region polite, luôn mount, không chiếm chỗ khi rỗng
    Note #note                 — đang gửi / chưa xác nhận được / chưa rõ / thất bại / lý do chặn (`{id}-note`)
    Recover #recover           — Text button “Kiểm tra lại” (`RecoveryIntent::Reconcile`) khi cần
```

Ba trục độc lập, adapter của caller chiếu từ nguồn của nó:

| Trục | Kiểu | Ghi chú |
| --- | --- | --- |
| Giá trị đã xác nhận | `ToggleValue`: `Off` · `On` · `Unknown` | Không optimistic. `Unknown` (khách, chưa đọc, đọc lỗi, đích không còn) không bao giờ mặc định thành `Off` |
| Ý định mới nhất | `TogglePhase`: `Idle` · `Pending { desired }` · `Uncertain { desired }` · `Failed` | Reducer có ticket/order của caller. `Failed` = biết chắc không đổi; mất phản hồi/timeout = `Uncertain` |
| Khả dụng | `blocked: Option<String>` | `Some(lý do)` chặn bấm và hiện lý do bằng chữ (không chỉ hover); chuỗi trắng = chặn không lý do |
| Số đếm | `CountFact`: `Hidden` · `Unavailable` · `Known(n)` | Chỉ số của chính đích này; `Unavailable` mặc định hiện “–” + “chưa có số liệu”, không thành 0. [Thấm và Ưng trên Web](../../../docs/design-system/reader-and-discussion-actions.md) ẩn dấu “–”, giữ mô tả truy cập |

`ToggleView::resolve` (thứ tự ưu tiên pending → uncertain → chặn → chưa rõ → thất bại → idle) trả
`pressed`, `busy`, `dispatch` (trạng thái mong muốn phát khi bấm), `note`, `reconcile`. 36 tổ hợp
value × phase × availability nằm trong vectors; generator từ chối hàng phát lệnh khi busy/uncertain/
chặn/chưa rõ, phát lại đúng trạng thái đang hiện, hoặc uncertain không mời Kiểm tra lại; và từ chối
`unavailable` hiện thành chữ số. Hai renderer test với cùng vectors.

- **Desired state, không toggle mù.** Bấm phát `on_set(!confirmed)` đúng một lần; pending/uncertain/
  chặn/chưa rõ không phát. `on_set` phải đưa phase sang `Pending` trước khi trả về để click thứ hai
  cùng frame bị bỏ qua. Bỏ phản hồi cũ (order/ticket/session) là việc của reducer, không phải view.
- **Uncertain → Kiểm tra lại**, không “Thử lại”: đọc lại trạng thái hiện hành hoặc replay đúng
  key/payload là quyết định của adapter. `Failed` cho bấm lại như một ý định mới có chủ ý.
- **Dấu chọn chỉ sau xác nhận.** Không có chữ “Đã ghi nhận” sau click; ✓ + container tonal chỉ khi
  owner trả `On`. Hai cue (hình dấu + màu), forced-colors giữ viền và dấu.
- **Tên truy cập theo hành động** (theo copy #73): `label` khi chưa bật/chưa rõ, `selected_name`
  (ví dụ “Bỏ Thấm”) khi đã xác nhận Bật; tên phải chứa chữ của nhãn (WCAG 2.5.3). Không
  dùng thêm `aria-pressed` để tránh đọc “Bỏ Thấm, đã nhấn”. Web: `aria-label` + `aria-describedby`
  tới `{id}-count {id}-note`; `aria-disabled`/`aria-busy` giữ focus. CMP: một node `Role.Button`,
  `contentDescription` = tên + số đếm, `stateDescription` = ghi chú; chặn dùng `enabled = false`.
- **Quiet, borderless:** recipe `action.toggle.content` trên nền trong suốt, `selected-container`/
  `selected-content` khi Bật; không viền kép/halo/glow, không cạnh tranh CTA. Hit target 48 (Web gọn
  44), glyph 20. Chữ 200% xuống dòng trong nút.
- **Glyph** là slot đầu `icon: Option<IconName>` từ registry, không đổi theo trạng thái (✓ ở slot
  cuối). Ghi nhận văn học dùng Pen Flight R2 A · Mềm (CHOICE-07), glyph Vink-owned
  có provenance/hash riêng trong `icons.json`, 20px trang trí. Gửi giữ mũi tên ngang. Không có glyph thì chữ bắt đầu sau padding 12, thẳng với Text button.

- **Tùy chọn Web (`toggle-contract-v1` không đổi).** Khi có `count_action`, caller đặt đích
  của `Known(n)` cạnh nút, kể cả khi n bằng 0. `off_tooltip` chỉ giải thích kết quả bật
  khi nút tách số có thể gửi ý định bật. Xem [Thấm trên Reader](../../../docs/design-system/reader-and-discussion-actions.md).
  `pressed_semantics` dùng cho nút có nhãn cố định như “Thấm”, “Ưng”, “Lưu”. Tên truy cập luôn là
  `label`, `aria-pressed` theo giá trị đã xác nhận và bỏ hẳn khi chưa rõ. Nút không đọc thành
  “Bỏ lưu, đã nhấn”. `failed_note` thay câu lỗi theo lý do, ví dụ hạn mức hoặc chiều bỏ lưu.
  `reading` giữ yên lặng giá trị chưa rõ khi owner đang đọc và ẩn Kiểm tra lại.
  `outcome` (`ToggleOutcome`/`ToggleLink`) chỉ báo kết quả đã xác nhận khi không có note.
  `note_icons` thêm vòng chờ, info, error hoặc ✓ trước note. Không prop nào đổi `ToggleView`,
  dispatch hay vectors. CMP chưa có consumer, Lưu bài trên native thuộc DEFERRED.

Tương quan CHOICE-10: primitive chỉ trình bày hướng A (pending + xác nhận sau ACK/readback). Hướng
B (optimistic có nhãn pending) cần một phase mới và `toggle-contract-v2`, không giả bằng cách
truyền `On` trước khi owner xác nhận. Lát adapter Web đã chốt CHOICE-10 **A** cho sản phẩm
([decision record](../../../docs/domains/literary-endorsement/architecture.md#lát-web-adapter-wp-04-06112026)).

## Props, sự kiện và trạng thái

Tên dùng chung; Leptos viết `snake_case` và component không tiền tố (`Button`, `on_press`), CMP viết
`camelCase` với tiền tố `Vink` (`VinkButton`, `onPress`). Cột cuối ghi cả khác biệt có chủ đích.

| Component | Props chính | Sự kiện | Không sở hữu / khác biệt nền tảng |
| --- | --- | --- | --- |
| `Text` | `role: TypeRole`, `tone: TextTone` (Default kế thừa màu nền chứa nó), `tag: TextTag` (Web: P/Span/Div/Strong) | — | Copy, dịch |
| `Heading` | `level: HeadingLevel`, `role: TypeRole?` | — | Mục lục, anchor. CMP: `heading()` không cấp |
| `Surface` | `tone: SurfaceTone`, `radius: Radius`, `padding: Space`; Web: `tag`, `label?` | — | Card tương tác (bọc link riêng) |
| `Container` | `measure: Measure` (Reading/Wide/Full) | — | Breakpoint của màn |
| `Stack` | `direction: Direction`, `gap: Space`, `align: Align`, `wrap: bool` | — | Thứ tự đọc khác thứ tự nguồn. CMP: `Stretch` = `Start` (con tự quyết bề rộng) |
| `Grid` | `min: GridMin`, `gap: Space` | — | Masonry, cột cố định |
| `Divider` | `decorative: bool` | — | — |
| `Button` | `variant: ButtonVariant` (Filled/Tonal/Outlined/Text/Danger/DangerText; Web có thêm `DangerTonal` và nhận `Signal<ButtonVariant>`), `state: ActionState`, `leading: IconName?`; Web: `kind: ButtonKind` (Button mặc định / Submit), `id?`, `described_by?` liên kết mô tả vào native target và nối note của state | Web gọi `on_press`, CMP gọi `onPress` một lần khi Enabled | Fetch, retry, permission, spinner (UIS-03). CMP không có Submit. Khi nhấn, `ButtonShapes` đổi từ viên thuốc (nhãn một dòng) hoặc `radius.xl` (nhiều dòng) sang `radius.md` theo `VinkMotion.material`. Pending/Disabled giữ hình. Web giữ state layer `:active` |
| `IconButton` | `icon`, `label` (bắt buộc), `surface: ActionSurface`, `state`, `pressed: bool?`; Web: `id?`, `described_by?` | `on_press` ×1 | Tooltip hover-only |
| `Link` | `href`, `variant: LinkVariant` (Inline/Standalone); Web: `target: LinkTarget` (SameTab/NewTab); CMP: `external`, `onNavigate` | Web: trình duyệt điều hướng, giữ modifier-click; CMP: `onNavigate(href)` | Router. URL ngoài allow-list hiện như chữ ở cả hai |
| `LinkButton` (Web) | `href`, `variant: ButtonVariant`, `target: LinkTarget`, `leading?`, `leading_size` (Small mặc định), `trailing?` | Trình duyệt điều hướng | Disabled, pending, router |
| `Tabs` (Web) | `label`, `items: Vec<TabItem<K>>`, `selected: K`, `id?`, `class?` | `on_select(K)` | Panel, dữ liệu sau tab, URL |
| `FilterChip` | `label`, `selected`, `state`; Web: `icon?`, `id?` | `on_toggle(bool)` ×1 | Danh sách lọc, query |
| `ToggleAction` | `id` (bắt buộc), `surface: ActionSurface`, `copy: ToggleCopy` (label, selected_name, count_unit, ghi chú, “Kiểm tra lại”), `value: ToggleValue`, `phase: TogglePhase`, `count: CountFact`, `blocked: Option<String>`, `icon: IconName?` (nét viền ở mọi giá trị; dấu ✓ chỉ hiện khi đã xác nhận là bật); Web: `blocked_description: Option<String>` opt-in tham chiếu một mô tả do pattern cung cấp, chỉ khi blocked/Idle (không đổi gate hoặc count) | `on_set(desired: bool)` ×1 khi được phép; `on_recover(Reconcile)` | Request, order/ticket, session, đếm lại. CMP: `blocked` dùng `enabled = false`, tên + số trong `contentDescription` |
| `TextField` / `TextArea` | `label`, `value`, `help?`, `error?`, `required`, `mode: FieldMode` (Editable/ReadOnly/Disabled), `kind: TextKind` cho TextField (CMP hỗ trợ Text/Email/Url/Tel), `rows` cho TextArea. CMP nhận `inputModifier`, `imeAction` và `onImeAction`. Web nhận `id`, `autocomplete?`, `actions: ViewFn?` (tối đa hai nút icon trong ô `Underline`; chỗ được giữ cả khi trống) | Web: `on_input(TextInput { value, composing })`, phát thêm khi `compositionend`; CMP: `onValueChange(TextFieldValue)` | Trim/normalize/parse, validate, save |
| `SearchBar` (Web) | `label`, `value`, `help?`, `mode`, `placeholder?` (mặc định là nhãn), `compact_placeholder?`, `name?`, `clear_href?`, `clear_available`, `clear_id?`, `leading?`, `submit_at_end` | `on_input`; `on_submit(String)`; `on_clear` | Form, URL, truy vấn. Tên nút xóa: “Xóa tìm kiếm” khi có `clear_href`, “Xóa chữ tìm” khi không |
| `SearchField` | như TextField + nút xóa khi có chữ | `on_input`; `on_submit(String)` (Web: Enter ngoài composition; CMP: hành động Search của IME) | Tìm kiếm, debounce |
| `Checkbox` / `Switch` | `label`, `checked`, `help?`, `error?` (Checkbox); Web: `id`, `disabled`; CMP: `enabled` | `on_change(bool)` ×1 | Read-only (không có trên choice native) |
| `RadioGroup` | `legend`, `options: [ChoiceOption]`, `value: String?`, `help?`, `error?`, `required`; Web: `id`, `disabled`, `variant` (`Standard` \| `Segmented`, #778 \| `Tiles`), `legend_hidden`, `ChoiceOption.detail` chỉ hiện ở `Tiles` và là mô tả của radio, `described_by?`, children ghi chú; CMP: `enabled`, `variant` (`Standard` \| `Tiles`), chưa có `detail` | `on_change(String)` ×1 | Read-only |
| `Select` | `label`, `options`, `value: String?`, `placeholder`, `help?`, `error?`, `required`; Web: `id`, `disabled`, `variant: Standard / Inset16` (geometry only); CMP: `enabled` | `on_change(String?)` | Tìm trong danh sách, chọn nhiều. Web `<select>` native, CMP menu Material |
| `FormSummary` | `title`, `items: [(field_id, message)]` | Web: link `#field_id` rồi focus field; CMP: `onSelect(field_id)` để host focus | Tự gom lỗi |
| `Icon` | `name: IconName`, `label: String?`, `size: IconSize` | — | Icon tự vẽ cho action đã có icon |
| `Avatar` | `name?`, `identity_key?`, `image: ImageState`, `size: AvatarSize`, `kind: AvatarKind` (Author/Account/Collection), `decorative`; CMP: `narrow` (host chọn theo bề rộng cửa sổ). Collection (#983) là hình bán vuông bo 28%, chữ từ tên, tông từ collection ID (đổi tên không đổi màu), fallback bookmark; `AvatarSize::List` 36 px cho hàng, `Medium` 40 px cho đầu trang | — | Gravatar, tra email, ảnh có xác thực, suy account từ tên, ảnh bìa hay màu tùy chọn cho bộ |
| `AvatarGroup` | `people: [Person]`, `max_visible`, `total: usize?`, `label`, `size` | — | Đếm, tải thêm |
| `AuthorByline` | `name`, `identity_key?`, `image`, `meta: [String]`, `size`; Web: `href?` (đã xác minh); CMP: `onOpenProfile?`, `narrow` | Web: link; CMP: `onOpenProfile()` | Route profile |
| `ImageFrame` | `image: ImageState`, `alt` (rỗng = trang trí), `ratio: AspectRatio` | — | Tải/giải mã ảnh, auth |

`ActionState`: `Enabled` · `Disabled { reason }` · `Pending { status }`. Web dùng `aria-disabled`
(+`aria-busy` khi pending) để control vẫn nhận focus và đọc được lý do; click bị chặn và
`preventDefault` nên Submit không gửi form. CMP: `Disabled` dùng `enabled = false` (TalkBack vẫn đọc),
`Pending` giữ node có focus, bỏ qua click và đặt `stateDescription`. Bề rộng không đổi khi pending.
Web `Button` pending chỉ hiện MicroArc UIS-03. Có `leading` thì vòng thay glyph ngay trong ô
`size.icon-sm`, nhãn đứng yên. Không có `leading` thì vòng đứng sau nhãn, cách `space.2`. Nút còn
chỗ trống thì nhãn đứng yên; nút vừa khít nhãn thì cả cụm được canh giữa trong bề rộng cũ. Chữ `Pending.status` không hiện dưới `Button` và `IconButton`; nó ở
lại trong DOM cho `aria-describedby`. Lý do của `Disabled` vẫn hiện dưới nút.
Web `Link.leading` áp dụng cho `Standalone`; tên truy cập vẫn đến từ nhãn của anchor.

`FieldMode`: `Editable` · `ReadOnly` (chọn/copy được, không sửa; Web `readonly`, CMP `readOnly`)
· `Disabled` (không focus). Error rỗng hoặc chỉ khoảng trắng **không** tạo invalid.

`ImageState`: `Absent` · `Loading` · `Ready { src }` (Web: URL; CMP: `Painter` đã giải mã) ·
`Failed`. Chỉ `Ready` hiển thị ảnh. Khi tải hoặc giải mã lỗi, Web hiện initials hoặc
fallback của khung ảnh. Bộ lọc nguồn nhận `https://`, `http://`, đường dẫn gốc `/…`,
`blob:` do adapter tạo và `data:image/{png,jpeg,webp,gif};base64`. Nguồn bị từ chối
được xử lý như `Failed`. Producer và adapter chịu trách nhiệm về định dạng bytes,
MIME và quyền tải theo [quy ước ảnh nội dung](content-images.md).

## Identity: initials và màu avatar (`avatar-identity-v1`)

Initials (Rust `vink_ui::identity::initials`, Kotlin `vink.ui.initials`):

1. Chuẩn hóa NFC tên hiển thị; tách từ theo khoảng trắng Unicode.
2. Bỏ từ không có chữ cái (BMP) hoặc chữ số ASCII — emoji, dấu câu đứng riêng.
3. Lấy ký tự chữ/số đầu tiên của **từ đầu** và **từ cuối** (một từ → một initial), kèm dấu tổ hợp
   ngay sau nó nếu NFC chưa gộp; viết hoa theo Unicode.
4. Không còn từ nào → `None` (neutral).

An Nhiên → AN; Nguyễn Hoài Thương → NT; Trần Linh → TL; Nguyễn → N; blank → neutral. **Khác bản cũ
của `appearance.rs`** (lấy ký tự đầu bất kỳ): `(Minh)` → M thay vì `(`, `🌸 Hoa` → H, chuỗi chỉ
emoji → neutral thay vì nửa grapheme. App chỉ gọi với `None` nên không đổi hiển thị hiện tại.

Màu: `tone = 1 + FNV-1a-32(UTF-8(NFC(identity_key))) mod 6`, key do caller cấp (ID ổn định, không
phải email, không phải vị trí trong list). Thiếu/rỗng key → tone trung tính. Tone giống nhau giữa
Sáng/Tối/đổi thứ tự; mỗi tone có cặp `color.avatar-N`/`color.on-avatar-N` đạt 4.5:1 cả hai theme.
Golden vectors ở [fixtures/identity.json](fixtures/identity.json), sinh vào hai renderer và được test
ở cả hai. Giới hạn đã biết: chữ thuộc ngoài BMP, Nl và Other_Alphabetic không được hứa giống nhau.

Kích thước (`tokens.json`, R1.2 #100 ngày 09/11/2026; spotlight giữ amendment 02/11): feed 32/32, spotlight 40/38, reader 44/44
(rộng/hẹp <760px); `Small` 32 và `Medium` 40 giữ token UIS-01.

## Ví dụ

```rust
use vink_ui::{ActionState, Button, ButtonVariant, TextField, TextInput};

let title = RwSignal::new(String::new());
view! {
    <TextField id="title" label="Tiêu đề" value=title on_input=move |i: TextInput| title.set(i.value)
        help="Có thể sửa sau." />
    <Button variant=ButtonVariant::Filled state=ActionState::Enabled on_press=move |_| save()>"Lưu"</Button>
}
```

```kotlin
var title by remember { mutableStateOf(TextFieldValue("")) }
VinkTextField(label = "Tiêu đề", value = title, onValueChange = { title = it }, help = "Có thể sửa sau.")
VinkButton("Lưu", onPress = ::save, variant = ButtonVariant.Filled)
```

## Ghi chú migration cho caller

- `apps/vink-web/src/appearance.rs::initials` ủy quyền cho `vink_ui::identity::initials`, giữ dấu `•`
  khi neutral; không có thay đổi DOM/route/persistence.
- Chưa thay `vk-*` của app. Khi adoption (#23): thay từng control bằng component, xóa CSS cũ cùng
  PR, chạy `verify web`; không trộn hai bản của cùng control trên một màn.

`PasswordManagerEmail` đặt ngay trước ô mật khẩu mới để trình quản lý mật khẩu nhận diện email đã xác minh. Trường email chỉ đọc, ẩn khỏi giao diện và thứ tự Tab, dùng `autocomplete="username"`. Ứng dụng kiểm tra email với phiên xác minh ở máy chủ.

Native HTML forms: Checkbox nhận name/value tùy chọn; HiddenField chỉ serialize context do app validate, không hiển thị/focus và không có counterpart CMP. Preview field.form + native_get_fields_preserve_names_values_and_selected_state kiểm phần này.

## CMP interaction foundation (12/11/2026)

Ba text control thêm `inputModifier` gắn vào input thật; `modifier` cũ vẫn ở wrapper.
TextField/TextArea thêm `imeAction` và `onImeAction`; default vẫn Next/Default. Khi editable và
không còn composition, callback của caller nhận action một lần; thiếu callback dùng hành vi
IME chuẩn. Search giữ Search/onSubmit, clear phát empty một lần rồi focus input. Không trim,
normalize hay round-trip TextFieldValue. FilterChip đổi màu bằng effects token, semantics selected
và callback cập nhật ngay; reduced/inactive snap, không scale vùng chạm.
[LayoutSpec, target-specific API và evidence](../../../docs/design-system/interaction-foundation.md).

## Phân cấp hành động và surface opt-in (#224)

Contract trình bày `ActionSurface::{Standard,Tonal}` (CMP: `ActionSurface.Standard/Tonal`)
áp dụng cho `IconButton`/`VinkIconButton`, `TooltipIconButton` và
`ToggleAction`/`VinkToggleAction`; shared pattern `EndorsementAction` chuyển tiếp cùng prop
để consumer giữ copy/Pen Flight. Default `Standard` giữ giao diện cũ. `ButtonVariant` không đổi.
Surface không cấp quyền, không gửi request, không đổi pressed/value/phase, không xác nhận một ghi nhận.

| Vai trò trong nhóm và ngữ cảnh | Variant/surface | Leading icon |
| --- | --- | --- |
| Việc cần nhấn mạnh, ví dụ lưu bản nháp | Button Filled | Khi giúp nhận ra hành động, ví dụ Edit/Add |
| Việc quan trọng vừa, ví dụ xem trước | Button Tonal | Visibility khi có ích |
| Việc phụ, hủy hoặc kiểm tra lại | Button Text; icon Standard vẫn hợp lệ | Không bắt buộc |
| Utility icon cần container rõ trên surface cha | IconButton Tonal | Icon là nội dung; accessible name bắt buộc, tooltip chỉ bổ trợ |
| Toggle cần container khi Off/Unknown | ToggleAction Tonal | Có chọn lọc, glyph giữ cùng label; chỉ confirmed On có check |
| Điều hướng trong nội dung | Link thật | Chỉ thêm khi cung cấp nghĩa, như mở ngoài |
| Choice/lọc | FilterChip/checkbox/radio theo semantics | Không dùng surface để giả selected |
| Phá hủy | Danger/DangerTonal/DangerText và confirmation của consumer | Không đổi semantics vì màu |

Không đặt quy tắc một Filled cho toàn trang; chọn độ nhấn theo nhóm hành động và tác vụ.
Không chuyển global Text thành Tonal, không thêm icon cho mọi label hoặc pill con quanh leading.

`Tonal` ở icon/toggle dùng `action.neutral.container/content` (alias
`color.surface-container-high`/`color.on-surface-variant`). Đây là nền trung tính, khác nền
selected `secondary-container` hiện có. On tiếp tục dùng pressed của icon hoặc check + action
name của ToggleAction; Unknown không có pressed claim. Disabled Tonal dùng disabled roles;
pending giữ confirmed value, container, native target và focus, có note. Hover/press dùng state
layer hiện hành; forced-colors và reduced-motion giữ contract cũ. Chỉ container có chủ ý đổi,
không đổi palette, font, authority hay recipe ACK-only.

CHOICE-01 **B**: hai family cần cùng vocabulary Standard/Tonal; một enum hai giá trị tránh
mapping hai enum tương đương, không tạo action framework hoặc tổ hợp Button không hợp lệ.
CHOICE-02 **B**: cùng neutral role dùng cho hai family để idle không trùng selected; tái dùng
palette qua alias, không thêm màu nguyên thủy. `action.tonal` của Button vẫn giữ nguyên.
Token contract 0.6.0, catalog 0.9.0, API coverage 0.5.0; đây là lựa chọn kỹ thuật trong #224,
không là owner signoff cho một quyết định sản phẩm/kiến trúc mới.

LayoutSpec rút gọn: vùng specimen có caption Mẫu → nhóm hành động → trạng thái/lý do;
nhãn tiếng Việt dài xuống dòng, leading/label/count/status có chỗ riêng, không fixed-height.
Tonal toggle đặt count dưới label trong cột co giãn, glyph và status ở hai bên; góc bo RadiusXl
giữ nhãn nhiều dòng trong vùng vẽ. Standard toggle giữ hàng cũ. CMP Button dành constraint
riêng cho leading/label/status; khi label có nhiều dòng dùng RadiusXl để shape không clip chữ,
nút một dòng vẫn RadiusFull. Đây là sửa reflow, không đổi variant mặc định hay typography.
Một native target, utility type=button; Link vẫn là link. Click/Enter/Space dispatch một lần,
pending/disabled/uncertain/unknown giữ guard; Reconcile là một Text action riêng.
Mục tiêu Web ≥48 CSS px mặc định (compact ≥44), CMP ≥48dp; focus một perimeter, không cướp focus.
Light/dark ở 100% và text200; text200 là multiplier preview, không phải OS/browser zoom.
`fidelity: NO_APPROVED_REFERENCE`; nguồn/ảnh cũ chỉ dùng kiểm hồi quy, self-review tối đa hai vòng.

Specimens mới: `action.icon-button/surfaces`, `action.toggle-action/surfaces`,
`action.toggle-action/tonal-lifecycle`, `action.toggle-action/tonal-long-label` ở cả renderer.
Icon/toggle app consumer vẫn dùng `ActionSurface::Standard`; [#226](../../../docs/design-system/reader-and-discussion-actions.md)
chưa opt-in. #225 đã dùng `ButtonVariant::Filled/Tonal`
và `RefreshAction.tonal` trong #244; không đồng nhất adoption Button với toggle surface mới.

## Underline Field System (R1-PR1 · #920)

Mục tiêu: bổ sung biến thể `Underline` nền trong suốt, nhãn cố định phía trên và vạch đáy trung tính/tím theo hướng sản phẩm ngày 08/12/2026 (`NO_APPROVED_REFERENCE` — mockup chat chỉ là mốc định hướng, không phải pixel golden), làm nền tảng dùng lại giữa `vink-ui`, Preview và `apps/vink-admin-web`.

### Inventory và phạm vi (PR 1/2)

| Nhóm / Caller | Quyết định PR1 | Ghi chú |
| --- | --- | --- |
| `TextField` / `TextArea` (`vink-ui/src/field.rs`) | Thêm `FieldVariant::Underline` (opt-in) | CHOICE-01 A: giữ nguyên `ExternalLabel` / `FloatingTonal` / `AuthTonal` cho caller chưa migrate |
| `SearchField` (`vink-ui/src/field.rs`) | Thêm `SearchVariant::Underline` (opt-in) | CHOICE-02 A: inline search trong form/bảng; thanh tonal của global search dock là `SearchBar`; nối `clear_available`/`clear_id`/`on_clear` cho search field |
| `Select` (`vink-ui/src/field.rs`) | Thêm `SelectVariant::Underline` (opt-in) | CHOICE-02 A: giữ native `<select>`, chevron 18px ở cạnh phải (reserve 26px, gap 8px); cao bằng `TextField` một dòng để hai vạch đáy thẳng hàng |
| `FilterChip` (`vink-ui/src/action.rs`) | Giữ nguyên | Chip lọc (`aria-pressed` + ✓) giữ nguyên vai trò chip và wrap nhiều dòng |
| `apps/vink-admin-web` | Migrate các dialog, tìm kiếm nội tuyến, bộ lọc và tra cứu | `members/{profile_page,list_page,last_seat_page}.rs`, `moderation/{shared,hub_page,work_case_page}.rs`, `feedback/detail_page.rs`, `system/{automation,audit_page}.rs`, `reauth.rs` (mốc PR1); [D0 r4](../../../docs/domains/accounts/admin-auth-design.md) áp dụng Underline cho cả trang Staff, cổng hết phiên và dialog xác thực lại. Ô nhập và ô chọn dùng nguyên vạch, lề và cỡ chữ của `vink-ui.css`; `admin.css` chỉ xếp chỗ |
| `apps/vink-preview/leptos` | Thêm scenario `underline` | `field.text-field`, `field.text-area`, `field.search-field`, `field.select` |
| Editor chính & Composer (`apps/vink-web/src/editor.rs`, `desk.rs`, `discussion/compact.rs`) | Excluded | Bảo vệ CodeMirror, tiêu đề tác phẩm và comment composer theo quyết định đã chốt |
| Product Web & Product Auth (`apps/vink-web`) | Product Web theo #921, Auth khách và bút danh theo #952 | Xem bảng Adoption Product Web (R1-PR2 · #921) bên dưới |
| CMP (`packages/ui-system/cmp`) | Ghi nhận spec/parity | Chưa mở rollout native trong PR1; giữ contract dùng chung (`FieldVariant`/`SelectVariant`/`SearchVariant`) để đối chiếu khi triển khai native |

### LayoutSpec rút gọn

```text
Field #field (.vk-ui-field.vk-ui-field--underline)
  Label #label (<label for="{id}">) — cố định phía trên, không đè giá trị, xuống dòng tự nhiên; "(bắt buộc)" bằng chữ
  Control #control (.vk-ui-field__control) — nền trong suốt, không viền 4 phía, không pill fill, border-radius: 0
    [Leading #leading]  — icon catalog tùy chọn (20px), căn lề trái khi có
    Input|TextArea|Select — min-block-size: var(--vk-density-control-height) (≥48px, compact ≥44px); padding-inline-start: 0 khi không có leading
      Idle:      box-shadow inset 0 -1px 0 var(--vk-field-outline)
      Hover:     box-shadow inset 0 -1px 0 var(--vk-on-surface)
      Focus:     box-shadow inset 0 -2px 0 var(--vk-primary); label & caret dùng --vk-primary (outline: 0; forced-colors dùng border-block-end 2px Highlight)
      Invalid:   box-shadow inset 0 -1px 0 var(--vk-error) (focus 2px); label & caret dùng --vk-error
      ReadOnly:  border-block-end 1px dashed var(--vk-field-outline); cho phép focus/copy, vạch chuyển màu --vk-primary khi focus
      Disabled:  border-block-end 1px dotted var(--vk-disabled-content); màu --vk-disabled-content; có giải thích mặc định khi thiếu help
    [Trailing #trailing] — nút reveal password / clear search căn giữa hàng nhập, giữ target 44–48px và focus riêng; Select giữ chevron ExpandMore 18px ở inset-end 0 (reserve 26px), giá trị dài rút gọn bằng dấu ba chấm
    [Actions #actions]  — `actions` của TextField/TextArea: hai target sát phải, giữa hàng nhập một dòng hoặc hàng cuối của TextArea, trên vạch đáy; bấm bằng con trỏ không lấy focus của ô
  Help #help / Error #error — liên kết aria-describedby="{id}-help {id}-error", không clip khi chữ 200%
```

Responsive & Accessibility: cùng cấu trúc ở 320/390/834/1440 CSS px và chữ 100%/200% sáng/tối; nhãn tiếng Việt dài xuống dòng; giá trị `<select>` dài không đè chevron; forced-colors giữ vạch đáy bằng `border-block-end` (`ButtonText`/`Highlight`/`CanvasText`).

### Chỉ báo hai bước và mã dùng một lần (#951)

- `CompactStepper` biểu diễn hai bước có tên do caller cấp. Danh sách có tên truy cập,
  đúng một `aria-current="step"` và dấu kiểm trang trí cho bước đã qua. Số của bước chưa tới dùng nền tonal, không viền. Vị trí hai
  nhãn giữ ổn định khi đổi bước. Form sở hữu chuyển bước và focus.
- `OtpField` dùng cùng label, lỗi, chế độ nhập và token của Underline. Sáu vạch
  trang trí nằm dưới một native input `inputmode="numeric"`,
  `autocomplete="one-time-code"`. DOM sở hữu nội dung, caret và selection. Caller
  đọc giá trị khi submit, kiểm mã, xử lý pending và xóa giá trị khi rời bước.
- Caller hiện tại là [D0 Admin](../../../docs/domains/accounts/admin-auth-design.md).
  Form mã phía Product dùng `TextField` với một đường đáy liên tục theo [#952](https://github.com/loveoverflowcom/vink/issues/952).

### Adoption Product Web (R1-PR2 · #921)

Áp dụng biến thể `Underline` từ PR1 vào các cụm nhập liệu Product Web ngoài editor chính (`CHOICE-01` phương án 2 + `CHOICE-02` phương án 1):

| Vùng / Caller | Nguồn & ID | Quyết định | Lý do |
| --- | --- | --- | --- |
| Sidebar Editor — Dạng bài (`compact=true`) | [tags.rs](../patterns/leptos/src/tags.rs) (`#work-tags-form-select`) | **Migrate** → `SelectVariant::Underline` + bỏ pill `.vk-work-options .vk-ui-select` | Bỏ bo pill/nền tonal trong cột bên 17–19rem; giữ nhãn ngoài, native `<select>`, chevron 18px |
| Sidebar Editor — Chủ đề (compact) và `TagSelector` inline trong Preview | [tags.rs](../patterns/leptos/src/tags.rs) (`#work-tags-query`, id theo caller inline) | **Combobox (#1435)** | Một ô “Thêm chủ đề” có gợi ý ngay dưới, cùng nền và chiều cao với ô Dạng bài. Giữ mũi tên, Enter, Escape và IME |
| Thẻ đã chọn & nút chọn dạng inline | [tags.rs](../patterns/leptos/src/tags.rs) (`TagChip`, `FilterChip`) | **Keep** | Giữ vai trò chip wrap nhiều dòng, trạng thái ngừng dùng/lỗi và nút xóa từng thẻ |
| Sidebar Editor — Quyền hiển thị | [publication.rs](../../../apps/vink-web/src/pages/publication.rs) (`#audience-visibility`) | **Keep** | `RadioGroup` hai lựa chọn; lệnh lưu và gửi ở nút đầu trang (#1435) |
| Phản đối kiểm duyệt (dialog & trang chi tiết) | [desk_review.rs](../../../apps/vink-web/src/pages/desk_review.rs) (`#appeal-reason-*`) | **Migrate** → `FieldVariant::Underline` | Đồng nhất ô lý do tùy chọn trong dialog/vùng verdict với Admin dialogs; giữ `ReadOnly` khi đang gửi |
| Chỉnh hồ sơ — Bút danh & Giới thiệu | [profile/browser.rs](../../../apps/vink-web/src/pages/profile/browser.rs) (`#profile-pen-name`, `#profile-bio`) | **Migrate** → `FieldVariant::Underline` | Thay `FloatingTonal` bằng nhãn cố định và vạch đáy; giữ lưu từng trường (#609/#724), `grow=true`, IME, recovery. Từ 25/12/2026 dùng `actions` cho [✓ ✕](../../../docs/domains/accounts/account-profile-design.md#nút-xác-nhận-từng-trường) và `grow_unbounded=true` |
| Chỉnh hồ sơ — Dialog địa chỉ tác giả | [profile/browser/handle.rs](../../../apps/vink-web/src/pages/profile/browser/handle.rs) (`#author-handle`) | **Migrate** → `FieldVariant::Underline` | Giữ xem trước `@handle`, quota, IME guard, `ReadOnly` pending |
| Chỉnh hồ sơ — Quyền riêng tư & lọc avatar | [profile/privacy.rs](../../../apps/vink-web/src/pages/profile/privacy.rs), [avatar.rs](../../../apps/vink-web/src/pages/profile/browser/avatar.rs) | **Keep** | Giữ `RadioGroup` segmented hai giá trị có icon (`Public`/`Lock`) + xác nhận/khóa và `FilterChip` avatar |
| Tuyển tập — Tạo & Sửa metadata | [collections/owner/browser.rs](../../../apps/vink-web/src/pages/collections/owner/browser.rs) (`#new-collection-*`, `#edit-collection-*`) | **Migrate** → `FieldVariant::Underline` | Giữ IME guard, `ReadOnly`, giới hạn byte, `dirty` và leave guard |
| Tuyển tập — Thêm tác phẩm | [collections/owner/browser.rs](../../../apps/vink-web/src/pages/collections/owner/browser.rs) (`#collection-picker-title`) | **Keep** | Danh sách chọn tác phẩm của tác giả, không có ô tìm riêng |
| Bàn viết — Tìm tác phẩm | [works.rs](../../../apps/vink-web/src/pages/desk/works.rs) (`#draft-search`), [vink.css](../../../apps/vink-web/style/vink.css) | **Restyle shell** (giữ `SearchBar`, pill tonal `surface-container-low` cao 48 px như hai Menu `#draft-tools`) | Hướng B (18/12/2026): ô tìm ở hàng công cụ, không còn dock. Giữ form submit, clear, viền focus 2 px quanh cả shell và `searchBarGeometry` (`box-shadow: none` trên shell); bỏ hộp pill lavender |
| Bàn viết — Trạng thái & Sắp xếp | [works.rs](../../../apps/vink-web/src/pages/desk/works.rs) (`#draft-status`, `#draft-sort`) | **Migrate** → `Menu` chọn đơn (`text` + `selected`, `role="menuitemradio"`) | Thay hai `<Select>` gốc bằng dropdown pill chung trong `vink-ui`, đồng bộ bề mặt sáng/tối, phím mũi tên và trả focus về trigger. |
| Khám phá — Tìm kiếm toàn trang & Lọc thẻ | [discovery.rs](../../../apps/vink-web/src/pages/discovery.rs) (`#public-query`, `#tag-picker`, `vk-applied-tag`) | **Keep** `SearchBar` & chip lọc | Giữ dock 56px, 3 phạm vi, GET/no-JS, link xóa, inset `#851` và chip lọc |
| Khám phá — Tìm tác giả | [discovery.rs](../../../apps/vink-web/src/pages/discovery.rs), [author_discovery.rs](../../../apps/vink-web/src/pages/author_discovery.rs) | **Keep** | Phạm vi tác giả dùng chung `#public-query`. Giữ Back, focus, phân trang và kết quả theo phiên |
| Editor chính & Comment composer | [desk.rs](../../../apps/vink-web/src/pages/desk.rs) (`#draft-title`), [editor.rs](../../../apps/vink-web/src/editor.rs), [compact.rs](../../../apps/vink-web/src/pages/discussion/compact.rs) | **Excluded** | Ngoại lệ bắt buộc bảo vệ mặt viết, CodeMirror 6 và ô soạn nhận xét |
| Product Auth | [Form Tài khoản và Reader](../../../apps/vink-web/src/account/forms.rs) | **Underline (#952)** | Đăng nhập, đăng ký, mã email, khôi phục và bút danh dùng nhãn cố định và đường đáy chung. |
| Xóa tài khoản | [Xóa tài khoản](../../../apps/vink-web/src/account/forms/deletion.rs) | **Migrate** → `FieldVariant::Underline` (31/12/2026) | Form mở trong `Dialog`, cùng ô nhập với đăng nhập. `AuthTonal` không còn màn sản phẩm nào gọi, chỉ có mẫu trong Preview. |
| Cài đặt giao diện | [Giao diện](../../../apps/vink-web/src/appearance.rs) | **Giữ kiểu riêng** | Dùng `RadioGroup`. |

```text
LayoutSpec: R1-PR2 Product Web adoption (selected, #921)
Context: Tác giả/thành viên/khách trên Product Web SSR+hydrate và CSR; trạng thái khó: 320px text 200% với tên/lỗi/thẻ tiếng Việt dài
Intent: Giảm container tonal/pill ở form, dialog và sidebar metadata nhưng giữ nguyên workflow viết, lưu, inline commit và search GET/no-JS
Sources: #921, #922 đã tích hợp vào develop @452de096; NO_APPROVED_REFERENCE (mockup chat là mốc hướng đi)

Region #work-options (.vk-work-options) — sidebar Tùy chọn bài viết (17–19rem hoặc gập dưới giấy)
  Region #work-info → #work-tags — Dạng bài SelectVariant::Underline, Chủ đề combobox #work-tags-query + TagChip wrap (#1435)
  Region #publication — RadioGroup Quyền hiển thị, không có nút gửi (#1435)
Region #desk-search-form (.vk-draft-search) — shell nền trong suốt, vạch đáy 1 px ở trạng thái thường và 2 px tại query khi focus, cùng keyline
Region #profile-fields / #author-handle-dialog / .vk-collections__form / .vk-review-field — TextField/TextArea FieldVariant::Underline, label trên, không nền tonal
```

- **Hierarchy & Sizing:** nhãn trường giữ `TypeRole::Label` cố định phía trên; `min-block-size` 48px (compact 44px), không thu nhỏ chữ hay target; khoảng cách giữa nhóm tạo ranh giới thay cho vỏ card/pill lồng nhau.
- **Responsive, Scroll & Interaction:** reflow một cột, chip và nhãn dài `wrap-anywhere`, không tạo cuộn ngang hay cuộn lồng mới ở 320/390/834/1440 px và chữ 100%/200%; giữ nguyên DOM input/textarea khi gõ IME (Telex/VNI), focus return và leave guard.
- **Compare:** đối chiếu cùng kịch bản sáng/tối 100%/200% ở 320/390/834/1440 px giữa bản trước (`develop`) và sau (`#921`); đo thực chiều cao field/sidebar và tương phản 4.5:1 chữ / 3:1 vạch đáy focus.
