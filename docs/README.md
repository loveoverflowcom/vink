# Vink — Việt Ink · bản đồ tài liệu

**Vink giúp người viết Việt duy trì việc viết, tìm được người đọc phù hợp và tiến bộ qua phản hồi
tử tế.** Trải nghiệm ưu tiên văn bản, tiếng Việt và cộng đồng có chủ đích ([vision](product/vision.md)).
PostgreSQL của Vink giữ tác phẩm, vòng đời xuất bản và thảo luận.

## Tìm theo câu hỏi

| Cần biết | Mở | Lệnh |
| --- | --- | --- |
| Yêu cầu `<ID>` nói gì | [Tiền tố ID → miền](domains/README.md#bản-đồ-miền) | `cargo xtask specification query <ID>` |
| Quyết định nào có hiệu lực, revision nào chờ ký | [Kho quyết định](decisions/README.md) | `cargo xtask decision query <ID>` |
| Hai khái niệm khác nhau ở đâu | [Thuật ngữ xuyên miền](domains/README.md#phân-biệt-thuật-ngữ-xuyên-miền) | |
| Hành trình này nằm ở route, code và test nào | [Bản đồ tính năng](engineering/feature-map.md) | |
| Cài môi trường, chạy lệnh, chọn lane | [Engineering](engineering/README.md) | `cargo xtask doctor` |
| Diff này cần kiểm gì | [Lệnh theo phạm vi](engineering/scoped-workflows.md) | `cargo xtask verify changed --base SHA --head SHA --plan` |
| Màn hình này phải trông thế nào | [Design system](design-system/README.md) | |
| Endpoint, payload, mã lỗi | [API](api/README.md) | |
| URL chuẩn và redirect | [URL chuẩn hóa](architecture/canonical-urls.md) | |
| Sửa thông tin này ở tệp nào | [Quyền sở hữu đặc tả](references/specification-ownership.md) | |
| Đường dẫn trong issue hoặc PR cũ giờ ở đâu | [Đối chiếu đường dẫn](references/documentation-paths.md) | |

## Ký hiệu

Dùng chung trong các bảng chỉ mục, thuật ngữ và quyết định.

| Ký hiệu | Nghĩa |
| --- | --- |
| `cur` · `head` | Revision có hiệu lực · revision mới nhất của cùng ID |
| `∅` | Chưa có bản ghi. Khác `0`, `false`, `unknown` và `unavailable` |
| `≡` | Trùng nhau |
| `A ≠ B` | Hai khái niệm khác nhau, không dùng thay nhau |
| `A ⊃ B` | A chứa B |
| `A ⇒ B` · `A ⇏ B` | Có A thì có B · có A chưa đủ để kết luận B |
| `A ∧ B` · `¬A` | Cả A và B · không A |
| `A → B` | Chuyển từ A sang B |

## Bốn chiều trạng thái

Ghi riêng từng chiều trong tài liệu, review và bàn giao.

| Chiều | Giá trị | Nguồn |
| --- | --- | --- |
| Quyết định sản phẩm | `PRODUCT_CONFIRMED`, `DEFERRED`, `OPEN` | [Kho quyết định](decisions/README.md) |
| Quyết định kiến trúc | `DESIGN_PROPOSED`, `Provisional`, `Accepted` | [Kho quyết định](decisions/README.md), [sổ kiến trúc](architecture/decision-log.md) |
| Mức triển khai | `NOT_IMPLEMENTED`, `core`, `persistence-api`, `worker-provider`, `web`, `cmp` | Sổ triển khai của [miền](domains/README.md#bản-đồ-miền) |
| Bằng chứng | Lệnh, SHA, kết quả, ranh giới | Sổ triển khai của miền, CI artifact |

- merge ⇏ signoff. merge ⇏ `Accepted`.
- `PRODUCT_CONFIRMED` ⇏ đã triển khai.
- test tồn tại ⇏ `PASS`. `PASS` chỉ có nghĩa tại SHA đã chạy.

Lời xác nhận hướng của chủ sản phẩm trong brief hay issue chưa phải signoff: ghi
`PRODUCT_DIRECTION_CONFIRMED` hoặc `ARCHITECTURE_DIRECTION_CONFIRMED` kèm proposal `PENDING`
trong [kho quyết định](decisions/README.md#đề-xuất-một-revision). Không tự đặt nhãn `*_CONFIRMED`
khác, kể cả cho lựa chọn thiết kế của owner; `verify static docs` chặn các nhãn đó trong Markdown.

## Bản đồ thư mục

| Thư mục | Nội dung | Tài liệu |
| --- | --- | --- |
| [domains](domains/README.md) | Yêu cầu, đặc tả, LayoutSpec và hiện trạng theo miền | README mỗi miền liệt kê đủ |
| [decisions](decisions/README.md) | Kho TOML, quy trình proposal và signoff | [truy vết yêu cầu → model](decisions/product-decision-coverage.md) · [giới hạn công cụ](decisions/registry-coverage.md) |
| product | Phạm vi sản phẩm | [vision](product/vision.md) · [PRD](product/requirements.md) · [DecisionDelta 10–30/11/2026, lịch sử](product/product-decision-history.md) |
| architecture | Quyết định và ranh giới toàn hệ thống | [tech stack](architecture/technology-stack.md) · [sổ D, INV, S](architecture/decision-log.md) · [bất biến và quyết định xuyên miền](architecture/requirements-and-evidence.md) · [PostgreSQL và Identity](architecture/identity-database-boundaries.md) · [frontend Cloudflare](architecture/edge-frontend.md) · [URL](architecture/canonical-urls.md) · [Protobuf](architecture/protobuf-api-contracts.md) |
| [engineering](engineering/README.md) | Setup, lệnh, kiểm chứng, vận hành cục bộ | README liệt kê đủ |
| [design-system](design-system/README.md) | Quy tắc giao diện và mục lục LayoutSpec | README liệt kê đủ |
| [api](api/README.md) | Danh mục API Product, Staff, RPC riêng | [App HTTP v1](../services/vink-app/contracts/http/v1/README.md) · [Identity RPC v1](../services/vink-identity/contracts/rpc/v1/README.md) · [kiểm kê Protobuf](api/protobuf-inventory.md) |
| references | Tra cứu | [sở hữu đặc tả](references/specification-ownership.md) · [đường dẫn cũ](references/documentation-paths.md) · [nguồn nghiên cứu](references/sources.md) |

Ngoài `docs/`: [production](../infra/production/README.md) · [Cloudflare edge](../infra/production/cloudflare-edge.md) ·
[model đích](../services/vink-app/behavior/target/README.md) · [AGENTS.md](../AGENTS.md) · [skills](../.agents/skills/README.md).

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

Khi đổi hành vi, cập nhật sổ triển khai của owner bằng trạng thái hiện hành thay vì nối thêm changelog.

Khi dọn tài liệu:

- Giữ SHA, lệnh, target, kết quả và giới hạn còn cần truy vết. Dẫn phần lịch sử về permalink GitHub ghim commit hoặc PR.
- Không để kế hoạch đã xong, bảng `cur`/`head` chép tay hay số đo cũ trông như backlog, luật hiện hành hoặc `PASS` ở `HEAD`.
- Không sửa bytes đã ký, import pin, hay baseline và fixture còn consumer.
- Tuổi tài liệu không phải lý do xóa bằng chứng duy nhất.
