# Nét · thiết kế kỹ thuật

Trang này đề xuất **nơi lưu, mô hình nội dung, thẻ, API, quyền và cách kiểm** của Nét. Quy tắc sản phẩm ở
[trang miền](README.md), quyền và vòng đời ở [đặc tả bản thử](specification.md), giao diện ở
[LayoutSpec](layout.md). Việc viết mã thuộc các lát của [#1510](https://github.com/loveoverflowcom/vink/issues/1510).

| Chiều | Trạng thái |
| --- | --- |
| Kiến trúc | `DESIGN_PROPOSED`. Trả lời CHOICE-01 và CHOICE-02 của [#1518](https://github.com/loveoverflowcom/vink/issues/1518), người nhận lát đó có thể đổi khi có bằng chứng mới |
| Sản phẩm | [VDR-SKETCHES@r3](../../decisions/proposals/sketches/VDR-SKETCHES.r3.toml) đã [ký](../../decisions/signoffs/sketches/VDR-SKETCHES.r3.toml) ngày 02/01/2027. Bản này chốt danh mục thẻ riêng (C5), 1–4 thẻ mỗi bài (C6), đoạn có vai trò (C7) và lời mời cuối là trường riêng (C8) |
| Triển khai | Chưa có mã Product, migration hay API |
| Bằng chứng | Đọc mã tĩnh tại `develop@d5fce53a85babc7aaf0a03b52e6d8ae4edc3e5e7` ngày 02/01/2027. Quy tắc lọc, chia khung và địa chỉ đã chạy thử trong Preview. Chưa chạy App, chưa đo truy vấn, chưa xem danh mục thẻ production |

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
  http/sketches ──► application/sketches ──► domain/sketches ──► domain/taxonomy (TagLabel, TagSlug, SearchKey)
  cli/sketch ─────►        ▲                                └──► domain/ids
                     persistence/sketches ──► error, snapshot, moderation_directory, principal

apps/vink-web
  pages/sketches, pages/sketch ──► sketches (kiểu, lọc, chia khung: thuần) ──► contract
           └────────────────────► vink-ui, vink-patterns

apps/vink-preview/leptos ──► vink-ui, vink-patterns
```

| Câu hỏi của [thiết kế vật lý](../../../.agents/skills/vink-architect/references/physical-design.md) | Trả lời |
| --- | --- |
| Ai đang biết quá nhiều | Nếu nhét Nét vào `works`, mọi truy vấn tác phẩm, Thấm, Lưu, Ấn và xếp hạng phải biết loại trừ Nét. Nếu nhét thẻ Nét vào `tags`, bảy nơi đọc thẻ phải biết phạm vi của thẻ |
| Phần nào bị cắt bỏ | Nét không đọc `works`, `tags`, `publications`. Văn đàn, Bàn viết và Reader không nhập module nào của Nét |
| Kiểm được gì riêng | Kiểm tài liệu, quyết định đăng và rút, lọc thẻ, chia khung đều là hàm thuần, không cần PostgreSQL hay trình duyệt |
| Chi phí mới | Một nhóm module ở App, một nhóm ở Web, sáu bảng. Không có crate, trait dùng chung hay service mới |

- `domain/sketches` chỉ lấy ba kiểu chữ của `domain/taxonomy`. Chưa tách ba kiểu này thành module riêng, vì chúng đã
  không phụ thuộc phân loại và mới có hai nơi dùng.
- Khóa ghế Admin dùng `moderation_directory` có sẵn. Không gọi `moderation` hay `publication`, vì duyệt Nét không phải một
  ca kiểm duyệt. Thêm `sketches` vào [bảng levels](../../../services/vink-app/src/persistence/levels.rs) với danh sách rỗng.
- Ở Web, [bảng levels](../../../apps/vink-web/src/levels.rs) có từ #1531 chốt `contract` không gọi lên module phía trên. #1519 thêm
  hàng `sketches` chỉ gọi `contract`, và `contract` không gọi lại `sketches`.
- [#1532](https://github.com/loveoverflowcom/vink/pull/1532) đang dời phần đọc công khai của Web sang các module mới. Người nhận #1519 đối chiếu lại chỗ đặt lần
  đọc của Nét sau khi PR đó vào `develop`.
- Thẻ hiển thị dùng chung chỉ chuyển sang `vink-patterns` khi Product có nơi gọi thật, ở #1519 và #1522. Trước đó chúng
  nằm trong Preview.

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

```json
{
  "schema_version": 1,
  "frames": [
    { "id": "k1", "blocks": [
      { "voice": "work", "verse": true, "text": "Buồn trông cửa bể chiều hôm,\nThuyền ai thấp thoáng cánh buồm xa xa?", "source": "kieu" } ] },
    { "id": "k2", "blocks": [
      { "voice": "editor", "verse": false, "text": "Không câu nào nói Kiều nhớ nhà." } ] }
  ],
  "sources": [ { "id": "kieu", "credit": "Nguyễn Du, Truyện Kiều, câu 1047–1048", "url": null } ],
  "ai_assistance": "none",
  "ending": { "kind": "write_prompt", "text": "Tả một ô cửa sổ qua mắt người đang chờ tin." }
}
```

- **Vai trò thay cho mẫu hiển thị.** #1510 lưu `template` là `opening`, `detail` hoặc `commentary`. Cách đó trộn giao diện
  vào nội dung. Tài liệu chỉ cần biết đoạn nào là lời của tác phẩm (`work`) và đoạn nào là lời của ban biên tập (`editor`).
  Trình đọc tự suy ra khung mở đầu từ vị trí và khung trích từ vai trò.
- Đoạn `work` bắt buộc có `source`. Máy chặn được câu trích thiếu nguồn, không chỉ dựa vào người duyệt.
- `verse` giữ xuống dòng và khổ thơ. Chữ thuần Unicode, không nhận HTML hay Markdown.
- Giọng đọc sau này đọc `blocks` theo thứ tự và phân biệt được lời tác phẩm với lời bình. Ảnh và chuyển động gắn theo ID
  khung, không đổi chữ. Bản thử không thêm trường trống cho các phần đó.
- `ending.kind` là danh sách đóng trong mã, [không suy từ tên thẻ](#việc-ở-cuối-bài).
- Nhan đề, mô tả, slug, ngôn ngữ, câu mở đầu và số khung là cột riêng để danh sách không phải đọc tài liệu.

**Giới hạn đề xuất:** 2–8 khung, mỗi khung tối đa 600 ký tự, cả tài liệu tối đa 32 KiB, nhan đề 120 ký tự, mô tả 200 ký tự,
1–4 thẻ, tối đa 8 nguồn. Bài dài hơn nên để sau bản thử và chỉ có đọc liền. Cần đối chiếu sáu bài của #1515 trước khi chốt số.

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

```sql
CREATE TABLE sketches (
    id uuid PRIMARY KEY,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE sketch_revisions (            -- bất biến, có trigger chặn UPDATE và DELETE
    sketch_id uuid NOT NULL REFERENCES sketches (id),
    revision integer NOT NULL CHECK (revision >= 1),
    title text NOT NULL, description text NOT NULL, slug text NOT NULL, lang text NOT NULL,
    opening text NOT NULL,                 -- đoạn đầu, tối đa 160 ký tự, suy từ tài liệu lúc nhập
    frame_count smallint NOT NULL,
    document jsonb NOT NULL,
    digest text NOT NULL CHECK (digest ~ '^[0-9a-f]{64}$'),
    imported_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (sketch_id, revision)
);

CREATE TABLE sketch_tags (
    id uuid PRIMARY KEY,
    slug text NOT NULL UNIQUE,             -- cố định từ lúc tạo
    label text NOT NULL,
    label_key text NOT NULL UNIQUE,        -- nhãn sau chuẩn hóa, chặn hai thẻ cùng tên
    retired_at timestamptz
);

CREATE TABLE sketch_revision_tags (        -- bất biến cùng bản
    sketch_id uuid NOT NULL, revision integer NOT NULL,
    position smallint NOT NULL CHECK (position BETWEEN 1 AND 4),
    tag_id uuid NOT NULL REFERENCES sketch_tags (id),
    PRIMARY KEY (sketch_id, revision, position),
    UNIQUE (sketch_id, revision, tag_id),
    FOREIGN KEY (sketch_id, revision) REFERENCES sketch_revisions
);

CREATE TABLE sketch_publications (         -- một hàng cho mỗi bài từng được đăng
    sketch_id uuid PRIMARY KEY REFERENCES sketches (id),
    revision integer NOT NULL,
    first_published_at timestamptz NOT NULL,
    published_at timestamptz NOT NULL,
    withdrawn_at timestamptz,
    FOREIGN KEY (sketch_id, revision) REFERENCES sketch_revisions
);

CREATE TABLE sketch_events (               -- chỉ thêm
    id uuid PRIMARY KEY,
    sketch_id uuid REFERENCES sketches (id), tag_id uuid REFERENCES sketch_tags (id),
    action text NOT NULL CHECK (action IN ('import','publish','withdraw','tag_create','tag_rename','tag_retire')),
    revision integer,
    admin_id uuid REFERENCES principals (id),   -- người duyệt, bắt buộc khi publish
    reported_by uuid REFERENCES principals (id),-- Moderator báo rút, nếu có
    reason text,                                -- bắt buộc khi withdraw
    database_role text NOT NULL DEFAULT session_user,
    recorded_at timestamptz NOT NULL DEFAULT now()
);
```

- Mã băm gồm nhan đề, mô tả, ngôn ngữ, tài liệu và ID thẻ theo thứ tự. Đổi thẻ của bài đã đăng là một bản mới và cần duyệt lại.
  Đổi nhãn của thẻ thì không.
- Tài liệu kiểm quyền và ghi chú nội bộ **không vào PostgreSQL** ở bản thử. Chúng ở nơi lưu riêng của Admin. App không có thì
  App không thể lộ.
- Khi xóa tài khoản của người duyệt, `admin_id` theo đúng cách nhật ký kiểm duyệt hiện có đang giữ tham chiếu.
- Bảng đếm của [#1523](https://github.com/loveoverflowcom/vink/issues/1523) chỉ tham chiếu `sketches (id)`.

**Migration.** Một tệp cộng thêm, không sửa bảng cũ, không backfill. Bản App liền trước không biết các bảng này nên lùi bản phát
hành vẫn chạy, và trạng thái rút vẫn nằm trong DB. Lùi hẳn tính năng là rút sáu bài rồi gỡ route, không cần xóa bảng.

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
vink-app sketch import  <tệp.json>                                   # kiểm rồi ghi một bản mới
vink-app sketch publish <id> <bản> <mã băm> --admin <uuid> --replaces <bản|none>
vink-app sketch withdraw <id> --current <bản> --admin <uuid>|--moderator <uuid> --reason "…"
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
    P->>P: Khóa ghế Admin, khóa bảng công khai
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
| Xem nháp, bài chờ, lý do rút | Không | Không qua API | Không qua API | Không | `sketch list` |

Không có đường ghi nào qua HTTP. Danh sách 12 thao tác của bot ở
[`http/automation.rs`](../../../services/vink-app/src/http/automation.rs) giữ nguyên.

## API

Hai thao tác đọc công khai, khai trong [catalog](../../../services/vink-app/contracts/http/v1/catalog.toml) và
[hợp đồng Protobuf](../../architecture/protobuf-api-contracts.md), có fixture JSON và Protobuf.

| Thao tác | Trả về | Không trả |
| --- | --- | --- |
| `GET /api/v1/sketches` | `sketches[]`: `id`, `slug`, `title`, `description`, `lang`, `opening`, `frame_count`, `tags[{id, slug, label}]` | Khung, nguồn, số bản, ngày duyệt, người duyệt, số bài chưa đăng |
| `GET /api/v1/sketches/{id}` | Các trường trên, `revision`, `frames[]`, `sources[]`, `ai_assistance`, `ending`, `published_on`, `corrected_on` nếu có | Người duyệt, lý do rút, ghi chú quyền, bản khác |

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
| Danh sách dùng hai câu SQL, trang đọc dùng hai câu SQL, không phụ thuộc số thẻ | Đếm trong test PostgreSQL |
| Danh sách không đọc cột `document` | Đọc câu SQL |
| Ghi lại kích thước HTML tăng thêm do thanh điều hướng | Đo HTML của `/` trước, sau |

Chưa đo gì. Với sáu hàng, PostgreSQL sẽ quét tuần tự và đó là kế hoạch đúng. Không thêm index trước khi có phân trang.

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
