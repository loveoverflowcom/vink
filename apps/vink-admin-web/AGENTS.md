## Entry points

[Điểm mount CSR](src/lib.rs) ghép [các trang quản trị](src/pages.rs).

## Authoritative contracts

Tra quyền theo [hợp đồng Staff](../../docs/domains/moderation/admin-staff-contract.md) và [registry kiểm duyệt](../../docs/domains/moderation/implementation.md).

## Do not hand-edit & boundaries

Sinh lại [binding Staff](src/api/proto/generated) từ [hợp đồng Protobuf](../../docs/architecture/protobuf-api-contracts.md). Giữ Admin trong [ranh giới ứng dụng](../../docs/engineering/web-preview-boundary.md).

## Fastest local verify

Kiểm hành vi phía Admin từ gốc repo.

```sh
./tools/local-budget run -- cargo xtask verify unit admin
```
