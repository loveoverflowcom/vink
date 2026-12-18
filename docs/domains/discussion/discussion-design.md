# Thảo luận hai tầng — LayoutSpec D2T-03

Ngày 03/11/2026; hướng đã được chọn trong issue #45 và handoff. Base `develop`
`14c33c95f6ddc77e2990f37b741841df942ea3c5`. Đây là đặc tả phần triển khai được từ
contract hiện tại, không phải bằng chứng nghiệm thu production.

Người đọc muốn trao đổi sau tác phẩm; tác giả có quyền đổi comments mode từ API.
Thứ tự đọc giữ nguyên hướng đã chọn, bổ sung đúng giới hạn provider:

```text
Screen #reader
  Region #reader-paper — tiêu đề, tác giả, bản công khai
  Region #feedback-region
    Row #feedback-heading — Nhận xét; thứ tự cũ → mới mà API hỗ trợ
    Region #comments-mode — mở/đóng từ settings; author control khi API cấp quyền
    Region #root-composer — input có nhãn; lý do chưa gửi được; receipt riêng
    Region #root-list
      Region #root-card — root hoặc neo trung tính
        Region #root-body — tác giả thật, UTC, visibility, body escaped, own-remove
        Region #reply-group — một mặt tonal; heading Phản hồi một lần
          Region #reply-list — flat chronological replies, không thụt thêm
          Region #reply-item — context → nội dung → action
        Region #reply-pagination — cursor thật, lỗi cục bộ
        Region #reply-composer — một composer/root, target đổi không mất chữ
    Region #root-pagination — cursor thật hoặc điểm kết thúc
    Region #reply-recovery — nhánh ngoài page giữ text/lần gửi chưa rõ; receipt đã nhận có status riêng
```

`ReaderHeader`, `FeedbackComposer`, `FeedbackItem`/`FeedbackThread` và pattern
thảo luận thuộc `packages/ui-system/patterns`; primitive từ `vink-ui`. App adapter giữ
DTO, transport, scope và draft. Không tạo account/avatar/feedback intent từ tên hay
work ID. Provider chưa có feedback intent, root total hay ranking: không dựng số
tổng, selector “Mới nhất/Nổi bật” hoặc intent của tác giả. Sharing trong mẫu độc lập
với comments mode ở cả hai renderer. `FeedbackIntent::Unspecified` không có nhãn riêng (tiêu đề `#feedback-heading` và nhãn textarea đã gọi tên form); các intent có tên giữ nhãn của chúng.

Desktop/tablet giữ cột đọc sau rail. Root/neo, nhóm Phản hồi và composer cùng hai biên;
không thụt replies theo target. Action wrap và input co theo chiều rộng; không
đặt chiều cao chữ cố định. Light/dark cùng cây, dùng semantic tokens hiện có. Không
có overlay mới. PR #57 đã đưa canonical Google manifest/pilot vào base; tích hợp
picker/caret/IME còn là phần chưa triển khai, API typed sticker/reaction chưa có.
Unicode gõ trực tiếp vẫn giữ nguyên. Context trong danh sách dùng
anchor có quyền; context ngoài trang chỉ hiện nhãn API cùng giải thích chưa có
endpoint tra cứu đúng scope, không quét toàn bộ hội thoại hoặc đoán nội dung.

## Nhận xét R3.1 / desktop R1.3 — #134, 10/11/2026

Hướng C đã chọn từ [issue #134](https://github.com/loveoverflowcom/vink/issues/134),
[LayoutSpec R3.1](https://drive.google.com/file/d/1S4xxyEpjtt4r6g9i8G8iJviWR_c_dQ8i/view)
và [desktop R1.3](https://drive.google.com/file/d/1G18GyQHrmYdxplNd9kdsn05hKRjl5AW8/view).
Phần này ghi geometry lịch sử R3.1. [#616](#ngữ-cảnh-và-trục-phản-hồi--616)
cập nhật riêng hai biên và nền nhóm. Controller, API, authority và recovery vẫn giữ owner.

```text
#feedback-region — cùng measure Reader
  #root-composer — một native TextArea, label thật trong tonal surface
  #root-list
    #thread-[root-id]
      #root — nền trang, tên 600; ngày/context nhỏ; avatar bên phải
      #reply-group — surface-container, heading Phản hồi
        #reply-list — một tầng cũ → mới; 16px giữa replies
        #reply-pagination — slot từ app, đúng cursor và lỗi
      #branch-endorsement-reason — chỉ gộp khi facts đồng nhất
      #reply-composer — cùng hai biên, surface-container-high, bo 28px
        #context / #collapse — giữ chữ, focus về đúng trigger
        #native-field / #send — nhãn truy cập, một chủ focus, Gửi + mũi tên ngang
      #delivery — ngoài chữ đang gõ, tonal bo 20px
        Chưa rõ kết quả gửi → Dùng lại nội dung lần trước, giữ nháp.
        Kiểm tra lần gửi — filled; Gửi bị chặn có mô tả lý do
```

Inset cân 16px ở 390/100, 12px ngang ở 320; giữ px khi chữ 200%.
Khoảng vùng 12px, replies 16px, nhánh 32px. Root trên nền trang;
không viền cây hoặc divider lặp. Native field không bị thay khi đang gõ.
Nhãn `Chờ duyệt · Chưa công khai` ở đúng item/receipt; cảnh báo rời trang chỉ hiện khi có chữ.

**CHOICE-01 B:** `DiscussionThread` sở hữu anatomy và slot footer DTO-free;
`RootThreadView` giữ cursor/error/transport. **CHOICE-02 A:** `ToggleAction` có
`blocked_description` opt-in; từng target giữ count/value/gate riêng và tham chiếu
lý do chung. Chỉ gộp ≥2 target công khai, mọi facts đã có, `Idle`, cùng enum
`SignedOut` hoặc `Unavailable`; mixed, thiếu facts, sending/uncertain/failed giữ note
ở target. Delta #722: khi host đăng nhập khả dụng, `SignedOut` là intent mở host, không gộp hay hiện lời nhắc; `Unavailable` và các lý do quyền thực vẫn giữ. Own-pending không có đích endorsement. Không suy từ copy hoặc cộng count.

Pen Flight chưa có trong registry ở base #138; tiếp tục do #73 sở hữu.
#134 dùng lại slot hiện có, không thêm glyph tạm hay thay policy. #128 tiếp tục
sở hữu các delta visual khác; #129 giữ input/clipboard/recovery chưa triển khai;
#130 CMP, #131/#132 nav nằm ngoài lát này.

## Ma trận tương tác và trạng thái

| Scenario | Facts / kết quả trình bày | Bảo toàn và hành động |
| --- | --- | --- |
| D2T-03-public | SSR chỉ gọi anonymous read, roots + tối đa 3 preview từ provider | Không serialize own-pending hoặc identity; bài vẫn đọc được nếu discussion lỗi |
| D2T-03-sharing-open / sharing-closed | Sharing chỉ là intent, comments mode là fact riêng | Giữ input ở cùng vị trí; Closed chặn gửi, không xóa chữ/thread |
| D2T-03-no-authority | Production chưa có authority/session | Khách được soạn cục bộ và bấm Gửi để mở Auth kể cả khi nháp trống. Gate đóng được giải thích trong Auth. Chỉ gửi khi có quyền và nháp hợp lệ sau một lần bấm mới. |
| D2T-03-paging | Cursor opaque, roots/replies cũ → mới | Dedupe theo ID, không suy has-more từ count; lỗi tải thêm hiện cạnh nút (`#root-pagination` sau `#root-list`; lỗi replies trong `.vk-discussion-root`), giữ phần đã tải và bấm lại gọi đúng cursor cũ; `#comments-mode` giữ lỗi làm mới cả vùng. Lỗi đọc không mô tả kết quả ghi chưa rõ; lỗi phiên/quyền giữ lý do riêng |
| D2T-03-load-retry | Đọc ban đầu lỗi: bài vẫn đọc được | “Thử lại” gọi lại resource nhận xét tại chỗ sau hydration |
| D2T-03-context | Reply-to-reply vẫn thuộc root ban đầu | Chỉ đổi target, giữ text; context unavailable không tiết lộ tên/snippet cũ |
| D2T-03-submitting | Một snapshot + command key + actor/session/work/root | Không gửi đôi; người dùng gõ tiếp; ACK chỉ xóa đúng snapshot chưa đổi |
| D2T-03-pending | Receipt `pending`, hoặc trạng thái khác đúng response | Không giả public/count/participant; refresh lấy projection mới |
| D2T-03-uncertain | Network, malformed success hoặc server không rõ kết quả | Giữ snapshot/key; đối soát bằng POST lại đúng payload/key theo API, không key mới |
| D2T-03-definitive | 401/403/404/409/422 phân biệt theo contract | Giữ chữ; Closed refresh policy; target unavailable bỏ context theo chủ ý; không tự gửi lại |
| D2T-03-scope | Đổi work/actor/session hoặc response cũ | Cô lập state; response cũ không tác động scope mới; không localStorage chung |
| D2T-03-author-mode | Chỉ API `viewer_is_work_author` + authority thật | PUT expected_generation; pending/error/conflict riêng; refresh trước lần đổi kế tiếp |
| D2T-03-own-remove | Chỉ API `can_remove` | DELETE repeatable; không cho work author xóa người khác; refresh projection |

Input native/HTML giữ newline, Unicode, composition; Enter chỉ xuống dòng, không
shortcut gửi. State đổi không remount textarea. Draft là bộ nhớ của route hiện tại,
không phải đã lưu; rời trang có thể mất chữ. Không nhận localStorage/cookie hay URL
để giả auth. Chưa có nguồn actor/session production: write adapter/controller có
seam kiểm chứng riêng, không biến preview thành integration.

## Đối chiếu và giới hạn bằng chứng

Regression dùng controller production cho stale ACK, typing mới, scope đổi,
double-submit, closed policy và lost ACK. Pattern projection chia sẻ scenario IDs
Web/CMP; CMP không có service consumer/native app. Quint hiện tại chỉ sở hữu core;
không gọi test Rust consumer là model-check/Kani. Browser, persistence, OS IME,
screen reader, responsive/theme screenshots và native runtime cần evidence riêng.
PR #56 đã merge tại `27927c4` để sửa editor selection/resize; base đã tích hợp.

Trạng thái gửi/duyệt mở rộng cho thiết kế sau (Refused, Held, quy tắc thử lại, ma trận cho designer)
nằm ở [brief #120](submission-design.md); brief không đổi phần đã triển khai ở đây.

Discussion HTTP có deadline 30 giây cho mỗi transport attempt. Timeout/abort giữ outcome chưa rõ và snapshot/key; timer bị hủy cùng feature owner. Thu ô trả lời chỉ đổi trình bày, không hủy transport. Scope đã được kiểm ở controller; production chưa có luồng đổi account/session để nghiệm thu runtime.

## Trạng thái sau khi gửi trên Reader Web

Theo hướng chủ sản phẩm ngày 18/12/2026, Web triển khai [VDR-DISCUSSION-R4@r2](../../decisions/proposals/discussion/VDR-DISCUSSION-R4.r2.toml) (`PENDING`), rồi đầu mục rút gọn của [r3](../../decisions/proposals/discussion/VDR-DISCUSSION-R4.r3.toml) (`PENDING`; khóa có tooltip, tiêu đề là số đếm, bỏ nhãn vị trí và câu cuối danh sách). Bản đã ký vẫn là r1. Các mô tả cũ về “Bạn đã gửi” và dòng biên nhận chờ duyệt dưới đây ghi lại thiết kế trước r2.

| Tình huống | Kết quả quan sát được |
| --- | --- |
| Gửi khi bộ gõ đang ghép chữ | Kết thúc ghép chữ, kiểm tra lại phiên, quyền và nội dung. Khách mở đăng nhập và giữ nháp. Thành viên gửi đúng chữ đã chốt một lần. |
| Máy chủ xác nhận đã lưu | Không thêm dòng dưới ô soạn, kể cả khi đóng bình luận. Không dựng thẻ phục hồi cho một phản hồi chỉ còn biên nhận. Giữ chữ mới gõ trong lúc chờ. |
| Chờ duyệt hoặc không được duyệt | Chỉ người viết thấy trong “Nhận xét của bạn”. Mở hàng tóm tắt để đọc thời gian, trạng thái, nội dung và lý do nếu có. Sau khi tải lại, người viết vẫn có thể mở lại mục bị từ chối. |
| Đã duyệt hoặc đã gỡ | Bỏ khỏi số đếm và danh sách riêng. Mục đã duyệt chỉ xuất hiện theo phân trang công khai, mục đã gỡ không hiện nội dung. |
| Gửi bị chặn, đổi phiên hoặc chưa rõ kết quả | Giữ nháp và thông báo tại ô soạn. “Kiểm tra lần gửi” dùng lại khóa và nội dung cũ. Không tự gửi lại. |

## Delta public/own Reader Web (10/11/2026)

SSR và browser dùng public projection; vùng “Nhận xét của bạn” (R4: “Bạn đã gửi”) sau root composer giữ own
pending/rejected hoặc kết quả gửi ngoài trang. [DecisionMap, LayoutSpec delta, scope và bằng chứng](web-reads.md)
sở hữu lát này; anatomy R3.1, native composer và Pen Flight giữ nguyên.

## Nhận xét R4 — lát logic (#359, #360; 20/11/2026)

Thiết kế R4 (`DESIGN_PROPOSED`, ảnh 01–10 trong
[thư mục Drive](https://drive.google.com/drive/folders/1OpT6_uY1GG-oGvhSl6b5xsmgSsM7hVdE)) chia hai
lát: A ([#359](https://github.com/loveoverflowcom/vink/issues/359), Ưng + anatomy) và B
([#360](https://github.com/loveoverflowcom/vink/issues/360), trạng thái). Lát này chỉ đưa **logic
và facts** vào controller/patterns, nối tối thiểu vào Reader Web để hành vi quan sát được. Geometry
R4 (nhóm nút liền góc trong 6px, nhóm Phản hồi tonal, desktop thụt theo cột tên, vùng tonal theo màu,
skeleton 300 ms, vòng tiến trình thay icon) còn `NOT_IMPLEMENTED` và thuộc lát UI kế tiếp.
Quyết định: [delta “Ưng”](../literary-endorsement/architecture.md#delta-thuật-ngữ-20112026--359)
và `VDR-DISCUSSION-R4@r1` (`PRODUCT_CONFIRMED`, signoff 20/11/2026).

<!-- vdr: active VDR-DISCUSSION-R4@r1 -->

| Facts / quy tắc | Owner | Trình bày ở r1 |
| --- | --- | --- |
| `ComposerStatus` một trạng thái chính: `Sending` > `Uncertain` > `Closed` > khách (`SignInAvailable`/`SignInClosed`) > biên nhận (`CommittedPending`, `Refused`) > `Draft`; focus thuộc trình bày | `discussion_state` | `data-status` trên `.vk-discussion-composer` |
| `Receipt` có kiểu (Pending/Approved/Rejected/Removed/Uncertain/Refused(mã)/SessionChanged) + `NoticeTone` (waiting hổ phách, unknown xanh, adverse đỏ, neutral) thay chuỗi | `discussion_state` | `data-tone` trên `.vk-discussion-delivery`, copy cũ giữ nguyên |
| `SendEmphasis`: Tonal khi trống, Filled khi có chữ, Progress khi gửi; lý do khóa từ `SendIntent` liên kết qua `aria-describedby` | `discussion_state`, `FeedbackComposer.send_variant` | Biến thể nút “Gửi” |
| `ReplyTarget`: Root “Trả lời bình luận gốc” / Reply “Đang trả lời X” + × về gốc (chỉ khi gốc nhận trả lời) / Unavailable “Chọn bình luận khác”; không suy “đã xóa”; đổi đích giữ chữ và ACK muộn không xóa chữ | `discussion_state` | Chip chữ, `IconButton` ×, nút chuyển focus |
| Thu ô giữ chữ: `collapsed_with_work` + `reopen` | `discussion_state` | “Bản trả lời được giữ lại · Mở lại” |
| “Bạn đã gửi” + `OwnChip` (chữ + icon + tone) | `discussion_reads` | Heading đổi tên, chip `data-tone` |
| Gỡ có xác nhận tại chỗ: `ask_remove`/`confirming`/`take_confirmed`; một mục mỗi lúc; tải lại, lỗi đọc, mất `can_remove`, đổi phiên đều hủy; DELETE chỉ sau “Gỡ” | `discussion_reads`, `OwnRemoveAction`, `RemoveConfirmation` | “Giữ lại” nhận focus, “Gỡ” `Danger` |
| Đọc: rỗng khi có kết quả không lỗi. Phân trang theo cursor | `pages/discussion.rs` (`shows_empty`, `has_more_roots`) | “Chưa có nhận xét công khai” và `#root-list[data-has-more]` |
| Bình luận đã tắt: “Bạn đã tắt…” chỉ khi API `viewer_is_work_author` | `closed_comments_message`, `DiscussionController.viewer_is_author` | Dòng trạng thái và lý do khóa ô soạn |

Chưa làm trong lát này: “Sao chép nháp” (clipboard, cần browser thật), skeleton trễ 300 ms, góc
tác giả đủ năm trạng thái ảnh 08 (đang đổi/xung đột/hệ thống khóa vẫn dùng `mutation_*` hiện có),
trang ẩn ảnh 10 với nhãn Ưng dạng chữ, anatomy/geometry R4 của lát A và CMP product. Phản hồi chờ
duyệt hiện cạnh ô soạn và trong “Bạn đã gửi”, không chèn hàng tạm vào nhánh.

## LayoutSpec R4 — lát UI (#359, #360; 20/11/2026)

Áp dụng trực tiếp lên vùng `#feedback-region` của Reader Web và `DiscussionThread` /
`FeedbackComposer` trong `vink-patterns`, không mở rộng sang CMP product hay Đề xuất 08 (nền trang
ngoài thẻ vẫn giữ `--vk-surface`).

### Cây vùng và ranh giới

Delta [#328](https://github.com/loveoverflowcom/vink/issues/328) ngày 26/11/2026 đưa Auth về lần bấm Gửi và giảm copy trong trạng thái mở. [LayoutSpec Auth Reader](../accounts/reader-authentication-design.md) sở hữu dialog.

- **`#feedback-region.vk-discussion`** (`max-inline-size: var(--vk-measure)`, giữ trong vùng đọc):
  - **`.vk-discussion-head`**: `<h2 id="feedback-heading">` `"Nhận xét"`. Thứ tự cũ đến mới có trong DOM của danh sách.
  - **`.vk-discussion-readonly-notice`** (chỉ hiện khi `ReplacementView` ẩn / gỡ sau kiểm duyệt): một dòng có icon khóa `"Trang này chỉ đọc"`, không hộp nền, nêu rõ không gửi mới/bấm `Ưng`, vẫn xem bình luận và gỡ mục của chính mình nếu còn quyền.
  - **`#comments-mode.vk-discussion-mode`** giữ mode đọc được trong DOM và nút Mở/Tắt bình luận theo quyền tác giả. Khi mở, khách và người đọc không có quyền đổi thiết lập sẽ đi thẳng vào ô soạn. Hàng trạng thái chỉ chiếm chỗ khi có thao tác, thông báo quan trọng hoặc nhãn fixture. Lỗi đọc nền có một “Thử lại”. Xung đột hoặc lần đổi chưa xác nhận dùng “Kiểm tra trạng thái bình luận” để đọc lại trạng thái. Cả hai nằm cạnh thông báo của vùng nhận xét.
  - **`.vk-discussion-composer` (`Root` / `Reply`)**: một mặt filled tonal bo `--vk-radius-xl`, theo [delta #849](#849-ô-soạn-filled-tonal-và-danh-sách-công-khai-rỗng). Khi tác giả đóng nhận xét, không mount ô soạn; controller giữ nháp và trạng thái gửi theo phiên/đích để phục hồi khi mở lại. Với nháp có chữ, chỉ hiện “Sao chép nháp”; nếu clipboard thất bại, hiện chữ có thể chọn để sao chép. Khi `Sending`, textarea vẫn nhận chữ mới. Lần gửi dùng snapshot cố định, nút Gửi khóa đến khi có kết quả.
    - Hàng đích (chỉ ô trả lời): chip `"Trả lời bình luận gốc"` hoặc chip tonal `--vk-primary-container` `"Đang trả lời X"` + nút `×` (`>=44px` vùng chạm) + nút `"Thu ô · Giữ chữ"`; khi thu ô hiện pill `.vk-discussion-reply-kept` `"Bản trả lời được giữ lại"` + `"Mở lại"`. Ô nhập đã mở vẫn giữ cùng node và vùng chọn khi thu. Mở lại đưa focus về đúng ô đó.
    - Đích không còn hiển thị: khối cảnh báo `--vk-warning-container` (`"Bình luận được trả lời không còn hiển thị"`, `"Sao chép nháp"` dùng `navigator.clipboard.writeText`, `"Chọn bình luận khác"` Filled), không suy `"đã xóa"`.
    - Thông báo cần xử lý ở r2 gồm `Uncertain` (xanh `--vk-info-container` + `"Kiểm tra lần gửi"` Filled + lý do khóa `Gửi` qua `aria-describedby`), `Refused` (đỏ `--vk-error-container`), `SignInAvailable` và `SignInClosed` (cùng nút Gửi, kể cả khi nháp trống. Auth chỉ mở sau khi kích hoạt, rồi hiển thị form hoặc lý do gate đóng), `Closed` (notice khóa ngắn theo `viewer_is_author`; ẩn ô soạn và hành động Trả lời; lần gửi chưa rõ vẫn có thể đối soát, nháp thật có thể sao chép).
    - Chân ô soạn có đúng một nút `Gửi`. Khi máy chủ nhận bài, trạng thái được đọc trong danh sách riêng. Nút Gửi dùng `SendEmphasis::Tonal` khi trống, `Filled` khi có chữ; chặn gửi toàn khoảng trắng và chốt IME trước khi gửi; khi `Sending`, `.vk-ui-button__status` `LoadingIndicator` thay chỗ icon `send` tại vị trí leading để không nhảy bề rộng.
  - **`#own-comments` (“Nhận xét của bạn”, [VDR-DISCUSSION-R4@r3](../../decisions/proposals/discussion/VDR-DISCUSSION-R4.r3.toml) `PENDING`)** mặc định thu gọn thành một hàng: khóa có tooltip “Chỉ bạn thấy cho đến khi được duyệt”, tiêu đề là số đếm theo trạng thái (“2 chờ duyệt · 1 bị từ chối”) và chevron. Danh sách chỉ giữ Pending và Rejected (lý do chỉ người viết thấy), Rejected đứng trước; nhận xét đã duyệt thuộc danh sách công khai kể cả khi ở trang chưa tải, nhận xét đã gỡ không còn hiện. Chỉ hiện “Gỡ” khi máy chủ cấp quyền. Lỗi đọc riêng hoặc lỗi xác nhận quyền tạm thời có một “Thử lại” tại vùng này, hiện cả khi thu gọn.
  - **`.vk-discussion-remove` (`OwnRemoveAction`)**: khi mở xác nhận, chuyển thành khung cảnh báo viền `2px solid var(--vk-error)` tại chỗ với `"Gỡ nhận xét này? Sau khi gỡ, bạn không thể khôi phục."`, `"Giữ lại"` (nhận focus) và `"Gỡ"` (`ButtonVariant::Danger`), không thêm modal hay toast hoàn tác.
  - **Đọc / Skeleton / Lỗi / Phân trang**:
    - Skeleton tĩnh (`use_loading_gate`: trễ `300 ms`, hiện tối thiểu `500 ms`; không dùng pulse/shimmer, không mang class `.vk-discussion-comment`) + `role="status"` cho screen reader.
    - Lỗi đọc lần đầu hiện “Không tải được nhận xét.” và “Thử lại” sau hydration. Từ [#860](https://github.com/loveoverflowcom/vink/issues/860) ngày 05/12/2026, nút giữ cùng DOM node và hiện tiến trình trong khi đọc lại. Lỗi tạm thời lặp lại giữ thẻ tại chỗ. Khi kết quả thay thẻ, chuyển focus tới tiêu đề Nhận xét nếu focus vẫn ở nút, giữ vị trí cuộn. Rỗng hiện “Chưa có nhận xét công khai”. Khi nhận xét không còn được cấp, trang hiện trạng thái không khả dụng.
    - Ô soạn giữ giới hạn nhập, Unicode, Enter xuống dòng và nháp khi trạng thái gửi thay đổi.
    - Lỗi tải thêm nằm ngay trên nút `"Xem thêm nhận xét"`, giữ nguyên các nhận xét đã tải và cursor cũ; lỗi nhánh nằm trong `.vk-discussion-reply-group` kèm `"Thử lại"`.
  - **`#root-list` (`.vk-discussion-root` + `.vk-discussion-thread`)**:
    - Metadata `data-order="oldest-first"` và `data-has-more` nằm ở danh sách công khai. Nút tải thêm dùng cùng cursor.
    - Thẻ root `--vk-surface-container-low` (radius `28px`, padding `16px`).
    - Nhóm thao tác root `.vk-discussion-actions`: **`Ưng · n` trước → `Trả lời` sau** (+ `OwnRemoveAction` tách sau nhóm). Trên root (khi hai nút cùng hiện), cặp `Ưng | Trả lời` dùng cụm pill tonal ghép sát (`gap: 2px`, góc ngoài `24px`, góc trong `6px`, chiều cao chạm `>=48px`; mặc định `--vk-secondary-container`, khi `Ưng` đã xác nhận, tim đầy, viền và chữ dùng `--vk-primary`; `Trả lời` mở dùng `--vk-primary-container`). Khi tác giả chuyển tác phẩm sang riêng tư hoặc tác phẩm bị rút qua kiểm duyệt (`ReplacementView`), mỗi nhận xét hiện nhãn chữ tĩnh `Ưng` không số (icon + chữ, không nền pill), kể cả khi trước đó đã có số xác nhận. Ẩn nút Ưng, Trả lời và ô soạn. Chỉ hiện “Gỡ nhận xét của tôi” khi `can_remove=true`.
    - Nhóm `.vk-discussion-reply-group`: hộp tonal lồng một tầng `--vk-surface-container` (radius `20px`), tiêu đề `"Phản hồi"` (không số đếm giả); phản hồi bên trong dùng nút chữ nhỏ theo thứ tự `Ưng · n` → `Trả lời` (+ `OwnRemoveAction`), `min-block-size: 44px`. Đích trả lời đang chọn được đánh dấu viền/nhãn `"Đang là đích trả lời"`.
    - **Responsive**:
      - `< 1024px`: thân nhận xét, nhóm thao tác, `.vk-discussion-reply-group` và `.vk-discussion-reply-composer` dùng cùng hai biên thẻ root, không thụt lề phụ; hai nút ở `320px`/chữ `200%` tự wrap, không cắt nhãn hay tràn ngang (`scrollWidth <= innerWidth + 1`).
      - `>= 1024px`: ở cấp root, thân, nhóm thao tác, nhánh và ô trả lời thẳng cột tên tác giả. Xem [hợp đồng trục tên R5](#danh-tính-nhận-xét--615) để lấy kích thước đang áp dụng.

### Đối chiếu trước / sau

| Bề mặt | Trước lát UI R4 | Sau lát UI R4 |
| --- | --- | --- |
| Icon & nhãn | Còn nhãn `"Hữu ích"` ở vài biến thể/rời rạc, thiếu `send`/`reply`/`copy`/`schedule`/`visibility-off`/`verified-user`/`lock`/`cancel` | Icon Material chính thức qua `icons.json` (Web + CMP); `EndorsementAction` dùng `heart-outline`/`heart` + `"Ưng"` |
| Cụm root & desktop | `Trả lời` trước `Ưng`; không thẻ tonal; mọi màn cùng biên trái | `Ưng · n \| Trả lời` pill liền góc trong `6px`; desktop `>=1024px` thụt thân/nhánh/ô trả lời theo cột tên |
| Ô soạn & trả lời | 1 hộp delivery đơn sắc; Gửi vẫn dùng `ArrowBack` xoay + spinner cạnh phải; thiếu `"Sao chép nháp"` clipboard ở `Closed` | 9 trạng thái tonal đúng ảnh 04; vòng tiến trình thay icon `send`; chip đích + `"Sao chép nháp"` clipboard thật; `ReadOnly` giữ node & text |
| `"Bạn đã gửi"` & Gỡ | Chip màu trung tính cho mọi `ApprovedOffPage`; confirm gỡ kiểu inline thô | Thẻ `20px`, chip `Success` xanh lá cho `ApprovedOffPage`, lý do riêng màu đỏ cho `Rejected`, xác nhận gỡ viền `2px solid var(--vk-error)` |
| Đọc, lỗi, tác giả, trang ẩn | Fallback `"Đang tải…"`, 1 dòng mode, trang ẩn vẫn hiện nút `Ưng`/composer | Skeleton tĩnh sau `300 ms`; mode 5 trạng thái tác giả + xung đột; `ReplacementView` hiện chữ tĩnh `Ưng` không số |

### Đối chiếu R4 trên Reader Web Linux

Đã đối chiếu ảnh R4 01–08 và 10 cùng các biến thể desktop với Reader. Ảnh 04 giữ textarea editable khi đang gửi. Riêng ảnh 10, Mạnh đã chốt nhãn tĩnh “Ưng” không số cho cả tác phẩm chuyển riêng tư và tác phẩm bị rút. Reader giữ quyền gỡ theo `can_remove`. Hợp đồng đọc và quyền truy cập được giữ nguyên. Phép đo tối kiểm màu chữ của receipt trên chính nền thông tin; nhãn field và hai pill phải đạt 4,5:1 cả trong khi đổi theme.

## Nhận xét R5 · #561

[Hướng đã duyệt và ảnh tham chiếu](https://github.com/loveoverflowcom/vink/issues/561) ·
[Semantic UI #560/#570](../../engineering/web-semantics.md#từ-yêu-cầu-tới-bằng-chứng) ·
[Auth theo ý định #328/#572](../accounts/reader-authentication-design.md). R5 thay phần trình bày R4. Quyền
ghi, premoderation, xác nhận gỡ, cursor, thứ tự và biên nhận vẫn theo hợp đồng
đang áp dụng.

```text
#feedback-region · cùng measure với Reader
  h2 Nhận xét
  #comments-mode · trạng thái ngoại lệ, thao tác tác giả hoặc retry khi cần
  #root-composer · nhãn Viết nhận xét, textarea tonal, Gửi có nhãn
  #own-comments · lượt tải riêng, mục riêng, lỗi hoặc phân trang thật
  #root-list · gốc/neo theo thứ tự cũ → mới
    Bút danh và thời gian · nội dung có xuống dòng · Ưng · Trả lời
    Trục phản hồi · phản hồi phẳng có ngữ cảnh khi trỏ tới phản hồi khác
      Ô soạn · icon Trả lời, Trả lời [bút danh], Đóng, textarea Viết phản hồi, Gửi
  Phân trang khi còn cursor, trạng thái rỗng/lỗi/phục hồi đúng ngữ cảnh
```

- Reader phối hợp state và transport trong `RootThreadView` và dùng lại
  `DiscussionThread`/`FeedbackComposer`. Nhận xét gốc dùng nền trang và khoảng
  cách. Bút danh dùng Be Vietnam Pro đậm hơn phần nội dung Literata. Tên, thời
  gian và hành động được xuống dòng ở chữ lớn mà vẫn cùng cột đọc.
- Gửi dùng nút Filled có chữ khi sẵn sàng. Giới hạn xuất hiện cùng lý do cần sửa.
  Khi có chữ, nhắc giữ nháp và duyệt công khai theo ngữ cảnh. Bản nháp, selection,
  IME, lần gửi và khả năng đối soát thuộc cùng controller. Đóng trả focus về
  đích trả lời hoặc control phục hồi của nhánh.
- Dùng `data-mode-kind` cho policy, `aria-expanded` cho nút mở ô trả lời,
  nhãn hành động đã xác nhận của Ưng và mô tả textarea trỏ vào đích hiện tại.
  Chữ tương đối được tính tại lúc trình bày ở trình duyệt. `time[datetime]`
  giữ dữ liệu thật cùng nhãn thời gian tuyệt đối đọc được qua trợ năng.

### Danh tính nhận xét · #615

- Gốc dùng avatar Reader 44 px và phản hồi dùng Medium 40 px. Avatar tròn, giữ đường kính
  khi thiếu chỗ. Khe avatar và cụm tên lấy từ `--vk-space-3` (12 px ở chữ 100%).
  Bút danh tối đa hai dòng, handle tóm tắt một dòng. Tên và handle đầy đủ vẫn nằm trong
  tên trợ năng của cùng một liên kết hồ sơ. Nhãn trung tính giữ avatar người mặc định
  và văn bản thuần. Thời gian nằm ngoài liên kết, cạnh tên khi vừa chỗ và xuống hàng
  theo trục tên khi thiếu chỗ.
- `--vk-discussion-root-author-inset` ở owner `patterns.css` bằng đường kính avatar gốc
  cộng khe của bút danh (56 px ở chữ 100%). Từ 1024 CSS px, thân gốc, thao tác, lý do
  chung và trục phản hồi lấy cùng vị trí này. Dưới breakpoint, phần gốc ở biên
  bài đọc và trục phản hồi dùng gutter giới hạn theo #616.

Kiểm ảnh Chrome của Product ở sáng/tối, 1440/100%, 390/100–150% và 320/200%.
Ca trả lời mất đích và response phân trang dùng fixture có nhãn. Tách ảnh
Preview khỏi kết quả kiểm Product.

### Ngữ cảnh và trục phản hồi · #616

[Issue #616](https://github.com/loveoverflowcom/vink/issues/616) ghi hướng chủ sản phẩm
chọn ngày 27/11/2026. [Ảnh c248](https://drive.google.com/file/d/1vnhc2zJ50wQ5pUkI82Ztstyg-SPc72fG/view)
là ảnh hiện trạng của ô trả lời, dùng để đối chiếu phân cấp. Cập nhật này thay riêng
yêu cầu đồng biên và nhóm tonal của #134/#128 cùng kiểu trình bày ngữ cảnh lịch sử.
Thứ tự cũ đến mới, ownership hai tầng và quyền công khai tiếp tục theo
[ADR](ownership.md). `VDR-DISCUSSION-R4@r1` vẫn sở hữu
vùng riêng, xác nhận gỡ, biên nhận chờ duyệt và thông báo đóng.

- `DiscussionThread` sở hữu một wrapper trình bày từ phản hồi đầu đến điểm cuối
  của phản hồi, phân trang hoặc bản soạn còn hiển thị. Ở desktop từ 1024 CSS px,
  wrapper nằm trên trục `--vk-discussion-root-author-inset` (56 px ở chữ 100%).
  Màn hẹp thụt theo `--vk-space-6`, giới hạn 20–28 CSS px. Đường dọc 1 CSS px dùng
  `--vk-outline-variant` giữa gutter, bên ngoài chữ, avatar và vùng focus. Khi nhánh
  rỗng và ô soạn đóng, wrapper không chiếm chỗ. Neo gốc trung tính dùng cùng lane.
- Các phản hồi chia chung một biên, kể cả khi phản hồi trỏ tới một phản hồi khác.
  Nhánh dùng nền Reader. Dấu tonal của đích đang chọn vẫn theo trạng thái editor.
  `ul` có tên “Phản hồi theo thứ tự cũ đến mới”. Pseudo-element trang trí không nhận pointer
  hay focus và không thêm node vào cây trợ năng.
- Đầu ô soạn dùng icon Reply trang trí phía trước, “Trả lời” regular ở
  `on-surface-variant`, tên semibold ở `on-surface`, nút đóng ở cuối. Ngữ cảnh đã đăng
  dùng cùng phân cấp chữ với “Đang trả lời”. Tên dài giới hạn hai dòng. Textarea vẫn nhận tên đầy đủ của đích qua `aria-describedby`. Tên đã đăng có
  link hồ sơ khi projection cấp `ProfileLink`. Hành động đến nhận xét chỉ xuất hiện
  khi đích công khai đã tải. Ô soạn dùng tên dạng văn bản lấy từ draft hợp lệ,
  và mô tả phục hồi dùng cùng ID khi đích mất.
- `RootThreadView` đưa ô soạn và bản thu gọn vào slot cố định của nhánh. Controller
  tiếp tục giữ nháp, selection, focus, IME, biên nhận và quyền gửi. Khi thu ô, native
  textarea được giữ. Mở lại đưa focus về đúng field. Đường nối dừng ở toàn bộ khối
  cuối đang hiển thị, kể cả khi khối đó là ô soạn hoặc “Bản trả lời được giữ lại”.

[Ánh xạ DOM/AX](../../engineering/web-semantics.md#từ-yêu-cầu-tới-bằng-chứng).

## Composer Markdown compact (#618)

Nhận xét gốc và phản hồi dùng chung ô soạn theo [delta #976](#976-ô-soạn-gạch-chân-và-phân-tầng-nhận-xét). Chọn chữ hoặc bấm Aa mở một hàng định dạng trong composer, dành chỗ cho nội dung và không phủ heading hoặc hành động; B/I/liên kết ở hàng chính, trích dẫn và danh sách trong mục thêm. Đậm và Nghiêng báo trạng thái đang áp dụng trên vùng chọn hoặc caret bằng pressed; trạng thái pha trộn không giả là toàn bộ đang bật. Lệnh Comment chia hoặc bỏ dấu Markdown khi có thể bảo toàn cấu trúc; vùng chọn cắt qua cấu trúc lồng phức tạp được giữ nguyên và báo lỗi thay vì sửa sai nháp. Escape, bỏ chọn hoặc rời vùng đóng thanh. Trường HTML hoạt động ngay khi Reader xuất hiện. Tải runtime khi người viết yêu cầu định dạng; nếu đã gõ, tiếp tục dùng textarea hiện hữu và lệnh Markdown chung thay vì thay editor. Với nháp trống chưa chỉnh, có thể nâng cấp sang Comment preset sau khi kiểm lại owner/focus/IME.

Enter xuống dòng; xác thực trả về nháp. Khi đóng nhận xét, controller giữ nội dung và chỉ hiện phục hồi sao chép nếu có nháp; không mount editor cho đến khi mở lại. Khi đổi chủ sở hữu, giải phóng view và đọc lại nháp của controller. Nội dung đã gửi dùng renderer của Reader, heading hiển thị cỡ chữ nhận xét và ảnh chỉ hiện nhãn. Giữ inset tác giả, đường nối và vị trí phản hồi theo #616.

## Delta trạng thái đóng (#722)

Quyết định sản phẩm trong #722 ngày 30/11/2026 thay cách trình bày `Closed` ở các phần lịch sử phía trên: notice ngắn và thread vẫn đọc được, không composer hoặc Trả lời; Ưng tiếp tục theo quyền riêng. Controller giữ nháp, đích và biên nhận, không tự gửi lại khi mở. Bản này không sửa các byte signoff cũ.

## Bố cục hướng A (#808 r02)

Chủ sản phẩm chọn [Design r02 — Hướng A](https://drive.google.com/drive/folders/141UiK-ESFi1MNG3kblx4lWrhWdOrp8vg)
cho [#808](https://github.com/loveoverflowcom/vink/issues/808) ngày 03/12/2026. Lựa chọn này chỉ
duyệt bố cục, không duyệt các lệch spec trong LayoutSpec r02. Phần này thay cách trình bày
`#comments-mode`, phục hồi khi đóng, biên nhận và hai mục riêng/công khai ở các phần trên. Quyền ghi,
premoderation, CAS, đối soát mất ACK, xác nhận gỡ, cursor, thứ tự và copy đã ký vẫn giữ nguyên.

```text
#feedback-region · flex wrap, mọi khối một hàng trừ hàng đầu
  .vk-discussion-head h2 “Nhận xét”  ⟷  .vk-discussion-mode-action (chỉ tác giả, không read-only)
                                         pill Tonal 40px, bo 20px, vùng chạm 44px; xuống hàng khi thiếu chỗ
  .vk-discussion-readonly-notice · read-only: một dòng khóa + giải thích, không hộp
  #comments-mode · ẩn khi open/system-locked; author-closed/changing là một dòng có icon, không nền;
                   conflict giữ khối info + lý do + “Kiểm tra trạng thái bình luận”/“Thử lại”
  .vk-discussion-live · sr-only, luôn mount: kết quả đổi mode/gỡ chỉ được đọc, lỗi hiện trong conflict
  .vk-discussion-composer (Root/Reply)
    open: FeedbackComposer như #618, disclosure kiểm duyệt khi có chữ
    closed + có nháp: .vk-discussion-draft-recovery (surface-container, bo 28px)
      “Nháp chưa gửi” | “Bản trả lời chưa gửi” · pre#<editor>-draft (Literata, nền bg-content, bo 16px)
      .vk-discussion-closed-actions: Sao chép nháp + trạng thái; thất bại → chọn sẵn chữ, viền primary 2px
    .vk-discussion-delivery-slot · chỉ Uncertain/Refused/SessionChanged, khi closed có nhãn “Lần gửi trước”
      .vk-discussion-delivery[data-layout=block] · hành động đối soát khi chưa rõ kết quả
  #own-comments · .vk-discussion-own-head (vạch trên outline-variant) (VDR-DISCUSSION-R4@r3, PENDING)
    #own-comments-privacy · IconButton LockOutline, tooltip “Chỉ bạn thấy cho đến khi được duyệt”
      (hover, focus, chạm), glyph thẳng mép trái danh sách
    h3 chứa nút thu gọn: “N chờ duyệt · M bị từ chối” + chevron; tên heading “Nhận xét của bạn: …”,
      chữ hiện “Nhận xét của bạn” khi chưa có số đếm; không huy hiệu số lượng
    #own-comments-list (mặc định ẩn) · chỉ pending và rejected, rejected trước
    .vk-discussion-own-card nền surface, viền outline-variant; các mục liền nhau, vạch ngăn, khối bo 16px
      trạng thái (chữ màu tone) · thời điểm (chữ phụ) + Gỡ thùng rác màu chữ phụ · thân
      · “Lý do” (icon cảnh báo màu error) trong hộp surface-container · xác nhận gỡ
    không nhãn vị trí cho phản hồi, không câu cuối danh sách · #own-comments-more cách khối 12px
  .vk-discussion-public-head h3 “Công khai” · chỉ khi có tầng riêng (Nhận xét của bạn hoặc phục hồi gốc khi đóng)
  EmptyState compact / #root-list / #root-pagination như R5, #616
  .vk-discussion-recovered · nhánh ngoài trang: thẻ surface-container + tiêu đề “Bản trả lời được giữ lại”
  .vk-discussion-fixture-note · chân vùng, chỉ với định danh thử cục bộ
```

- Khoảng cách: 12px giữa khối, dòng trạng thái cách tiêu đề 4px, hai mục riêng/công khai thêm 16px.
  Hàng thu gọn có viền mảnh phía trên, nhãn UI 14px/600 và thời gian dùng cỡ chú thích.
- Responsive giữ #615/#616. Ở 320px hoặc chữ 200%, pill xuống hàng dưới tiêu đề; nút, chip và
  trạng thái sao chép tự xuống dòng, `scrollWidth <= innerWidth + 1`.
- Light/Dark dùng token hiện hành (`surface-container`, `bg-content`, `warning-container`,
  `info-container`, `error-container`, `primary`); không thêm token.

| Trạng thái | Trình bày |
| --- | --- |
| Ca khó: tác giả, đóng, nháp mới, biên nhận chờ duyệt, clipboard bị chặn, công khai rỗng | Dòng khóa · thẻ nháp chọn sẵn chữ · Nhận xét của bạn · Công khai + EmptyState |
| Mở lại | Ô soạn nhận đúng nháp, selection và đích; Gửi bật nhưng không tự gửi; trạng thái đã lưu chỉ hiện trong danh sách |
| Người khác/khách khi đóng | Dòng “Tác giả đã tắt nhận xét.”, không pill, composer hay Trả lời; Ưng theo quyền |
| Read-only (`ReplacementView`) | Một dòng “Trang này chỉ đọc”; không lặp “Hệ thống đang khóa bình luận” |
| Đang đổi mode | Dòng LoadingIndicator “Đang cập nhật thiết lập bình luận…”, pill pending |
| Xung đột / lỗi đọc nền | Khối info với lý do và một hành động đọc lại |
| Mất ACK | Khối Unknown “Chưa rõ kết quả gửi” + “Kiểm tra lần gửi” (cùng key) |
| Skeleton / lỗi tải đầu | Giữ skeleton tĩnh và thẻ lỗi R4 |
| Phản hồi ngoài trang | Thẻ “Bản trả lời được giữ lại” chỉ khi còn nháp, đang gửi hoặc có thông báo cần xử lý |

Ở mốc #808 trước r2, Web giữ chữ biên nhận “Chờ duyệt · Chưa công khai” và biên nhận khi
đóng (VDR-DISCUSSION-R4@r1 §3), câu đóng của #722, chip R4, câu xác nhận gỡ, disclosure kiểm duyệt dưới ô soạn và chữ “Chỉ bạn thấy…” (không thu về icon). Nhãn
fixture giữ chữ cũ, chỉ chuyển xuống chân vùng. EmptyState compact giữ căn giữa theo #558.

Bằng chứng lịch sử (03/12/2026, base `develop@4a0ecd08`): `cargo xtask verify web` cho
discussion, endorsement, review, auth, notifications PASS trên App + Identity + PostgreSQL thật và
Chrome; `verify unit web --filter discussion` PASS (41). Ảnh runtime before/after cùng fixture,
viewport, theme và cỡ chữ ở [run Drive](https://drive.google.com/drive/folders/1lwaNJpDK4Bz85dBQPfWypPxbm3Kx8Gus)
(38 ảnh, metadata đã đọc lại). Ảnh r02 là concept, không phải runtime. Chưa kiểm: IME hệ điều
hành thật, trình đọc màn hình thật, Safari/Firefox.

## 849. Ô soạn filled tonal và danh sách công khai rỗng

[#976](#976-ô-soạn-gạch-chân-và-phân-tầng-nhận-xét) thay bề mặt tonal của ô soạn. Trạng thái công khai rỗng giữ điều kiện và chữ theo bảng dưới; hình hiện hành là hai tách trà.

[Issue #849](https://github.com/loveoverflowcom/vink/issues/849) ghi hướng đã chọn ngày
05/12/2026 và hai quan sát từ ảnh crop. Bố cục dưới đây là bảng trạng thái của revision
này. Kích thước, theme và SHA của ảnh crop chưa được xác định.

```text
#feedback-region — Nhận xét
  Ô soạn gốc → mặt tonal [ô nhập · Aa · Gửi] khi nghỉ
    Khi mở: [ô nhập 3–8 dòng] → [định dạng khi cần] → [Aa · Gửi]
    Lý do chặn gửi, lỗi định dạng và thao tác đối soát
  Nhận xét của bạn (khi có mục riêng)
  Công khai (khi có tier riêng)
    Danh sách hoặc EmptyState → hai tách trà → tiêu đề → lời mời tùy quyền đọc/viết
  Luồng trả lời → đích trả lời → cùng mặt tonal
```

| Cảnh | Bề mặt, nội dung và thao tác |
| --- | --- |
| Nghỉ | Một nền `--vk-surface-container`. Gợi ý “Chia sẻ cảm nhận…” hoặc “Viết phản hồi…”, nhãn HTML còn trong cây trợ năng. Aa và Gửi dạng icon nằm cùng hàng, nút rộng và cao ít nhất 48 CSS px. |
| Focus bằng chuột/chạm | Nền `--vk-surface-container-high`, caret do trình duyệt/editor vẽ. Nội dung mở ít nhất ba dòng khi đủ chiều cao, hai dòng khi viewport thấp. Viền focus dành cho bàn phím và forced-colors. |
| Có chữ / định dạng | Nội dung giữ bề rộng cột, cuộn trong ô khi dài. Aa và một nút Gửi có chữ cùng icon nằm sau ô nhập. Thanh định dạng xuống hàng theo bề rộng. Focus, selection và draft owner tiếp tục do adapter hiện có quản lý. |
| Công khai rỗng | Hình hai tách trà 160 px (128 px dưới 760 px), cỡ chung với các mục khác, ẩn khỏi cây trợ năng, căn giữa cùng tiêu đề “Chưa có nhận xét công khai”. Khi mở và trang cho phép viết, thêm “Hãy mở đầu cuộc trò chuyện.” vào cùng status. Trang chỉ đọc hoặc tác giả đã đóng dùng tiêu đề trung tính. |
| Đang tải / lỗi / chưa rõ lần gửi | Dùng skeleton, lý do lỗi và hành động khôi phục hiện có. Một trang công khai có cursor tiếp theo vẫn có phần dữ liệu cần tải. |

`CompactField` và CSS Web sở hữu bố cục root/reply. `FeedbackComposer` nhóm ô nhập và
nút gửi khi caller chọn compact. `EmptyState` nhận mark trang trí bằng hai icon có sẵn,
cùng chữ và trạng thái từ Discussion. Kiểm lại hai theme, 320/390/834/1440 CSS px,
chữ 100%/200%, pointer, Tab và forced-colors. Đối chiếu public empty với tải, lỗi,
phân trang và tier riêng trước khi báo đạt.

## 976. Ô soạn gạch chân và phân tầng nhận xét

[Issue #976](https://github.com/loveoverflowcom/vink/issues/976) ghi hướng chủ sản phẩm duyệt ngày
09/12/2026: ô soạn gạch chân học cách YouTube mở dần thao tác, nhận xét gốc và phản hồi phân tầng
rõ hơn. [Redesign r01](https://drive.google.com/drive/folders/1VZ-jgNPdJJmXWrZ9G7z59B_1qvvI-lBv)
là DESIGN_PROPOSED, chỉ tham chiếu hướng. Phần này thay bề mặt tonal của #849, nền đích trả lời
của #616 và nút Ưng/Trả lời tonal ở gốc. Quyền ghi, premoderation, biên nhận, nháp, phục hồi,
thứ tự provider, copy và hai tầng phẳng giữ nguyên.

```text
#feedback-region · h2 Nhận xét (Literata)
  #root-composer · nền surface-container, bo góc
    nghỉ: ô nhập một dòng cao 64px, không biểu tượng, “Chia sẻ cảm nhận của bạn…”
    mở: ô nhập tự tăng đến 8 dòng, viền focus 2px primary
      [Aa] [B · I · Liên kết · ⋯] ………… [Hủy] [Gửi]
      lý do chặn gửi · lỗi định dạng
  lỗi hoặc đối soát nếu cần · Nhận xét của bạn · Công khai · #root-list
  #thread-[id] · container vk-discussion-thread
    gốc: [avatar 44] | Tên 600 · thời gian caption → ngữ cảnh → thân Literata → Ưng · Trả lời · Gỡ
    trục phản hồi: rail 1px --vk-outline-variant qua tâm avatar gốc
      phản hồi: [avatar 32] | Tên · thời gian → Đang trả lời <tên> → thân → thao tác
      đích đang trả lời: đoạn rail 2px --vk-primary, không nền
      ô trả lời: đoạn rail 2px --vk-primary · Trả lời <tên> · Về nhận xét gốc · × → ô soạn
```

- **Ô soạn hiện hành.** Giữ cách mở dần của #976. Nền chung bao cả vùng nhập và hàng thao tác.
  Dùng font UI cho textarea và CodeMirror. Khi ô rỗng nhận focus, giữ gợi ý và chiều cao dòng
  nhập. Chữ dài hoặc xuống dòng mới tăng chiều cao. Forced-colors dùng outline Highlight.
- **Cân đối ô soạn gốc.** Chủ sản phẩm duyệt 64 px ngày 17/12/2026. Ô cách tiêu đề “Nhận xét” 16 px,
  lề chữ 20 px, bo góc 16 px, dòng chữ nằm giữa theo chiều dọc. Bấm vào không dời tiêu đề hay dòng
  chữ; chỉ thêm hàng thao tác bên dưới. Ô trả lời cùng cấu trúc, cao 48 px và lề 12 px vì thuộc nhánh.
- **Thao tác ô soạn.** Aa mở định dạng. Hủy thu gọn, giữ nháp và editor của cùng phiên,
  không gửi hoặc xóa. Bấm Gửi khi đang ghép chữ sẽ chốt IME, sau đó mở Auth theo quyền hiện có
  hoặc gửi nội dung hợp lệ. Từ 32rem trở xuống thanh định dạng xuống hàng. Từ 14rem trở
  xuống nút Gửi có hàng riêng.
- **Phân tầng.** Khi nhánh rộng từ 20rem, thân, ngữ cảnh, trạng thái và thao tác nằm trong cột
  nội dung: gốc lùi `--vk-discussion-root-author-inset` (44 + space-3), phản hồi lùi avatar 32 +
  space-3. Hẹp hơn (320/200%) thì nội dung về biên như #616. Trục phản hồi bắt đầu từ cột nội
  dung gốc, rail đi qua tâm avatar gốc. Khoảng giữa các nhánh 28px, giữa phản hồi 20px.
- **Thao tác nhận xét.** Ưng, Trả lời và Gỡ là nút chữ `on-surface-variant`, vùng nhấn 48px,
  không nền mặc định. Chỉ Trả lời đang mở (`aria-expanded=true`) dùng `secondary-container`.
  Ưng đã chọn dùng tim đầy và `--vk-primary`; pending, chưa rõ, lỗi, chỉ đọc, bị chặn và số
  đếm giữ facts cùng copy hiện có.

| Trạng thái | Trình bày |
| --- | --- |
| Nghỉ / hover | Gợi ý trên nền dịu. Aa, Hủy và Gửi thu gọn, vẫn nhận Tab |
| Focus chuột, chạm hoặc Tab | Viền 2px primary, ô trống một dòng, hiện Aa · Hủy · Gửi |
| Có chữ / định dạng | Gửi Filled; thanh B · I · Liên kết · ⋯ ngay sau Aa |
| Lỗi định dạng / gửi bị chặn | Lý do hiện dưới hàng thao tác, kể cả khi ô không có focus |
| Đang gửi / chưa rõ / biên nhận | Gửi bận trong khi chờ. Chỉ hiện khối đối soát khi chưa rõ kết quả. Không lặp trạng thái đã lưu dưới ô soạn. |
| Trả lời | Đích và ô trả lời có đoạn rail 2px primary; Trả lời gốc mở dùng secondary-container |
| Đóng / chỉ đọc | Như #722/#808: không ô soạn, thẻ nháp giữ nguyên |

| Lựa chọn ban đầu của #976 | Lý do trước khi cập nhật ô soạn |
| --- | --- |
| CHOICE-01 | **Footer mở dần (B).** Ô nghỉ chỉ có vạch. Aa/Gửi dùng clip thay vì `display:none`, nên Tab, `.focus()` và trình đọc màn hình vẫn tìm thấy; khách bấm vào ô rồi Gửi để mở Auth như trước. Lý do chặn luôn hiện cùng hàng thao tác |
| CHOICE-02 | **Phẳng + rail (A).** Bỏ nền đích trả lời; đoạn rail 2px primary cùng tiêu đề “Trả lời <tên>” và × nên tín hiệu không chỉ dựa vào màu |
| CHOICE-03 | **Underline dùng chung (A).** `CompactField` truyền `FieldVariant::Underline`; không thêm prop cho `FeedbackComposer` |
| Font khi nhập | **Literata** cho cả textarea và CodeMirror: khớp thân nhận xét đã đăng; CodeMirror trước đó dùng font mặc định monospace |

