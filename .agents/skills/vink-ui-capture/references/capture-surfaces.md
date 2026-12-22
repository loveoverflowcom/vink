# Ma trận thu thập

Dùng khi chụp một nhóm màn hoặc toàn UI. Kiểm source và manifest ở checkout hiện hành trước khi dùng; không đoán lệnh cho host chưa có.

## Inventory theo owner

| Surface | Nguồn phải đọc | Bằng chứng cần giữ |
| --- | --- | --- |
| App Web | [feature map](../../../../docs/engineering/feature-map.md), [routes](../../../../apps/vink-web/src/lib.rs), [shell](../../../../apps/vink-web/src/shell.rs), [navigation](../../../../apps/vink-web/src/navigation.rs) | Route thực, click-path, selected destination, back/return context, guard, overlay, responsive |
| Component/pattern | [UI system](../../../../packages/ui-system/README.md), [patterns](../../../../packages/ui-system/patterns/README.md), [components](../../../../packages/ui-system/shared/components.md), [states](../../../../packages/ui-system/shared/states.md), [navigation contract](../../../../packages/ui-system/shared/navigation.md) | API/source owner, trạng thái hỗ trợ, nơi dùng, khác biệt renderer có chủ đích |
| Preview/recipe | [catalog](../../../../packages/ui-system/shared/preview-catalog.json), [Leptos](../../../../packages/ui-system/leptos/README.md), [CMP](../../../../packages/ui-system/cmp/README.md) | Catalog version, entry ID, scenario ID, renderer, scope/theme; mẫu không có service authority |
| Staff | [Admin](../../../../apps/vink-admin-web/README.md), [host](../../../../infra/production/admin-edge.md) | Host riêng, nhóm `/members`, `/moderation`, `/feedback`, `/system`, phiên, focus và fixture |
| Tokens | [tokens.json](../../../../packages/ui-system/shared/tokens.json), [schema](../../../../packages/ui-system/shared/tokens.schema.json), [shared](../../../../packages/ui-system/shared/README.md) | Version/hash, alias/role, generated derivatives, overrides, effective values kèm đơn vị |

Đường dẫn chuẩn ở [bảng URL](../../../../docs/architecture/canonical-urls.md). ID gợi ý: `explore.feed`, `reader.detail`, `desk.home`,
`editor.draft`, `me.utility`. Màn tài khoản ghi rõ đang chạy Identity hay fixture.

## Chọn coverage có thể kiểm đếm

Phạm vi hẹp của người dùng thắng; phần còn lại là `OUT_OF_SCOPE`. Khi được giao toàn UI, mặc định:

- **App:** mọi route thực ở default state, light/dark, 1440×900, 834×1112 và 390×844 CSS px. Thêm 320px và chữ 200% cho vùng rủi ro
  (rail/bar, reader/editor, dialog, chữ Việt dài). Ghi chiều cao thực, DPR, browser version; CSS px không phải pixel ảnh hay dp.
- **Navigation:** rail 220/96 nếu checkout hỗ trợ, bottom bar, đích đang chọn, reader return/back, Tôi overlay, resize và unsaved
  guard. Ảnh trước/sau có ID liên kết; state bị guard giữ lại cũng là bằng chứng.
- **States:** guest, local-fixture, auth thật nếu có; loading, empty, no-results, error, forbidden, offline, conflict/uncertain, dirty
  confirmation khi tái hiện an toàn được. Fault injection mang nhãn `simulated`.
- **Preview:** liệt kê toàn bộ catalog/scenario, chụp scenario hỗ trợ ở light/dark. Thêm compact, nested theme, chữ 200%,
  focus/pending/disabled/overlay khi liên quan. Không ép tích Descartes; ghi biến thể đã chọn và phần chưa chạy.
- **Tokens:** snapshot nguồn và catalog, resolved value của các role liên quan theo renderer và theme. Role chưa đo là `NOT_MEASURED`;
  source value không tự thành runtime value hay contrast PASS.

Ảnh runner có sẵn dùng lại được sau khi xác minh context; không chỉ đếm PNG.

## Runner và giới hạn

- **Web:** [browser-smoke](../../../../apps/vink-web/e2e/browser-smoke.mjs) dùng Chrome DevTools Protocol. Kiểm `contexts.json`, lệnh và
  output thực trước khi nhập ảnh. Runner có thể tạo scratch DB và fault injection: chỉ chạy local, không trỏ vào dữ liệu thật.
- **Thông báo mô phỏng:** `cargo xtask verify web --scenario notifications --capture full`. Đối chiếu count trước/sau Seen, số dòng chưa
  đọc, cảnh báo và nút thử lại theo [fixture](../../../../apps/vink-web/e2e/notifications-smoke.mjs). Dữ liệu thật theo
  [đường kiểm Gateway](../../../../docs/domains/notifications/implementation.md#85-gateway-qua-process-thật-verify-postgres).
- **Leptos Preview:** deep link `#<catalog-id>/<scenario-id>`, runner
  [preview-smoke](../../../../apps/vink-preview/leptos/e2e/preview-smoke.mjs). Chế độ focus opt-in thêm ảnh `#specimen` cho một số entry;
  ảnh focus không thay ảnh raw.
- **CMP Desktop:** `host=desktop`, `capture_mode=offscreen`; không suy thành tương tác cửa sổ thật.
- **Android/iOS:** có host chẩn đoán, chưa có app sản phẩm. Ghi `surface_kind=diagnostic-host`, package/bundle, OS/device, build variant;
  chụp bằng emulator/device (`adb` screencap) hoặc simulator (`simctl` screenshot) đang chạy host đó. Không dùng ảnh Web hay CMP Desktop
  lấp mục native.

Thiếu SDK/emulator là `BLOCKED`, chưa có host là `NOT_IMPLEMENTED`, nền tảng chủ ý không hỗ trợ là `UNSUPPORTED` kèm lý do. OS IME,
TalkBack/VoiceOver, predictive back, persist và lifecycle cần bằng chứng runtime riêng.
