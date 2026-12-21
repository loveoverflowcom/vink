# M2 · Tuyển tập cá nhân

[Đặc tả COL-01..06 và Q1–Q9](../../../../docs/domains/collections/specification.md).
`collections.qnt` là model duy nhất của policy này. Miền hữu hạn gồm một owner, hai tuyển tập,
ba WorkId của owner và một bài người khác; tối đa tám id lượt duyệt. Mỗi bước là một commit
đã tuần tự hóa. Quyền đọc body và policy của work do Publication cấp; model dùng các giá trị
biểu diễn public pointer hiện hành hoặc trạng thái không đọc được.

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
| `permission_order_and_context` · 44 bước | Owner, non-owner, membership, public và private, public pointer còn hợp lệ, reorder/CAS, filtered cursor và context |
| `metadata_and_lifecycle` · 31 bước | Pending, từ chối, retry, khóa version/attempt/policy, đóng, xóa, retirement |
| `mutatedOrStep` · bước 3 | OR thay AND làm lộ membership của tuyển tập riêng tư |
| `mutatedPendingStep` · bước 2 | Công khai tuyển tập khi metadata đang chờ |
| `mutatedStaleStep` · bước 5 | Approval metadata cũ được áp lên metadata mới |

Runner typecheck, mô phỏng 1.000 mẫu với seed 41 và tối đa 40 transition, kiểm drift vector,
và đòi ba counterexample thật. Rust replay nhận 75 bước hợp lệ và 10 bước input của các mutant
qua Domain/Application, so kết quả và state với vector. Đây là kiểm ở lõi thuần, gồm cả
contract page/context. Authority tại commit, PostgreSQL, HTTP/caching, provider, browser và
Apalache/exhaustive checking nằm ngoài bằng chứng này.
