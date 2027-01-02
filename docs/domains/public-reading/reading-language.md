# Ngôn ngữ giao diện đọc · thử nghiệm Web và CMP

[Định hướng V3 ngày 17/12/2026](https://github.com/loveoverflowcom/vink/issues/1159) ·
[Quy tắc #1160](https://github.com/loveoverflowcom/vink/issues/1160) ·
[Bộ chọn Web #1161](https://github.com/loveoverflowcom/vink/issues/1161).
Chủ sản phẩm quyết định phạm vi và duyệt câu chữ hai tiếng. Miền Đọc công khai giữ quy tắc,
khóa và bộ tình huống. Web và CMP chịu trách nhiệm trình bày, lưu và kiểm từng nền tảng.

## Điều kiện áp dụng

- [Đề xuất ngôn ngữ r1](../../decisions/proposals/public-read/VDR-READING-LANGUAGE.r1.toml)
  và [ngoại lệ mục A của URL r2](../../decisions/proposals/platform/VDR-CANONICAL-URLS.r2.toml)
  đều **PENDING**. [URL r1](../../architecture/canonical-urls.md) còn hiệu lực.
  Giữ quyền [UX-01](README.md#ux-01), [ACC-04](../accounts/README.md#acc-04) và
  [định dạng nguồn r2](../../decisions/proposals/content/VDR-DOCUMENT-SOURCE-FORMAT.r2.toml).
- Sản phẩm giữ tiếng Việt. Phải có phê duyệt, cờ bật, đủ khóa vi/en và kiểm câu chữ,
  trợ năng, lỗi trên từng nền tảng trước khi thử với người dùng. Thiếu điều kiện thì
  ẩn bộ chọn, dùng vi, bỏ qua kho kể cả khi đã lưu en. Không xóa lựa chọn.
- Riêng bản kiểm chứng CSR `verify web --scenario standalone` có đủ hai tiếng cho **bộ chọn**,
  điều hướng của hành trình và câu chữ Reader Web ([#1162](https://github.com/loveoverflowcom/vink/issues/1162),
  dùng CHOICE-01 phương án A: enum `CopyKey` và `match` đầy đủ trong `apps/vink-web/src/reading_language.rs`).
  [#1163](https://github.com/loveoverflowcom/vink/issues/1163) phụ trách CMP.
  HTML tĩnh, SSR và hydrate vẫn là vi. Gắn `lang` cho đúng vùng đã dịch và tên từng tiếng.
  Giữ ngôn ngữ tác phẩm, tiêu đề, tên tác giả, đoạn, khổ thơ và văn bản gõ dở.

## Quy tắc dùng chung

Hồ sơ trình duyệt trên cùng origin dùng một khóa `vink.ui.reading-language` trong
`localStorage`. CMP dùng một lựa chọn theo bản cài. Máy dùng chung có thể giữ lựa chọn của
người trước. Đăng nhập, chuyển tài khoản, đăng xuất đều giữ nguyên. Thành viên mới có quyền
chỉnh màu, cỡ chữ và rail riêng. Khách chỉ đổi tiếng ở lối vào công khai.

| Tình huống | Ý định và kết quả | Tác động tới kho |
| --- | --- | --- |
| Mở mới, khóa vắng hoặc lạ | Tự động, theo thiết bị rồi mặc định vi | Chỉ đọc |
| Mở với đúng `vi` hoặc `en` | Chọn tay thắng mọi tín hiệu thiết bị | Không ghi lại |
| Chọn English khi Tự động đã ra English | Chuyển sang chọn tay, máy đổi sang vi vẫn dùng English | Ghi `en` |
| Chọn Tự động | Bỏ ghim, dùng kết quả thiết bị kể cả khi trùng tiếng vừa chọn | Xóa khóa |
| Đọc lỗi | Chưa biết ý định cũ, tạm theo thiết bị rồi vi. Có thể chọn lại rõ ràng | Không tự sửa, mở mới đọc lại |
| Ghi hoặc xóa lỗi | Áp dụng trong phiên, đóng mở hộp vẫn báo lỗi. Thử lại dùng ý định mới nhất | Giữ giá trị bền trước đó đến khi ghi thành công |

Duyệt danh sách **đã sắp** từ `navigator.languages` hoặc hệ điều hành. Bỏ mã rỗng,
sai cấu trúc hoặc ngoài phạm vi. So phần tiếng chính không phân biệt hoa thường, ví dụ
`VI-vn` → vi. Lấy kết quả hỗ trợ đầu tiên rồi mới dùng vi mặc định. Không đưa nguyên
header HTTP `Accept-Language` vào danh sách, không tính trọng số, không dùng IP, URL
hay tài khoản. Đọc lại khi mở tài liệu mới. Không bao giờ ghi kết quả suy ra.
Web ghi đồng bộ theo thứ tự thao tác. CMP cần tuần tự hóa cả ghi và xóa để lần cũ không thắng.

Nếu sau R1 có `preferred_locale`, thứ tự là ghim tài khoản → lựa chọn tay trên máy →
Tự động → vi. Không tự ghi từ khách. Khi lệch, hiển thị theo tài khoản, thông báo một lần
mỗi lần đăng nhập với một nút dùng tiếng của máy. Chỉ bấm nút mới cập nhật tài khoản.
Bỏ qua giữ nguyên hai giá trị.

Không thêm tiền tố đường dẫn, `?lang=`, cookie, `hreflang` hay biến thể SEO.
Liên kết thường, liên kết sâu và URL trở về sau đăng nhập không đổi kho.
Nếu HTML sau này phụ thuộc ngôn ngữ theo yêu cầu, cần `Vary` tương ứng hoặc
`Cache-Control: private`.

## Khóa câu chữ cần duyệt

Tên khóa là hợp đồng đối chiếu cho hai nền tảng, trừ các câu riêng của CMP ghi ở cuối bảng. Dòng Cài đặt nằm trong phần tài khoản
tiếng Việt. Chỉ giá trị và bộ chọn theo tiếng đã chọn. Tên riêng của hai ngôn ngữ giữ nguyên.
Phần trong ngoặc nhọn là dữ liệu chèn dưới dạng văn bản.

| Khóa | Tiếng Việt | English |
| --- | --- | --- |
| picker.trigger (ẩn) | Ngôn ngữ · Language: {tên} | Ngôn ngữ · Language: {tên} |
| picker.settings | Ngôn ngữ đọc | Ngôn ngữ đọc |
| picker.title | Ngôn ngữ | Language |
| picker.close (tên nút) | Đóng | Close |
| picker.auto | Tự động | Automatic |
| picker.vi | Tiếng Việt | Tiếng Việt |
| picker.en | English | English |
| picker.scope (ẩn) | Chỉ áp dụng cho các màn đọc. Lưu trên trình duyệt này. | Reading screens only. Saved in this browser. |
| picker.scopeMobile (ẩn) | Chỉ áp dụng cho các màn đọc. Lưu trên thiết bị này. | Reading screens only. Saved on this device. |
| picker.result (ẩn) | (hiện là {tên}) | (currently {tên}) |
| picker.saved (ẩn) | Đã lưu lựa chọn trên trình duyệt này. | Selection saved in this browser. |
| picker.savedMobile (ẩn) | Đã lưu lựa chọn trên thiết bị này. | Selection saved on this device. |
| picker.readError (ẩn) | Chưa đọc được lựa chọn đã lưu. | Couldn’t read the saved selection. |
| picker.saveError | Chưa lưu được | Couldn’t save |
| action.retry | Thử lại | Retry |
| nav.main (ẩn) | Điều hướng chính | Main navigation |
| nav.skip (ẩn đến khi focus) | Bỏ qua tới nội dung | Skip to content |
| nav.explore | Văn đàn | Circle |
| nav.sketches | Nét | Sketches |
| nav.desk | Bàn viết | Writing Desk |
| nav.profile | Cá nhân | Profile |
| nav.results | Về kết quả tìm kiếm | Back to search results |
| nav.back | Quay lại | Back |
| nav.signIn | Đăng nhập | Sign in |
| reader.slow | Vẫn đang tải… | Still loading… |
| reader.checkLink | Hãy kiểm tra lại đường dẫn. | Check the link and try again. |
| reader.contentError | Chưa thể tải nội dung lúc này. | Couldn’t load this content right now. |
| reader.listError | Chưa thể tải danh sách lúc này. | Couldn’t load this list right now. |
| reader.retryRequiresJs | Cần JavaScript để thử lại. | JavaScript is required to retry. |
| reader.errorTitle | Chưa tải được tác phẩm | Couldn’t load this work. |
| reader.loading | Đang mở tác phẩm… | Opening work… |
| reader.refresh | Làm mới | Refresh |
| reader.refreshing | Đang tải… | Loading… |
| reader.loadError | Tạm thời chưa đọc được nội dung. | Couldn’t load this work. |
| reader.notFound | Không tìm thấy tác phẩm | Work not found |
| reader.cached | Đang đọc bản đã tải trước đó. | Reading a previously loaded version. |
| reader.refreshError | Chưa kiểm tra được bản mới. Bạn vẫn đang đọc bản đã tải trước đó. | Couldn’t check for updates. You’re reading a previously loaded version. |
| reader.updated | Tác phẩm vừa có bản cập nhật. | An update is available. |
| reader.updateHint | Bạn vẫn đang đọc bản đã mở. Xem bản mới sẽ đưa bạn về đầu tác phẩm. | You’re still reading the earlier version. Opening the update takes you to the start. |
| reader.showUpdate | Xem bản mới | Open update |
| reader.hidden.badge | Không hiển thị | Hidden |
| reader.hidden.title | Nội dung đã được ẩn | This work is hidden |
| reader.hidden.detail | Tác phẩm này không còn hiển thị với người đọc. | This work is no longer visible to readers. |
| reader.deleted.badge | Đã xóa | Deleted |
| reader.deleted.title | Tác phẩm đã bị xóa | This work has been deleted |
| reader.deleted.detail | Bạn vẫn có thể đọc các nhận xét còn hiển thị. | You can still read visible comments. |
| reader.withdrawn.badge | Gỡ sau kiểm duyệt | Removed after review |
| reader.withdrawn.title | Bản này đã bị gỡ sau khi kiểm duyệt. | This version was removed after review. |
| reader.withdrawn.detail | Bản công khai của tác phẩm đã được rút sau khi kiểm duyệt. | The public version was withdrawn after review. |

CMP dùng câu riêng, ngắn hơn, cho các khóa sau ([ReadingLanguageCopy](../../../apps/vink-mobile/shared/src/commonMain/kotlin/vink/mobile/shared/ui/reader/ReadingLanguageCopy.kt)). CMP không hiện `reader.updateHint`
và các dòng `badge`, `detail` của trang thay thế.

| Khóa | Tiếng Việt trên CMP | English trên CMP |
| --- | --- | --- |
| reader.refreshError | Chưa làm mới được | Couldn’t refresh |
| reader.updated | Có bản mới | Update available |
| reader.showUpdate (ẩn) | Xem bản mới của tác phẩm | View the new version of this work |
| reader.withdrawn.title | Bản này đã bị gỡ sau kiểm duyệt | This version was removed after review |

Không suy ra thêm quyền xem từ một nhãn. Giữ riêng trang thay thế, không tìm thấy và lỗi tải.
Các màn xác thực, tài khoản, Bàn viết, tìm kiếm, quản trị, thảo luận, kiểm duyệt và thông báo
ngoài các điểm vào trên vẫn dùng tiếng Việt. Không dịch dữ liệu tác giả hay lỗi thô từ máy chủ.

## LayoutSpec Web V3 · L1 D, L2 B, L3 C khi lỗi

[Mốc thiết kế](https://drive.google.com/drive/folders/17gwLnqBiXyjWaVNZISsUCJPSphdIz1F5)
do chủ sản phẩm định hướng, chưa signoff. Đối chiếu shell, AccountHub và SignedInSettings
ở `faa60ac65`. Khách có một lối vào nhìn thấy, thành viên có dòng riêng.

```text
Screen #shell
  Column #navigation (khách từ 760 px) → #language-rail → Đăng nhập
  Region #me (khách dưới 760 px) → #language-mobile → tiêu đề và form
  Region #page-appearance (thành viên) → #language-settings → giá trị và dấu mở
  Overlay #language-dialog
    Row #language-title → tiêu đề và nút đóng
    Column #language-options → radio auto, vi, en
    Row #language-error → lỗi và Thử lại (chỉ khi chưa lưu)
```

Nút tonal cao 40 px, địa cầu 18 px, mã VI/EN 13 px đậm 600 ở cỡ chuẩn. Căn giữa rail
thu gọn. Hộp tối đa 360 px, bo 28 px, nền surface-container-low, tiêu đề Literata 24/600.
Ô cao tối thiểu 52 px, bo 16 px. Nền primary và dấu chọn thể hiện ô đang chọn ở cả hai theme.
Cho phép tăng chiều cao và xuống dòng ở cỡ lớn, cuộn dọc trong hộp khi thấp.

Chạm hoặc Enter mở tại lựa chọn hiện tại. Tab ở trong hộp. Phím mũi tên, Space hoặc chạm
áp dụng ngay, không tự đóng. Phạm vi và nơi lưu nằm trong mô tả, kết quả nằm trong nhãn
Tự động, xác nhận trong vùng trạng thái ẩn. Lỗi tồn tại đến khi lưu được.
Đóng bằng ✕, Escape, Back hoặc chạm nền trả focus về nút mở. Không chồng hộp,
không thêm history, đổi query, fragment hay cuộn trang. Mở trực tiếp cả khi giảm chuyển động.
Giữ nguyên các nút DOM của form, Reader và trình soạn thảo, không thay vùng đang nhập khi IME hoạt động.
Kiểm 1280, 390, 320 px, sáng và tối, chữ 100% và 200%, cả rail thu gọn.

## Kho và ngôn ngữ máy trên CMP

`ReadingLanguageController` nhận kho và danh sách ngôn ngữ từ adapter trong `:shared`
([Android #1164](https://github.com/loveoverflowcom/vink/issues/1164),
[iOS #1165](https://github.com/loveoverflowcom/vink/issues/1165)). Cả hai chỉ ghi `vi` hoặc `en`,
xóa khóa khi chọn Tự động và coi giá trị sai kiểu là đọc lỗi.

| Hệ | Kho riêng `vink.reading_language` | Danh sách ngôn ngữ máy | Hàm nối |
| --- | --- | --- | --- |
| Android | `SharedPreferences`, `commit()` báo lỗi ghi | `Configuration.locales` | `createAndroidReadingLanguageController` |
| iOS | Suite `NSUserDefaults`, `synchronize()` rồi đọc lại để báo lỗi ghi | `NSLocale.preferredLanguages` | `createIosReadingLanguageController` |

Host sản phẩm [#1062](https://github.com/loveoverflowcom/vink/issues/1062) và
[#1063](https://github.com/loveoverflowcom/vink/issues/1063) giữ một controller theo vòng đời màn Đọc,
truyền cờ pilot, gọi `updateDeviceLanguages` khi trở lại hoạt động hoặc đổi cấu hình và `dispose`
khi rời. Mở liên kết không chạm tới controller. Host iOS khai báo `UserDefaults` trong privacy manifest.
TalkBack, VoiceOver và nghiệm thu trên bản cài thuộc hai host này.

## Đối chiếu triển khai

[Bộ tình huống](reading-language-vectors.json) dùng JSON vì Web đã có serde_json và
JVM test có FixtureJson. Đọc cùng tệp UTF-8, không thêm bộ phân tích vào mã sản phẩm CMP.
Mỗi ID có giá trị bền ban đầu (`null` là vắng), danh sách ưu tiên và kết quả
`chế độ/tiếng/nguồn`. `unknown` chỉ lỗi đọc. `off` chỉ bộ chọn bị tắt.
`enabled` và `complete` mặc định đúng trong phạm vi kiểm. Các bước lần lượt chọn,
thử lại hoặc mở mới với danh sách khác. Chỉ `operation` mới cho phép ghi hoặc xóa,
`failed` giữ nguyên kho và yêu cầu báo lỗi. Mở mới đọc từ lần ghi thành công cuối.

Chạy `cargo xtask verify unit web` để phát lại trong Rust, `cargo xtask verify web --scenario standalone`
cho CSR và `cargo xtask verify web --scenario password` cho đối chứng legacy.
Kotlin thực thi ở #1163. `ReadingLanguageStoreScenarios` chạy cùng kịch bản mở lại, ghi liên tiếp
và lỗi xóa trên adapter của hai hệ. Kết quả từng lần chạy thuộc PR.
