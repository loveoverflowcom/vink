# M2 · Tuyển tập cá nhân

[Đặc tả COL-01..06 và Q1–Q9 (đã cập nhật Q4/Q8 theo #1201)](../../../../docs/domains/collections/specification.md).
`collections.qnt` là model duy nhất của policy đổi quyền trực tiếp này. Miền hữu hạn gồm một owner,
hai tuyển tập, ba WorkId của owner và một bài người khác. Mỗi bước là một commit đã tuần tự hóa.
Quyền đọc body của work do Publication cấp; model dùng các giá trị biểu diễn public pointer hiện hành
hoặc trạng thái không đọc được.

Dùng pin Quint của discussion. Chạy từ gốc repo:

```sh
npm ci --ignore-scripts --no-audit --no-fund --prefix services/vink-app/behavior/discussion
node services/vink-app/behavior/target/verify.mjs --collections
cargo xtask verify unit app --filter collections
```

Thêm `--write` cho runner khi chủ động cập nhật fixture. Chạy Cargo theo
[local resource budget](../../../../docs/engineering/local-resource-budget.md) trên Mac.
Lane chung `cargo xtask verify discussion` cũng giữ các kiểm tra này.

| ITF | Phạm vi |
| --- | --- |
| `permission_order_and_context` · 40 bước | Owner, non-owner, membership, đổi quyền trực tiếp `private <-> public`, public pointer còn hợp lệ, reorder/CAS, filtered cursor và context |
| `audience_and_lifecycle` · 23 bước | CAS `metadata_version` chung giữa `edit` và `set_audience`, `expected_audience` chặn tab cũ, sửa giữ nguyên quyền, đóng, xóa, retirement |
| `mutatedOrStep` · bước 3 | OR thay AND làm lộ membership của tuyển tập riêng tư |
| `mutatedPrivateLeakStep` · bước 1 | Bỏ qua `audience == "public"` làm mở tuyển tập vừa tạo ở chế độ Chỉ mình tôi |
| `mutatedAudienceStep` · bước 3 | `edit` bỏ qua `expectedVersion`/`expectedAudience` sau khi tab khác công khai tuyển tập |

Runner typecheck, mô phỏng 1.000 mẫu với seed 41 và tối đa 40 transition, kiểm drift vector,
và đòi ba counterexample thật. Rust replay chạy toàn bộ bước hợp lệ và input của ba mutant
qua Domain/Application, so kết quả và state với vector. Đây là kiểm ở lõi thuần, gồm cả
contract page/context. Authority tại commit, PostgreSQL, HTTP/caching, provider, browser và
Apalache/exhaustive checking nằm ngoài bằng chứng này.
