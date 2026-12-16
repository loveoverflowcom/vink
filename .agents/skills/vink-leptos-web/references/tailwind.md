# Viết và review utility Tailwind trong Leptos

Tra [nền tảng Web](../../../../docs/engineering/tailwind-web-foundation.md) để biết phiên bản,
nguồn compiler, thứ tự layer, ngoại lệ và cách kiểm. Dùng component của `vink-ui` hoặc
`vink-patterns` trước khi tự ghép điều khiển ở trang.

## Viết class tại consumer

Đặt layout mới trong Rust. Viết nguyên tên utility để compiler đọc được mọi nhánh.
Dùng `class:` cho tên đơn giản, tuple cho variant có dấu hai chấm hoặc giá trị trong ngoặc.
Mỗi tuple chỉ nhận **một token** vì Leptos dùng `classList` sau hydrate.

```rust
view! {
    <div class="flex flex-wrap items-center gap-vk-2"
         class:rounded-none=banner
         class:rounded-vk-md=!banner
         class=("forced-colors:border", true)
         class=("forced-colors:border-[CanvasText]", true)>
        {children()}
    </div>
}
```

- Với enum, trả về chuỗi tĩnh đầy đủ từ từng nhánh `match`. Ghép tên hook ngữ nghĩa
  theo enum được phép. Tránh `format!("bg-vk-{tone}")` vì compiler không chạy Rust.
- Chọn một utility cho mỗi thuộc tính ở cùng breakpoint và state. Đảo vị trí class
  trong HTML không giải quyết xung đột. Kiểm cả override từ cha khi chuyển style con.
- Ưu tiên role `text-vk-*`, `bg-vk-*`, `gap-vk-*`, `rounded-vk-*`, `duration-vk-*`.
  Cho phép geometry như `min-w-0`, `[min-inline-size:0]` và màu hệ thống trong forced colors.
  Với role còn thiếu, mở rộng token nguồn. Tránh palette mặc định và literal tùy ý.
- Nếu chuỗi xuất hiện ở nhiều caller, đặt hằng hoặc helper cạnh component.
  Xem [InlineNotice](../../../../packages/ui-system/leptos/src/feedback.rs) và
  [DraftMetadata](../../../../packages/ui-system/patterns/leptos/src/lib.rs).

## Trước khi duyệt

1. Kiểm utility có mặt trong **output của đúng host**. So computed style trước/sau hydrate,
   focus, bàn phím, loading/error/disabled, breakpoint hẹp, theme lồng, forced colors,
   reduced motion và cỡ chữ ứng dụng 100%/150%. Ghi stress 200% riêng.
2. Gỡ declaration thừa khi đã chuyển sang utility. Giữ hook phục vụ JS, E2E, ARIA hoặc
   state runtime. Khi xóa cả selector, kiểm cả tên ghép và các gói import stylesheet.
   Cập nhật `retained_css` nếu họ selector thay đổi. Không đưa CSS giữ lại sang hàng loạt `@apply`.
3. Với Editor, kiểm cùng EditorView, chữ chưa lưu, selection, undo và composition.
   [Hướng dẫn runtime](editor-and-runtime.md#editor-and-discussion) phân biệt mô phỏng
   trình duyệt và IME hệ điều hành. Ảnh không xác nhận tương tác hay quyền người dùng.
