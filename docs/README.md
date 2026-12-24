# Vink — Việt Ink · bản đồ tài liệu

**Vink giúp người viết Việt duy trì việc viết, tìm được người đọc phù hợp và tiến bộ qua phản hồi
tử tế.** Trải nghiệm ưu tiên văn bản, tiếng Việt và cộng đồng có chủ đích; thiết kế theo Material 3
Expressive nhưng đủ yên tĩnh để đọc dài.

Vink sở hữu tác phẩm, vòng đời xuất bản và thảo luận trong PostgreSQL. Bình luận hai tầng do Vink
tự xây bằng Rust core ([ownership](domains/discussion/ownership.md), chốt 03/11/2026);
Discourse chỉ là nguồn tham khảo. Tra hiện trạng triển khai ở [các registry theo miền](domains/README.md). Hướng dẫn build và kiểm chứng nằm ở [engineering](engineering/README.md).

Tra đường dẫn trong issue hoặc PR cũ qua [bản đối chiếu đường dẫn](references/documentation-paths.md).


## Đọc theo thứ tự nào

| Tài liệu | Câu hỏi được giải quyết |
| --- | --- |
| [Vision](product/vision.md) | Vink tồn tại để làm gì và trải nghiệm nào đáng đầu tư? |
| [Yêu cầu theo miền](domains/README.md) · [Bảng thuật ngữ](domains/README.md#phân-biệt-thuật-ngữ-xuyên-miền) · [Nguồn và cách tra](references/specification-ownership.md) | Bản đọc theo ID, hiệu lực quyết định, ranh giới khái niệm, giới hạn và bằng chứng |
| [Requirements](product/requirements.md) | Phạm vi, yêu cầu có ID và tiêu chí nghiệm thu |
| [Kho quyết định TOML](decisions/README.md) | Quyết định nào đang có hiệu lực, revision nào đang chờ signoff? |
| [Tech stack](architecture/technology-stack.md) | Chọn công nghệ nào, vì sao và khi nào đổi hướng? |
| [Decision log](architecture/decision-log.md) | D-01, bất biến INV-01–INV-08, spike S-01–S-05 |
| [Development](engineering/README.md) | Setup, lệnh, cấu trúc code, lane kiểm chứng |
| [Feature map](engineering/feature-map.md) | Hành trình người dùng → route → owner → phép kiểm |
| [Thiết kế](design-system/README.md) | LayoutSpec hiện hành và owner của token/asset |

## Tra từ câu hỏi đến mã và bằng chứng

Trong bảng quyết định của mỗi trang, đọc cả cột **Trạng thái** và **Vị trí**. Phần [giải thích thuật ngữ và nơi sửa](references/specification-ownership.md) dành cho người tiếp tục cập nhật.

| Câu hỏi | Yêu cầu và revision | Mã sở hữu | Bằng chứng và hướng làm việc |
| --- | --- | --- | --- |
| Mở bài bao lâu thì tính một lượt xem? | [Điều kiện tính lượt](domains/work-views/README.md#view-01) giải thích bản đã ký và đề xuất về ngưỡng thời gian | [Ngưỡng dùng chung](../packages/work-view-policy/src/lib.rs) | [Kiểm chứng Lượt xem](domains/work-views/implementation.md) · [Ghi thay đổi quy tắc](../.agents/skills/vink-specify/SKILL.md) |
| Ấn được tính thế nào? | [Hai thành phần của điểm](domains/reputation/README.md#rep-01) và bảng revision trên cùng trang | [Hàm tính điểm](../services/vink-app/src/domain/reputation/formula.rs) | [Phạm vi các phép kiểm](domains/reputation/README.md#bang-chung) · [Kiểm hành vi](../.agents/skills/vink-behavior/SKILL.md) |
| Có được đưa một màn thử nghiệm vào bản Web phát hành? | [Các quyết định kiến trúc](architecture/requirements-and-evidence.md#quyết-định-theo-revision) dẫn tới đề xuất về ranh giới Web, Preview và Test | [Mã kiểm ranh giới](../xtask/src/web_boundary.rs) | [Caller, host và phép kiểm artifact](engineering/web-preview-boundary.md) · [Đối chiếu kiến trúc](../.agents/skills/vink-architect/SKILL.md) |
| Sửa focus trong Bàn viết cần xem gì? | [Soạn đúng tiếng Việt](domains/writing/README.md#wr-02) và các revision Editor R4 ở bảng phía trên | [Trang Bàn viết](../apps/vink-web/src/pages/desk.rs) | [LayoutSpec, ca hồi quy và kết quả theo PR](domains/writing/editor-layout.md) · [Sửa lỗi UI](../.agents/skills/vink-ui-fix/SKILL.md) |

## Bốn chiều trạng thái

Giữ tách bạch trong tài liệu, review và bàn giao: quyết định sản phẩm (`PRODUCT_CONFIRMED`,
`DEFERRED`, `OPEN`), quyết định kiến trúc (`DESIGN_PROPOSED`, `Provisional`, `Accepted`), mức triển
khai (`NOT_IMPLEMENTED`, `core`, `persistence-api`, `worker-provider`, `web`, `cmp`) và bằng chứng
kiểm chứng (lệnh, SHA, ranh giới). Nhập tài liệu, qua check hay merge code không làm một đề xuất
thành `Accepted`.

Lời xác nhận hướng của chủ sản phẩm trong brief hay issue chưa phải signoff: ghi
`PRODUCT_DIRECTION_CONFIRMED` hoặc `ARCHITECTURE_DIRECTION_CONFIRMED` kèm proposal `PENDING`
trong [kho quyết định](decisions/README.md#đề-xuất-một-revision). Không tự đặt nhãn `*_CONFIRMED`
khác, kể cả cho lựa chọn thiết kế của owner; `verify static docs` chặn các nhãn đó trong Markdown.

## Bản đồ theo nhóm

| Nhóm | Owner |
| --- | --- |
| Sản phẩm | [Vision](product/vision.md), [Requirements](product/requirements.md) |
| Quyết định sản phẩm 10–11/11/2026 | [DecisionDelta](product/product-decision-history.md), [xuất bản/kiểm duyệt/tombstone](domains/moderation/publication-moderation.md), [pilot AI](domains/moderation/evaluator-pilot.md), [sửa bình luận](domains/discussion/comment-editing.md), [tuyển tập](domains/collections/specification.md), [Đề xuất và Top 100](domains/discovery/ranking.md), [phân loại V2](domains/discovery/taxonomy-v2.md) (thay [hashtag](domains/discovery/hashtags.md), nay là lịch sử), [registry](decisions/product-decision-coverage.md), [model đích](../services/vink-app/behavior/target/README.md) |
| Kiến trúc nền | [Tech stack](architecture/technology-stack.md), [decision log](architecture/decision-log.md), [PostgreSQL/Identity](architecture/identity-database-boundaries.md), [Auth D-05](domains/accounts/authentication-authority.md), [frontend Cloudflare](architecture/edge-frontend.md), [URL chuẩn hóa](architecture/canonical-urls.md), [độ hạt lưu văn bản](domains/writing/content-storage-proposal.md), [document canonical](domains/writing/document-source-format.md), [tiêu đề theo định dạng](domains/writing/title-authority.md) |
| Thảo luận | [ownership](domains/discussion/ownership.md), [admission](domains/discussion/admission.md), [reads](domains/discussion/reads.md), [outbox](domains/discussion/outbox.md), [core](domains/discussion/core.md), [LayoutSpec](domains/discussion/discussion-design.md) |
| Ghi nhận văn học, phân loại | [LVE](domains/literary-endorsement/architecture.md), [taxonomy](domains/discovery/taxonomy.md) |
| Ấn (#600, backend S06 đã tích hợp ở #672, mặc định tắt; gate công khai AC-07 còn mở) | [PRD §19](product/requirements.md#19-điểm-vink-reputation-v1), [đặc tả](domains/reputation/specification.md), [registry](domains/reputation/implementation.md), [SR-01](domains/reputation/scoring-research.md) |
| Social, thông báo, lượt xem, tài khoản | [Social Graph](domains/social-graph/architecture.md), [notifications](domains/notifications/architecture.md), [work views](domains/work-views/specification.md), [tài khoản bot](domains/accounts/bot-accounts.md), [xóa tài khoản](domains/accounts/account-deletion.md), [khôi phục mật khẩu](domains/accounts/password-recovery.md) |
| API | [Danh mục API](api/README.md), [bảng kiểm kê Protobuf](api/protobuf-inventory.md), [ADR Protobuf](architecture/protobuf-api-contracts.md), [hướng dẫn API Engineering](engineering/api-engineering.md), [hướng dẫn Protobuf](engineering/protobuf-guide.md), [App HTTP v1](../services/vink-app/contracts/http/v1/README.md), [Identity RPC v1](../services/vink-identity/contracts/rpc/v1/README.md) |
| Vận hành | [production](../infra/production/README.md), [Cloudflare edge](../infra/production/cloudflare-edge.md), [auth operations](domains/accounts/authentication-operations.md) |
| Hướng dẫn agent | [AGENTS.md](../AGENTS.md), [skills](../.agents/skills/README.md) |
| Nguồn nghiên cứu nền | [sources](references/sources.md) |

## Quy ước lưu trữ

Mỗi thông tin có một owner. Repository giữ những gì cần để build, chạy, kiểm và hiểu quyết định
hiện hành; lịch sử quá trình nằm ở nơi khác.

| Nơi lưu | Nội dung |
| --- | --- |
| Git | Source, đặc tả và LayoutSpec hiện hành, quyết định (TOML, ADR), test, fixture, regression baseline, runtime asset kèm provenance, tóm tắt bằng chứng tối thiểu trong registry owner |
| Google Drive | Concept, canvas, artwork gốc, ZIP thiết kế, ảnh preview, ảnh trước/sau, visual evidence ([vink-ui-evidence-drive](../.agents/skills/vink-ui-evidence-drive/SKILL.md)) |
| GitHub Actions artifact | Output thô của lane kiểm chứng (log, trace, capture, manifest) |
| GitHub Issue/PR | Lịch sử triển khai, review, handoff, nghiệm thu theo lượt |
| Máy local (`target/`, ignored) | File tạm, capture, log, cache |

Không thêm thư mục archive hay evidence vào Git; Git history đã giữ lịch sử. `cargo xtask verify
static repo` từ chối file theo dõi quá cỡ, ảnh/archive/log ngoài allowlist có lý do và thư mục
evidence/archive (xem [repository guards](engineering/scoped-workflows.md#guard-chống-phình-repository)).
Khi đổi hành vi, cập nhật registry owner bằng trạng thái hiện hành thay vì nối thêm changelog. Khi dọn hoặc tách lớp tài liệu: giữ tối thiểu `SHA`/lệnh/target/kết quả/giới hạn cần truy vết và dẫn phần chi tiết lịch sử về permalink GitHub ghim commit/PR; không trình bày kế hoạch đã xong, bảng current/head sao chép hay số đo lịch sử như backlog, luật hiện hành hoặc `PASS` ở `HEAD`; không sửa bytes đã ký, import pin hay baseline/fixture còn consumer, và không dùng tuổi tài liệu làm lý do xóa bằng chứng duy nhất.
