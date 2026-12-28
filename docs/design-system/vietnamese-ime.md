# Bộ gõ tiếng Việt trên CMP · spike #1056

Kết quả Desktop ngày 12/12/2026 (UTC+07), base `develop@a7664d2445ded9ab0ef443524d801c6497c14b62`. Thuộc
[EPIC #1052](https://github.com/loveoverflowcom/vink/issues/1052) · PR 03. Phạm vi là
`VinkTextArea` của `:ui`, recipe `composition.interaction/ime` trong `:diagnostics` và hai host
chẩn đoán. Phép đo không bao gồm Editor native, lưu nháp hay tài khoản. Chính sách nháp thuộc luồng Bàn viết.
Yêu cầu nguồn: [WR-02](../domains/writing/README.md#wr-02). Hợp đồng field:
[interaction foundation](interaction-foundation.md).

## Hai lớp bằng chứng

| Lớp | Đi qua | Không đi qua |
| --- | --- | --- |
| Replay dưới bàn phím | Request nhập liệu thật của `VinkTextArea`: Desktop/iOS dùng chung `PlatformTextInputMethodRequest` (skiko), Android dùng `InputConnection` của view đang focus. Lệnh gửi theo lô như bộ gõ: `setComposingText`, `commitText`, `deleteSurroundingText`, `finishComposingText`, `setComposingRegion`, `setSelection` | Bàn phím thật, adapter UIKit/AWT phía trên request, `InputMethodManager`. Không phân biệt được Telex với VNI vì field chỉ thấy khung chữ |
| Bàn phím thật | Người gõ trên thiết bị, đọc dòng đo `ime-probe` và nhật ký `ime-log` của recipe | Chưa chạy ở lát này (bảng AC-01) |

Telex và VNI khác phím nhưng cho cùng khung chữ, ví dụ `tieengs` / `tie6ng1` →
`t, ti, tie, tiê, tiên, tiêng, tiếng`. Năm từ mẫu ở
[ImeReplay.kt](../../packages/ui-system/cmp/diagnostics/src/commonMain/kotlin/vink/ui/preview/ImeReplay.kt)
đi qua hai kiểu gửi: **vùng soạn** (mỗi phím thay vùng composition, dấu cách chốt từ) và **xóa rồi
chốt** (không vùng soạn, mỗi phím xóa khung trước rồi commit khung mới).

## Recipe `composition.interaction/ime`

```text
InteractionSpecimen/ime
  Ghi chú — Mẫu gõ tiếng Việt · không lưu hoặc gửi dữ liệu
  TextArea #ime-area — Khổ thơ thử bộ gõ [Mẫu], 6 dòng, 2 khổ, “hương” ở khổ 2 dạng NFD
  Dòng đo #ime-probe — Độ dài · chọn a–b · đang soạn c–d «…» | không soạn · NFC | có dấu tổ hợp
  Nhật ký #ime-log — 4 thay đổi gần nhất: soạn «…» | chốt vùng soạn | chốt, chữ đổi | sửa chữ | chọn
  Nút Tonal #ime-overlay → Dialog “Bảng chen ngang [Mẫu]” [Đóng, quay lại vùng gõ] → focus về #ime-area
```

Caller giữ `TextFieldValue` bằng `rememberSaveable(TextFieldValue.Saver)`, không chuẩn hóa hay cắt
chữ. Catalog 0.13.0 thêm kịch bản; Leptos vẫn `unsupported` cho entry native này.

```sh
# Replay Desktop (JVM) cùng các test CMP khác; trace JSON Lines ở apps/vink-preview/cmp/build/captures/ime-replay
cargo xtask ui-preview cmp verify
# Host native, gõ tay theo bảng AC-01
VINK_UI_ENTRY=composition.interaction VINK_UI_SCENARIO=ime cargo xtask ui-preview android run
VINK_UI_ENTRY=composition.interaction VINK_UI_SCENARIO=ime VINK_UI_IOS_DEVICE=<UDID> cargo xtask ui-preview ios run
```

Gõ tay: mở recipe, chạm cuối dòng 1, gõ Telex rồi VNI từng từ “tiếng Việt đường khổ thơ”. Khi gõ,
dòng đo phải hiện `đang soạn …` (bộ gõ có vùng soạn) hoặc chỉ `sửa chữ` (bộ gõ xóa rồi chốt).
Ghi lại dòng đo và nhật ký cho từng ca AC-02, kèm ảnh nếu lệch.

## AC-01 · Ma trận thiết bị, bàn phím, chế độ gõ

| Nền | Thiết bị / OS | Bàn phím | Telex | VNI | Điều kiện làm lại |
| --- | --- | --- | --- | --- | --- |
| Desktop JVM (skiko) | Linux, JDK 21, Compose 1.13.0 offscreen | Replay | PASS | PASS | — |
| Android | Pixel 7 AVD · Android 17 (API 37.1) | Replay `ImeReplayTest` | Khung chung | Khung chung | PASS 2/2 qua `InputConnection` · `cargo xtask ui-preview android verify` |
| Android | Pixel 7 AVD · Android 17 | Gboard 18.6.5 | PASS trong trình viết | UNSUPPORTED | Bản này không ghép VNI, kể cả ở ô tìm của Cài đặt Android; cần bản hoặc chế độ có VNI |
| Android | — | Laban Key | NOT_RUN | NOT_RUN | Cài từ Play Store, đặt làm bàn phím mặc định |
| Android | Galaxy Tab SM-X133 · Android 16, One UI 8 (máy thật) | Samsung Keyboard 5.9.20 | PASS trong trình viết | NOT_RUN | Đổi kiểu gõ sang VNI trong cài đặt bàn phím Samsung |
| iOS | Simulator iPhone SE · iOS 26.5 | Bàn phím tiếng Việt hệ thống | PASS trong trình viết | PASS trong trình viết | Thêm Vietnamese Telex và VNI trong Settings › General › Keyboard rồi chạy `cargo xtask ui-preview ios verify`; thiếu bàn phím thì ca tự bỏ qua |
| iOS | — | Replay Kotlin/Native | UNSUPPORTED ở lát này | UNSUPPORTED | Chưa có `iosTest` dùng `runComposeUiTest`; Desktop đã đi qua cùng request skiko |

Ghi mỗi lượt gõ tay: tên máy, phiên bản OS, tên và phiên bản bàn phím, chế độ, SHA, ca, dòng đo
mong đợi/thực nhận.

Trên Android, [ImeReplayTest](../../packages/ui-system/cmp/androidDiagnostic/src/androidTest/kotlin/vink/ui/diagnostic/ImeReplayTest.kt)
đặt `FLAG_ALT_FOCUSABLE_IM` cho riêng cửa sổ kiểm thử trước khi ô nhận focus. Nếu bàn phím hệ thống
cũng kết nối, Android có thể gửi `finishComposingText()` giữa hai phím mô phỏng. Khi đó khung
sau nối vào chữ vừa chốt, ví dụ `t` rồi `ti` thành `tti`. Khi gõ tay, mở host như trên để dùng
bàn phím hệ thống bình thường.

### Bàn phím thật trong trình viết (#1348)

Các dòng “PASS trong trình viết” gõ từng phím của bàn phím thật trong mẫu `screen.editor`, không phải recipe
`ime`: gõ dở một từ, Lưu, mở và đóng Tùy chọn, gõ tiếp, bấm Đậm, thêm tiêu đề, đổi sáng/tối giữa từ
(Android), rời rồi ở lại viết. Chữ không mất hoặc đổi ở bước nào. Trên iOS kịch bản nằm trong
[DiagnosticTests](../../packages/ui-system/cmp/iosDiagnostic/Tests/DiagnosticTests.swift); trên Android gõ qua `adb`.

- **iOS không có vùng soạn.** Telex và VNI của hệ thống sửa thẳng văn bản, `composition` luôn là `null`. Gợi ý
  tự sửa còn treo bị chèn khi bấm nút, ví dụ `tiê` thành `tiêu`, nên trình viết tắt tự sửa như Web.
- **iOS đặt con trỏ theo chữ đang vẽ.** Nếu `VisualTransformation` bỏ bớt ký tự, chạm cuối tiêu đề sẽ rơi vào
  giữa từ. Dấu `#` vì vậy được giữ trong chữ và chỉ vẽ ẩn.
- **Con trỏ cuối tiêu đề vẽ thấp một dòng** khi bài đã có thân, trên cả hai nền. Chữ gõ vẫn vào tiêu đề. Gộp dấu
  xuống dòng vào đoạn tiêu đề sửa được chỗ vẽ, nhưng trên iOS chạm cuối tiêu đề lại rơi vào thân bài.
- **Samsung giữ vùng soạn tới dấu cách.** Bấm thanh định dạng, như bấm Lưu, chốt từ đang gõ rồi chèn ký hiệu tại
  con trỏ. Trên Galaxy Tab ở `8e49037f`, gõ dở `Tiếng` rồi bấm Đậm cho `Tiếng****`, gõ tiếp vào giữa hai cặp dấu.

## AC-02 · Composition và commit

Android tại [ad4c588d](https://github.com/loveoverflowcom/vink/commit/ad4c588d750ce72b1fd4ae0e6819b1e7ad9b3f2f)
đạt cả 8 kịch bản trong `VietnameseImeCases` về chữ, con trỏ và trạng thái kết thúc vùng soạn.
Ca đổi giao diện kiểm từng khung `t → th → tho → thơ` sau hai dấu xuống dòng. Vùng soạn `87–90`
còn nguyên sau khi đổi sáng/tối. Sau khi tạo lại Activity, ô giữ nguyên văn bản và vị trí con trỏ 90.
Vùng soạn đã kết thúc.

Bảng dưới ghi riêng kết quả Desktop qua request skiko.
Mọi ca có caller giữ nguyên `TextFieldValue` đều không mất chữ; mỗi bước, caller, semantics của
field và giá trị request trả cho IME trùng nhau, và không có lần khởi động lại phiên nhập.

| Ca | Lệnh IME (rút gọn) | Mong đợi | Desktop |
| --- | --- | --- | --- |
| Gõ từng phím, vùng soạn | `setComposingText` mỗi khung, `commitText("tiếng ")` | `tiếng Việt đường `, con trỏ 17, mỗi phím một lần cập nhật composition rồi một commit | PASS |
| Gõ từng phím, xóa rồi chốt | `deleteSurroundingText(n,0)` + `commitText(khung)` | Cùng chữ, không có composition | PASS |
| 5 từ × 2 kiểu × NFC/NFD | Khung đã chuẩn hóa NFC hoặc NFD | Giữ nguyên dạng nhận được; NFD không bị gộp | PASS 20/20 |
| Thêm dấu giữa từ | Con trỏ trong `Viêt`: `setComposingRegion(6,10)`, `setComposingText("Việt")`, `finish` | `Tiếng Việt`, con trỏ 10 | PASS |
| Sửa dấu từ đã chốt | `setComposingRegion(0,5)`, `setComposingText("Tiếng")` trên `Tiềng` | `Tiếng Việt` | PASS |
| Bộ gõ dời con trỏ | `setSelection(4,4)` rồi gõ `mới` | `khổ mới thơ`, con trỏ 8 | PASS |
| Dán NFC rồi NFD | `commitText` hai dòng | Hai dòng giữ đúng dạng, con trỏ 47 | PASS |
| Xuống dòng, cách khổ | `finish`, `commitText("\n\n")`, gõ tiếp | `khổ\n\nthơ\n` | PASS |
| Sáu nút định dạng của `screen.editor` | Bấm từng nút khi đang soạn `mưa` giữa bài rồi gõ `to` | Chốt `mưa`, chèn đúng một lần, giữ phần sau con trỏ. Chữ tiếp theo vào giữa cặp dấu hoặc sau tiền tố | PASS |
| “Thêm” ở dải “Cần tiêu đề để gửi” | Gõ tiếp `mưa` trong thân bài rồi bấm khi còn vùng soạn | Giữ `Đêm mưa`, tạo hoặc dùng lại dòng `# `, con trỏ 2, gõ `Gió` thành `# Gió`. Chỉ mở bảng gửi khi đã có tên | PASS |
| Enter giữa composition | Phím Enter khi đang soạn `tiên` | Field chốt `tiên` trước rồi mới xuống dòng | PASS |
| Đóng bàn phím giữa từ, mở lại | `finish` ở `tiê`, rồi `setComposingRegion(0,3)` và gõ tiếp | `tiếng` | PASS |
| Overlay lấy focus khi đang soạn | Mở dialog khi `khi` đang soạn, đóng dialog | Field tự chốt `khi` (IME không được hỏi), focus về vùng gõ, phiên nhập mới, gắn lại vùng soạn thành `khiến` | PASS |
| Đổi theme khi đang soạn | Đổi sáng/tối giữa `thơ` | Composition giữ nguyên, không mở phiên mới | PASS |
| Undo/redo phím cứng | Enter, gõ `tiếng Việt ` bằng IME, Ctrl+Z rồi Ctrl+Shift+Z (Cmd trên macOS) | Ghi nhận: undo bỏ toàn bộ chữ IME từ lần phím cuối (`Khổ một\n`), redo trả lại cả hai từ | PASS (đặc tả hiện trạng) |
| Đổi selection khi đang soạn | Chọn vị trí 1 khi `th` đang soạn | Field chốt `th`, báo IME (giá trị request trùng caller) | PASS |
| IME bỏ qua báo đổi selection | Tiếp tục `setComposingText("tho")` | Ghi nhận: chèn tại con trỏ mới → `kthohổ th`. Bàn phím thật phải reset vùng soạn | PASS (đặc tả hiện trạng) |

Đối chứng âm, chứng minh replay bắt được lỗi caller:

| Caller sai | Kết quả |
| --- | --- |
| Dựng lại `TextFieldValue(it.text)` (round-trip String) | Gõ `tiên` thành `tiêntiêtietit`, con trỏ 0 |
| Chuẩn hóa NFC trong `onValueChange` khi bộ gõ gửi NFD | Gõ `tiếng ` thành `tiêtiêntiêngtiếngtiếng ` |

## AC-03 · Kết luận cho Editor

1. **Giữ nguyên `TextFieldValue`.** Editor nhận và trả đúng giá trị field đưa ra, kể cả
   `composition`. Không round-trip qua String, không NFC/trim trong vòng nhập. Hai đối chứng âm cho
   thấy chữ bị lặp ngay. Văn bản nguồn giữ nguyên văn theo
   [VDR-DOCUMENT-SOURCE-FORMAT@r2](../decisions/proposals/content/VDR-DOCUMENT-SOURCE-FORMAT.r2.toml).
2. **Chỉ đọc chữ đã chốt để lưu hay gửi.** Autosave và gửi đọc `value.text` khi
   `composition == null`. Phản hồi lưu đến muộn không được ghi đè giá trị đang soạn.
3. **Mất focus khi mở overlay.** Replay Desktop ghi nhận phần đang soạn trở thành chữ thường
   (ví dụ `khi` chưa xong). Editor cần giữ phần chữ này. Trên Android, `TextFieldValue.Saver`
   khôi phục chữ và selection khi tạo lại Activity. Không suy từ mất focus rằng hệ điều hành đã chốt từ.
4. **Undo của field thô.** Trong phép đo, lệnh IME không tạo mốc undo riêng: Ctrl+Z (Cmd+Z trên macOS) bỏ cả hai từ
   gõ bằng IME và về mốc của phím Enter trước đó. Nếu Bàn viết cần undo theo từ hoặc theo câu,
   Editor phải tự giữ lịch sử.
5. **Đổi selection phụ thuộc bàn phím.** Field chốt và báo IME; nếu bàn phím bỏ qua, chữ chèn sai
   chỗ. Đây là ca ưu tiên khi gõ tay với Gboard, Laban Key, Samsung và iOS.
6. **Theme và host utility không động tới phiên nhập.** Giữ một call site cho vùng gõ.

Giới hạn: replay không mô phỏng bàn phím nào và không thay quan sát thật. Undo chỉ đo bằng phím
cứng trên Desktop. Bộ gõ thật chỉ đo trong [trình viết](#bàn-phím-thật-trong-trình-viết-1348), chưa đo theo recipe.
Các ca `screen.editor` dùng mẫu CMP, không thực hiện lưu hoặc gửi bài thật.

## Phép kiểm

| Lệnh | Kết quả |
| --- | --- |
| `gradlew :preview:desktopTest --tests vink.ui.preview.VietnameseImeReplayTest` | PASS 14/14 |
| `gradlew :diagnostics:desktopTest` (`ImeReplayTest`, `ReplayTest`…) | PASS |
| Android · `vink.ui.diagnostic.ImeReplayTest` qua `InputConnection` | PASS 3/3 trên Pixel 7 AVD Android 15, macOS arm64, JDK 21. Ca “Thêm” dùng dòng `# ` có sẵn và giữ nguyên `Đêm mưa` sau khi gõ tên bài |
| `cargo xtask ui-preview ios verify` | PASS trên simulator iPhone SE, gồm hai ca Telex và VNI (#1348) |

[Xem kết quả lần đầu tại #1074](https://github.com/loveoverflowcom/vink/blob/6787cb9897c4fa5def403435d48c7f63ba08740a/docs/design-system/vietnamese-ime.md)
trước khi [#1412](https://github.com/loveoverflowcom/vink/pull/1412) sửa lỗi dựng APK của #1053.
