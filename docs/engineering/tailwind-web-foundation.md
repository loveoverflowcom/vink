# Nền tảng Tailwind CSS v4 cho Web và Leptos preview (#417 / #418)

Ứng dụng dùng utility cho bố cục mới tại consumer Rust. Dùng lại primitive và pattern
trước khi thêm class. [Quy tắc viết và review](../../.agents/skills/vink-leptos-web/references/tailwind.md)
và [cách đo](web-performance-baseline.md) có phạm vi riêng.

## Quyết định và ranh giới

[VDR-WEB-TAILWIND-FOUNDATION@r1](../decisions/proposals/ui-system/VDR-WEB-TAILWIND-FOUNDATION.r1.toml)
vẫn **PENDING**. Bảng mô tả triển khai kỹ thuật. Chỉ chủ sở hữu ký quyết định.
Nghiệm thu giao diện, hiệu năng và phát hành là các kết luận riêng.

| Lựa chọn | Cách thực hiện và lý do |
| --- | --- |
| CHOICE-01 B | [Package riêng](../../packages/ui-system/leptos/tailwind/package.json) pin `tailwindcss` và `@tailwindcss/cli` đúng 4.3.5. [xtask](../../xtask/src/tailwind.rs) kiểm pin và lock, cài bằng `npm ci --ignore-scripts`. CLI phải hiểu `class:` của Leptos (từ 4.1.8). Web phát `/pkg/vink.css`, minify ở release. Preview phát `vink-preview.css`. |
| CHOICE-02 A | Không dùng Preflight để bảo toàn reset, native controls, prose và focus. Thứ tự `theme, base, legacy, components, utilities` cho phép utility thường thắng rule thường ở legacy. Với `!important`, thứ tự layer đảo lại. Kiểm fallback reduced motion và forced colors khi thay rule cha hoặc con. |
| CHOICE-03 A | [tokens.json](../../packages/ui-system/shared/tokens.json) là nguồn duy nhất. [Generator](../../xtask/src/ui_tokens.rs) sinh tokens CSS/Rust/Kotlin và `tailwind-theme.css`. `@theme inline` dùng `var(--vk-*)` tại phần tử để giữ ThemeScope gần nhất, role override, density và motion. Giữ rem cho chữ và đơn vị hình học của từng token. |
| CHOICE-04 B | Xóa namespace mặc định cho màu, font, chữ, weight, shadow và easing. [UI qualification](../../xtask/src/ui_qualification.rs) kiểm literal Rust và CSS, gồm cả class chưa sinh CSS. `style_exceptions` phải có lý do, owner và declaration còn tồn tại. |

## Đầu vào và ngoại lệ

Cả ba entry dùng `source(none)` và chỉ khai báo `@source` cho UI, patterns và nguồn
của host. [Web](../../packages/ui-system/leptos/tailwind/web.css) quét `apps/vink-web/src`,
[Preview](../../packages/ui-system/leptos/tailwind/preview.css) quét `apps/vink-preview/leptos/{src,examples}`,
[Admin](../../packages/ui-system/leptos/tailwind/admin.css) quét `apps/vink-admin-web/src`.
Không quét toàn repo, target hay bản thảo. Preview nhập thêm `writing-history.css`.
[Web assets](../../xtask/src/web_assets.rs) theo dõi recipe, compiler, nguồn và các import.
Khi lỗi compiler phải dừng build. Một lần cache hit không kiểm được tính tái lập.

[API coverage](../../packages/ui-system/shared/api-coverage.json) sở hữu danh sách
`retained_css` của `vink.css`, `vink-ui.css` và CSS host Preview. Mỗi nhóm chỉ một
consumer Rust đại diện và lý do giữ. `verify static repo` tách class, ID, tên keyframes
và selector độc lập không có hook. Pseudo-state dùng chung hook thuộc cùng họ.
Kiểm tĩnh nhận literal, `class:`, biến thể enum và ID dẫn xuất. Nó không chứng minh
mọi tổ hợp selector đều xuất hiện trong DOM. Rà JS, fixture, E2E và tên ghép trước khi xóa.

- **Migrated** gồm bố cục Notice, StatusBadge, ListEnd, DraftMetadata và các cụm
  của Desk, Discovery, Reader và Editor dùng utility trong Rust. Hook ngữ nghĩa có
  thể còn trên markup. Phần style còn hiệu lực được kiểm kê riêng theo họ.
- **Retained** gồm reset, focus và bootstrap của Web, prose của `document`, biến thể
  và chuyển động của UI, các override theo container, pattern dùng chung và fixture Preview.
  Rust mount CodeMirror sau hydrate. Override trong `web.css` nằm ngoài layer để cạnh tranh
  với style-mod do editor chèn. Font và biến theme thuộc generator.
- **Dead** được xóa khỏi CSS và danh sách sau khi kiểm caller của đúng host.
  Bằng chứng xóa thuộc [#423](https://github.com/loveoverflowcom/vink/issues/423).

Theo đề xuất r1, Tailwind v4 yêu cầu Safari 16.4+, Chrome 111+, Firefox 128+.
Firefox 121–127 còn là khoảng trống tương thích. Không suy chính sách hỗ trợ sản phẩm
từ một lần chạy Chrome.

## Nghiệm thu kỹ thuật

Mốc code `903a3303` so với `b76bfbe4` trên macOS 15.6 arm64, Node 22.15.0,
Rust 1.100.1, Leptos 0.8.23, bindgen 0.2.130, Chrome 158. Mỗi dòng chỉ kết luận
trong phạm vi phép kiểm đã nêu. Đối chiếu từng AC và phần chưa nghiệm thu tại issue.

| Issue và AC | Kết quả | Phạm vi |
| --- | --- | --- |
| [#417](https://github.com/loveoverflowcom/vink/issues/417) AC-02, AC-03, AC-06 | PASS | `verify unit xtask` với `--filter tailwind::tests::` và `--filter ui_qualification::` kiểm pin, scan, lỗi compiler, literal và phân loại. |
| [#419](https://github.com/loveoverflowcom/vink/issues/419) AC-07 | PASS | `ui-tokens --check` đối chiếu đầu ra sinh, chưa kiểm runtime CMP. |
| [#420](https://github.com/loveoverflowcom/vink/issues/420) AC-03, AC-04, AC-06 | NOT_RUN | Chrome qua discovery-corpus, giữ query, cursor và focus sau retry và quay lại. Chưa đủ trạng thái hiếm và IME. |
| [#421](https://github.com/loveoverflowcom/vink/issues/421) AC-03 / AC-05 | PASS / NOT_RUN | SSR không lộ nháp. Cùng EditorView sau hydrate, composition mô phỏng và undo. Chưa kiểm OS IME và chọn xuyên bài dài. |
| [#422](https://github.com/loveoverflowcom/vink/issues/422) AC-02–06 | NOT_RUN | Chrome qua appearance-shell. Thiếu ma trận tài khoản, Social và quyền xuất bản. |
| [#423](https://github.com/loveoverflowcom/vink/issues/423) AC-01, AC-02 | PASS ở candidate cho ba CSS | Guard và diff dọn rule. `build web --release`, `build preview`. Cần kiểm lại trên bản tích hợp. |
| [#416](https://github.com/loveoverflowcom/vink/issues/416) AC-07, #423 AC-04 | UNSUPPORTED | Launcher từ chối browser. Đã [đo artifact](web-performance-baseline.md) riêng, chưa có cặp hành trình cùng profile. |
| #423 AC-05 | NOT_RUN | Chưa đủ số đo để kết luận ngân sách toàn rollout. |

Chrome trực tiếp với PostgreSQL scratch và dữ liệu mẫu qua `reader-bundle`, `editor-chrome`,
`discussion`, `discovery-corpus`, `appearance-shell`. Preview kiểm riêng tooltip rail khi hover,
Escape và focus. Trên cùng DOM, đổi CSS cũ và mới cho ảnh PNG trùng từng byte ở Khám phá,
Reader (nhận xét), Bàn viết và sửa hồ sơ. Ba cấu hình ép qua DOM là 1440 sáng 100%,
390 tối 150% và 390 sáng 200% (stress), cao 900 px. Chạy lại `verify preview` và
`verify web` trên host hỗ trợ để nghiệm thu đầy đủ.
