# Markdown Live Preview và mục lục

[Tạo bài và bố cục hiện hành](format-picker-design.md) · #1141 thay phần chọn định dạng.

## LayoutSpec hợp nhất

```text
LayoutSpec: Single Live Preview + Mục lục Cách 1 + Nút lưu nháp (#1141)
Context: Tác giả soạn/sửa bản thảo Markdown tại /desk và /desk/:id trên Vink Web.
Intent: Giữ mặt viết yên tĩnh, một EditorView duy nhất bảo toàn nguồn và undo/IME, tách rõ nút hành động chính theo trạng thái phiên bản.
Sources: origin/develop@fd4cb980; apps/vink-web/src/pages/desk.rs, apps/vink-web/src/editor.rs, apps/vink-web/editor/src/editor.ts, apps/vink-web/style/vink.css, packages/ui-system/shared/tokens.json.
References: Bản mẫu 18/11 (ban-viet-live-preview.html, ban-viet-gui-luu.html, thư mục 5 ảnh Drive); NO_APPROVED_REFERENCE.

Screen #ban-viet (/desk — DeskIndex)
  Region #heading (.vk-desk-heading)
    Heading #desk-title ("Bàn viết")
    [Khi đã có tác phẩm hoặc đang tìm] Row .vk-desk-create
      Button #create-draft ("Viết bài")
  [Kết quả không lọc có 0 tác phẩm] EmptyState tạo bản thảo đầu tiên
    Row .vk-desk-create
      Button #create-draft ("Viết bài")

Screen #ban-viet-editor (/desk/:id — DraftEditor)
  Column .vk-desk--editor[data-format=markdown]
    Header .vk-editor-heading
      Link .vk-editor-heading__back[href="/desk"] (Tonal pill + ArrowBack + "Bàn viết")
      Heading #editor-heading ("Chỉnh sửa bài viết")
    Region #editor-toolbar (EditorToolbar, paper_first=true)
      Slot #save-slot[data-status=saved|unsaved|saving|failed|conflict|loading][data-quiet]
        Readout [data-testid="save-status"] (rỗng khi clean hoặc autosave bình thường, #593; trạng thái chưa lưu/lỗi/xung đột khi cần xử lý)
        Action #save (ButtonVariant::Filled khi bẩn, Tonal khi Retry):
          - Chưa có phiên bản được xác nhận: SVG Save (Lucide 18×18 stroke, cách chữ 8px) + "Lưu nháp" | khi pending: Spinner 18×18 + "Đang lưu…"
          - Đã xác nhận phiên bản >= 1: SVG Save (Lucide 18×18 stroke, cách chữ 8px) + "Lưu" | khi pending: Spinner 18×18 + "Đang lưu…"
      Actions: Native <details id="editor-save-details"> ("Thêm")
    Region .vk-editor-recovery (chỉ hiện khi failed hoặc conflict)
    Region #editor-markdown-toolbar (role="group", aria-label="Công cụ Markdown")
      Group .vk-editor-format-tools
        Button #md-heading-tool (H + ExpandMore, mở menu #md-heading-menu chọn Văn bản thường / Tiêu đề cấp 1..6)
        Button #md-bold ("B" — Đậm)
        Button #md-italic ("I" — Nghiêng)
        Button #md-link (icon Liên kết)
        Button #md-find (kính lúp, "Tìm trong bài")
      Khi tìm, bảng tìm thay thanh định dạng, có nút chuyển kết quả, đóng và mở hàng thay thế.
      Button #outline-toggle[aria-expanded=true|false] ("Mục lục")
    Grid .vk-editor-workspace[data-outline=open|closed]
      Region .vk-editor-paper
        FieldBody: Label#editor-body-label + BodyEditor [data-testid="editor-body"] (1 EditorView duy nhất)
        [Markdown có lỗi title] Lỗi H1 đầu tiên cạnh nhãn Nội dung, liên kết qua aria-describedby
      Aside #editor-outline-panel.vk-editor-outline (khi mở)
        Header .vk-editor-outline__top: Heading#outline-title ("Mục lục") + IconButton#outline-close ("Đóng mục lục")
        Nav [aria-label="Các tiêu đề mục trong bản thảo"]:
          OrderedList #outline-list.vk-editor-outline__list
            - Item H1 đầu tiên (.vk-editor-outline__item--title): Literata 650 1.12rem
            - Item H2 (.vk-editor-outline__item--h2): Be Vietnam Pro 600 0.89rem
            - Item H3–H6 (.vk-editor-outline__item--sub): 0.83rem, thụt --outline-indent (tối đa 3 nấc * 16px desktop / 12px hẹp)
            - Nút chọn mục: min-block-size 48px, nền Lavender --vk-primary-container + aria-current="location" khi đang viết
          Empty/Pending #outline-empty ("Chưa có tiêu đề mục" | "Đang cập nhật mục lục…")
    Region .vk-editor-work-info (WorkInfo — gắn thẻ TAG-PR-05)
    Region .vk-publication (PublicationPanel — gửi duyệt revision đã lưu)

Hierarchy: Một primary CTA trên #editor-toolbar theo trạng thái dirty/saving/retry.
Sizing: Nút điều khiển đạt tối thiểu 48×48 CSS px (hoặc ≥44px compact); icon trong #save cố định 18×18 CSS px, gap 8px; Select Inset16 dùng 16/16/40 CSS px (icon, inset, padding cuối; padding đầu 16px); cột mục lục 17rem khi viewport rộng ≥1024px ở scale 100%, gap 24px.
Responsive: <1024px hoặc chữ 200%, #editor-outline-panel chuyển thành panel/sheet nổi toàn chiều ngang có backdrop và trả focus về #outline-toggle khi đóng; các cụm nút trong #editor-markdown-toolbar tự xuống hàng không tràn ngang ở 320px/200%.
Scroll: Thanh định dạng bám đỉnh vùng cuộn của giấy trên desktop và của trang trên màn hẹp. Chế độ Tập trung ẩn thanh này. Cuối bài chừa 35dvh để tác giả có thể cuộn dòng cuối lên cao. Nhảy mục lục dùng scrollIntoView({ y: "center" }) trên EditorView.
Overlays: #md-heading-menu dùng role="menu" gọn dưới #md-heading-tool (Escape trả focus về #md-heading-tool).
Themes: Light/Dark dùng chung token --vk-surface, --vk-surface-container, --vk-primary, --vk-primary-container, --vk-on-primary-container, --vk-on-surface-variant.
States: phân biệt rõ loading, clean (yên lặng từ #593), dirty ("Lưu nháp"/"Lưu"), pending ("Đang lưu…"), failed/uncertain, conflict, outline empty/partial/ready, và conversion blocked khi composing/saving/conflict.
Interaction: Caret vào dòng heading lộ dấu # với class .cm-markdown-marker, rời dòng ẩn dấu bằng Decoration.replace({}); chạm vùng **đậm**/*nghiêng*/[liên kết](url) lộ cú pháp cục bộ; khi view.composing/compositionStarted chỉ map decoration theo changes để bảo vệ IME tiếng Việt; mọi lệnh H/B/I/Liên kết kiểm tra generation/composing/readOnly và ghi một bước Undo.
Accessibility: 1 H1 trang (#editor-heading), aria-current="location" trên mục đang viết, vùng bấm ≥48px, aria-busy và aria-disabled trên #save khi đang gửi/lưu, vòng focus visible 2px.
Invariants:
  - Icon của #save: 18×18 CSS px, stroke-width 2px, cách nhãn 8 CSS px (dung sai ±1px).
  - Không tràn ngang (scrollWidth <= clientWidth + 1) ở 320/390/834/1024/1440px × 100%/200%.
  - Một EditorView duy nhất không bị remount khi ẩn/hiện cú pháp, mở/đóng mục lục, đổi theme.
Compare: So sánh ảnh chụp và assertion thực tế trên Chrome (Light/Dark, 320/390/1024/1440, 100%/200%) cho Markdown.
```

## Viết và tìm trong bài dài

- Nút H, B, I, liên kết và tìm kiếm có vùng chạm tối thiểu 44 × 44 CSS px. Chú thích ưu tiên phía trên và ẩn trên thiết bị không hỗ trợ rê chuột.
- Đậm và nghiêng áp dụng theo cây CommonMark. Trong vùng đã có định dạng, đặt con trỏ và bấm lại để gỡ. Giữa một từ chưa định dạng, lệnh áp dụng cho từ đó. Vùng chọn nhiều dòng được bọc từng dòng, giữ khoảng trắng biên, khổ thơ và dấu đầu dòng. Một lần hoàn tác trả về nguồn trước lệnh.
- Tìm trên toàn bộ nguồn bằng kính lúp hoặc Ctrl/⌘+F. Enter và Shift+Enter chuyển kết quả. Mở hàng thay thế bằng nút Thay thế, Ctrl/⌘+H hoặc Ctrl/⌘+Alt+F. Escape trả focus về kết quả trong bài. Gõ ở bảng tìm không sửa nháp. Thay tất cả là một bước hoàn tác.
- Bảng tìm chỉ thuộc Bàn viết. [Runtime](../../../apps/vink-web/editor/README.md) giữ truy vấn trong EditorView và dùng cùng lịch sử sửa với bài.

## Lựa chọn kỹ thuật

- **`#256 CHOICE-01`:** Chọn **A + phối hợp bounded**: dùng `commonmarkLanguage` (`@codemirror/lang-markdown`) cùng `ViewPlugin` đọc `view.visibleRanges` để gắn line decoration (`cm-writing-h1..6`, `cm-writing-quote`) và inline mark/replace decorations (`HeaderMark`, `StrongEmphasis`, `Emphasis`, `Link`, `InlineCode`, `QuoteMark`), kèm guards trong `compositionStarted` chỉ map `decorations.map(update.changes)`. Lý do: tái dụng incremental parse của Lezer/CodeMirror mà không parse lại toàn văn bản mỗi khi di chuyển caret. Với link nhiều dòng, replacement chỉ che cú pháp trong từng dòng nhìn thấy và giữ nguyên các chỗ xuống dòng.
- **`#256 CHOICE-02`:** Chọn **B — CommonMark 0.31.2 lõi không extension**, đồng nhất với `packages/markdown-text` dùng chung khi tính tiêu đề ở server và xem trước chuyển đổi (`pulldown-cmark` `Options::empty()`). Mọi cú pháp ngoài CommonMark lõi (fence, HTML thô, escape) hiển thị nguyên văn an toàn.
- **`#257 CHOICE-01`:** Chọn **A — duyệt có giới hạn (`ensureSyntaxTree(state, doc.length, 8)`) trên cùng cây cú pháp** và công bố trạng thái `ready` / `partial` kèm `generation` (bộ đếm tăng khi sửa nguồn) để chặn click mục cũ (`stale`). Khi cây còn partial, tiếp tục parse ở frame sau, kể cả khi tác giả không gõ thêm.
- **`#257 CHOICE-02`:** Chọn **Cột phải (landmark ở desktop) ở desktop rộng (`>= 1024px`, scale 100%) và sheet/modal dialog ở màn hẹp hoặc chữ `200%`**, kiểm `Escape` và trả focus về `#outline-toggle`.
