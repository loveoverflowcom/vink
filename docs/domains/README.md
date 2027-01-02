# Tài liệu theo miền

README của mỗi miền được sinh từ TOML và kho quyết định. Trang đó có mục lục đặc tả, bảng
`cur`/`head`, yêu cầu theo ID và điều kiện nghiệm thu. [Nơi sửa từng loại thông tin](../references/specification-ownership.md) ·
[Ký hiệu](../README.md#ký-hiệu).

## Bản đồ miền

| Miền | Tiền tố ID | Hiện trạng triển khai |
| --- | --- | --- |
| [Tài khoản và xác thực](accounts/README.md) | `ACC` `DEL` | [Auth Web](accounts/web-authentication.md) · [vận hành](accounts/authentication-operations.md) · [Google](accounts/google-sign-in.md) · [bot](accounts/bot-accounts.md) · [phiên Staff](accounts/staff-session.md) · [hai bước, mặc định tắt](accounts/two-factor-authentication.md) |
| [Bàn viết và trình soạn thảo](writing/README.md) | `WR` `UX-03` | [định dạng nguồn](writing/document-format-implementation.md) · [danh sách](writing/desk-pagination-implementation.md) · [phản hồi](writing/author-feedback-implementation.md) · [ảnh](writing/editor-images.md) |
| [Xuất bản](publication/README.md) | `PUB` `AUD` | [runtime](publication/implementation.md) · [Web tác giả](publication/author-web.md) |
| [Kiểm duyệt](moderation/README.md) | `MOD` | [runtime](moderation/implementation.md) · [route Product và Staff](moderation/staff-router.md) |
| [Đọc công khai](public-reading/README.md) | `UX-01` | [READ-01](public-reading/conditional-reads.md) · [READ-02](public-reading/read-freshness.md) · [SSR](public-reading/server-rendering.md) |
| [Khám phá và phân loại](discovery/README.md) | `TAG-FR` `TAG-INV` `TAG-UC` `RANK` `TOP` `ED` `HTG` `DISC-CARD` `UX-02` | [API khám phá](discovery/discovery-api.md) · [phân loại V2](discovery/taxonomy-v2.md) |
| [Thảo luận](discussion/README.md) | `COM` | [core](discussion/core.md) · [đọc trên Web](discussion/web-reads.md) · [outbox](discussion/outbox.md) |
| [Ghi nhận văn học](literary-endorsement/README.md) | `LVE-FR` `LVE-UC` | [runtime](literary-endorsement/implementation.md) |
| [Ấn](reputation/README.md) | `REP` | [sổ triển khai](reputation/implementation.md) · [bật tính năng](reputation/activation.md) |
| [Tuyển tập](collections/README.md) | `COL` | [đặc tả và hiện trạng](collections/specification.md#phạm-vi-triển-khai-và-bằng-chứng) |
| [Lưu bài](saved-works/README.md) | `SAV` | [sổ triển khai](saved-works/implementation.md) |
| [Lượt xem](work-views/README.md) | `VIEW` | [sổ triển khai](work-views/implementation.md) |
| [Hồ sơ và Theo dõi](social-graph/README.md) | `SOC` `UX-04` | [sổ triển khai](social-graph/implementation.md) |
| [Thông báo](notifications/README.md) | `NOTIF` | [sổ triển khai](notifications/implementation.md) · [Web Push](notifications/web-push.md) |
| [Thống kê quản trị](analytics/README.md) | `ANL` | [sổ triển khai](analytics/implementation.md) |
| [Nét](sketches/README.md) | `SKT` | [đặc tả bản thử, đã có App và API](sketches/specification.md) · [LayoutSpec R2](sketches/layout.md) · [thiết kế kỹ thuật, đề xuất](sketches/technical-design.md) |
| [Biểu cảm](expressions/README.md) | | [sổ triển khai](expressions/implementation.md) |
| [Bất biến hệ thống](../architecture/requirements-and-evidence.md) | `INV` `ARCH` | Kiểm bằng `cargo xtask verify static repo` |
| [Vận hành và phục hồi](../engineering/requirements-and-evidence.md) | `OPS` | [production](../../infra/production/README.md) |

Tra một ID: `cargo xtask specification query WR-03`. Tra quyết định của một miền trong kho:
`cargo xtask decision query --domain publication`.

## Phân biệt thuật ngữ xuyên miền

Bảng chỉ ghi ranh giới nghĩa. Trường hợp biên nằm ở trang owner. Trạng thái ký nằm ở bảng
`cur`/`head` của miền đó.

| Phân biệt | Nghĩa | Owner |
| --- | --- | --- |
| `Work` ≠ `Draft` ≠ `Revision` ≠ `Publication` | `Work`: tác phẩm, định danh ổn định. `Draft`: bản đang sửa, riêng tư, có version. `Revision`: snapshot bất biến tạo khi gửi duyệt. `Publication`: con trỏ tới bản đang công khai | [Writing](writing/README.md#wr-03) · [Publication](publication/README.md#pub-01) · [Literary core](writing/literary-domain-core.md) |
| `Account` ≠ `Principal` ≠ `Author` | `Account` (`User`): danh tính và credential ở Identity. `Principal` (`PrincipalId`): định danh bền trong App để gắn quyền và sở hữu. `Author`: vai trò chủ tác phẩm và hồ sơ công khai | [Accounts](accounts/README.md#acc-01) · [Social Graph](social-graph/README.md#soc-id-01) · [Auth authority](accounts/authentication-authority.md) |
| Loại tài khoản ≠ vai trò ≠ dịch vụ | Thành viên, Bot: **loại tài khoản**, mỗi loại có `Principal` riêng. Bot là tác giả có nhãn, do chương trình ngoài điều khiển bằng token automation. Moderator (phiên Product), Admin (phiên Staff): **vai trò** cấp cho thành viên. Trợ lý AI (`evaluator`): **dịch vụ** đánh giá bản gửi, không có tài khoản, không sở hữu tác phẩm | [Tài khoản bot](accounts/bot-accounts.md) · [ACC-06](accounts/README.md#acc-06) · [MOD-09](moderation/README.md#mod-09) · [MOD-11](moderation/README.md#mod-11) |
| `Username` (tên cũ) ≠ `Handle` ≠ `PenName` | `Username`: tên đăng nhập cũ, chỉ còn được nhận trong thời gian chuyển sang đăng nhập bằng email (`USER-08@r3`), không hiển thị. `Handle`: định danh URL `/@handle`, không dùng để đăng nhập, để lại tombstone khi xóa tài khoản. `PenName`: bút danh hiển thị, có thể trùng và đổi độc lập | [Accounts](accounts/README.md#acc-03) · [Social Graph](social-graph/README.md#soc-id-02) |
| Mã email ≠ mã ứng dụng ≠ mã dự phòng | Mã email: Vink gửi tới hộp thư, dùng để đăng nhập hoặc xác minh. Mã ứng dụng: ứng dụng xác thực sinh từ khóa TOTP. Mã dự phòng: dùng một lần, thay mã ứng dụng, không thay mật khẩu. Khôi phục mật khẩu không gỡ xác thực hai bước | [Xác thực hai bước](accounts/two-factor-authentication.md#1-thuật-ngữ) · [ACC-08](accounts/README.md#acc-08) |
| `Approved` ⇏ `Published` | `Approved`: kết luận kiểm duyệt cho một `Revision`. `Published` ⇒ `Approved` ∧ `audience = Công khai` ∧ con trỏ đã chuyển trong transaction | [AUD-02](publication/README.md#aud-02) · [MOD-02](moderation/README.md#mod-02) · [Đặc tả](moderation/publication-moderation.md) |
| `Private` ≠ `Hidden` ≠ `Withdrawn` ≠ `Deleted` | `Private`: audience “Chỉ mình tôi”; chưa từng công khai thì không để lại trang. `Hidden`: từng công khai → riêng tư (`PUB-07`). `Withdrawn` (`review_withdrawn`): bị kiểm duyệt thu hồi (`O-17`). `Deleted`: tác giả xóa (`PUB-04`, `PUB-05`) | [Publication](publication/README.md#pub-05) · [Quyền tác giả](publication/author-authority.md) |
| `Discussion` ⊃ `Comment` ⊃ `Reply` | `Discussion`: một `Thread` cho mỗi `Work`. `Comment`: tầng 1, là `root`. `Reply`: tầng 2, phẳng trong cùng `root`, không lồng tiếp | [COM-01](discussion/README.md#com-01) · [Core](discussion/core.md) |
| `Endorsement` ≠ `Reaction` ≠ `Reputation` | `Endorsement` (LVE): ghi nhận văn học tích cực cho tác phẩm hoặc nhận xét. `Reaction`: cảm xúc chung, tách khỏi LVE (`LVE-FR-07`). `Reputation`: chỉ số tổng hợp tính ở backend | [LVE-FR-07](literary-endorsement/README.md#lve-fr-07) · [Expressions](expressions/README.md) · [REP-01](reputation/README.md#rep-01) |
| Thấm ≠ Ưng ≠ Ấn | Thấm: ghi nhận cho tác phẩm. Ưng: ghi nhận cho nhận xét (tên cũ “Hữu ích”). Ấn: chỉ số công khai tổng hợp Ảnh hưởng (từ Thấm) và Đóng góp (từ Ưng) theo công thức REP-01 | [Literary Endorsement](literary-endorsement/README.md) · [REP-01](reputation/README.md#rep-01) |
| Đọc gần đây ≠ Lượt xem | Đọc gần đây: tối đa 16 tác phẩm theo tài khoản, xem trước 8, để mở lại. Lượt xem: thống kê có chống trùng, không sinh danh sách đọc | [ACC-05](accounts/README.md#acc-05) · [VIEW-11](work-views/README.md#view-11) |
| `SavedWork` ≠ `Collection` | `SavedWork`: danh sách đọc lại riêng của người đọc, ≤ 10.000 `WorkId`. `Collection`: tuyển tập tác giả sắp xếp từ tác phẩm của chính mình, riêng tư hoặc công khai | [SAV-01](saved-works/README.md#sav-01) · [COL-01](collections/README.md#col-01) |
| Nét ≠ `Work` ≠ Tạp Chí | Nét: nội dung văn học do Vink biên tập, đọc theo khung, Admin hoặc Moderator tạo, Admin duyệt. `Work`: tác phẩm của thành viên hoặc bot. Tạp Chí: tuyển chọn tác phẩm, đang hoãn | [SKT-01](sketches/README.md#skt-01) · [ED-02](discovery/README.md#ed-02) |
| `Evaluation` ≠ `Case` ≠ `Appeal` ≠ `Report` | `Evaluation`: kết quả evaluator, không mang authority. `Case` (`ReviewCase`): ca trong hàng chờ duyệt. `Appeal`: tác giả hoặc người viết xin xem lại. `Report`: thành viên báo cáo vi phạm | [MOD-02](moderation/README.md#mod-02) · [Community Moderation V1](moderation/community-moderation-v1.md) |
| Mức duyệt ≠ chế độ duyệt ≠ chuyển cấp | Mức duyệt (`moderator`, `admin`): cấp người tối thiểu để công khai bài bot, lưu theo tác phẩm. Chế độ duyệt (Human, AI, Hybrid): đường xử lý chung của Works, không áp cho bài bot. Chuyển cấp hoặc trả ca (N12): chỉ đổi điều phối, không đổi mức đã lưu | [MOD-17](moderation/README.md#mod-17) · [MOD-08](moderation/README.md#mod-08) · [MOD-12](moderation/README.md#mod-12) |
| `Event` ≠ `Notification` ≠ `Delivery` | `Event`: tín hiệu nghiệp vụ từ App hoặc outbox. `Notification`: dòng hoặc nhóm đã gom trong inbox; `Seen` ≠ `Read`. `Delivery`: lượt đẩy qua kênh ngoài như Web Push | [NOTIF-04](notifications/README.md#notif-04) · [Architecture](notifications/architecture.md) · [Web Push](notifications/web-push.md) |
| `Scope` ≠ `Fence` ≠ `Epoch` | `Scope`: ngữ cảnh truy vấn hoặc phiên của một owner đọc. `Fence`: từ chối kết quả hoặc seed cũ hơn (`ticket`, `removal fence`, `standing fence`). `Epoch`: mốc tăng đơn điệu, vô hiệu dữ liệu và lease trước barrier | [Read freshness](public-reading/read-freshness.md#ranh-giới-race-và-an-toàn) · [Read lifecycle](../../apps/vink-web/behavior/README.md) · [Discussion reads](discussion/web-reads.md#scope-và-quyền-sở-hữu) |
| `Receipt` ≠ `ObservedState` | `Receipt`: biên nhận idempotent của server sau commit bền. `ObservedState`: điều client đang giữ hoặc đọc thấy; có thể `stale`, `cached_unverified`, `unavailable` hoặc mất ACK | [Discussion core](discussion/core.md) · [Read freshness](public-reading/read-freshness.md#owner-và-luồng-hiện-hành) · [NOTIF-06](notifications/README.md#notif-06) |
