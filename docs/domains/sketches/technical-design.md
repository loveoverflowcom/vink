# Nét · thiết kế kỹ thuật

Trang này đề xuất **nơi lưu, mô hình nội dung, thẻ, API, quyền và cách kiểm** của Nét. Quy tắc sản phẩm ở
[trang miền](README.md), quyền và vòng đời ở [đặc tả bản thử](specification.md), giao diện ở
[LayoutSpec](layout.md). Việc viết mã thuộc các lát của [#1510](https://github.com/loveoverflowcom/vink/issues/1510).

| Chiều | Trạng thái |
| --- | --- |
| Kiến trúc | `DESIGN_PROPOSED`. App áp dụng NET-TD-01, 02, 03 và 05. Web áp dụng NET-TD-04 |
| Sản phẩm | [VDR-SKETCHES@r3](../../decisions/proposals/sketches/VDR-SKETCHES.r3.toml) đã [ký](../../decisions/signoffs/sketches/VDR-SKETCHES.r3.toml) ngày 02/01/2027. Bản này chốt danh mục thẻ riêng (C5), 1–4 thẻ mỗi bài (C6), đoạn có vai trò (C7) và lời mời cuối là trường riêng (C8) |
| Triển khai | App có CLI, PostgreSQL và hai API đọc. Web đọc liền ở `/sketches/:id/:slug`. Thẻ mở `/sketches?tag=…`. Tab `/sketches` và trang đọc cùng dùng API danh sách. Viết thử mở `/desk/new?sketch=<UUID>`. Trang viết mới chỉ tải đề bài từ `ending` sau khi xác nhận phiên |
| Bằng chứng | [Test PostgreSQL](../../../services/vink-app/tests/postgres/sketches.rs) và [kiểm thuần](../../../services/vink-app/src/domain/sketches/tests.rs). Kết quả theo SHA ở [#1518](https://github.com/loveoverflowcom/vink/issues/1518). Trang đọc Product dùng dữ liệu tổng hợp ([#1519](https://github.com/loveoverflowcom/vink/issues/1519)). Chưa kiểm nội dung thật |

## Các lựa chọn

| ID | Câu hỏi | Chọn | Điều làm đổi lựa chọn |
| --- | --- | --- | --- |
| NET-TD-01 | Lưu nội dung ở đâu | PostgreSQL của App, nhập từ tệp ngoài repo | Chủ sản phẩm chấp nhận chữ công khai trên GitHub từ lúc mở PR |
| NET-TD-02 | Thẻ của Nét | [Danh mục riêng, dùng lại phần xử lý chữ tiếng Việt](#thẻ) | Có màn hình thật cần đi từ một thẻ Nét sang tác phẩm Văn đàn |
| NET-TD-03 | Một nguồn cho nhiều cách đọc | [Khung gồm các đoạn có vai trò](#mô-hình-nội-dung), không lưu mẫu hiển thị | Buổi thử đọc cho thấy cần mẫu do người soạn chọn |
| NET-TD-04 | Lọc ở đâu | Một hàm thuần trên danh sách đã tải, dùng chung cho máy chủ và trình duyệt | Danh sách công khai vượt một trang 24 bài |
| NET-TD-05 | Có cần service, crate hay hàng đợi mới không | Không | Một bên khác ngoài App cần cùng quy tắc |

## Ranh giới mã

Mũi tên chỉ chiều được phép gọi tên. Không có chiều ngược lại.

```text
services/vink-app
  http/sketches, cli/sketch ──► application/sketches ──► domain/sketches
                                          │
                                          └─► domain/taxonomy (TagLabel)
  persistence/sketches ──► application/sketches, error, moderation_directory, principal

apps/vink-web
  pages/sketch_list, pages/sketch ──► sketches ──► contract
           └────────────────────────► api/sketches, vink-ui
  pages/desk/sketch_prompt ──► api/sketches

apps/vink-preview/leptos ──► vink-ui, vink-patterns
```

| Câu hỏi của [thiết kế vật lý](../../../.agents/skills/vink-architect/references/physical-design.md) | Trả lời |
| --- | --- |
| Ai đang biết quá nhiều | Nếu nhét Nét vào `works`, mọi truy vấn tác phẩm, Thấm, Lưu, Ấn và xếp hạng phải biết loại trừ Nét. Nếu nhét thẻ Nét vào `tags`, bảy nơi đọc thẻ phải biết phạm vi của thẻ |
| Phần nào bị cắt bỏ | Nét không đọc `works`, `tags`, `publications`. Văn đàn, Reader và danh sách Bàn viết không đọc Nét. Chỉ [hộp đề bài](../../../apps/vink-web/src/pages/desk/sketch_prompt.rs) ở trang viết mới cần bản công khai theo ID |
| Kiểm được gì riêng | Kiểm cấu trúc tài liệu, quyết định đăng, đếm và sắp xếp thẻ bằng hàm thuần. Kiểm giao dịch rút bằng PostgreSQL |
| Chi phí mới | Sáu bảng, một view và một port SketchStore để application không biết SQL. Không thêm crate hay service |

- `domain/sketches` kiểm cấu trúc và quyết định đăng bằng các giá trị thuần. Chỉ phần quản lý thẻ dùng `TagLabel`, slug và khóa tìm kiếm. Không gọi luật phân loại tác phẩm.
- [Bảng levels](../../../services/vink-app/src/persistence/levels.rs) không cho module lệnh khác mượn lệnh Nét.
  [Adapter](../../../services/vink-app/src/persistence/sketches.rs) lấy ghế hoặc bổ nhiệm ở `moderation_directory`, khóa trạng thái tài khoản qua `principal`. Không dùng quy trình duyệt Work.
- Ở Web, [bảng levels](../../../apps/vink-web/src/levels.rs) có từ #1531 chốt `contract` không gọi lên module phía trên. #1519 thêm
  hàng `sketches` chỉ gọi `contract`, và `contract` không gọi lại `sketches`.
- [#1532](https://github.com/loveoverflowcom/vink/pull/1532) đã dời phần đọc công khai của Web sang các module mới. [Trang đọc](../../../apps/vink-web/src/pages/sketch.rs) dùng
  [resource theo ID](../../../apps/vink-web/src/api/sketches.rs) bên ngoài cache tác phẩm. SSR lấy bản đang công khai và hai Nét khác trong cùng một truy vấn, dùng kết quả đó để quyết định chuyển hướng và dựng HTML. Khi chuyển bài trong trình duyệt, Web gọi API chi tiết rồi đọc danh sách cho mục Nét khác. Lỗi danh sách vẫn cho đọc bài.
- [Danh sách](../../../apps/vink-web/src/pages/sketch_list.rs) và [trang đọc](../../../apps/vink-web/src/pages/sketch.rs) dùng chung [hàm tạo link thẻ](../../../apps/vink-web/src/sketches.rs). Product không nhập thành phần của Preview.

## Mô hình nội dung

| Khái niệm | Nghĩa | Giữ ở đâu |
| --- | --- | --- |
| Nét | Danh tính bền vững của một bài | `sketches` |
| Bản | Nội dung bất biến đã nhập, có số thứ tự và mã băm | `sketch_revisions` |
| Khung | Một nhịp đọc, có ID ổn định | Trong tài liệu của bản |
| Đoạn | Phần nhỏ nhất của khung, có vai trò | Trong tài liệu của bản |
| Nguồn | Ghi công công khai cho câu trích, ảnh, tài liệu | Trong tài liệu của bản |
| Thẻ của bài | Liên kết có thứ tự từ bản tới thẻ | `sketch_revision_tags` |
| Công khai | Bản nào đang được đọc, hoặc đã rút | `sketch_publications` |
| Nhật ký | Ai nhập, duyệt, rút, lúc nào, vì sao | `sketch_events` |
| Việc ở cuối bài | Lời mời sau khung cuối | Trong tài liệu của bản |
| Ảnh | Chưa có trong bản thử, thêm bằng `schema_version` sau | Chưa có |

[Tệp nhập mẫu tổng hợp](../../../services/vink-app/tests/fixtures/sketch.json) chứa `id` UUID, `revision` nguyên dương tăng dần,
`title`, `description`, `lang` (mã ngôn ngữ chữ thường), `slug` (ASCII thường và số, nối bằng gạch ngang),
`tags` (mảng UUID theo thứ tự) và `document`. Schema v1 không nhận trường lạ. Dùng `ai_assistance` để ghi
phần hỗ trợ được phép công khai, `none` nếu không có. Nếu ghi URL nguồn, dùng HTTPS.

- **Vai trò thay cho mẫu hiển thị.** #1510 lưu `template` là `opening`, `detail` hoặc `commentary`. Cách đó trộn giao diện
  vào nội dung. Tài liệu chỉ cần biết đoạn nào là lời của tác phẩm (`work`) và đoạn nào là lời của ban biên tập (`editor`).
  Trình đọc tự suy ra khung mở đầu từ vị trí và khung trích từ vai trò.
- Đoạn `work` bắt buộc có `source`. Máy chặn được câu trích thiếu nguồn, không chỉ dựa vào người duyệt.
- `verse` giữ xuống dòng và khổ thơ. Chữ thuần Unicode. Từ chối HTML và giữ nguyên các ký tự Markdown như chữ thường, không diễn giải thành định dạng.
- Giọng đọc sau này đọc `blocks` theo thứ tự và phân biệt được lời tác phẩm với lời bình. Ảnh và chuyển động gắn theo ID
  khung, không đổi chữ. Bản thử không thêm trường trống cho các phần đó.
- `ending.kind` là danh sách đóng trong mã, [không suy từ tên thẻ](#việc-ở-cuối-bài).
- Nhan đề, mô tả, slug, ngôn ngữ, câu mở đầu và số khung là cột riêng để danh sách không phải đọc tài liệu.

**Giới hạn đang kiểm khi nhập** 2–8 khung, mỗi khung tối đa 600 ký tự, cả tệp JSON UTF-8 tối đa 32 KiB, nhan đề 120 ký tự, mô tả 200 ký tự,
1–4 thẻ, tối đa 8 nguồn. Bài dài hơn nên để sau bản thử và chỉ có đọc liền. Đếm ký tự theo cụm tự vị. Đối chiếu lại khi có nội dung thật của #1515.

### Việc ở cuối bài

r3 B6 giữ mọi Nét của bản thử kết bằng Viết thử. Giữ nguyên, vì số “bấm tiếp” của cả sáu bài cần cùng một nghĩa. Nhìn dài hơn thì
lời mời này không hợp với mọi bài.

| Loại bài | Viết thử hợp không | Hướng sau bản thử |
| --- | --- | --- |
| Kỹ thuật, phân tích, trích dẫn | Hợp, người đọc vừa thấy một cách viết | `write_prompt` |
| Ngẫu hứng, sáng tác | Hợp vừa phải | `write_prompt` hoặc `none` |
| Tiểu sử, giai thoại, giải thưởng, tin tức | Dễ gượng | `read_sketch` dẫn tới một Nét khác, hoặc `none` |

Người soạn chọn `ending.kind` cho từng bài. Thêm một loại mới là thêm một biến thể trong mã, kèm cách hiển thị và cách đếm.
Trình đọc không bao giờ rẽ nhánh theo thẻ. Sáu bài của bản thử nên phần lớn thuộc nhóm
hợp với Viết thử, kèm một bài tiểu sử hoặc giải thưởng để biết lời mời có gượng thật không.

## Dữ liệu

[Migration của App](../../../services/vink-app/migrations/20270119000000_sketches.sql) là nguồn cấu trúc bảng, khóa và trigger.
`sketch_cards` chỉ đọc bản đang công khai, kể cả khi có bản mới chờ duyệt. Mỗi API dùng một câu SQL
để lấy cả thẻ theo thứ tự. Chỉ trang chi tiết lấy `document`. Ngày tính theo giờ Việt Nam.

- Mã băm SHA-256 của JSON tuần tự hóa lại từ kiểu đã kiểm bao gồm ID, revision, slug, nhan đề, mô tả,
  ngôn ngữ, ID thẻ theo thứ tự và tài liệu. Không chuẩn hóa chữ trong bài. Đổi thẻ cần bản mới và duyệt lại.
- Phiếu quyền và ghi chú nội bộ ở nơi lưu riêng của Admin. Không đưa vào tệp, lệnh, log hay Git.
  Nhật ký giữ ID người thực hiện, vai trò, phiên bản liên quan, thời điểm, tài khoản DB và lý do rút.
- Bảng đếm của [#1523](https://github.com/loveoverflowcom/vink/issues/1523) chỉ cần tham chiếu `sketches (id)`.

**Lùi bản.** Migration chỉ thêm đối tượng, không backfill. Rút bài bằng lệnh trên App hiện hành trước khi gỡ tính năng.
Binary cũ báo `diverged` trên DB đã nâng cấp, không chuyển lưu lượng sang đó. Không sửa lịch sử migration.
Theo [quy trình PostgreSQL](../../../services/postgres/README.md), nếu cần schema trước Nét, khôi phục bản sao lưu
trước migration vào DB riêng, đối soát thay đổi phát sinh, áp lại biên nhận xóa và kiểm recovery fence, readiness,
Văn đàn, Bàn viết cùng URL bài đã rút trước khi đổi đích. Giữ DB hiện hành và lịch sử rút.
Khi khôi phục bản sao có bảng Nét, đối soát con trỏ với lịch sử rút mới nhất **trước khi mở phục vụ**.
Biên nhận xóa tài khoản và tác phẩm không bao hàm việc rút Nét.

## Thẻ

### Mã hiện có nói gì

| Bằng chứng | Ở đâu | Hệ quả nếu thẻ Nét vào chung bảng |
| --- | --- | --- |
| `facet` chỉ nhận `form` hoặc `theme`, khóa bằng CHECK và khóa ngoại ghép ở các bảng nháp và snapshot | [`20261108000000_work_taxonomy.sql`](../../../services/vink-app/migrations/20261108000000_work_taxonomy.sql) | “Nguyễn Du” hay “Nobel Văn học” không phải dạng bài cũng không phải chủ đề |
| Facet lạ làm cả lần đọc thành lỗi toàn vẹn | [`persistence/taxonomy/mod.rs`](../../../services/vink-app/src/persistence/taxonomy/mod.rs), hàm `facet` | Thêm facet thứ ba rồi lùi bản App thì danh mục thẻ của Văn đàn hỏng theo |
| Danh sách, gợi ý và phân giải slug đọc mọi thẻ `active` | [`persistence/taxonomy/query.rs`](../../../services/vink-app/src/persistence/taxonomy/query.rs) | Thẻ Nét hiện ở ô Chủ đề của Bàn viết và sheet Lọc thẻ |
| Sitemap liệt kê mọi thẻ `active` | [`persistence/sitemap.rs`](../../../services/vink-app/src/persistence/sitemap.rs) | Trang `/tags/…` rỗng của thẻ Nét được gửi cho máy tìm kiếm, kể cả khi bài chưa đăng |
| Tác giả và bot gửi ID thẻ, App chỉ kiểm facet và trạng thái | [`persistence/taxonomy/assignment.rs`](../../../services/vink-app/src/persistence/taxonomy/assignment.rs) | Gọi thẳng API là gắn được thẻ Nét cho tác phẩm |
| Tác phẩm có tối đa một dạng bài và ba chủ đề gốc, chủ đề có hai cấp, AI chỉ gắn chủ đề con | [TAG-FR-02](../discovery/README.md#tag-fr-02), [phân loại V2](../discovery/taxonomy-v2.md) | Các luật này không có nghĩa với thẻ biên tập phẳng |
| Nhãn, slug và khóa tìm kiếm là kiểu thuần, không biết facet | [`domain/taxonomy/text.rs`](../../../services/vink-app/src/domain/taxonomy/text.rs) | Dùng lại được ngay, không cần chung bảng |

### So ba phương án

| Tiêu chí | A · Dùng chung hoàn toàn | B · Chung bảng, thêm phạm vi | C · Danh mục riêng, dùng lại xử lý chữ |
| --- | --- | --- | --- |
| Đúng nghĩa | Sai. Tên tác giả, giải thưởng thành chủ đề của tác phẩm | Đúng nếu mọi nơi đọc nhớ lọc phạm vi | Đúng |
| Dùng lại | Cao nhất | Bảng, lệnh vận hành, tìm kiếm | Chuẩn hóa nhãn, slug, khóa tìm kiếm |
| Ảnh hưởng Bàn viết, Văn đàn | Thẻ Nét hiện ngay. Trái yêu cầu của chủ sản phẩm | Bảy nơi đọc phải sửa. Quên một nơi là **lộ ra** | Không sửa nơi nào. Quên gì thì **Nét thiếu thẻ**, không lộ |
| Quản trị | Một danh mục lẫn hai nghĩa | Một danh mục, thêm khái niệm phạm vi | Hai danh mục, mỗi cái một nghĩa |
| Di chuyển và lùi bản | Không có migration | Hai lần phát hành: lọc trước, tạo thẻ sau. Bản cũ hơn sẽ hiện thẻ Nét | Một migration cộng thêm, lùi bản an toàn |
| Truy vấn | Như hiện nay | Thêm điều kiện vào index một phần của danh mục | Bảng nhỏ, nối theo khóa chính |
| Phụ thuộc giữa module | Nét phụ thuộc toàn bộ phân loại tác phẩm | Hai miền cùng ghi một bảng, chung khóa phiên bản | Nét chỉ biết ba kiểu chữ |
| Dữ liệu tham khảo văn học sau này | Phải gỡ thực thể ra khỏi chủ đề | Thực thể vẫn mang facet giả | Hồ sơ tác giả có thể trỏ tới thẻ bằng một khóa ngoại |

**Chọn C, theo r3 C5.** Brief đặt B làm hướng nghiên cứu trước. Đọc mã cho thấy B đắt hơn vẻ ngoài: lợi ích chính của B là một danh tính
chung để đi từ Nét sang Văn đàn, mà bản thử không được dẫn tới bài thành viên (r3 B6). Đổi lại B sửa đường đọc nóng của Văn đàn và
lỗi sót của nó là lỗi lộ. C chấp nhận một điểm trùng: “Thơ” có thể có ở cả hai danh mục.

**Khi nào xem lại.** Khi có màn hình được duyệt cần “tác phẩm cùng thẻ” ở cuối một Nét. Lúc đó thêm cột `work_tag_id` cho phép trống,
trỏ tới `tags (id)`. Không cần gộp bảng.

[TAG-FR-01](../discovery/README.md#tag-fr-01) nói “một catalog chung cho mọi nguồn phân loại” là nói về phân loại tác phẩm. Nét
không phải tác phẩm (r3 B5) nên phương án C không trái yêu cầu đó.

### Quy tắc của thẻ Nét

| Việc | Bản thử | Để sau |
| --- | --- | --- |
| Danh tính | UUID. Slug cố định từ lúc tạo, giữ dấu như `TagSlug` | |
| Đổi tên | Chỉ đổi nhãn. Link lọc cũ và liên kết của bài giữ nguyên | |
| Trùng | Chặn nhãn trùng sau chuẩn hóa. Lệnh cảnh báo nhãn gần giống sau khi bỏ dấu | |
| Ngừng dùng | Không gắn cho bản mới. Bài đang công khai giữ thẻ và vẫn lọc được | |
| Ai quản | Người vận hành theo yêu cầu của Admin, bằng `vink-app sketch-tag`. Nhập bài gặp thẻ lạ thì từ chối, không tự tạo | Màn hình ở Vink Admin |
| Thứ tự | Trên bài theo thứ tự người soạn. Trong bảng lọc theo số bài giảm dần, rồi theo nhãn | Ghim thẻ |
| Tên tiếng Anh | Chưa có, bản thử chỉ có tiếng Việt | Bảng nhãn theo ngôn ngữ, khóa `(tag_id, lang)` |
| Bí danh, hợp nhất | Chưa có. Sáu bài chưa cần | Bảng tên phụ và `merged_into` như danh mục tác phẩm |
| Nhóm thẻ, quan hệ giữa các thẻ | Không có | Chỉ làm khi danh mục vượt khoảng 40 thẻ và người đọc tìm không ra |

Một thẻ không được có ý nghĩa gì trong mã. Tên thẻ không chọn mẫu, không đổi cách đọc và không đổi luồng đăng.

## Nhập, duyệt, đăng và rút

Bản thử chưa có màn hình soạn. Người vận hành chạy lệnh, Admin duyệt đúng bản và mã băm.

```text
vink-app sketch-tag create "<nhãn>" --admin <uuid>
vink-app sketch-tag rename <id-thẻ> "<nhãn>" --admin <uuid>
vink-app sketch-tag retire <id-thẻ> --admin <uuid>
vink-app sketch-tag list
vink-app sketch import <tệp.json> --admin|--moderator <uuid>
vink-app sketch publish <id> <bản> <mã-băm> --admin <uuid> --replaces none|<bản>|withdrawn:<bản>
vink-app sketch withdraw <id> --current <bản> --admin|--moderator <uuid> --reason "<lý do>"
vink-app sketch list
```

```mermaid
sequenceDiagram
    participant S as Người soạn
    participant A as Admin
    participant V as Người vận hành
    participant P as App và PostgreSQL
    S->>A: Gửi bài và phiếu nguồn ở nơi lưu riêng
    A->>V: Duyệt bản 2, mã băm 9f3c…
    V->>P: import tệp
    P->>P: Kiểm tài liệu, thẻ và giới hạn
    P-->>V: id, bản 2, mã băm
    V->>P: publish id, 2, 9f3c…, thay bản 1
    P->>P: Khóa bảng công khai, ghế Admin và trạng thái tài khoản
    P->>P: Kiểm ghế, mã băm, bản đang công khai, số bài dưới 6
    P->>P: Đổi con trỏ và ghi nhật ký trong một giao dịch
    P-->>V: Đã đăng
```

| Tình huống | Kết quả |
| --- | --- |
| Nhập lại cùng ID, bản, nội dung | “Đã có”, không ghi thêm |
| Cùng bản, khác nội dung | Từ chối |
| Đăng khi bản công khai không phải bản nêu ở `--replaces` | Từ chối, đọc lại rồi quyết lại |
| Chạy lại lệnh đăng sau khi mất phản hồi | Con trỏ đã ở đúng bản thì trả “đã đăng”, không thêm nhật ký |
| Người duyệt mất ghế, bị đình chỉ hoặc chỉ là Moderator | Từ chối, không ghi gì |
| Hai người cùng đăng bài thứ sáu và thứ bảy | `LOCK TABLE sketch_publications IN SHARE ROW EXCLUSIVE MODE` xếp hàng hai lệnh, lệnh sau bị từ chối. Người đọc không bị chặn |
| Rút đúng lúc có người đọc | Lần đọc bắt đầu sau khi rút thấy 404. Lần đọc đã bắt đầu trả bản cũ một lần |

`sketch list` in ID, bản nhập mới nhất, mã băm và giá trị cho `--replaces`. Lần đầu dùng `none`.
Sau khi rút bản N, gửi lại dưới số bản mới, Admin duyệt mã băm mới và dùng `withdrawn:N`.
Cách này chặn cả lệnh đăng cũ đến muộn và lệnh rút bản N gửi lại nhầm vào lần đăng sau.
Lỗi nhập hoặc từ chối trả mã 2. Khi mất phản hồi hay gặp lỗi lưu trữ, kiểm lại trạng thái trước khi thử lại.

**Giới hạn cần nói rõ:** lệnh ghi ID của Admin do người vận hành nhập. PostgreSQL xác nhận ghế còn hiệu lực nhưng không chứng minh
chính Admin đó đã bấm duyệt. Bằng chứng duyệt của bản thử là lời duyệt kèm mã băm ở nơi lưu riêng. Muốn mạnh hơn thì cần màn hình
duyệt ở Vink Admin, thuộc giai đoạn sau.

## Quyền

| Việc | Khách, thành viên | Moderator còn bổ nhiệm | Admin còn ghế | Bot | Đường đi ở bản thử |
| --- | --- | --- | --- | --- | --- |
| Đọc bài công khai | Có | Có | Có | Có, như mọi khách | `GET` công khai |
| Soạn, sửa | Không | Có | Có | Không | Ngoài hệ thống |
| Duyệt và đăng | Không | Không | Có | Không | Lệnh vận hành |
| Rút khẩn cấp | Không | Có | Có | Không | Lệnh vận hành, ghi người báo |
| Tạo, đổi tên, ngừng thẻ | Không | Không | Có | Không | Lệnh vận hành |
| Xem trạng thái nháp, bản chờ và con trỏ hiện hành | Không | Không qua API | Không qua API | Không | `sketch list` chỉ in ID, bản, mã băm và con trỏ. Lý do rút chỉ có trong nhật ký |

Không có đường ghi nào qua HTTP. Danh sách 12 thao tác của bot ở
[`http/automation.rs`](../../../services/vink-app/src/http/automation.rs) giữ nguyên.

## API

JSON chi tiết đặt các trường tóm tắt ở cấp đầu. Protobuf nhóm chúng trong `summary`. Hai thao tác đọc công khai, khai trong [catalog](../../../services/vink-app/contracts/http/v1/catalog.toml) và
[hợp đồng Protobuf](../../architecture/protobuf-api-contracts.md), có fixture JSON và Protobuf.

| Thao tác | Trả về | Không trả |
| --- | --- | --- |
| `GET /api/v1/sketches` | `sketches[]`: `id`, `slug`, `title`, `description`, `lang`, `opening`, `frame_count`, `tags[{id, slug, label}]` | Khung, nguồn, số bản, ngày duyệt, người duyệt, số bài chưa đăng |
| `GET /api/v1/sketches/{id}` | Các trường trên, `revision`, `schema_version`, `frames[]`, `sources[]`, `ai_assistance`, `ending`, `published_on`, `corrected_on` nếu có | Người duyệt, lý do rút, ghi chú quyền, bản khác |

| Trạng thái | Khi nào | Lưu đệm |
| --- | --- | --- |
| 200 | Có bản công khai, hoặc danh sách rỗng | `private, no-cache`, ETag mạnh tính từ đúng byte trả về |
| 304 | ETag khớp, **sau khi** đã đọc lại DB | Như trên |
| 404 | Chưa đăng, đã rút, ID lạ. Cùng một thân lỗi | `no-store` |
| 422 | ID sai dạng hoặc tham số lạ | `no-store` |
| 503 | PostgreSQL lỗi | `no-store` |

[`http/conditional.rs`](../../../services/vink-app/src/http/conditional.rs) đã làm đúng thứ tự này cho các lần đọc công khai khác: 304
vẫn chạy truy vấn. Vì vậy không có khóa đệm nào phải xóa khi rút bài.

### Lọc

- Web tải danh sách một lần rồi lọc bằng một hàm thuần. Máy chủ gọi cùng hàm đó khi dựng HTML cho `/sketches?tag=…`, nên link lọc
  dùng được khi tắt JavaScript. Không thêm endpoint thẻ.
- Thẻ trong bảng lọc suy từ chính các bài trong danh sách. Thẻ chưa có bài, thẻ của bài chưa đăng hoặc đã rút không thể xuất hiện.
- **Mỗi lần một thẻ.** Với tối đa sáu bài, hai điều kiện VÀ gần như luôn còn 0–1 bài, còn HOẶC làm danh sách dài ra trái với ý lọc.
- URL là nguồn của trạng thái lọc: `/sketches?tag=nguyễn-du`. Back, Forward, mở tab mới và gửi link đều đúng. Canonical của trang đã
  lọc là `/sketches`, và trang đã lọc mang `noindex`.
- Thẻ lạ hoặc không còn bài: trả trang 200 với “Không có Nét nào mang thẻ này” và lối bỏ lọc.

**Khi vượt 24 bài công khai:** thêm `tag`, `cursor` vào `GET /api/v1/sketches` và thêm `tags[{…, count}]` ở trang đầu. Con trỏ là
`(first_published_at, id)`. Cần thêm index một phần cho bài đang công khai và index `sketch_revision_tags (tag_id)`. Nhiều thẻ thì
lặp `tag` với nghĩa VÀ, giống Văn đàn. Các phần này chỉ cộng thêm, không đổi trường đã có.

**Thứ tự:** bài đăng gần nhất đứng đầu, theo `first_published_at` giảm dần rồi `id`. Sửa bài không đẩy bài lên đầu. Chưa có ghim
bài, vì Admin đổi được thứ tự bằng lịch đăng.

```mermaid
sequenceDiagram
    participant B as Trình duyệt
    participant E as Edge
    participant W as App dựng HTML
    participant D as PostgreSQL
    B->>E: GET /sketches?tag=nguyễn-du
    E->>W: Chuyển tiếp, không lưu đệm
    W->>D: Danh sách và thẻ trong một snapshot
    D-->>W: Tối đa 24 hàng
    W-->>B: HTML đã lọc, kèm danh sách đầy đủ để hydrate
    Note over B: Đổi thẻ: lọc tại chỗ, không gửi request
    B->>W: GET /api/v1/sketches/{id}
    W->>D: Đọc bản đang công khai
    D-->>W: Một bản, hoặc không có
    W-->>B: 200, hoặc 404 nếu vừa bị rút
```

## Lộ nội dung và bộ nhớ đệm

| Nơi có thể còn chữ | Cách chặn |
| --- | --- |
| Repo công khai, lịch sử Git | Bài và phiếu quyền không vào repo. Fixture dùng chữ tự soạn |
| Gói JavaScript, WASM, HTML tĩnh | Nội dung chỉ đến qua API và HTML của từng lần đọc. Preview dùng bài mẫu và bị [chặn khỏi gói Product](../../engineering/web-preview-boundary.md) |
| Log, kết quả lệnh | In ID, số bản, mã băm. Không in chữ của bài |
| Danh sách, bảng thẻ, số đếm | Suy từ bài đang công khai, không có số “đang chờ” |
| HTML, `<title>`, Open Graph | Dựng theo từng lần đọc, 404 không có nhan đề |
| Edge, CDN | HTML động đã là `no-store`. Giữ nguyên |
| IndexedDB của Web | Không đưa Nét vào `public_persistence` ở bản thử, để không phải dọn khi rút |
| Sitemap | Đọc trực tiếp DB, `no-store`. Thêm `/sitemap-sketches.xml` ở App và ở biểu thức của Edge Worker |
| Tab đang mở | Lần đọc kế nhận 404 và trình đọc báo bài không còn |
| Ứng dụng đã lưu thẻ chia sẻ | Không thu hồi được. Ghi trong hướng dẫn vận hành |

## Hiệu suất

| Điều kiện | Cách kiểm |
| --- | --- |
| Mở Văn đàn, Reader, Bàn viết không thêm request hay truy vấn vì Nét | So số request và số câu SQL trước, sau |
| Trang Nét nằm trong nhóm tải `sketches` riêng, không nới trần của [`web_split_budget.rs`](../../../xtask/src/web_split_budget.rs) | Bản release, so Brotli của lõi và của nhóm |
| Danh sách dùng một câu SQL, trang đọc dùng một câu SQL, không phụ thuộc số thẻ | Đếm trong test PostgreSQL |
| Danh sách không đọc cột `document` | Đọc câu SQL |
| Ghi lại kích thước HTML tăng thêm do thanh điều hướng | Đo HTML của `/` trước, sau |

Kết quả đo của trang đọc theo SHA ở [#1519](https://github.com/loveoverflowcom/vink/issues/1519). Số đo của thanh điều hướng ở [#1522](https://github.com/loveoverflowcom/vink/issues/1522). Với sáu hàng, PostgreSQL sẽ quét tuần tự và đó là kế hoạch đúng. Không thêm index trước khi có phân trang.

## Tiêu chí chấp nhận

Mỗi dòng giao cho một issue có sẵn. Nghiệp vụ và dữ liệu đã có ở AC của issue thì không lặp lại, chỉ ghi phần thiếu.

| ID | Điều phải đúng | Lát |
| --- | --- | --- |
| **Nghiệp vụ** | | |
| NET-AC-01 | Thẻ của Nét không xuất hiện ở ô Chủ đề, gợi ý thẻ, sheet Lọc thẻ, `/tags/…` và `sitemap-tags.xml`. Gửi ID thẻ Nét vào API thẻ của nháp bị từ chối | #1518 |
| NET-AC-02 | Tạo thẻ “Phép ẩn dụ”, gắn cho một bài, đăng bài: thẻ lọc được mà không sửa mã và không phát hành lại Web | #1518, #1522 |
| NET-AC-03 | Đổi nhãn thẻ: bài đang công khai hiện nhãn mới, link lọc cũ còn đúng, không có bản nội dung mới | #1518 |
| NET-AC-04 | Nhập bài có thẻ chưa tồn tại bị từ chối và không tạo thẻ | #1518 |
| NET-AC-05 | Đoạn `work` thiếu `source` bị từ chối. Bài thứ bảy không đăng được | #1518 |
| **Kỹ thuật** | | |
| NET-AC-06 | `domain/sketches` biên dịch và kiểm được mà không có SQLx, Axum, Leptos. Bảng levels có `sketches` và không có cạnh tới `taxonomy`, `publication`, `moderation`. Ở Web, module thuần `sketches` chỉ gọi `contract` | #1518, #1519 |
| NET-AC-07 | Rút bài rồi gửi lại ETag cũ: 404 ở API và HTML, danh sách và bảng thẻ không còn dấu vết | #1518, #1519 |
| NET-AC-08 | Lùi về bản App liền trước: Văn đàn và Bàn viết chạy như cũ, bài đã rút không hiện lại | #1518, #1524 |
| **Giao diện** | | |
| NET-AC-09 | Danh sách đọc tốt với 1, 3, 6 và nhiều bài, khi không bài nào có ảnh, và khi chỉ một bài có ảnh | #1516, #1522 |
| NET-AC-10 | Bảng lọc chỉ có khi lọc làm danh sách ngắn lại. Đang lọc thì thấy tên thẻ, số bài và lối bỏ lọc mà không phải cuộn | #1522 |
| NET-AC-11 | Back sau khi lọc, sau khi mở bài: về đúng bộ lọc, vị trí cuộn và focus | #1522 |
| NET-AC-12 | Thẻ ở trang đọc chỉ đứng sau phần kết | #1519 |
| **Trợ năng** | | |
| NET-AC-13 | Chọn thẻ xong, focus ở tiêu đề kết quả và trình đọc màn hình nghe số bài | #1522 |
| NET-AC-14 | 320 CSS px ở chữ 200%, 1280 CSS px phóng to 400%: không cuộn ngang, không mất nút | #1516, #1519, #1522 |
| NET-AC-15 | Lời tác phẩm là `blockquote` có nguồn. Ngắt dòng thơ được đọc đúng thứ tự | #1519 |
| **Hiệu suất** | | |
| NET-AC-16 | Các điều kiện ở [Hiệu suất](#hiệu-suất) | #1519, #1522, #1523 |
| **Hồi quy** | | |
| NET-AC-17 | Ca trình duyệt của Văn đàn, Bàn viết, Reader, đăng nhập và sitemap hiện có vẫn đạt, chỉ đổi nhãn điều hướng | #1522 |
| NET-AC-18 | Danh sách thao tác của bot không đổi | #1518 |
