# Nguồn đặc tả và cách đọc bằng chứng

[Bản đồ theo miền](../domains/README.md) dẫn tới yêu cầu có ID, điều kiện nghiệm thu, giới hạn của từng lát và quyết định liên quan. [PRD](../product/requirements.md) giữ mục tiêu, ưu tiên theo giai đoạn, ngoại lệ xuyên miền và nguồn gốc của từng mục. Hai trang dùng chung ID để nối bối cảnh với bản ghi.

## Ai sửa dữ liệu nào?

| Nội dung | Nơi sửa | Nơi đọc và lý do chọn định dạng |
| --- | --- | --- |
| Yêu cầu, trường hợp sử dụng, bất biến có ID trong PRD | `domain-specification.toml` ở miền tương ứng. OPS thuộc [yêu cầu vận hành](../engineering/operational-requirements.toml) | README miền sinh từ TOML cho phép tra cùng một ID qua GitHub hoặc CLI. ACC-03 gộp mức ưu tiên ở §8 với quy tắc đầy đủ ở §14.6. |
| Bất biến toàn hệ thống và các cạnh Cargo bị cấm giữa App, Identity, Notifications, Web | [Bất biến hệ thống](../architecture/system-invariants.toml) | [Yêu cầu và bằng chứng](../architecture/requirements-and-evidence.md) phân biệt lớp bằng chứng **cần có** với quy tắc mà xtask thực sự kiểm trên manifest. |
| Nội dung ký, revision, quyết định có hiệu lực và lịch sử nhập | [Kho quyết định v1](../decisions/README.md) | Trang miền lấy loại, trạng thái, current, head và liên kết từ registry. Diễn giải lựa chọn cũ trỏ đích danh revision. Mã nguồn lịch sử Q, P, OQ và UX chỉ dùng để lần lại nguồn. |
| Mức triển khai Lượt xem theo từng VIEW; kết quả từng phép kiểm S02 của Điểm Vink và Reader #388 của Lưu bài | Các bản ghi `implementation` và `evidence` trong TOML của miền | [Lượt xem](../domains/work-views/README.md#trien-khai) · [Điểm Vink](../domains/reputation/README.md#bang-chung) · [Lưu bài](../domains/saved-works/README.md#bang-chung). Kết quả, lệnh, phạm vi, hạn chế và bối cảnh đo giữ tại lát đã chạy. |
| Registry triển khai, bản đồ tính năng, các phép đo khác | [Engineering](../engineering/README.md) và sổ triển khai của từng miền | Ghi cùng nhau cấu hình máy, SHA, thay đổi đang có, ca lỗi, mẫu đo và điều kiện phát hành. Chẳng hạn bảng S06 so nhiều corpus và nhiều biến thể trên những SHA riêng; một cờ PASS cho cả miền sẽ làm mất nghĩa của AC-07. |
| Ví dụ nghiệp vụ, ngoại lệ theo hành trình, mô hình quyền, tường thuật ADR, vấn đề mở | PRD, vision, đặc tả miền và [sổ kiến trúc](../architecture/decision-log.md) | Markdown giữ được bảng chân trị, vòng đời, hình và lập luận. Ví dụ §18 mô tả cách đọc dòng trung tính khi một bài đã lưu bị ẩn. |
| LayoutSpec, nghiên cứu, runbook và hướng dẫn tác nghiệp | [Design system](../design-system/README.md), thiết kế miền, [nguồn tham khảo](sources.md), engineering, skills và runbook ở code owner | Các bước có thứ tự, ví dụ thao tác, nguồn so sánh và giới hạn nghiên cứu cần đọc trong ngữ cảnh. Bản đồ đường dẫn cũ giữ ở [bảng đối chiếu](documentation-paths.md). |
| API, schema DB, mô hình Quint, hằng runtime, token, fixture, licensing | Thư mục code sở hữu hợp đồng, migration, model, gói policy, asset hoặc test | Tool và ứng dụng đã tiêu thụ trực tiếp các tệp này. Trong Lượt xem, timer và UI cùng đọc [policy dùng chung](../../packages/work-view-policy/src/lib.rs). Trong Biểu cảm, manifest Noto và model đã có consumer; [registry miền](../domains/expressions/implementation.md) ghi giới hạn CMP và Preview. |

## Cách đọc mã và trạng thái

**ID** là mã ổn định để lần về cùng một yêu cầu hoặc quyết định. Chẳng hạn VIEW-01 trả lời khi nào một lần mở bài được tính. **Revision** là một phiên bản của quyết định. **Current** chỉ bản đang có hiệu lực, **head** chỉ bản mới nhất. Có thể có head đang chờ và chưa có current. **Signoff** ghi lời của người có thẩm quyền đối với đúng revision và mã băm SHA-256. **Pin** ghi danh tính nội dung tại nguồn để kiểm lại về sau. Một PR đã merge hoặc phép kiểm đạt chỉ chứng minh thay đổi hoặc kết quả tại lần đó.

## Schema và truy vết

`schema_version = 1` thuộc đặc tả. Schema quyết định và serialization phục vụ chữ ký do [registry](../decisions/README.md) sở hữu. Tên miền là tên thư mục. Mỗi section ghi loại, tên và đường dẫn tới bối cảnh áp dụng. Yêu cầu có ID ổn định, tiêu đề, phát biểu hoặc tiêu chí quan sát được. Các trường ưu tiên, ví dụ nghiệm thu, đề xuất UX, nguồn lựa chọn, phạm vi triển khai lịch sử và bằng chứng cần có được đọc theo đúng tên. Thiếu một trường tùy chọn nghĩa là nguồn chưa ghi riêng thông tin đó.

`decision_reading` ghim SHA-256 của payload, diễn giải một lựa chọn của đúng revision cho một yêu cầu trong miền. `brief_status` ghi trạng thái trong brief. Hiệu lực trong kho, kết quả ký, mức triển khai và kết quả một lần chạy có nguồn độc lập. Ví dụ [cho Lượt xem](../domains/work-views/README.md#view-01) và [cho Điểm Vink](../domains/reputation/README.md#rep-01).

`dependency_boundary` sở hữu danh sách cấm có consumer. Công cụ đối chiếu package với Cargo metadata offline và giữ cả quy tắc cũ về tên xuất hiện trong manifest. Điều kiện kiểm bằng model, SQL, browser hoặc người đọc tiếp tục có owner riêng. Quy ước thiết kế, ví dụ ưu tiên module nhỏ trong ADR, là hướng dẫn khi review.

Từ gốc checkout:

```sh
cargo xtask specification query VIEW-01
cargo xtask specification query ARCH-IDENTITY-DEPENDENCIES
cargo xtask specification query REP-EVIDENCE-01
cargo xtask specification render notifications
cargo xtask specification render --write
cargo xtask specification validate
cargo xtask verify static repo
```

`render <miền>` in Markdown ra stdout. `render --write` cập nhật các trang đã đánh dấu sinh tự động. Sửa TOML, nguồn quyết định hoặc tiêu đề tài liệu liên quan rồi sinh lại trước khi commit. Cả hai lane static docs và repo kiểm drift.
