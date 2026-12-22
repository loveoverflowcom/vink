# Bản đồ owner UI

Điểm bắt đầu để tìm file; đọc source hiện hành trước khi khẳng định nguyên nhân hoặc sửa. Dùng component đang có trước khi
tạo mới. Nguồn gốc và các SHA mà nhóm skill UI kế thừa ở [provenance](provenance.md), chỉ cần khi bảo trì skill.

## Owner map cho bàn giao code

`src/...` dưới đây tính từ `apps/vink-web/`.

| Phần | Owner |
| --- | --- |
| Router và hydration | [lib.rs](../../../../apps/vink-web/src/lib.rs) |
| Shell và điều hướng | [shell.rs](../../../../apps/vink-web/src/shell.rs) dùng primitive [vink-ui navigation](../../../../packages/ui-system/leptos/src/navigation.rs) |
| Giao diện `/me` và `/settings` | [appearance.rs](../../../../apps/vink-web/src/appearance.rs) giữ bootstrap và preference, [me.rs](../../../../apps/vink-web/src/pages/me.rs) giữ điểm chỉnh |
| Trang Product (Khám phá, Reader, hồ sơ, bộ sưu tập, not found…) | `src/pages/`, bắt đầu từ [mod.rs](../../../../apps/vink-web/src/pages/mod.rs) |
| Bàn viết | `src/pages/desk.rs`; danh sách và adapter focus/IME ở `src/pages/desk/works.rs`; paging và trạng thái đọc ở `src/author_works.rs` |
| Pure save state, leave intent; guard rời trang | `src/desk_state.rs`; `src/navigation.rs` |
| Document, render nguồn | `src/document.rs`, `src/document/markdown.rs` |
| CodeMirror bridge; runtime | `src/editor.rs`; `editor/` |
| Consumer API, transport, SSR read seam | `src/contract.rs`, `src/api.rs`, `src/server.rs` |
| Admin | [Router Staff](../../../../apps/vink-admin-web/src/lib.rs), [URL chuẩn](../../../../docs/architecture/canonical-urls.md); host riêng, giữ Back và focus theo nhóm |
| Giá trị token | `packages/ui-system/shared/tokens.json` → sinh `packages/ui-system/leptos/style/{tokens.css,tailwind-theme.css}`, Rust, Kotlin bằng `cargo xtask ui-tokens` |
| CSS và utility Web, ba owner | Primitive `packages/ui-system/leptos/{src,style/vink-ui.css}`; composition `packages/ui-system/patterns/leptos/{src,patterns.css}`; layout trang và prose `apps/vink-web/{src,style/vink.css}`. Rule DOM CodeMirror nằm ngoài layer ở cuối `packages/ui-system/leptos/tailwind/web.css`. [Cách viết utility](../../vink-leptos-web/references/tailwind.md) |
| Leptos Preview | [Host preview](../../../../apps/vink-preview/leptos), CSS host ở [preview.css](../../../../apps/vink-preview/leptos/style/preview.css) |
| Compose Multiplatform | [Owner CMP](../../vink-cmp-mobile/references/owners-and-evidence.md) |
| Browser smoke | `apps/vink-web/e2e/browser-smoke.mjs` |
| Domain, application, HTTP, persistence | `services/vink-app/src/` |
