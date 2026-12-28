
# Tài khoản và Chỉnh hồ sơ R5

> [Tài khoản theo #1117](personal-library.md) thay bố cục trang chính R5 và chuyển điểm quay lại của A3, A4 về Cài đặt. Luồng Chỉnh hồ sơ, thiết lập địa chỉ và các điều kiện xác nhận phiên bên dưới vẫn áp dụng.

Hướng Quiet Lavender và ảnh 26/11 ở [#589](https://github.com/loveoverflowcom/vink/issues/589).
[HTML R5 v1](https://drive.google.com/file/d/1yQmt7mfxwqgLSgeVV1aw8HPbyUvn0u5e/view)
dùng dữ liệu minh họa. Product dùng token Vink và dữ liệu của phiên hiện hành.

## LayoutSpec

| Vùng | Bố cục và điểm cố định |
| --- | --- |
| A1 Nhận diện | Avatar và bút danh. Đích Thông báo thuộc [thanh điều hướng](../notifications/design.md#2-shell-rail-chuông-thanh-dưới). Dùng [tóm tắt danh tính hai dòng](../../design-system/application-layout.md#tóm-tắt-danh-tính-r5-605) cho bút danh. Giữ các đích xem và chỉnh hồ sơ. |
| A1 Nhận diện (#718) | Chỉnh hồ sơ với icon bút chì đứng ở vị trí cố định. Khi có địa chỉ, kể cả tên gợi ý chưa xác nhận, Xem hồ sơ nằm cạnh Chỉnh hồ sơ và vẫn hiện trong lúc đối soát. Khe Xem hồ sơ giữ chỗ khi đọc lần đầu, không có chỉ báo chờ. Khi chưa có địa chỉ, chỉ hiện Chỉnh hồ sơ. Lỗi đọc địa chỉ có Thử lại dưới hàng liên kết. |
| A2 Cài đặt | Cột thành viên dùng giới hạn chiều rộng `--vk-measure`. Tiêu đề Cài đặt, icon 24 px của các hàng và icon Giao diện dùng chung một trục. Thứ tự: Quyền riêng tư, **Quản lý tài khoản**, [Giao diện](../../design-system/appearance-preferences.md#giao-diện-thành-viên-413-576), Thông báo, [Về Vink](legal-pages-design.md) khi trang chính sách được mở, Đăng xuất. Quyền riêng tư dùng khiên dấu tích nét viền ([#805](https://github.com/loveoverflowcom/vink/issues/805)) và mở màn A4 Quyền riêng tư từ đầu trang. Quản lý tài khoản (#718) là link toàn hàng có icon người và chevron. Giao diện và nhóm thao tác phiên có đường phân cách hết cột. Đăng xuất là nút chữ toàn hàng ở cuối. Trang Tài khoản không có hàng Email hay Xóa tài khoản. |
| A3 Quản lý tài khoản (#718) | `/settings/account`. BackLink về Cài đặt trả focus về hàng Quản lý tài khoản. Back và H1 hiện từ đầu vùng nội dung, kể cả lúc kiểm tra phiên. Cột `--vk-measure`. Icon Back, H1 và các nhóm cùng một trục trái; vùng chạm 48 px của Back lấn ra ngoài trục. H1 serif cỡ headline, dưới là dòng phụ màu dịu “Quản lý thông tin đăng nhập và dữ liệu cá nhân”. Tiêu đề nhóm là H2 sans cỡ label, màu dịu. Mỗi nhóm là danh sách phân đoạn không viền: mỗi hàng là một mặt `surface-container-low` cao tối thiểu 56 px, các hàng cách nhau khe 2 px, nhóm bo góc ngoài `radius-lg`. Nhóm **Đăng nhập và bảo mật** gồm Email đăng nhập, Phương thức đăng nhập, Thiết bị và phiên đăng nhập và Xác thực hai bước. Email là địa chỉ đã xác minh của phiên, chỉ đọc: nhãn nhỏ màu dịu, địa chỉ sáng hơn trên một dòng riêng, cuối hàng là nhãn nền tonal “Đã xác minh” kèm dấu tích (không dùng icon khiên trùng với Xác thực hai bước). Khi hẹp hoặc chữ lớn, nhãn này xuống dưới địa chỉ. Khi tải chậm, chỉ hàng Email có chỉ báo UIS-03, và khi lỗi có Thử lại ngay trong hàng. Nhóm **Dữ liệu tài khoản** gồm Tải dữ liệu của bạn và [Xóa tài khoản](account-deletion-design.md). Bốn chức năng chưa có là hàng tĩnh màu dịu với nhãn nền tonal “Sắp ra mắt”: không focus, không chevron, không request và không giả trạng thái. Xóa tài khoản là link thật duy nhất, nằm trong khối riêng nền pha màu lỗi, không viền, chữ và icon thùng rác màu lỗi, có dòng phụ “Xóa vĩnh viễn tài khoản và dữ liệu liên quan”. Khách và tài khoản bị đình chỉ chỉ thấy lời nhắc đăng nhập và Hỗ trợ quản lý tài khoản. |
| A4 Quyền riêng tư (#858) | `/settings/privacy`. Cùng cột với Chỉnh hồ sơ, từ trên xuống gồm BackLink Cài đặt, H1 Quyền riêng tư và vùng thiết lập. BackLink trả focus về hàng Quyền riêng tư. Vùng thiết lập dùng cùng radio, xác nhận, phiên bản và quy tắc lưu của R3 cho Giới thiệu, Người theo dõi bạn và Bạn đang theo dõi, kèm ghi chú ảnh đại diện khi có. Trên màn hẹp, các ô xuống dưới nhãn theo R3. Header hiện trong lúc đọc, chỉ vùng thiết lập chờ dữ liệu của phiên. Lỗi đọc có Thử lại tại chỗ. |
| R1 Đầu trang (#778) | Back về Tài khoản ở dòng trên, H1 Chỉnh hồ sơ ở dòng riêng, cùng kiểu chữ Title với Tài khoản. Pill có chữ trên desktop, tròn 48 CSS px trên mobile. Link về entry của Tài khoản có sẵn khi mở trang trực tiếp. Trang dùng cùng cột với Tài khoản: căn trái theo vùng nội dung, rộng tối đa `--vk-measure`. |
| R2 Nội dung (#778, delta #478) | Hai phần **Hồ sơ → Quyền riêng tư**, tách bằng khoảng trống thay cho đường kẻ. Vùng ảnh đại diện preset ([#762](https://github.com/loveoverflowcom/vink/issues/762)) là điểm nhấn, rồi Bút danh, Giới thiệu và hàng [Liên kết](../social-graph/author-address-design.md). Bút danh và Giới thiệu dùng TextField và TextArea biến thể Underline: nhãn chỉ là “Bút danh”, “Giới thiệu”, không hiện “(bắt buộc)” hay dòng trợ giúp. “Luôn công khai, có thể trùng tên. Nhấn Enter để lưu, Esc để hủy.” và “Nhấn Ctrl + Enter để lưu, Esc để hủy.” là mô tả gắn qua `aria-describedby`; `required` native mang trạng thái bắt buộc. Giới thiệu có placeholder “Viết đôi lời về bạn…”, tăng chiều cao theo nội dung, không có tay kéo và không cuộn bên trong ô. Trạng thái lưu và lỗi của từng ô hiện ngay dưới ô. Hàng Liên kết không có nền: tiêu đề cùng cỡ với nhãn hai ô trên, bên dưới là @handle dạng link mở tab mới và nút bút **Đổi liên kết**. Khi hết lượt, nút bút nhường chỗ cho dòng “Đã hết lượt đổi.” |
| R3 Quyền riêng tư (#778, delta #478) | Danh sách cài đặt theo nhóm, không viền. Nhóm Quyền riêng tư (`#quyen-rieng-tu`) gồm ba nhóm có nhãn ngắn: **Hồ sơ** (hàng tĩnh Ảnh đại diện · “Luôn công khai” khi có bộ chọn preset [#762](https://github.com/loveoverflowcom/vink/issues/762), rồi Giới thiệu), **Người theo dõi bạn** (Danh sách, Số lượng) và **Bạn đang theo dõi** (Số lượng và danh sách, [#714](https://github.com/loveoverflowcom/vink/issues/714)). Các hàng của một nhóm là khối nền `surface-container-low` cách nhau 2 px, góc ngoài `lg`. Hàng chỉ hiện tên quyền; mô tả phạm vi là mô tả của radiogroup qua `aria-describedby`. Mỗi quyền có hai radio chia đều chiều rộng, nền `surface-container-high`. Ô đã lưu dùng `primary-container` với dấu tích trước chữ. Hàng có vùng nội dung từ 31rem đặt tên ở trái và cụm 18rem ở phải, căn giữa theo chiều dọc. Hẹp hơn thì cụm chiếm cả dòng dưới tên, xếp dọc khi không đủ chỗ. Khoảng cách giữa các nhóm 24px. Hàng tĩnh không focus. |
| R4 Xác nhận từng trường (#609, #724, delta 25/12/2026) | Bút danh và Giới thiệu chỉ lưu khi người dùng xác nhận: bấm ✓, nhấn Enter ở Bút danh hoặc Ctrl/Cmd+Enter ở Giới thiệu. Rời ô không gửi gì. ✕ hoặc Escape trả về bản đã lưu. Bố cục và trạng thái ở [Nút xác nhận](#nút-xác-nhận-từng-trường). |

Bố cục R1–R3 theo phương án A của [#778](https://github.com/loveoverflowcom/vink/issues/778),
chủ sản phẩm chọn ngày 02/12/2026; thiết kế tương tác ở
[Claude design](https://claude.ai/artifact/9fVTqNqcqU6JLvMzcYTWaS) (riêng tư, chủ sở hữu chia sẻ khi cần).
Thiết kế ghi cột 600 px căn giữa; Product dùng `--vk-measure` (42rem) căn trái như Tài khoản.
Ngày 06/12/2026 chủ sản phẩm yêu cầu giảm chữ, đồng nhất TextField và gom nhóm cài đặt
([#478](https://github.com/loveoverflowcom/vink/issues/478)): khối hàng nền tonal thay đường kẻ
và nhóm không nền của bản 02/12. Segmented vẫn hiện cả hai lựa chọn ngay tại hàng, không thêm bước
mở hàng, để giữ hợp đồng bàn phím và xác nhận của R3. Trạng thái lưu của cả hai ô nằm ngay dưới ô.
Concept có thanh “Hủy / Lưu thay đổi” và bốn hàng quyền Kết nối; A không dùng hai điểm này vì
mâu thuẫn R4 và #714. Nút xác nhận ngày 25/12/2026 thuộc riêng từng ô, trang vẫn không có thanh lưu chung.

R2–R3 mô tả Web trước Avatar System. Khi triển khai [#762](https://github.com/loveoverflowcom/vink/issues/762),
dùng [delta preset](../social-graph/social-profile-design.md#edit-profile) cho vùng ảnh,
Lưu ảnh và hàng quyền avatar. R4 tiếp tục điều khiển các trường còn lại.

Back là link nội bộ với focus return của Product. Nháp được khôi phục trong cùng phiên.
Dialog Handle giữ focus, quota và cảnh báo tại quyết định. Segmented dùng radio native: Tab vào
lựa chọn đã lưu. Phím mũi tên hoặc chạm chọn Chỉ mình tôi để lưu ngay. Công khai mở Dialog
nêu đúng phạm vi, tối đa 25rem. Nút Hủy nền tonal nhẹ bo tròn đứng trước Công khai nền đặc.
Hủy, Escape hoặc bấm ngoài trả focus về lựa chọn đã lưu. Dấu tích chỉ đổi khi có kết quả từ App.
Mỗi lựa chọn cao tối thiểu 44 CSS px. TextField/TextArea giữ native control,
label, lỗi và IME. Từ [R1-PR2 (#921)](../../../packages/ui-system/shared/components.md#adoption-product-web-r1-pr2--921),
Bút danh, Giới thiệu và địa chỉ tác giả dùng nền trong suốt và nhãn cố định phía trên.
Vạch đáy 1 px tăng lên 2 px khi focus. Lỗi giữ vạch màu lỗi và dòng lỗi có icon.
Forced colors dùng outline `Highlight` khi focus. AuthTonal giữ công thức riêng.
Giới thiệu tăng chiều cao theo nội dung
và bỏ tay kéo khi hỗ trợ `field-sizing`.
Desktop/mobile dùng 100% và 125% từ Giao diện. 200% dùng root-font stress riêng.

[#602](https://github.com/loveoverflowcom/vink/issues/602) cập nhật cách trình bày của A2 theo
[concept R1](https://drive.google.com/file/d/1wRQ9W1kNWNrRi6fdqioGqxsl-BKqLrgT/view).
Hàng link có lớp hover, pressed và vòng focus. Dữ liệu, quyền mở vùng, đích và focus khi quay về
tiếp tục theo phiên và điều hướng R5.

## Điều hướng A2–A4 (#858)

Khi kích hoạt hàng A2, tại đích không có fragment, router đưa vùng cuộn tài liệu về đầu khi
commit. Focus chuyển tới H1 mà không cuộn thêm. BackLink mang fragment của hàng xuất phát.
Browser Back/Forward tiếp tục khôi phục vị trí của entry, và focus return chỉ đợi hàng hoặc
tiêu đề tương ứng khi người dùng chưa đổi focus hoặc bắt đầu thao tác khác.
`/me/edit#quyen-rieng-tu` mở Chỉnh hồ sơ và đưa cuộn lẫn focus đến đúng nhóm R3 khi
nhóm xuất hiện. Khi đi theo lịch sử, focus đợi nhóm xuất hiện và giữ vị trí cuộn do trình duyệt
khôi phục. Điều hướng hoặc thao tác mới hủy lần chờ đó. Màn A4 dùng cùng bộ
điều khiển hồ sơ theo phiên với R3 và thực hiện phép đọc riêng khi vào màn.

Tài khoản và Chỉnh hồ sơ dùng chung lượt đọc và dữ liệu đã xác nhận trong lần điều hướng giữa
hai màn của cùng phiên. Khi quay về Tài khoản, Chỉnh hồ sơ sẵn sàng ngay khi phiên cho phép.
Khi rời cả hai màn hoặc thay phạm vi phiên, lượt đọc chung đang chờ bị hủy. Việc đồng bộ lại
khi nhận tín hiệu thay đổi hồ sơ, khôi phục tài liệu từ lịch sử hoặc đến hạn đọc lại giữ biểu mẫu
và địa chỉ đã xác nhận. Chủ sở hữu Handle tiếp tục đọc riêng phiên bản và lượt đổi cần cho lệnh.

Hàng A2 phản hồi bằng trạng thái pressed của link. Nội dung A3 và nhóm quyền A4 xuất hiện với
hiệu ứng opacity nhẹ dùng token thời lượng ngắn. Shell và header giữ nguyên vị trí trong lúc
chờ. Giảm chuyển động bỏ hiệu ứng opacity. Chỉ báo chờ dùng [UIS-03](../../../packages/ui-system/shared/states.md)
và nhường ngay cho kết quả thật. Khi rời màn hoặc không còn phạm vi phiên tương ứng, phép đọc
thuộc màn bị hủy và trạng thái của màn cũ được bỏ.

## Lựa chọn và bàn giao

- CHOICE-01 dùng `RadioVariant::Segmented` với legend, radio native và mô tả phạm vi.
- CHOICE-02 đặt `PrivacySelect` trong form có phiên bản. `PolicyField` mở hộp thoại khi
  công khai và giữ phiên bản lúc chọn. App kiểm tra quyền và phiên bản lúc ghi.
- CHOICE-03 dùng `vink_ui::BackLink` trên `Link`. Caller truyền `href` nội bộ, `label` của đích,
  và thuộc tính `id` hoặc `data-profile-return` khi cần. Guard/router thuộc host.
- `TextField variant=Underline mode=… described_by=…` và
  `TextArea variant=Underline grow=true mode=… described_by=…` dùng cùng recipe và input native.
  Cả hai nhận `actions` cho cặp ✓ ✕.
  `described_by` nối mô tả của host trước trợ giúp và lỗi. Trạng thái disabled/read-only và giá
  trị theo phiên đến từ form.

## Caller Web

| Vùng | Owner |
| --- | --- |
| Tài khoản, Quản lý tài khoản, Quyền riêng tư, Chỉnh hồ sơ, Handle inline | [AccountHub và AccountManagementPage](../../../apps/vink-web/src/account.rs) trong [các trang của Tài khoản và Cài đặt](../../../apps/vink-web/src/pages/me.rs), [các màn hồ sơ riêng](../../../apps/vink-web/src/pages/profile.rs), [form](../../../apps/vink-web/src/pages/profile/browser.rs) và [handle](../../../apps/vink-web/src/pages/profile/browser/handle.rs) nhận delta R5 và bố cục A #778. |
| Hồ sơ công khai, người theo dõi, đang theo dõi | [follow.rs](../../../apps/vink-web/src/pages/follow.rs) sở hữu đường dẫn, focus và saved position. BackLink dẫn tới hồ sơ chuẩn và dùng nhãn **Hồ sơ** theo [#605](https://github.com/loveoverflowcom/vink/issues/605). [Guard quyền riêng tư](../social-graph/relationship-list-design.md#quyền-riêng-tư-và-phục-hồi-610) luôn hiện **Về hồ sơ** cùng icon trên mọi cỡ màn hình. |
| Bàn viết, Reader, Thông báo, Khám phá | Back có guard, overlay, history hoặc khôi phục vị trí theo từng hành trình. |
| Auth, editor format, Desk, discovery filters | Các control dùng variant hiện hành. Giao diện giữ RadioGroup chuẩn, theme/text/rail và storage scope theo thành viên. |
| Microcopy | [PR #586](https://github.com/loveoverflowcom/vink/pull/586) là draft khi bắt đầu. Copy Bút danh, Giới thiệu, Thiết lập và Lưu trong các vùng R5 tương thích với PR đó. Auth và Following theo PR #586. |

## Nút xác nhận từng trường

Chủ sản phẩm chốt ngày 25/12/2026 theo [bản bấm thử](https://claude.ai/artifact/Dq9cWmBDGgc8iNtUPD1B9r)
(riêng tư, chủ sở hữu chia sẻ khi cần). Phần này thay quy tắc chốt khi rời ô của #609 và #724.

```text
#profile-fields
  Bút danh   [ chữ đang nhập                     (✓)(✕) ]   nút ở giữa hàng, sát phải
             trạng thái hoặc lỗi
  Giới thiệu [ chữ đang nhập, tăng theo nội dung        ]
             [                                   (✓)(✕) ]   nút ở hàng cuối, trên vạch đáy
             trạng thái hoặc lỗi
```

| Trạng thái | Nút | Dòng dưới ô |
| --- | --- | --- |
| Chữ đúng bằng bản đã lưu | Không có | Trống |
| Chữ khác bản đã lưu, đang ở trong ô | ✓ ✕ | Trống |
| Chữ khác bản đã lưu, đã rời ô | ✓ ✕ | “Chưa lưu.” |
| Đang ghi đúng chữ trên màn hình | ✓ thành chỉ báo chờ | “Chờ lưu…”, “Đang lưu…” |
| Lưu xong | Không có | “Đã lưu.” trong ba giây |
| Lần ghi hỏng hoặc chưa rõ kết quả | ✓ thử lại, ✕ | “Chưa lưu được.” hoặc “Chưa xác nhận được lần lưu.”, kèm “Bấm dấu tích để thử lại.” |
| Chưa đọc lại được sau khi mất phản hồi | Chỉ ✓ | “Chưa xác nhận được lần lưu. Bấm dấu tích để kiểm tra.” |
| Chưa đọc lại được sau khi App báo phiên bản cũ | Chỉ ✓ | “Chưa tải được hồ sơ mới nhất. Bấm dấu tích để thử lại.” |
| Chữ không hợp lệ khi bấm ✓ | ✓ ✕ | Lỗi của ô, focus về ô |

- Chỗ của hai nút và một dòng trạng thái luôn được giữ, nên ô bên dưới không xê dịch khi chúng hiện ra.
- ✕ vắng mặt khi kết quả của chính chữ đó còn chưa rõ, vì App có thể đã ghi. Gõ tiếp thì ✕ hiện lại.
- Mỗi nút có vùng chạm 48 px, phần tô 36 px. ✓ dùng màu hành động chính, ✕ dùng nền trung tính.
- Tab đi từ ô tới ✓ rồi ✕. Bấm bằng con trỏ giữ focus tại chỗ. Bấm bằng bàn phím trả focus về ô.
- Tên tiếp cận là “Lưu bút danh”, “Hủy thay đổi bút danh”, và “Thử lại: Bút danh” khi cần thử lại.
- Nếu lần đọc lại cũng thất bại, ✓ có tên “Kiểm tra lần lưu: Bút danh” hoặc “Kiểm tra lần lưu: Giới thiệu”. Với cùng nội dung, lần bấm này chỉ đọc lại. Khi đã đọc được, bấm ✓ lần nữa mới gửi lại.
- Gõ tiếp khi lần xác nhận trước còn chờ lưu thì lần đó vẫn được gửi. Chữ mới có ✓ ✕ riêng và ✕ trả về chữ đã xác nhận.
- Chữ mới không hợp lệ trong lúc lần lưu trước còn cần kiểm tra thì lỗi của ô và dòng hướng dẫn cùng hiện.
- Giữ phím Enter hoặc Ctrl/Cmd+Enter chỉ xác nhận một lần, nên không tự thử lại sau khi mất phản hồi.
- Vùng thông báo cho trình đọc màn hình gọi riêng “Giới thiệu” và “Quyền xem Giới thiệu”. Nút thử lại của từng mục cũng dùng hai tên này.
- Enter khi bộ gõ đang ghép chữ không lưu. Nếu bấm ✓ trước khi bộ gõ chốt chữ, ô giữ focus để người dùng chốt chữ rồi xác nhận lại.
- Rời trang khi còn chữ chưa lưu vẫn hỏi như trước.

## Chỉnh từng trường (#609, #724)

[#724](https://github.com/loveoverflowcom/vink/issues/724) thay phần chọn phiên bản của #292/#336
và #609 (PR #662). Bút danh và Giới thiệu lưu theo lần xác nhận hợp lệ sau cùng của từng ô. Bản lưu
ở hai ô khác nhau được giữ đồng thời. Sau khi App từ chối vì phiên bản cũ, Web đọc hồ sơ hiện hành
và thử lại tối đa một lần cho ý định nội dung đã chốt. Mất phản hồi thì giữ chữ và để ✓ kiểm tra hoặc thử lại theo bảng trên.
“Đã lưu” chỉ xuất hiện khi nhận phản hồi ghi của lần lưu hiện tại.

Quyền riêng tư chỉ hỏi lại khi công khai. Hủy hoặc Escape trả focus về lựa chọn.
Nếu phiên bản đã cũ thì đọc quyền hiện tại và yêu cầu chọn lại. Khi rời trang, người dùng có thể
giữ nháp trong cùng phiên. API Handle và quy tắc SOC-OPEN-01 tiếp tục do owner hiện hành quản lý.
