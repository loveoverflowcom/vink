## Entry points

Mở [host Leptos](leptos/src/lib.rs) cho specimen và mock Web, [host CMP](cmp) cho Compose. [Bảng host](README.md) dẫn đến lệnh chạy từng nền tảng.

## Authoritative contracts

[Ranh giới Web/Preview](../../docs/engineering/web-preview-boundary.md) quy định caller, fixture và điều kiện đưa một màn sang sản phẩm.

## Do not hand-edit & boundaries

Chỉnh [entry Tailwind Preview](../../packages/ui-system/leptos/tailwind/preview.css) để build lại stylesheet. Giữ mock trong host Preview.

## Fastest local verify

Kiểm phần Rust của host Leptos từ gốc repo. Với CMP, chọn phép kiểm trong bảng host ở trên.

```sh
./tools/local-budget run -- cargo xtask verify unit preview
```
