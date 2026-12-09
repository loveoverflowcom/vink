## Entry points

[Router Leptos](src/lib.rs) ghép các [trang sản phẩm](src/pages/mod.rs).

## Authoritative contracts

Tra hành vi tại [miền phụ trách](../../docs/domains/README.md) và [contract HTTP v1](../../services/vink-app/contracts/http/v1/README.md).

## Do not hand-edit & boundaries

Đổi contract rồi sinh lại [mã Protobuf phía Web](src/contract/proto/generated). Kiểm caller và artifact theo [ranh giới Web/Preview](../../docs/engineering/web-preview-boundary.md).

## Fastest local verify

Kiểm state và contract của Web từ gốc repo.

```sh
./tools/local-budget run -- cargo xtask verify unit web
```
