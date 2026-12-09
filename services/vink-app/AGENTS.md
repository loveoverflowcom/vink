## Entry points

Từ [điểm khởi động](src/main.rs), theo [HTTP](src/http) đến [application](src/application) và [domain](src/domain).

## Authoritative contracts

Tra [contract HTTP](contracts/http/v1/README.md) và [registry của miền](../../docs/domains/README.md), ví dụ [kiểm duyệt](../../docs/domains/moderation/implementation.md).

## Do not hand-edit & boundaries

Sinh lại [binding HTTP](src/http/proto/generated) và [binding Identity](src/identity/proto/generated) từ [hợp đồng Protobuf](../../docs/architecture/protobuf-api-contracts.md). Giữ chiều phụ thuộc theo [physical design](../../.agents/skills/vink-architect/references/physical-design.md).

## Fastest local verify

Kiểm target API từ gốc repo khi đổi handler.

```sh
./tools/local-budget run -- cargo xtask verify check app --target api
```
