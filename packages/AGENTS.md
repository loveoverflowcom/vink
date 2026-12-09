## Entry points

Từ nền lên: [contract và state thuần](read-lifecycle/src/lib.rs) → [UI primitives](ui-system/leptos) → [patterns](ui-system/patterns) và feature slices → [app shell](../apps/vink-web/src/lib.rs).

## Authoritative contracts

[Thiết kế phụ thuộc](../.agents/skills/vink-architect/references/physical-design.md) định hướng các tầng. [Bản đồ UI](ui-system/README.md) xác định owner của từng thay đổi.

## Do not hand-edit & boundaries

[web_boundary](../xtask/src/web_boundary.rs) kiểm đồ thị qua intl_graph, web_auth_graph và read_lifecycle_graph. [checks::ui_system](../xtask/src/checks.rs) chặn phụ thuộc service và I/O của UI. Sơ đồ tầng còn lại là định hướng thiết kế.
Sửa [nguồn token](ui-system/shared/tokens.json) rồi sinh lại đầu ra theo [hướng dẫn UI](ui-system/README.md).

## Fastest local verify

Chọn phép kiểm theo package đã sửa từ gốc repo, rồi chạy lệnh tương ứng trong kế hoạch.

```sh
./tools/local-budget run -- cargo xtask verify changed --plan
```
