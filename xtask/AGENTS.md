## Entry points

Theo [CLI](src/cli.rs) đến [điểm điều phối](src/main.rs). Các phép kiểm tài liệu đi qua [checks](src/checks.rs).

## Authoritative contracts

[Scoped workflows](../docs/engineering/scoped-workflows.md) định nghĩa selector và phạm vi kiểm. [Local resource budget](../docs/engineering/local-resource-budget.md) quy định cách chạy trên máy dùng chung.

## Do not hand-edit & boundaries

Khi đổi view đặc tả, sửa [nguồn TOML](../docs/references/specification-ownership.md) hoặc [renderer](src/decision) rồi sinh lại Markdown bằng lệnh trong [chỉ dẫn gốc](../AGENTS.md#local-instructions).

## Fastest local verify

Kiểm các guard trong checks từ gốc repo. Khi đổi module khác, thay bộ lọc bằng tên module đó.

```sh
./tools/local-budget run -- cargo xtask verify unit xtask --filter checks::
```
