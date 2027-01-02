# Contract shell, điều hướng và lớp phủ (UIS-04)

**Trạng thái:** UIS-04/06 ([#22](https://github.com/loveoverflowcom/vink/issues/22)) — NEW. Đã triển khai ở
cả hai renderer, đăng ký trong cả hai preview (`navigation.*`) với trạng thái `implemented-unverified`;
`navigation.adapter` trên Leptos là `unsupported` vì Web kiểm router/guard bằng app thật. Khác UIS-02/03,
shell Web (`apps/vink-web/src/shell.rs`) đã dùng các primitive này; màn route vẫn chưa (thuộc #23).

Thư viện **trình bày** khung và **phát intent**. Nó không import router, không đọc/ghi storage, không
biết session, quyền hay bản nháp, không tự điều hướng và không có guard thứ hai. Host (app Web, adapter
CMP) sở hữu: danh sách đích có kiểu và quyền thật, route ↔ URL/back stack, `NavigationGuard`, preference
lưu ở đâu, focus/cuộn sau khi đổi route.

## LayoutSpec (đã trình bày trước code)

```text
AdaptiveScaffold #shell                   — .vk-ui-scaffold[data-layout][data-compact-rail][data-hide-bar]
  SkipLink #skip                          — "Bỏ qua tới nội dung" → #<main id> (host cấp id)
  NavigationRail #navigation              — <aside aria-label>; rộng/hẹp/ẩn theo NavLayout
    Slot #brand                           — tùy chọn, host cấp; Web Vink bỏ slot (#102)
    RailToggle #rail-toggle               — disclosure thường trực: aria-expanded, aria-controls, tên + tooltip
    NavList #nav-primary                  — <nav aria-label>: NavItem* theo thứ tự host
    Slot #account                         — chân rail Web: Cá nhân (NavItem); từ #413 Web không đặt nút Giao diện (NavUtility) ở rail
  Column #content
    TopBar #top-bar                       — tùy host; chỉ hiện ở layout Bar
    Slot #main                            — <main id tabindex=-1> của host; giữ instance khi đổi khung
  BottomNavigation #bottom-navigation     — <nav aria-label>: NavItem* (Web: fixed, đo chiều cao)
  Tooltip #rail-tooltip                   — ngoài vùng rail cuộn (không bị containment cắt)
  Slot #overlay-host                      — dialog/sheet của host, điều phối bằng OverlayLayer
```

Web dùng Văn đàn → Nét → Bàn viết → Cá nhân, với Cá nhân ở chân rail. Thanh dưới thêm Thông báo
trước Cá nhân khi phiên có quyền. Rail dùng chuông. Khi phát hành ứng dụng di động, đối chiếu lại
thứ tự và tên đích ở host di động theo [SKT-05](../../../docs/domains/sketches/README.md#skt-05).
Thư viện không thêm tab (Thư viện/Thảo luận/Kiểm duyệt) và không ẩn/hiện đích theo vai trò: host truyền
danh sách đã lọc theo capability thật. Điều hướng route **không** dùng `role=tablist`; tab chỉ dành cho
panel trong một trang.

Trên thanh dưới và rail, dùng [quy tắc biểu tượng](../../../docs/design-system/README.md#biểu-tượng).
Cùng trạng thái hiện hành điều khiển hình tô đặc, nền và ngữ nghĩa lựa chọn. Khi host
chặn đổi trang, giữ nét viền cho đích vừa bấm và giữ nguyên đích hiện tại.

## Chọn khung (`NavLayout::resolve`)

| Kiểu | Giá trị | Owner |
| --- | --- | --- |
| `WindowClass` | `Compact` · `Medium` · `Expanded` | Host đo bề rộng **khả dụng**: Web `from_css_px` (760/1100, shell #7), CMP `fromDp` (600/840, Material) |
| `NavContext` | `{ compact_rail, hide_bar }` | Route của host (Web: editor `/ban-viet/:id` bật cả hai) |
| `RailPreference` | `Expanded` · `Compact` · không có | Người dùng; host lưu (`vink.ui.rail`) và bootstrap trước CSS |
| `NavLayout` | `RailExpanded` · `RailCompact` · `Bar` · `BarHidden` | Thư viện, hàm thuần |

1. `Compact` → `Bar`, hoặc `BarHidden` khi `hide_bar` (editor không bị thanh che). Preference rail
   không áp cho thanh.
2. Có preference → rail theo preference (**người dùng > mặc định theo ngữ cảnh**).
3. Không có → `RailExpanded` chỉ khi `Expanded` và không `compact_rail`; còn lại `RailCompact`.

`next_preference(layout_đang_thấy)` đảo rail đang **thấy** (không phải giá trị reactive có thể trễ
sau resize); thanh dưới không có toggle. Breakpoint nội dung 1200 không đổi ngưỡng rail 1100.
Native chọn theo window size class/dp của nền tảng, không chép px. Bảng đầy đủ:
[fixtures/navigation.json](fixtures/navigation.json) (`layouts`, 36 tổ hợp).

**Shell Web Vink:** từ 760 đến 1099 CSS px, cột nội dung chừa 96 px cho rail thu gọn.
Toggle mở rail 220 px bằng dialog có scrim và giữ nguyên bề rộng nội dung. Thu gọn, Escape,
bấm scrim và Back trả focus về toggle. Từ 1100 px, preference đã lưu và ngữ cảnh editor
quyết định rail 96/220 px. Mở rail trong cửa sổ vừa chỉ kéo dài đến lúc đóng dialog.

**Web, trước hydration:** CSS (`vink-ui.css` và phần shell trong `vink.css`) dành chỗ cho rail
theo media query và `:root[data-rail]` do host đặt trước CSS. Bootstrap cập nhật tên,
`aria-expanded` và `aria-controls` của toggle. CSS chọn glyph từ `aria-expanded`.
Preview và CMP đặt `NavLayout` tường minh (`data-layout="rail:compact"`…).

## Primitive

| Component | Leptos | CMP | Ghi chú |
| --- | --- | --- | --- |
| `NavDestination` | `{ key, label, icon, href }` | `NavDestination(key, label, icon)` | `key` ổn định cho test/active; Web có `href` thật |
| `NavItem` | `<a href aria-current=page>`, có thể nhận glyph đã chọn, badge trang trí và tên truy cập từ host | `onNavigate(key)` | Web: không chặn click — router/guard của host nhận link; modifier/middle click, copy link, tab mới giữ nguyên |
| `NavUtility` | `<button aria-haspopup=dialog aria-expanded>` | `onOpen()` | Primitive nút tiện ích chung trên rail; từng mở dialog Giao diện ở chân rail Web trước #413. |
| `NavigationRail` | `expanded: Signal<bool>`, `on_toggle` | `expanded`, `onToggle` | Toggle luôn hiện (cả khi thu), ≥44 CSS px / 48dp, nhãn + tooltip hover/focus, Escape ẩn tooltip; icon `menu` ↔ `menu-open` |
| `BottomNavigation` | ≥`size.bottom-bar`, safe-area, đo chiều cao → `--vk-ui-bar-height` | `NavigationBar` | Đích chia đều, nhãn xuống dòng, không cắt chữ 200%. Host có thể dùng slot đuôi cho đích động. [Chính sách Web](../../../docs/domains/notifications/design.md#2-shell-rail-chuông-thanh-dưới) quyết định đích theo phiên. |
| `TopBar` | `<header>` brand + actions | `VinkTopBar` | Không chứa đích chính |
| `AdaptiveScaffold` | `ScaffoldLayout::Auto { context }` \| `Fixed(NavLayout)` | `layout: NavLayout` | Đổi khung chỉ đổi khung: `#main` và editor không remount |

Web Vink (#102, cập nhật bởi #413 ngày 23/11/2026) bắt đầu rail bằng toggle, sau đó đến danh
sách đích. Chân rail chỉ giữ liên kết tới `/toi` (không còn nút Giao diện hay dialog
`#profile-menu`); `/toi` (`#page-appearance`) là điểm chỉnh Giao diện duy nhất cho cả khách và
người đã đăng nhập. Primitive `NavUtility` và `OverlayLayer` vẫn được giữ trong `ui-system` dùng chung.
Trên thanh dưới Web, indicator Lavender bao icon hoặc avatar của đích hiện tại. Nhãn luôn
nằm trên hàng riêng bên dưới và toàn bộ liên kết vẫn là vùng bấm. [Web #131](https://github.com/loveoverflowcom/vink/issues/131) và [CMP #132](https://github.com/loveoverflowcom/vink/issues/132) theo dõi hai renderer.
Leptos chỉ render wrapper brand khi host truyền slot. Toggle dùng cặp icon hiện có ở cỡ
`size.icon-sm` (20px), căn theo trục icon của đích. Trang Khám phá tự render logo trong
heading, nên Web shell bỏ TopBar. Mẫu TopBar và Rail của CMP đặt `VinkBrandMark` trong slot brand. Biểu tượng 36 dp dùng [bản trong suốt theo giao diện](../../../apps/vink-web/assets/brand/README.md) và tên tiếp cận “Vink”.

Rail dùng `size.rail-expanded` 220 và `size.rail-compact` 96 (px Web, dp CMP). Mục rail Web ở
hàng ngang cao tối thiểu 56 px, bo `radius.control-56`. Khi xếp dọc, indicator 56×32 px bo
`radius.control-40` bao biểu tượng và nhãn 12 px (`text.rail-label`) nằm bên dưới; thanh dưới
dùng cùng indicator. Từ R4.2 (#403, phần nút Giao diện ở chân rail được #413 thay thế có
phạm vi ngày 23/11/2026) rail và thanh dưới dùng `color.bg-nav` (= `color.bg-page`, cùng màu
nền trang); chỉ đích hiện hành có nền `primary-container`, tiện ích mở dialog nếu host có
mount `NavUtility` dùng viền 2 px `primary` (Web không còn mount từ #413). Pane rail cuộn khi
cửa sổ thấp. Tooltip đặt ngoài vùng cuộn, bên phải nút toggle trên cùng hàng, không che đích đầu
tiên. Lớp z: rail/thanh 5 < tooltip/skip-link 10 < dialog native (top layer).

## Lớp phủ (`OverlayLayer`)

Một chủ nhỏ, không phải modal service toàn cục: **một modal hoạt động** tại một thời điểm.

| Thao tác | Kết quả |
| --- | --- |
| `open(id)` | `ok` (cả khi chính `id` đang mở) · `busy(active)` khi modal khác đang mở |
| `close(id, reason)` | `closed(id, reason)` · `stale` khi `id` không còn là modal hoạt động (đóng muộn bị bỏ) |
| `back()` / `escape()` | Đóng modal hoạt động với lý do `back`/`escape`; không có modal → `pass` (Back đi tiếp tới router/back stack, Escape không làm gì) |

`CloseReason`: `dismiss` (nút Đóng) · `escape` · `back` · `outside` · `resize` · `navigate`.
`focus_return(reason, trigger_visible)`: `navigate` → `leave` (route mới tự quyết focus); còn lại →
`trigger` nếu trigger còn hiển thị, ngược lại `main`. Web: ngoài dialog inert (`showModal`), Tab giữ
bên trong, resize xuống mobile đóng và trả focus main, cuộn trang được giữ.

**Back trên Web:** `NavigationGuard` của app (một guard duy nhất) hỏi lớp phủ trước: `popstate` khi lớp
phủ mở → đóng (`back`), chặn router và đẩy URL trang về như khi giữ bản nháp; lần Back sau mới tới
guard editor. Link/điều hướng bằng code đóng lớp phủ (`navigate`) rồi mới hỏi guard editor. Thư viện
không nghe `popstate`. **CMP:** adapter của host gọi `back()` trước khi pop back stack; Android
predictive back/iOS gesture chưa được kiểm (mục verification riêng, không giả bằng phím JVM).

**Cuộn và focus của cài đặt Tài khoản trên Web (#858).** Router xử lý cuộn đầu tài liệu cho
liên kết mở màn không có fragment, kể cả chế độ Quản lý tài khoản đổi query trên `/toi`.
[Profile return](../../../apps/vink-web/src/profile_return/browser.rs) đặt focus vào H1 mà không
cuộn lặp, khôi phục hàng khi đi theo BackLink và tôn trọng vị trí do lịch sử trình duyệt phục hồi.
Fragment Quyền riêng tư của Chỉnh hồ sơ có thể chờ nhóm được tải sau hydration.
Bộ lọc, phân trang và overlay tiếp tục dùng hành vi cuộn của caller. Xem [LayoutSpec A2–A4](../../../docs/domains/accounts/account-profile-design.md#điều-hướng-a2a4-858).

**Lớp nổi neo vào nút (Web, #1368).** Tooltip, menu và tooltip của rail dùng chung một phép đặt chỗ
thuần, `overlay::place` trong `vink-ui`: chừa 8 px mỗi mép, tránh thanh dưới đang hiện, và bù khi tổ
tiên có `transform`, `filter` hoặc `contain`. Mỗi lớp tự gắn listener `pointerdown`, `resize`, `scroll`
trên `window` khi mở và gỡ khi đóng hoặc khi component bị gỡ; không có gì mở thì không có listener. Cuộn
được bắt ở pha capture nên gồm cả vùng cuộn bên trong, chỉ tính vùng đang chứa nút. Menu và tooltip hiện
do bàn phím thì bám nút; tooltip hiện do chuột thì ẩn.

**`<dialog>` ngoài component `Dialog` (Web).** Ba chỗ giữ riêng vì khác cấu trúc, không phải vì chưa
chuyển:

| Nơi | Lý do |
| --- | --- |
| [Lớp phủ của shell](../../../apps/vink-web/src/shell.rs) | `OverlayLayer` và `NavigationGuard` điều phối một modal, lý do đóng gồm Back và đổi cỡ; nội dung là cả một bảng, không phải tiêu đề kèm hàng nút |
| [Bảng bên của trang soạn thảo](../../../apps/vink-web/src/pages/desk/panel.rs) | Là khung cố định trên màn lớn, chỉ thành modal trên màn hẹp, giữ nguyên node khi đổi cỡ |
| [Đăng nhập trong trang đọc](../../../apps/vink-web/src/pages/discussion/auth.rs) | Chiếm cả màn hẹp, giữ vị trí cuộn của bài và chỉ trả focus sau khi phiên được xác nhận |

## Bảo toàn

- Đổi theme/rail/thanh, mở/đóng lớp phủ, resize không lưu, không gọi guard, không remount `#main`.
  Web giữ cùng `EditorView` (caret/selection/undo/IME); CMP giữ `TextFieldValue` ở state của host.
- Rời thật đi qua guard hiện có; lưu-rồi-rời chỉ sau ack đúng phiên; ack muộn không điều hướng.
- Lối thoát hiện có (xuất `.txt`, rời không lưu có xác nhận) không bị vô hiệu hóa.
- URL/back stack không chứa bản thảo, session hay token; return context chỉ là đích nội bộ đã kiểm.

## Ngoài phạm vi

Đăng nhập/capability thật (D-05), tab Thư viện/Thảo luận, menu/tooltip chung cho mọi control, sheet
native, Android predictive back, iOS swipe-back, TalkBack/VoiceOver, editor CMP production. Preview
CMP có adapter chẩn đoán (đích có kiểu, back stack, deep link, chữ chưa lưu) — không phải app native.

## Qualification preview (UI-REPAIR-09)

`navigation.rail/*` là specimen **rail riêng**: 220/96 theo token, route và ghi chú
ở ngoài rail, không tạo cột trang bên phải. `default` vẫn là rail mở rộng; nó không
đổi thành thanh dưới khi viewport gallery hẹp. `long-labels` giữ stress rail 96,
ghi rõ giới hạn đọc với chữ lớn và có nút mở rộng thường trực; capture thành công
không tự là PASS usability cho variant ép này.

Các deep link cũ của `navigation.scaffold` giữ mode cố định để kiểm variant. Host
đặt canvas tối thiểu theo lớp cửa sổ (Web 760/1100 CSS px, CMP 600/840 dp) trong
vùng cuộn ngang có nhãn; không ép cột nội dung vào phần còn lại của màn hẹp.
`adaptive` và `adaptive-editor` đo **frame khả dụng** (Web ResizeObserver được
ngắt khi unmount; CMP BoxWithConstraints), rồi gọi policy hiện có. Metadata hiển
thị requested/effective và bề rộng với đơn vị của renderer. Preference và context
giữ precedence; input, route, vùng chọn và overlay không remount qua resize.
Ở Web, đóng overlay sau khi rail trigger bị ẩn trả focus về main, giữ cuộn.

Web rail 220 reflow icon lên trên nhãn khi bề rộng theo rem không đủ cho chữ lớn;
giữ token chiều rộng và cỡ chữ. CMP dùng spacing dp, không sao chép query CSS.
Đây là qualification của preview, không phải triển khai điều hướng native product.
