# Vùng công khai của Bàn viết — LayoutSpec r4

> [Editor R4](../writing/editor-layout.md) đặt vùng này trong Tùy chọn bài viết. RadioGroup `#audience-visibility` có “Chỉ mình tôi” và “Công khai”; lựa chọn chỉ đổi ý định. Lệnh gửi nằm ở nút duy nhất đầu trang. Các trạng thái và quy tắc snapshot bên dưới tiếp tục áp dụng; nút Xem trước đã bỏ theo delta 24/11 (#475).

[Publication UX R7](publication-ux-r7.md) ghi delta 07/12/2026 cho heading Editor, trạng thái công khai và liên kết mở chi tiết kiểm duyệt.

Phạm vi: **PUB-AUTHOR-WEB-01**. Vùng nối Bàn viết với API publication có sẵn
([publication-runtime](implementation.md)) và [chi tiết kiểm duyệt trong Bàn viết](../moderation/desk-moderation-design.md)
([moderation-runtime](../moderation/implementation.md#7-web-kiểm-duyệt)). Không đổi quyết định
sản phẩm; không phải signoff. Spec này do agent triển khai viết **trước** khi có mã UI, ở trạng
thái `proposed` (không có người duyệt riêng); phần “Kết quả đối chiếu” ghi những gì đã thực sự
chạy sau khi triển khai.

**r2 (13/11/2026, `codex/client-state-interaction-alignment`)** chỉ đổi ba điều, không đổi cấu trúc
hay hành động chính: (1) ở vùng hẹp so với chữ, thẻ phục hồi lồng bỏ bớt padding, hành động xếp dọc
và nút theo công thức container hẹp của `vk-state-panel`; (2) pha `acknowledged` (đã ghi nhận,
chưa đọc lại được kết quả); (3) hợp đồng focus khi control vừa bấm biến mất. Chi tiết ở mục
“Rà soát client-state” của [owner doc](author-web.md).

**r3 (25/11/2026, `refactor/ban-viet-cong-khai-ui`)** tinh giản trình bày tại chỗ trong Tùy chọn bài
viết mà không đổi domain, API, state machine hay quy tắc kiểm duyệt:
- Bỏ nút tải lại (`#publication-refresh`) cùng tooltip; đồng bộ tự động khi mở, đổi phiên, quay lại
  tab/cửa sổ (`focus`/`visibilitychange`), có mạng trở lại (`online`) và sau mỗi lệnh.
- Bỏ dòng “Máy chủ đang áp dụng…” (`#audience-applied`) và các dòng giải thích dư thừa.
- Gom trạng thái máy chủ thành một dòng ngắn gọn duy nhất (`#publication-status`).
- Đổi nhãn “Gửi duyệt bản đã lưu” thành “Gửi duyệt”, giữ nguyên hành vi.
- Liên kết “Xem kết quả kiểm duyệt” (`#editor-review-status`) chỉ hiện khi tác phẩm có ngữ cảnh
  kiểm duyệt (đang công khai, đang gửi, có ticket mở, có bản đã từng gửi/từ chối/phản đối).
- Vùng `#publication` dùng chung nền với Bàn viết (`bg-transparent` trên `bg-content`), không
  border, không container màu riêng; giữ `tabindex="-1"` làm đích trả focus trong vùng khi nút chính
  và lựa chọn đang ẩn/khóa.

**r4 (29/12/2026, [#1435](https://github.com/loveoverflowcom/vink/issues/1435))** bỏ nút gửi trong bảng. Nút `#save` ở đầu trang vừa
lưu vừa gửi duyệt hoặc chuyển riêng tư ([bảng nhãn](../writing/writing-outline-layout.md#nút-duy-nhất-ở-đầu-trang-w1)). Vùng này
giữ lựa chọn, trạng thái, câu giải thích và phần phục hồi. Chọn được quyền hiển thị cả trước lần lưu đầu. Khi lệnh dừng vì điều
tác giả phải xử lý, bảng tự mở một lần và focus đến `#publication-recovery`, trừ khi đang ở chế độ Tập trung hoặc sự cố thuộc về
thanh lưu. Reducer, API và quy tắc kiểm duyệt không đổi. Kiểu một nút đã được ký tại
[VDR-EDITOR-SAVE-PROJECTION@r6](../../decisions/proposals/editor/VDR-EDITOR-SAVE-PROJECTION.r6.toml) ([ACCEPTED](../../decisions/signoffs/editor/VDR-EDITOR-SAVE-PROJECTION.r6.toml)).

**Gửi bản rỗng (#533).** Nháp mới và lựa chọn chưa hiện lỗi. Khi bấm “Lưu và gửi duyệt”, vùng
`#submission-summary` trong Tùy chọn nêu các trường cần bổ sung. Lỗi hiện sát ô Tiêu đề
và Nội dung theo thứ tự đọc. Với Markdown, hướng dẫn H1 nằm ở Nội dung. Trường đầu tiên
nhận focus; bảng mở trên màn hẹp, editor giữ nguyên chữ, undo và vùng chọn. Chữ đã có vẫn được lưu nháp, ví dụ
“Đã lưu nháp. Thêm tên bài để gửi duyệt.”, và không có snapshot hay ca duyệt nào. Sau khi sửa đủ, cần bấm lần nữa.

```text
LayoutSpec: Vùng công khai tại chỗ, r4 — kiểu một nút theo #1435
Context: tác giả đã đăng nhập, mở /desk/{id}. Nội dung thật của tác giả không đưa vào tài liệu;
  dữ liệu mẫu trong fixture/e2e mang nhãn [Mẫu].
Intent: viết/duyệt trạng thái — vùng chọn quyền và đọc trạng thái, một nút ở đầu trang. Tác giả phải làm
  được: (1) biết ngay trạng thái công khai/kiểm duyệt hiện tại; (2) chọn “Công khai” và xác nhận gửi
  đúng bản vừa lưu; (3) chọn “Chỉ mình tôi” → “Lưu và chuyển riêng tư”, việc rút bài không chờ lần lưu;
  (4) hiểu và xử lý mất phản hồi, xung đột, đổi phiên.

Screen #draft-editor — /desk/{id}
  Region #editor-toolbar — thanh đầu trang
    Region #publication-live — role=status cho tiến trình/xác nhận, luôn có mặt kể cả khi bảng đóng (#975 XB-09)
    Action #save — nút duy nhất: lưu, gửi duyệt hoặc chuyển riêng tư theo trạng thái
  Region #work-options — Tùy chọn bài viết (bg-content, cùng mặt nền với Bàn viết)
    Region #publication — section (tabindex=-1, nền trong suốt, không border, không container riêng)
      Region #audience-visibility — RadioGroup “Chỉ mình tôi” / “Công khai”
      Text #publication-status — một dòng trạng thái ngắn gọn từ dữ kiện máy chủ (label, on-surface; ẩn khi chưa có bản gửi)
      Text #publication-note — việc nút đầu trang sẽ làm với lựa chọn này
      Text #publication-blocked — lý do chưa gửi được (chỉ khi có)
      Region #submission-summary — trường còn thiếu, kèm lối đến từng trường (chỉ sau khi bấm)
      Region #publication-recovery — thông báo mất phản hồi/xung đột/lỗi kèm hành động phục hồi (chỉ khi có sự cố)
      Link #editor-review-status — “Xem kết quả kiểm duyệt” → /desk?review={id} (chỉ hiện khi cần)
```

## Xóa tác phẩm trong Editor (#692, #810)

Bàn viết → mở bài viết → nút ⋮ **Tùy chọn bài viết** → **Xóa bài viết**.
Editor mở `DialogKind::Sheet` với
tiêu đề “Xóa bài viết?”, tên bài, phạm vi bản nháp/nội dung công khai và thông tin
không thể hoàn tác. Nút “Hủy” đứng trước nút xác nhận destructive. Escape/Back trả
focus về hành động mở hoặc Tùy chọn bài viết nếu nút đã ẩn, giữ chữ và không gửi lệnh xóa.

Đang đọc thế hệ công khai hoặc đang xóa thì khóa xác nhận. Mất phản hồi đưa tới
“Kiểm tra lại” gắn đúng lệnh bao gồm key và thế hệ ban đầu. Nếu báo conflict, đọc lại
rồi yêu cầu xác nhận lại. Khi App xác nhận xóa, thu hồi snapshot đọc công khai trong
tab, làm mới danh sách Bàn viết và chuyển focus tới tiêu đề. Từ Editor, xác nhận xóa
là xác nhận kết thúc phiên viết. Tác phẩm bị từ chối bản mới hoặc thu hồi xuất bản vẫn
có các thao tác chỉnh sửa/gửi duyệt mà App cho phép.

Dùng token bề mặt và destructive của Vink ở cả hai theme. Tên dài xuống dòng, các
nút xuống hàng ở 320/390 px và chữ 200%; hộp thoại cuộn nội dung trong viewport. Reader
dùng các phép chiếu xóa, ẩn, thu hồi và không khả dụng hiện có; Đã lưu và Thông báo đọc
quyền hiện tại từ App. Không thêm action của nhân sự trong Product Web.

## Phương án đã chọn (và phương án bỏ)

| Quyết định | Chọn | Bỏ | Lý do |
| --- | --- | --- | --- |
| CHOICE-01 Lưu và gửi | **B**: “Lưu và gửi duyệt” gọi chính hàm lưu của editor (`DraftSession`) rồi chỉ **quan sát** kết quả; chụp snapshot đúng `draft_version` + `metadata_version` được máy chủ xác nhận | A: bắt tác giả bấm “Lưu” riêng rồi mới được gửi | Không sao chép logic lưu, không sửa editor. Nếu có chữ/thẻ mới sau khi bấm thì **dừng**, không chụp (xem Interaction). A vẫn là hành vi khi thẻ chưa tải hoặc lưu đang lỗi/xung đột: nút khóa kèm lý do |
| CHOICE-02 Trình bày | **A**: vùng gọn, mở rộng tại chỗ sau thông tin tác phẩm. Từ r4, lệnh gửi ở nút đầu trang, phần phục hồi vẫn tại chỗ | B: nút trạng thái + dialog | Trạng thái “chưa xác nhận”, “xung đột” phải còn thấy và thao tác được sau khi gửi; ở chữ 200% và 320 CSS px vùng tại chỗ chỉ xếp dọc trong luồng trang, không thêm vùng cuộn hay bẫy focus; dialog che trạng thái lưu của editor mà tác giả đang cần đọc |
| CHOICE-03 Làm mới | **A**: tự động đồng bộ khi mở, đổi phiên, quay lại tab/cửa sổ (`focus`/`visibilitychange`), có mạng trở lại (`online`) và sau mỗi lệnh (không có nút tải lại thủ công trên tiêu đề; chỉ giữ “Tải lại” trong khung phục hồi khi đọc lỗi) | B: A + polling hữu hạn | Kiểm duyệt không có SLA; polling thêm hẹn giờ, chồng request và rủi ro cướp focus/cuộn. Đảo được khi có số liệu |

Các lựa chọn trên là triển khai, không phải quyết định sản phẩm.

## Hierarchy

Thứ tự đọc/focus trong vùng = thứ tự DOM: lựa chọn → trạng thái → câu giải thích → trường còn thiếu → phục hồi → liên kết kết
quả. Trang có **một** nút đậm, ở đầu trang. Lựa chọn đang dùng có nền `primary-container` và dấu tích. Việc nút làm:

| Điều kiện (từ dữ kiện máy chủ + editor) | Nút đầu trang |
| --- | --- |
| Chọn “Công khai” (chọn sẵn khi nháp chưa từng gửi hoặc rút, 25/12/2026), chưa có bản gửi | “Lưu và gửi duyệt”; câu giải thích ghi “Người khác đọc được sau khi bài được duyệt.” |
| Chọn “Công khai”, đã có bản đang công khai/đang gửi, có sửa thêm | “Lưu và gửi duyệt” (cùng luồng) |
| Chọn “Công khai”, bản đã gửi đang chờ, chưa sửa thêm | “Đang chờ duyệt”, không bấm được |
| Chọn “Công khai”, bản đang đăng, chưa sửa thêm | “Đang công khai”, không bấm được |
| Chọn “Chỉ mình tôi”, máy chủ đang công khai hoặc đang chờ | “Lưu và chuyển riêng tư” |
| Chọn “Chỉ mình tôi”, máy chủ đang riêng tư | “Lưu” |
| Đang chờ phản hồi | cùng nút ở trạng thái pending (`ActionState::pending`) |
| Mất phản hồi, đọc trạng thái chưa xong hoặc lỗi | “Lưu”, chỉ lưu nháp; `#publication-blocked` nêu lý do, “Kiểm tra lại” nằm ở phần phục hồi |

Chọn radio **không gửi request**. Nút nói đúng việc sẽ làm; không dùng “Đăng”, “Xuất bản”.
Chưa đọc được bản đã gửi thì nút không đoán là bài có sửa: chỉ mời gửi khi trang còn thay đổi chưa lưu.

## Sizing

Nằm trực tiếp trong `.vk-work-options__body` của Bàn viết, dùng chung nền `bg-content` (`background:
transparent`), không border ngăn cách và không container màu riêng; khoảng cách `--vk-space-2`;
vùng phục hồi dùng `.vk-editor-recovery` (error/warning container) khi có sự cố.
Không viền trang trí, không card/pill lồng nhau. (r2) Thẻ phục hồi là phần tử lồng duy nhất; khi
vùng hẹp so với chữ (container `vk-publication` ≤ 16rem, tính theo gốc rem nên chạm tới ở chữ 200% trên
điện thoại, không ở 100%) nó còn `--vk-space-2` padding, hành động xếp dọc, và nút dùng công thức
`vk-state-panel` (bớt padding ngang để vừa nguyên từ tiếng Việt). Nút phục hồi không có icon dẫn đầu. Tiêu đề bản dài (200 ký tự) và lý do từ chối dài
xuống dòng (`overflow-wrap: anywhere`), không cắt. Hành động xuống hàng (`flex-wrap`), mục tiêu chạm
`--vk-size-hit-target`.

## Responsive

Một cột ở mọi viewport; không breakpoint riêng. 320/390 CSS px: tóm tắt, radio (xếp dọc), nút và
thông báo xếp dọc theo DOM, nút tự xuống hàng. Desktop: cùng cấu trúc, nút nằm một hàng nếu đủ chỗ.
Không có phần ẩn sau “mở rộng”: vùng luôn hiện, chỉ **dài ra** theo trạng thái.

## Scroll

Cuộn của trang; không vùng cuộn riêng, không sticky, không `position: fixed`. Làm mới trạng thái
không đổi `scrollY` và không chuyển focus (cập nhật tại chỗ, nút giữ nguyên node).

## Overlays

Không có overlay mới. Dialog “rời trang khi còn chữ chưa lưu” của editor giữ nguyên chủ sở hữu
(`NavigationGuard`): vùng công khai không đăng ký điều hướng riêng và không giữ trang vì một lệnh
đang chờ.

## Themes

Light/dark dùng chung cấu trúc và token của `.vk-work-info` / `.vk-editor-recovery`
(`--vk-surface-container-low`, `--vk-on-surface`, `--vk-on-surface-variant`, `--vk-error-container`,
`--vk-warning-container`). Trạng thái không chỉ bằng màu: có chữ và biểu tượng của `InlineNotice`.
Focus dùng viền của primitive. Không thêm token mới.

## States

| Trạng thái (client) | Hiển thị |
| --- | --- |
| `reading` (chưa có dữ kiện) | “Đang đọc trạng thái công khai…” (`role=status`); editor không bị che |
| `unavailable` | thông báo + “Tải lại”; mất quyền/không tìm thấy xóa dữ kiện riêng cũ, mất mạng giữ dữ kiện gần nhất |
| `unreadable` | “Chưa hiểu trạng thái máy chủ trả về. Không gửi gì. Hãy tải lại.” — khóa mọi lệnh |
| `ready` | lựa chọn + tóm tắt + câu giải thích |
| `saving` / `capturing` / `requesting_public` | nút pending “Đang gửi duyệt…” là chỗ báo tiến trình duy nhất, giữ một nhãn đến khi xong; lựa chọn quyền khóa. `role=status` đọc cùng câu nhưng ẩn khỏi màn hình; readout yên lặng, chỉ hiện lại khi lưu lỗi |
| `making_private` | nút pending “Đang chuyển riêng tư…” |
| `uncertain(stage)` | thông báo cảnh báo: chưa rõ lệnh đã được ghi hay chưa; “Kiểm tra lại” |
| `conflict` | nêu đúng loại: nháp / thông tin tác phẩm (thẻ) / trạng thái công khai; “Đã hiểu”; khi đã chụp bản và xung đột là của trạng thái công khai: thêm “Gửi lại bản đã chụp” |
| `failed` | lý do ngắn (phiên hết, bị từ chối, bản đã bị từ chối, gõ thêm khi đang lưu…) + cách tiếp |
| `acknowledged` (r2) | máy chủ đã ghi nhận lệnh nhưng lần đọc xác nhận chưa thành công: thông báo nói đúng điều đó + “Tải lại”; không còn “Đang gửi…”, chưa nói bản nào đang công khai; hành động chính khóa kèm lý do |
| `reconciled` | một câu xác nhận lấy từ trạng thái đã đọc lại (`role=status`), tự gỡ ở lần thao tác sau |

Bản đang công khai r1 và bản gửi r2: tóm tắt **luôn nói r1 vẫn đang được đọc** khi r2 chờ hoặc bị từ
chối; không hiển thị như toàn tác phẩm bị ẩn. “Đã được duyệt” và “Đang công khai” là hai câu khác
nhau: chỉ con trỏ công khai của máy chủ mới cho “Đang công khai”. Không có trạng thái “cần sửa” riêng,
không SLA, không thông báo giả; `needs_admin` đọc là “Đã chuyển cho người duyệt” — không phải “AI đang
duyệt” hay “bị từ chối”. Giá trị lạ → `unreadable`, không suy ra.

## Interaction

- **Chọn → xác nhận:** chọn radio chỉ đổi lựa chọn cục bộ, nhãn nút đầu trang và câu giải thích (không request). Bấm nút
  là xác nhận. Ctrl+S hoặc ⌘S chỉ lưu nháp. Chuyển riêng tư không xóa bài.
- **Bấm “Lưu và gửi duyệt”:** (1) ghim thế hệ (`generation`) đang hiển thị và dấu “đã bấm” của
  editor (đếm sửa + lựa chọn thẻ); (2) nếu còn chữ chưa lưu, gọi đúng hàm “Lưu” của editor;
  (3) chờ máy chủ xác nhận **đúng** chữ + thẻ đó; (4) chụp snapshot ở đúng phiên bản được xác nhận;
  (5) gửi `request-public` với đúng `revision_id` vừa chụp; (6) đọc lại trạng thái. Bất kỳ chữ/thẻ
  nào phát sinh sau bước 1 **dừng** việc gửi với câu “Bạn đã gõ thêm khi đang lưu. Chưa gửi bản
  nào.” — không chụp, không gửi bản khác.
- **IME:** chọn radio không đọc thân bài; bấm nút khi body đang tổ hợp **không bắt đầu gì** (vùng nhận
  `is_composing` từ editor, như phím tắt lưu chờ commit); sau commit cùng nút lưu và chụp đúng chữ đã
  commit. Enter không kích hoạt nút vùng này (vùng nằm trong khung `.vk-editor` nhưng mọi nút là
  `type=button`, nên Enter không gửi form).
- **Chống gửi trùng:** nút khóa ngay khi bắt đầu (không chờ response); Enter/chạm lặp bị bỏ.
- **Mất phản hồi:** “Kiểm tra lại” giữ nguyên key + payload; sau mất phản hồi của `request-public`/
  `set-private` trang đọc trạng thái trước, chỉ phát lại nếu thế hệ đã ghim vẫn còn hiệu lực.
- **Rút bài:** “Lưu và chuyển riêng tư” rút trước, không chờ editor và không chụp; chữ còn thay đổi được lưu nháp ngay sau đó.
  Ngăn gửi tiếp của lần gửi đang chờ.
- **Focus:** không tự chuyển focus khi làm mới. Khi control vừa bấm biến mất sau khi vùng dựng lại
  (“Đã hiểu”, “Kiểm tra lại”, “Gửi lại bản đã chụp”) focus **không** rơi về `<body>`: về lựa chọn Công khai rồi Riêng tư,
  rồi vùng `#publication` (`tabindex=-1`, không cuộn). Nút đầu trang giữ nguyên node khi đổi nhãn. Focus đang ở nơi khác không bị lấy. Khi nút còn
  trong DOM (đổi nhãn/trạng thái) focus ở nguyên tại nút.
  Escape/Back thuộc editor/NavigationGuard; vùng này không có overlay.
- **Reduced motion:** không có chuyển động mới; indicator pending của primitive dùng cơ chế sẵn có.

## Accessibility

`<section aria-label="Công khai">`. Radio là `fieldset role=radiogroup` có
legend. Thay đổi trạng thái đã xác nhận qua vùng `role=status` (polite, atomic) — một vùng duy nhất;
lỗi cần xử lý dùng `InlineNotice` với `announce` do primitive quyết định, không đọc lại hai lần.
Nút pending có tên truy cập “Đang …”. Liên kết kết quả là link thật. Thứ tự focus = DOM. Chữ 200% và
320 CSS px: mọi nhãn/hành động tới được bằng cuộn trang, không cuộn ngang.

## Invariants

Kiểm bằng browser thật trong `verify web` (phase `publication-author`), tọa độ CSS px:

1. `#publication` không cuộn ngang: `scrollWidth ≤ clientWidth` của `#publication` và của
   `document.documentElement` ở 320 CSS px với chữ 200% (dung sai 0; không có ngoại lệ).
2. Mọi nút/radio/liên kết trong `#publication` có vùng nhìn tới được bằng cuộn trang và cao ≥
   `--vk-size-hit-target` (dung sai 1 px làm tròn sub-pixel).
3. Không nhãn, lý do hay tiêu đề bị cắt: `scrollHeight` của phần tử chứa chữ ≤ `clientHeight` + 1 px
   (không `text-overflow: ellipsis`, không `overflow: hidden` trên chữ).
4. Làm mới trạng thái không remount editor: nút `#save` và vùng soạn giữ nguyên node và
   `scrollY` (dung sai 0); focus không đổi.
5. Chữ tổ hợp tiếng Việt và tiêu đề 200 ký tự hiển thị đủ dấu, xuống dòng không tràn.
6. (r2) Nhãn hành động không xuống dòng thành từng từ một: tối đa `max(2, ⌈số từ / 2⌉)` dòng ở mọi
   ô của ma trận (đo bằng `Range` rect của `.vk-ui-button__label`).
7. (r2) Sau khi một lệnh ổn định, `document.activeElement` không là `<body>` và nằm trong
   `#publication` hoặc ở nơi khác tác giả đã tự đặt.

## Compare

Đối chiếu theo ID vùng: hiện diện, cha–con, thứ tự, CTA, responsive, theme, trạng thái. Ma trận:
320 / 390 / desktop (≥ 1024) × sáng / tối × chữ 100% / 200% (ghi riêng) × {pending, uncertain,
conflict, public-r1 + pending-r2, private}. Báo riêng Functional, Geometry, Visual,
Accessibility/Responsive, Interaction. Ảnh phải được mở và đọc; ảnh tự chụp không thành mốc.

## Kết quả đối chiếu

Đối chiếu bản triển khai (`develop@23fffd8` + lát này) với spec, theo vùng. Bằng chứng chạy và ảnh:
[publication-author-web](author-web.md#bằng-chứng).

| Vùng / điểm | Kết quả |
| --- | --- |
| `#publication`, thứ tự DOM, một cột ở mọi viewport | Khớp |
| `#publication-status` chỉ dữ kiện máy chủ; r1 công khai + r2 chờ nói r1 vẫn được đọc | Khớp |
| `#audience-choice`: chọn không gửi request; dòng “Máy chủ đang áp dụng” tách khỏi lựa chọn | Khớp |
| `#publication-actions`: một hành động chính theo bảng Hierarchy | Khớp |
| `#publication-recovery`: nằm sau tóm tắt, trước lựa chọn | Khớp; nút phục hồi là dạng Text trong khung `.vk-editor-recovery` (đổi sau vòng 1: dạng Filled tràn 19 px ở 320 px/200%) |
| `#review-detail`: liên kết `#editor-review-status` (id giữ nguyên cho phase cũ) | Khớp; dùng `LinkVariant::Standalone` để đủ mục tiêu chạm |
| Vùng nằm trong khung `.vk-editor`, ngoài `<form>` | **Lệch có chủ ý:** nằm *trong* `<form>` (cuối khung) với mọi nút `type=button`; Ctrl/Cmd+S vẫn dùng được khi focus ở vùng |
| Thêm so với spec | `#publication-live` (một vùng `role=status` cho tiến trình/kết quả), nút làm mới biểu tượng ở tiêu đề, dòng giải thích cạnh nút (riêng tư / gửi), dòng lý do khi nút bị khóa vì lệnh chưa rõ |
| IME | Nhấn khi đang tổ hợp không bắt đầu gì (thêm `is_composing` truyền từ editor); kiểm bằng IME mô phỏng |
| Invariants 1–5 | PASS ở 12 ô × 5 trạng thái, trừ ghi chú còn mở F-7 (nhãn “Kiểm tra lại” xuống ba dòng ở 320 px/200%) |
| Reduced motion, screen reader, bàn phím-only toàn luồng, cảm ứng thật | **NOT_RUN** |
