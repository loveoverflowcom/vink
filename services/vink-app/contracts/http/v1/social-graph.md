# Social Graph · hợp đồng HTTP v1

Từ bút danh trên WorkCard, Reader, bình luận hoặc ngữ cảnh trả lời, Web mở `/@handle` từ
ref công khai của đúng tác giả. Card có đích tác phẩm riêng để hai link đều dùng được bằng
bàn phím. Người chưa có bài vẫn có Profile. Các ma trận là hợp đồng đích của #288. Hai phần cuối ghi các đường HTTP đã nối.
Owner và chuyển trạng thái nằm ở [đặc tả liên miền](../../../../../docs/domains/social-graph/architecture.md).

## Ma trận quyền và hành động

| Actor / standing | Hành động → đích | Quyết định của server tại lần đọc hoặc commit | Trạng thái/điều khiển ở Web |
| --- | --- | --- | --- |
| Khách, hoặc chưa có binding (`needs_principal`) | Đọc hồ sơ còn hiệu lực, bài công khai, list/count | Public projection theo từng trường, độc lập với cookie. Tìm/đọc không provision. | Đọc được qua SSR/no-JS. CTA dẫn tới đăng nhập/hoàn tất bút danh rồi quay lại đích nội bộ hợp lệ. |
| Chủ có phiên active | Đọc/sửa Profile của mình, giữ/đổi Handle | Own read theo session. Khi ghi, lấy principal từ phiên, so chủ, standing, lifecycle và version tại commit. | Tôi → Chỉnh hồ sơ, quyền từng trường, quota và phiên bản. Cấm self-follow. |
| Chủ active | Xem Following/Followers của mình | Đọc list và count của mình kể cả `self`, page thuộc scope own. | Có thể phân trang toàn bộ danh sách hợp lệ. |
| Thành viên active khác | Đọc Profile/list/count người khác | Public projection giống khách. Phần riêng chỉ trả quan hệ liên quan trực tiếp tới viewer và target. | Follow/Unfollow theo trạng thái đã xác nhận. Mutual chỉ cấp cho hai bên. |
| Thành viên active khác | Đặt Follow/Unfollow profile hợp lệ | Kiểm phiên, Origin, hai principal khác nhau, capability và lifecycle sau khóa. Cấm lấy follower từ body. Tác giả có 0 bài vẫn hợp lệ. | Pending tại nút, mất ACK → đọc receipt và trạng thái hiện tại. |
| Người thứ ba, kể cả admin chỉ có quyền moderation | Xem Mutual của hai người khác, sửa Profile của họ hoặc đọc trường self | Không có quyền Social tương ứng. Public views chỉ trả facts công khai. | Không có control/endpoint liệt kê Mutual người khác. |
| Thành viên active | Đọc Đang theo dõi / mở bài | Kiểm membership, Publication hiện tại và provenance trước sort/limit. Follow không mở nháp, private, pending, withdrawn hay revision cũ. | Chế độ trong Khám phá. Phân biệt chưa theo dõi ai, đã theo dõi nhưng chưa có bài đủ điều kiện, lỗi đầu trang và lỗi append. |
| Chỉ hạn chế đăng/bình luận (SOC-DEP-02) | Đọc, sửa Profile/quyền của mình, Follow và Feed | Được như active đối với các hành động Social khi có capability riêng có nguồn. Lệnh đăng/bình luận kiểm capability tại owner tương ứng. | Giữ cạnh và các control Social. Đây là trạng thái đích phụ thuộc Account. |
| Hết phiên, Identity disable hoặc App full suspension | Dùng own/viewer/Feed, ghi hoặc replay | Guard Identity/App hiện hành đóng quyền private/write. Public actor-free đánh giá riêng. Identity/DB unavailable trả lỗi riêng cho đường phụ thuộc. | Bỏ dữ liệu của phiên cũ, cung cấp trạng thái đăng nhập/hạn chế/lỗi phù hợp. |
| Mọi actor | Nhắm tới Profile đang xóa/đã xóa qua byline cũ | Kiểm fence trước resolve alias, cấp ref, bytes, đọc trang tiếp hoặc ghi cạnh. | URL hồ sơ cũ ngừng dẫn tới danh tính. Trang bài thay thế theo Publication. Bình luận hợp lệ giữ nhãn đã xóa. |

## Dữ liệu mỗi người được thấy

Các trường có quyền đọc giữ policy riêng; hai trường Đang theo dõi dùng chung một thiết lập. `self` chỉ cấp cho chủ đã xác thực. Handle chuẩn là địa chỉ
của Profile đang hoạt động. Đổi bút danh không xoay địa chỉ.

| Trường | Mặc định | Chủ chỉnh quyền | Quy tắc đọc |
| --- | --- | --- | --- |
| Bút danh | everyone | Không | Bắt buộc và luôn công khai. |
| Ảnh đại diện preset (#748, contract đích) | Chưa chọn | Quyền đọc cố định | Chỉ phát ID preset đã lưu khi được phép hiển thị danh tính. Xem [chuyển tiếp](#chuyển-tiếp-avatar-preset-748) cho `policies.avatar` cũ. |
| Bio | everyone | Có | Tùy chọn, người ngoài chỉ nhận giá trị khi được phép. |
| Ngày sinh đầy đủ | self | Có, sau gate ngày sinh | Tùy chọn. Công khai cả ngày/tháng/năm cần xác nhận chủ động, gắn với đúng giá trị/trường ở phiên bản lưu (OPEN-01). |
| Followers list | everyone | Có | Cạnh vào. Có thể phân trang dù count riêng. |
| Followers count | everyone | Có | Chỉ cấp tổng khi quyền count cho phép, dù list đang ẩn. |
| Following list + count | self | Có, trong cùng lệnh xác nhận | Cạnh ra. Chỉ cấp cùng nhau khi cả hai policy là `everyone`. A vẫn có thể xuất hiện trong Followers công khai của B khi A giữ Following riêng tư. |

| Biểu diễn | Dữ liệu được phép | Loại trừ |
| --- | --- | --- |
| Public Profile / author ref | Bút danh, current Handle và href cùng origin, giá trị công khai, liên kết list/count có quyền và tác phẩm đang public. Ref dùng chung cho card/Reader/root/reply/context/search. | Trường private và cả dấu hiệu có giá trị private, quota, version lệnh, viewer, id credential/subject. Không ghép URL bằng bút danh. |
| Own Profile | Tên, giá trị đã lưu hoặc chưa điền, quyền từng trường, version Profile, trạng thái setup và quota Handle, list/count của chủ. | Dữ liệu xác thực. Chỉ trả qua scope riêng của đúng chủ. |
| Viewer đối với một Profile | Own relationship, capability đặt trạng thái, version/thông tin đối soát được phép, Mutual giữa viewer và chủ khi có đủ hai cạnh. | Cạnh riêng giữa hai người khác, count/list self của target. Không dùng để xếp hạng công khai. |
| Đã xóa | Discussion còn được đọc có nhãn “Tài khoản đã xóa”. Trang bài theo Publication. | Không có public ref, id người cũ, ảnh hoặc link trong row, reply context, SSR hay metadata. Không suy trạng thái xóa từ lỗi mạng. |

**Ví dụ dữ liệu minh họa.** An đã công khai số Followers và giữ Following riêng. Đây là
phần Profile trong public response. Nếu An có bio/ngày sinh ở chế độ self, public body,
header và metadata phải giống trường hợp chưa điền, khi các facts công khai khác bằng nhau.

```json
{"author":{"pen_name":"An","handle":"an-may-27","href":"/@an-may-27"},"followers_count":3}
```

Trong form riêng, An thấy cả nội dung bio và quyền của trường.

```json
{"profile_version":4,"bio":{"value":"Viết về miền sông nước","visibility":"self"},"handle_setup_complete":true,"remaining_handle_changes":2}
```

Cùng lúc, viewer Bình đã Follow An và An chưa Follow lại. Phiên Bình nhận trạng thái quan hệ sau.

```json
{"target_handle":"an-may-27","following":true,"mutual":false,"pair_version":1}
```

Sau khi xóa tài khoản An, bình luận còn hiển thị nhãn tác giả như sau.

```json
{"author":{"kind":"deleted","label":"Tài khoản đã xóa"}}
```

List được phép và đọc thành công mới có trạng thái rỗng. Count được phép và đúng bằng 0 mới
hiện số 0. UI có thể bỏ control khi server không cấp quyền đọc list. Với giá trị tùy chọn,
người ngoài nhận cùng cách biểu diễn khi chưa điền hoặc bị ẩn. Chủ phân biệt được chưa điền,
đang tải, lưu lỗi và xung đột ở phần riêng. Khi count là self, bỏ cả tổng trang, total_count,
link “trang cuối” và metadata tiết lộ aggregate. Người đọc vẫn có thể tự đếm list công khai
hoặc suy Mutual từ hai cạnh công khai. Server chỉ cấp Mutual trực tiếp cho hai người trong cặp.

## Thời điểm đọc, cache và ảnh

- Mỗi page/GET/HEAD dùng một snapshot nhất quán của các fact dùng để cấp quyền, đọc cùng dữ
  liệu sẽ serialize. Request có snapshot trước commit đổi quyền có thể kết thúc theo quyền cũ.
  Snapshot lấy sau commit dùng quyền mới dù request đã vào hàng đợi trước đó. Nếu phải chờ khóa,
  đọc lại fact có thẩm quyền sau chờ. Client đã biết mutation/logout/fence loại cả response cũ
  đang bay. Bản sao đã nhận hợp lệ ngoài Vink không thể thu hồi.
- Resolve lifecycle, policy, scope và representation hiện hành **trước** `If-None-Match`.
  Chỉ cho 304 đối với đúng biểu diễn vẫn còn được đọc, validator phù hợp các byte thật.
  Nếu vừa giấu trường đã từng phát, trả body mới đã lọc. Nếu mất hẳn quyền, trả kết quả từ chối
  hoặc không còn tài nguyên. Mọi lỗi và phản hồi riêng dùng `no-store`. Public validator không
  phụ thuộc giá trị self, phiên hoặc private profile version. [READ-01](README.md#conditional-public-reads-read-01)
- HTML công khai, hydration JSON, title/description, OpenGraph, preloads, search, suggestion,
  list totals và cursor đều chỉ dùng projection public. CHOICE-05 cho phép public SSR + private
  overlay, hoặc authenticated SSR trong response riêng `private, no-store` cách ly theo request.
  Own/viewer và Feed không đi qua shared cache, IndexedDB hoặc `PublicKey::Works`. Đổi account
  kể cả A→B→A tạo generation mới. Bỏ request, page chain, receipt UI, dữ liệu form và Back cache
  của phiên cũ. Khi biết vừa thu hồi, xóa dữ liệu hiển thị liên quan ở cả tab, refetch khi
  focus/Back. Đường đọc mới có thể tiết lộ field phải revalidate trước khi hiển thị từ cache.
- Association hồ sơ → preset được cấp qua projection hiện hành, kiểm lifecycle và quyền
  đọc nội dung trước validator. Bytes WebP của catalogue dùng URL immutable khi phát hành.
  Hai loại cache có vòng đời riêng. [Chuyển tiếp preset](#chuyển-tiếp-avatar-preset-748).
  Upload và quyền đọc media cá nhân thuộc phạm vi có điều kiện của [#298](https://github.com/loveoverflowcom/vink/issues/298).

## Trang tiếp, lỗi và đối soát

Cursor bị ràng buộc với resource, target, scope public/own/viewer, mode, query, khóa sắp
và version contract. Với dữ liệu riêng, ràng buộc thêm viewer và phiên. Cursor opaque không chứa giá trị riêng
người nhận có thể giải mã. Mỗi lần đọc lại lọc quyền, lifecycle và membership hiện tại
trước LIMIT. Sai scope, hết hạn hoặc graph revision đã đổi theo CHOICE-06 thì bỏ cursor,
tải trang đầu. Với live membership, restart local khi xác nhận Follow/Unfollow, bỏ append
đang bay, refresh để thấy bài mới ở phía trên cursor. Trong cả hai cách, Back chỉ khôi
phục anchor còn được đọc. Trang lỗi không biến thành trang cuối rỗng.

| Kết quả quan sát | Ý nghĩa khi consumer xử lý |
| --- | --- |
| Thành công / no-op / replay cùng lệnh | Trả kết quả của ID đã ghi, version và trạng thái có quyền. Đối chiếu version mới nhất trước khi cập nhật nút/quota. |
| Input sai, Handle reserved/trùng, hết lượt | Lỗi trường hoặc giới hạn nghiệp vụ, transaction không trừ lượt. Giữ bản đang sửa và focus. |
| Chưa xác thực / không có quyền / target không còn đọc được | Dừng thao tác, xóa dữ liệu ngoài quyền. Đường public trả cùng footprint cho private/absent khi cần che sự tồn tại. |
| Conflict version / tái dùng command ID khác payload | Đọc lại owner/relationship và receipt. Giữ bản nháp của đúng phiên. Người dùng đối chiếu trước khi gửi ý định mới. |
| Mất ACK / timeout sau gửi | Có thể đã commit. Đọc kết quả theo command ID và state/version hiện tại. Retry cùng ID, cùng payload hoặc yêu cầu đối soát. Không gửi toggle mới. |
| Authority, DB hoặc mạng unavailable | Hiện lỗi và đường thử lại. Không giả chưa Follow, count bằng 0, tài khoản đã xóa hoặc đã lưu. |

## Địa chỉ tác giả #290

| Route | Kết quả |
| --- | --- |
| `GET /@{handle}`, `HEAD /@{handle}` | 200 hồ sơ SSR có bút danh, địa chỉ hiện hành, Bio có quyền và trang tác phẩm. Alias trả 301, `Location: /@<current>`; tên đã thu hồi trả 410, tên chưa cấp trả 404. Mọi kết quả dùng `Cache-Control: no-store`. Chỉ đọc query `cursor` trên địa chỉ hiện hành. Alias dẫn đến trang đầu. Browser quyết định fragment. |
| `GET /api/v1/authors/{handle}` | Resolver actor-free cho #292. JSON phân biệt `current`, `alias` (href đích), `missing`, `gone`. Lỗi kho hoặc đang backfill trả 503. Xem biểu diễn current ở phần hồ sơ. |
| `GET /api/v1/me/handle` | Chỉ phiên chủ đang active. Trả `principal_id`, `pen_name`, `handle`, `setup_complete`, `remaining_changes`, `version`, `aliases` và `has_public_works`. |
| `POST /api/v1/me/handle` | JSON gồm `command_id` UUID, `principal_id` của phiên đã mở form, `expected_version`, `intent` (`setup` hoặc `rename`), `handle`. So Origin, actor, standing, chủ, lifecycle và version. Thành công trả receipt gồm `command_id`, `accepted_version`, `handle`, `remaining_changes`. |
| `GET /api/v1/me/handle/receipts/{command_id}` | Receipt của lệnh đã nhận thuộc phiên chủ. Cùng ID và payload replay được. Khi mất ACK, đọc receipt và own state để lấy kết quả lệnh và trạng thái mới nhất. |

Handle canonical dài 1–40 byte, gồm `a-z`, `0-9` và một dấu nối giữa hai nhóm.
Từ dành riêng nằm trong [luật tên](../../../src/domain/handle.rs) và constraint
[registry](../../../migrations/20261124000000_author_handles.sql). Input sai trả 422.
Các lỗi 409 gồm `version_conflict`, `handle_taken`, `handle_alias_reserved`,
`handle_quota_exhausted` và xung đột nội dung với command ID đã nhận.
Đổi cùng tên sau setup là no-op có receipt. Own Handle, alias, missing, gone và lỗi dùng `no-store`.

## Hồ sơ và bút danh #292/#293

| Route | Hợp đồng hiện hành |
| --- | --- |
| `GET /api/v1/me/profile` | Phiên active đọc hồ sơ của chính mình. [Own Profile](fixtures/author.profile.own.json) gồm `principal_id`, bút danh, Bio, tám policy, `profile_version` và hai fact setup/quota Handle. `no-store`. |
| `PUT /api/v1/me/profile` | JSON `principal_id`, `expected_version`, `pen_name`, `bio` (chuỗi hoặc null), `policies` (tám trường), và `following_visibility` (`everyone` hoặc `self`) khi đổi cặp Đang theo dõi hoặc `confirmed_public_field` khi mở một quyền riêng lẻ. Actor lấy từ phiên. Principal trong payload là điều kiện của form bắt đầu lệnh. `200` trả Own Profile sau commit, `409 version_conflict` trả version quan sát được, `422 validation_failed` chỉ trường lỗi. Body sai kiểu, thiếu khóa `bio` hoặc có trường lạ như `date_of_birth` trả `422 validation_failed` với `field=body`; phiên được kiểm trước body. `no-store`. |
| `GET/HEAD /api/v1/authors/{handle}?cursor=…` | Actor-free. [Current](fixtures/author.profile.current.json) giữ `author` và `has_public_works`, bổ sung `bio` nếu có quyền và đã điền. `publications` có `state: page`, tối đa 12 `works` và `next_cursor` nếu còn trang. `state: restart` yêu cầu mở trang đầu khi cursor sai hoặc thuộc địa chỉ khác. Mỗi item luôn có `work_id`, `title`, `tags` (#587, [Có tác phẩm](fixtures/author.profile.works.json)); `excerpt` và `first_published_at` chỉ có khi đọc được từ publication hiện hành. |

Profile dùng lại parser bút danh (trim, NFC, 1–80 ký tự). Bio tối đa 500 ký tự Unicode, bỏ
khoảng trắng hai đầu, giữ xuống dòng và chuẩn hóa CRLF thành LF. Chuỗi trống xóa Bio. Tám
policy và giá trị Bio lưu cùng transaction với bút danh. Version mới kiểm độc lập với Handle.
Theo [#724](https://github.com/loveoverflowcom/vink/issues/724), luôn dựng PUT của một trường
nội dung từ hồ sơ hiện hành và ý định đã chốt của chính trường đó. Sau `409`, Web đọc Own Profile
và thử lại tối đa một lần với version mới. Giữ nguyên những trường khác theo bản vừa đọc. Sau mất
phản hồi, đọc lại Own Profile giúp biết trạng thái hiện hành. Chỉ phản hồi `200` của chính lần ghi
xác nhận lần ghi đó. Web giữ chữ và yêu cầu chủ động thử lại nếu kết quả còn bất định.

Theo #714, `following_visibility` phải khớp cả hai field `following_list` và
`following_count`. Cả hai chiều gửi giá trị đích và phiên bản hiện hành. Chỉ mở công khai mới hỏi lại. Cặp truyền lên
khác nhau hoặc ý định không khớp trả `422` với `field=policies`. Trường Following vắng được
diễn giải thận trọng là `self`. Bản ghi legacy mixed chiếu thành `self` cho cả hai trường;
lần lưu hợp lệ sau đó chuẩn hóa cặp dưới cùng fence của Principal và CAS.
Giới thiệu và hai quyền Người theo dõi cho phép ẩn ngay. Khi chuyển từ `self` sang
`everyone`, gửi đúng một `confirmed_public_field` (Protobuf trường 8 hoặc JSON) bằng
`bio`, `followers_list` hoặc `followers_count`. Không gửi cùng `following_visibility`.
Thiếu, sai, thừa xác nhận hoặc mở nhiều mục trả `422` với `field=policies`.
Phiên bản cũ trả `409`, cần đọc lại rồi chọn lại. Ngày sinh vẫn chỉ có policy `self`.
Ảnh preset dùng lệnh riêng, không mở quyền ảnh cũ bằng PUT hồ sơ.

**Item tác phẩm trên hồ sơ (#587).** Chỉ tác phẩm còn publication pointer của đúng chủ hồ sơ
mới vào trang; set-private, rút hoặc ẩn bài gỡ pointer nên bài và trích đoạn biến mất cùng
lần đọc. Item dùng cùng projection với WorkCard của Khám phá, gồm một query trang và hai lượt
đọc batched snapshot/catalog, không đọc riêng từng bài:

| Field | Quy tắc |
| --- | --- |
| `work_id`, `title` | Bắt buộc, như trước #587. Nhan đề lấy từ revision đang công khai. |
| `excerpt` | Tùy chọn, trích từ revision đang công khai, không bao giờ từ bản nháp. Giữ xuống dòng của thơ. Bỏ field khi revision không có chữ sau nhan đề. |
| `first_published_at` | Tùy chọn, RFC 3339. Chỉ có khi lịch sử Publication ghi mốc `exact`. Bỏ field với bài legacy hoặc chưa rõ lịch sử, không thay bằng `published_at` của pointer. |
| `tags` | Luôn có. Thẻ đang hoạt động của metadata snapshot gắn với publication, dạng trước rồi chủ đề, như `WorkCard.tags`. `[]` khi publication không có snapshot. |
| `stats` | Tùy chọn. Tổng Thấm, Nhận xét và Lượt xem công khai như `WorkCard.stats` (#1191). |

Item không mang byline (trang đã nêu tác giả) hay `published_at` của pointer. Client trước #587 bỏ qua field mới; client mới đọc item chỉ có nhan đề
như mọi field tùy chọn đều vắng.

Lấy Handle, lifecycle, Bio đã lọc và bài đang public cùng một snapshot PostgreSQL. Trang
lọc ownership và publication pointer trước LIMIT. Cursor thuộc địa chỉ canonical công khai,
sắp mới nhất theo thời điểm và WorkId, mang vị trí của bài đã xuất hiện. Current JSON dùng
`private, no-cache` và validator từ byte đã serialize. Bio bị ẩn hoặc chưa điền đều bỏ field.
SSR công khai dùng cùng projection và `no-store`. Dữ liệu own chỉ tải sau xác thực trong Web.

**Author attribution v1.** Các card, publication/Reader, bình luận gốc, trả lời và
`reply_to` của bình luận công khai mang [`author`](fixtures/author.attribution.json).
`linked` mang `pen_name`, Handle hiện hành và `href` cùng origin. `deleted` chỉ mang nhãn
“Tài khoản đã xóa”. `unavailable` mang nhãn văn bản và dừng tại đó. Ref đến từ Principal ở
cùng snapshot với item; bản thân tác phẩm, revision và comment ID giữ vai trò riêng.
`author_display_name` cũ chiếu từ cùng dữ liệu đã lọc. Client cũ cho phép trường mới tiếp tục
vẽ nhãn an toàn. Client cũ kiểm schema Discussion nghiêm ngặt từ chối payload mới. Web mới
đọc dữ liệu legacy dưới dạng chữ, và bỏ liên kết khi biến thể hoặc href chưa được xác nhận.
Reader thay thế theo O-17 tiếp tục dùng nhãn đã lọc.

## Chuyển tiếp avatar preset #748

[SOC-AVATAR-01](../../../../../docs/domains/social-graph/README.md#soc-avatar-01) dùng
cùng hàng Profile, version và khóa chính chủ như PUT Bio. Catalogue Pilot B r1 là nguồn ID,
tên và SHA-256 của hai bản WebP. Own Profile bổ sung `avatar_picker` gồm
`current` (mẫu hiện hành hoặc `null`), `has_selection` (có lựa chọn để bỏ, kể cả khi
không resolve được) và `legacy_notice` (chỉ chính chủ). Client Web cũ đọc được tám policy;
Web mới chỉ mở picker khi có `avatar_picker`.

| Route | Hợp đồng |
| --- | --- |
| `GET /api/v1/me/profile/avatar/catalogue` | Phiên active. Trả danh sách mẫu hiện được chọn mới, theo thứ tự manifest. Mỗi mẫu có `id`, `url_128`, `url_256`, `name`, `accessible_name`, `collection`, `retired`. `no-store`. |
| `PUT /api/v1/me/profile/avatar` | JSON `principal_id`, `expected_version`, `command_id` UUID khác rỗng và khóa bắt buộc `avatar_id`. ID đang phát hành đặt ảnh, `null` bỏ ảnh. Trường lạ hoặc ID chưa được cấp quyền chọn trả `422`. Tranh chấp version trả `409 version_conflict`. `200` trả `command_id`, `accepted_version` và `profile` hiện hành. `no-store`. |
| `GET /api/v1/me/profile/avatar/receipts/{command_id}` | Chính chủ tra receipt của lệnh avatar mới nhất. Trả cùng shape với PUT hoặc `404` nếu receipt đã bị thay hoặc chưa có. `no-store`. |

Controller giữ nguyên ID lệnh, version và payload để đối soát mất ACK. App giữ dấu vân
tay của payload và version đã nhận của lệnh avatar mới nhất trên hàng Profile, cùng giao
dịch với giá trị mới. PUT lại cùng lệnh trả receipt đó. Cùng ID lệnh với nội dung khác
trả `422 idempotency_key_reused` khi receipt còn lưu. Nếu một lệnh avatar khác đã thay
receipt, version cũ chặn ghi lại. Receipt không chứa lịch sử mẫu, URL hay bytes.

Public `linked` và tài khoản của phiên active chỉ thêm `avatar` khi resolve được preset,
gồm ID và hai URL gốc tương đối có hash. Các dạng `deleted`, `unavailable`, alias và
gone dùng shape hiện hành. Không chiếu legacy notice, receipt hay lựa chọn chưa resolve
ra public. Trong projection chưa xác minh lại từ cache, Web giữ fallback neutral.

| Tình huống | Kết quả cần giữ khi chuyển tiếp |
| --- | --- |
| Hồ sơ cũ `everyone` | Chưa chọn preset. Giữ fallback. Mặc định cũ chỉ mô tả policy, không tạo liên kết tới ảnh. |
| Hồ sơ cũ `self` | Chưa chọn preset. Giữ fallback. Giữ dấu hiệu riêng để chính chủ thấy thông báo preset sẽ công khai trước lần đầu chủ động chọn và lưu. Guest, người khác và cache công khai nhận cùng biểu diễn như hồ sơ chưa chọn. |
| Hồ sơ mới hoặc chưa từng chọn | Chưa chọn preset. Giữ fallback; đăng ký và thao tác trên trường khác không chọn ảnh. |
| PUT cũ thiếu ý định avatar preset | Giữ ID preset và trạng thái thông báo. Client cũ phải tiếp tục nhận `policies.avatar` và gửi đủ tám khóa. Ví dụ chính chủ phiên hiện hành đọc hồ sơ legacy `self`, rồi gửi PUT chỉ sửa Bio với version đúng và policy như đã đọc. Bio đổi qua CAS, preset và dấu hiệu `self` giữ nguyên. Khóa legacy không điều khiển quyền của preset. |
| Chủ chọn ID hợp lệ và bấm Lưu ảnh | Ghi riêng ý định đặt ảnh dưới fence và version của Profile. Preview, Hủy, và lần lưu thất bại không thay đổi giá trị. Với legacy `self`, chỉ sau commit đặt preset đầu tiên thì mới kết thúc thông báo. Quyền đọc preset đã lưu đến từ lifecycle và danh tính hiện hành. |
| Chủ bỏ lựa chọn rồi bấm Lưu ảnh | Ý định xóa tường minh đưa ID về trạng thái chưa chọn và giao diện về fallback. Phân biệt với payload cũ không gửi ý định. Xóa ảnh không khôi phục trạng thái phải báo lại thông tin đã được trình trước lần lưu đầu. |
| Phiên cũ, đổi tài khoản hoặc version cũ | Hợp đồng phiên, Origin, principal và CAS tiếp tục áp dụng. Hết quyền thì từ chối. Version cũ thì báo xung đột, đọc lại trước lần gửi mới. Đổi generation bỏ preview, ACK và read của phiên cũ. Mất ACK đối soát kết quả cùng scope trước khi retry. |
| Danh tính neutral/unavailable/ẩn danh hoặc đã xóa | Chỉ dùng biểu diễn hiện có cho biến thể đó. Không cấp ID preset, URL hay dấu hiệu từng có ảnh. Đã xóa giữ nhãn “Tài khoản đã xóa” nếu ngữ cảnh còn được phép đọc. |
| Mẫu retired | Chặn lượt chọn mới. Hồ sơ đã lưu ID vẫn resolve khi bytes còn phát hành. |
| Mẫu bị gỡ bắt buộc hoặc ID không resolve | Dùng fallback; không phát URL cũ qua projection mới, không tự chuyển sang một ID khác, không tái cấp ID đã dùng. |

PUT Profile hiện hành tương đương giữ nguyên avatar. PUT Avatar dùng command riêng để
không gửi lại Bio, bút danh hoặc policy. Cả hai đi qua cùng fence của principal và
dùng chung `profile_version`. Migration giữ nguyên policy legacy và không backfill mẫu.

PostgreSQL chỉ lưu ID logic hiện hành cho lựa chọn ảnh. Catalogue giữ ID bền, cả ID đã nghỉ
hoặc bị gỡ. Đổi bytes cùng căn tính tạo URL mới; một căn tính khác dùng ID mới. Local và
Cloudflare Pages dùng cùng bytes WebP và đường dẫn ứng dụng trung lập. Thêm mẫu giữ nguyên URL
các mẫu khác. Xem [owner kiểm chứng theo lát](../../../../../docs/domains/social-graph/implementation.md#avatar-preset-748).

## Theo dõi tác giả và danh sách quan hệ #294

- **Tóm tắt trên Public Profile.** `GET /api/v1/authors/{handle}` ([Current](fixtures/author.profile.current.json)) bổ sung `relationships` theo quyền đọc từng mục (`followers_count` và `followers_href` theo quyền độc lập; `following_count` và `following_href` được cấp hoặc bỏ cùng nhau). Bỏ `relationships` khi mọi trường đều ẩn.

| Route | Kết quả và cache | Lỗi chính | Fixture |
| --- | --- | --- | --- |
| `GET/HEAD /api/v1/authors/{handle}/followers` | `200` `PublicRelationshipList::Page` (`private, no-cache`, `ETag`/`304`); `alias`/`restart` dùng `no-store`. Thí điểm PR 01 (#886) hỗ trợ song song JSON & Protobuf (`Vary: Accept`, `ETag` riêng theo codec). | `403 relationship_list_private` (kiểm trước cursor và trước `If-None-Match`), `404`, `406`, `410 profile_gone`, `422`, `503` | [public list](fixtures/author.relationship.list.public.json), [pb page](fixtures/follow.public_followers.page.pb), [private](fixtures/error.relationship_list_private.json), [gone](fixtures/error.profile_gone.json) |
| `GET/HEAD /api/v1/authors/{handle}/following` | Như trên cho cạnh ra (chưa bật Protobuf ở PR 01; thuộc PR 03) | Như trên | Như trên |
| `GET /api/v1/authors/{handle}/relationship/me` | `200` `no-store`: `kind=self` (`can_follow=false`, `own_relationships` gồm đủ số, href hai hướng và thiết lập hiệu lực `following_visibility`) hoặc `kind=other` (`can_follow`, `following`, `mutual`, `pair_version`, `accepted_order`) | `401`, `403 actor_unavailable`, `404`, `410 profile_gone`, `503` | [viewer me](fixtures/author.relationship.me.json) |
| `PUT /api/v1/authors/{handle}/relationship/me` | Body `{command_id, expected_order, following}` (`deny_unknown_fields`, kiểm `Origin` và phiên trước body); `200` `no-store` trả `outcome` (`accepted` / `replayed`), state mới, `committed` khi replay và `relationships`. Thí điểm PR 01 (#886) hỗ trợ song song `application/json` và `application/protobuf` ([follow.proto](proto/vink/product/follow/v1/follow.proto), [ADR](../../../../../docs/architecture/protobuf-api-contracts.md)). | `401`, `403 self_follow` / `actor_unavailable`, `406`, `409 target_unavailable` / `version_conflict` (kèm `error.follow`), `410 profile_gone`, `413`, `415`, `422 follow_key_reused` / `validation_failed`, `503` | [set](fixtures/author.relationship.set.json), [pb set](fixtures/follow.set_follow.response.accepted.pb), [self](fixtures/error.self_follow.json), [conflict](fixtures/error.follow_version_conflict.json), [key reused](fixtures/error.follow_key_reused.json) |
| `GET /api/v1/me/follows/receipts/{command_id}` | `200` `no-store`: `committed` tại thời điểm nhận lệnh và `observed` hiện hành | `401`, `403 actor_unavailable`, `404`, `422`, `503` | [receipt](fixtures/author.follow.receipt.json) |
| `GET /api/v1/me/follows/membership?handles=…` | `200` `no-store`: tối đa 50 canonical handle, trả trạng thái `following`/`mutual`/`pair_version`/`accepted_order` cho handle còn hiệu lực (bỏ self/missing/retired) | `401`, `403 actor_unavailable`, `422 handles`/`query`, `503` | [membership](fixtures/author.follow.membership.json) |
| `GET /api/v1/me/relationships/followers` | `200` `no-store`: `OwnRelationshipList` cho chủ đã xác thực (kể cả khi policy là `self`), mỗi người kèm `mutual`; sai scope cursor trả `state=restart` | `401`, `403 actor_unavailable`, `422`, `503` | [own list](fixtures/author.relationship.list.own.json) |
| `GET /api/v1/me/relationships/following` | Như trên cho cạnh ra | Như trên | [own list](fixtures/author.relationship.list.own.json) |

Cursor Follow v2 chỉ mang mốc cạnh ngẫu nhiên và phạm vi, không chứa thời điểm theo dõi.
Mốc được tra lại sau khi kiểm quyền trong cùng snapshot; mốc không còn thuộc danh sách hiện
hành trả `restart`. Cursor riêng không dùng qua lần xác thực khác, kể cả cùng PrincipalId.

## Đang theo dõi #296

`GET/HEAD /api/v1/me/following-feed` dùng actor do phiên xác thực cung cấp. Mọi kết quả
mang `Cache-Control: private, no-store`. Server xử lý quyền hiện tại cả khi nhận
`If-None-Match`; route này không phát validator. Phiên vắng/hết hạn trả 401. Phiên
bị từ chối hoặc hồ sơ actor không còn hiệu lực không nhận dữ liệu Feed. Khi tắt Feed,
endpoint trả 404 với cùng quy tắc cache.

| Query | Kết quả |
| --- | --- |
| Không có tham số | `state: page`, tối đa 12 thẻ mới nhất. |
| `around=<WorkId>` | Mở một trang từ thẻ còn đúng quyền, gồm thẻ đó. Nếu thẻ không còn đủ điều kiện, trả trang đầu theo quyền hiện hành. |
| `cursor=<token>` | Trang sau mốc. Token lỗi, thuộc phiên khác hoặc neo đã mất quyền trả `state: restart`. |
| `cursor=<token>&seen=<uuid,uuid,…>` | Trang sau mốc và `retained` gồm các thẻ trong `seen` còn đúng quyền, bằng cùng snapshot. |
| `seen=<uuid,uuid,…>` | `state: checked` và `retained` cho một batch độc lập, tối đa 48 WorkId phân biệt. |

Phản hồi 200 kèm `X-Vink-Feed-Return-Scope`, dấu điều hướng riêng của phiên
hiện tại. Client có thể gửi lại dấu đã lưu cùng `around`; khi dấu khác phiên
hiện tại, server trả trang đầu. Dấu này không cấp quyền đọc. Mọi yêu cầu
`around` vẫn kiểm quyền của phiên hiện hành và quyền của từng tác phẩm.

`page` gồm `viewer`, `has_following`, `works`, `retained` (rỗng nếu không
revalidate) và `next_cursor` (null ở cuối). `checked` gồm `viewer` và `retained`.
`viewer` là PrincipalId xác thực để Web kiểm scope của response. `has_following`
là phép kiểm tồn tại cạnh active tới hồ sơ còn hoạt động. Mỗi thẻ dùng shape `WorkCard`
của API tác phẩm, trong đó `published_at` của riêng representation này là mốc công
khai lần đầu `exact`. Tiêu đề, trích đoạn, tác giả và thẻ đến từ projection hiện hành.

Sắp giảm dần theo `(first_published_at, WorkId)`. Cursor v1 chứa khóa tác phẩm công
khai và MAC gắn phiên, actor, representation, query cố định, thứ tự và page size.
`q`, `tag`, `mode` và tham số query lạ đều trả 422 ở endpoint Feed. Client chỉ trao
cursor trong request API và bắt đầu lại sau thay đổi Follow đã được xác nhận.

## Tìm và gợi ý tác giả #295

`GET /api/v1/authors?q=&limit=&cursor=` (và `HEAD`) trả một trang
[author ref công khai](fixtures/authors.search.json). Query trống gợi ý hồ sơ có
Handle hiện hành theo thứ tự ASCII của Handle. Từ khóa thường khớp phần đầu bút danh
gập dấu/hoa thường hoặc phần đầu Handle. `@handle` khớp chính xác Handle hiện hành,
không phân biệt hoa thường ASCII. URL Handle cũ tiếp tục đi qua resolver #290.
Cỡ trang mặc định 12 và giới hạn 24. Cursor buộc vào bộ lọc và thứ tự này, chỉ mang
vị trí từ Handle công khai. Cursor sai trả `422` cho trường `cursor`, client quay về
trang đầu. Lỗi kho hoặc cổng backfill chưa mở trả `503`. Mọi kết quả dùng `no-store`.

Projection lấy hồ sơ còn Handle trong một snapshot. Khách và thành viên nhận cùng
danh sách, thứ tự và cursor. Client hydrate nút Theo dõi từ API membership riêng của
Graph #294. Kết quả công khai chỉ chứa `pen_name`, `handle`, `href` và cursor trang
nếu có. Đặc tả lựa chọn sản phẩm nằm ở [SOC-OPEN-05/06](../../../../../docs/domains/social-graph/architecture.md#lựa-chọn-sản-phẩm-và-phụ-thuộc).
