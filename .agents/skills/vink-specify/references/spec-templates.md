# Mẫu đặc tả và bản ghi quyết định (`vink-specify`)

Khi spec dẫn một quyết định đã chuyển, dùng [kho TOML](../../../../docs/decisions/README.md) để tra
ID và revision. Chỉ ghim trong spec cần theo dõi freshness. Bàn giao ghi snapshot và đối chiếu
ngữ nghĩa ngay cả khi pin còn đúng.

## 1. Mẫu bản ghi quyết định (Decision Record)

Dùng mẫu này cho bàn giao hoặc quyết định còn lưu ở Markdown. Với ID đã chuyển, lấy dữ liệu
tương ứng cho proposal và ghi phần căn cứ/tác động vào bàn giao.

```markdown
### [ID quyết định] — [Tên ngắn gọn, phạm vi áp dụng]

- **Câu hỏi cần giải quyết:** [Tình huống thực tế và vấn đề sản phẩm/kiến trúc cần chốt]
- **Lựa chọn đã chốt & lý do:** [Phương án được chọn, hệ quả chính, người quyết định (`PRODUCT_CONFIRMED` bởi chủ sản phẩm hoặc `DESIGN_PROPOSED` bởi agent)]
- **Nguồn xác nhận:** [Ngày, ngữ cảnh cuộc trao đổi / PR / issue]
- **Quyết định cũ bị thay thế (nếu có):** [ID/mục cũ bị thay thế một phần hay toàn bộ; phần nào của quyết định cũ vẫn giữ nguyên]
- **Tài liệu sở hữu cần cập nhật:** [Nguồn TOML hoặc Markdown của miền và các bản đọc cần sinh lại]
- **Điểm còn mở & điều kiện xem lại:** [Các mục `OPEN` liên quan và thời điểm/lát cắt bắt buộc phải chốt]
```

## 2. Mẫu đặc tả 7 phần theo miền

Chỉ dùng các mục có liên quan tới phạm vi thay đổi; giữ ngắn gọn và dẫn link thay vì chép lại:

```markdown
## 1. Mục tiêu và nghiệm thu
- **Yêu cầu sở hữu:** [ID và link đến bản đọc của miền]
- **Trạng thái 4 chiều:**
  - Quyết định sản phẩm: `PRODUCT_CONFIRMED` | `DEFERRED` | `OPEN`
  - Quyết định kiến trúc: `DESIGN_PROPOSED` | `Provisional` | `Accepted`
  - Mức triển khai: `NOT_IMPLEMENTED` | `core` | `persistence-api` | `worker-provider` | `web` | `cmp`
  - Bằng chứng: [lệnh/lane + SHA hoặc `NOT_RUN`]
- **Nghiệm thu quan sát được:** [Hành vi thành công và các nhánh từ chối/lỗi]

## 2. Thuật ngữ domain
| Tên trong sản phẩm (Tiếng Việt) | Tên trong code / API / DB | Trạng thái (`existing` / `proposed`) | Ghi chú ranh giới |
| --- | --- | --- | --- |

## 3. Quyền và trách nhiệm
| Actor | Hành động | Đối tượng & trạng thái | Điều kiện cho phép | Nguồn quyền & kiểm tra bền vững tại commit (PostgreSQL, không phải giả định của model) |
| --- | --- | --- | --- | --- |

## 4. Trạng thái và chuyển trạng thái
- [Các trục trạng thái độc lập, version/generation fence, idempotency receipt, điều kiện từ chối stale]

## 5. Trải nghiệm người dùng (UX contract)
- [Hiển thị theo trạng thái, copy tiếng Việt, xử lý chờ/lỗi/xung đột]
- **Ranh giới thiết kế trước runtime (nếu áp dụng):**
  - *Target UX vs hành vi đang chạy:* [...]
  - *Dữ liệu mẫu vs API thật:* [...]
  - *Phụ thuộc runtime cần hoàn tất trước khi nghiệm thu E2E:* [...]

## 6. Hợp đồng dữ liệu, quyền riêng tư và AI
- **Lưu trữ & vòng đời xóa:** [Bảng/trường sở hữu, hành vi khi chuyển riêng tư / tác giả xóa / kiểm duyệt thu hồi bản công khai]
- **Ranh giới AI provider (nếu có):**
  - Chỉ gửi khi có hành động gửi duyệt rõ ràng (không bao giờ gửi khi lưu nháp riêng `MOD-05`/`INV-08`).
  - Chỉ gửi đúng snapshot bất biến đang xét; không gửi thông tin định danh thừa.
  - Không ghi nội dung bài/bình luận riêng tư vào log vận hành.
  - Xác định rõ thời gian lưu kết quả đánh giá và hành vi khi bài bị xóa.
  - Không suy quyền sử dụng dữ liệu chỉ vì struct/bảng đã có sẵn trường đó.

## 7. Triển khai, bằng chứng và gap còn lại
- **Code owners:** [`services/vink-app/src/...`, `apps/vink-web/src/...`]
- **Kiểm chứng:** [`cargo xtask verify quick|discussion|postgres|web|kani`]
- **Gap còn lại:** [Phần chưa triển khai hoặc chưa chạy kiểm thử]
```
