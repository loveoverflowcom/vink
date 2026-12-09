# Tech stack và kiến trúc Vink

**Bản đồ hiện trạng source tại 09/12/2026:** commit `c066e89`. Đây là chỉ mục kỹ thuật, không phải signoff kiến trúc hoặc xác nhận production đang chạy cùng cấu hình. Tra current/head ở [kho quyết định](../decisions/README.md), hành vi theo [miền](../domains/README.md) và runtime theo [Engineering](../engineering/README.md).

Bản nghiên cứu bootstrap 30/10–23/11/2026 (các phương án Discourse, ProseMirror, chương, JSON ban đầu và topology SSR) nằm ở [snapshot lịch sử đầy đủ](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md). Không dùng những lựa chọn lịch sử đó như yêu cầu mới.

## 1. Khuyến nghị chính

| Thành phần | Hiện trạng trong source | Owner |
| --- | --- | --- |
| Web sản phẩm | Leptos, SSR/hydrate legacy và CSR standalone | [ranh giới Web](../engineering/web-preview-boundary.md) |
| Vink Admin | CSR, app riêng và phiên Staff riêng | [ranh giới Web](../engineering/web-preview-boundary.md) |
| Editor | CodeMirror 6; bridge JS có phạm vi | [Writing](../domains/writing/README.md) · [document canonical](../domains/writing/document-source-format.md) |
| App | Rust/Axum, worker cùng package | [manifest](../../services/vink-app/Cargo.toml) |
| Identity | Service riêng, chủ credential/session | [Auth](../domains/accounts/authentication-authority.md) |
| Notifications | Service riêng, owner inbox/rollup; App kiểm quyền đọc | [Notifications](../domains/notifications/README.md) |
| Database | PostgreSQL/SQLx, ba DB owner | [provisioning](../../services/postgres/provision.sh) |
| API | HTTP Product/Staff và private RPC; JSON/Protobuf theo operation | [catalog sinh](../api/protobuf-inventory.md) · [ADR](protobuf-api-contracts.md) |
| UI | Material 3 Expressive, token SSOT và Tailwind v4 | [Tailwind](../engineering/tailwind-web-foundation.md) |
| Kiểm chứng | xtask, Rust, PostgreSQL, Quint, Web theo lane | [scoped workflows](../engineering/scoped-workflows.md) |

Phiên bản dependency và công cụ đọc từ manifest/lockfile và [hướng dẫn setup](../engineering/README.md), không nhân bản ở đây.

## 2. Ba hướng vẫn đáng cân nhắc

**Lịch sử lựa chọn, không còn ba phương án runtime đang cạnh tranh.** Ngày 03/11/2026 owner chọn Vink sở hữu thảo luận bằng Rust/PostgreSQL, không chạy Discourse. Xem [ADR ownership](../domains/discussion/ownership.md). [So sánh A/B/C tại snapshot](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L49-L62).

## 3. Những gì thực sự học từ Cantos

**Lịch sử tham khảo** Cantos tại SHA `a8e2b6f40b58e0e72a2bdab2d4f44240cb6a0330` (30/10/2026): service sở hữu hợp đồng, tách editing head khỏi publication, kiểm chứng theo phạm vi. Không kéo crate, storage, credential/session hoặc topology Cantos vào Vink chỉ vì tương tự. [Bảng đối chiếu và nguồn đã ghim](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L63-L79).

## 4. Topology khởi điểm

Source có hai đường Web: App legacy SSR/hydrate (default feature hiện tại) và frontend standalone + App API-only. [ADR edge](edge-frontend.md), [build/runbook](../engineering/edge-frontend-implementation.md) và [manifest App](../../services/vink-app/Cargo.toml) sở hữu điều kiện build/cutover; chưa suy ra deployment đang dùng đường nào.

App + worker dùng database App; Identity và Notifications có process/database riêng. App gọi hai dịch vụ qua hợp đồng private RPC. App giữ thẩm quyền truy cập nội dung, worker không tự quyết publication từ output AI. Xem [Notifications architecture](../domains/notifications/architecture.md), [private RPC](../api/private-rpc.md), [provisioning](../../services/postgres/provision.sh). [Topology bootstrap lịch sử](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L80-L95).

## 5. Quyền sở hữu dữ liệu

| Owner | Dữ liệu và quyền |
| --- | --- |
| App | Principal nghiệp vụ, hồ sơ, tác phẩm, nháp, revision, publication, discussion, moderation, Thấm/Ưng, Ấn, collection và social graph |
| Identity | Credential, bằng chứng xác thực, phiên và lifecycle định danh |
| Notifications | Ingest receipt, rollup, inbox/read state; không quyết quyền đọc nội dung App |

Không ghi chéo database. [Ranh giới PostgreSQL/Identity](identity-database-boundaries.md) mô tả thiết kế nền hai owner; [Notifications](../domains/notifications/architecture.md) bổ sung owner thứ ba. Cơ chế xóa tài khoản và phối hợp lifecycle theo [Accounts](../domains/accounts/README.md). Cantos không phải owner dữ liệu Vink.

## 6. Mô hình nội dung ở mức định hướng

Mô hình hiện tại phân biệt Work, working draft, immutable revision, moderation decision và public pointer. Không suy luận đã duyệt là đang công khai; không coi draft version, decision version và generation là cùng một thứ. Quyền tác giả, thu hồi, riêng tư và xóa theo [Publication](../domains/publication/README.md), [Author Authority](../domains/publication/author-authority.md). Document theo [format canonical](../domains/writing/document-source-format.md); bình luận theo [Discussion](../domains/discussion/README.md).

### Vì sao không dùng Topic/Post làm nguồn tác phẩm chính?

Vink sở hữu publication và nội dung; Discourse là nguồn nghiên cứu, không phải dependency. [Lập luận lịch sử](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L124-L129).

### Chuẩn bị cho ghi chú bên lề

**Ý tưởng lịch sử, không phải yêu cầu đang giao.** [Phương án neo đoạn và mô hình nhiều chương](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L130-L133).

## 7. Frontend và editor

### Frontend standalone và triển khai SSR trước cutover

[ADR edge](edge-frontend.md) và [hướng dẫn triển khai](../engineering/edge-frontend-implementation.md) sở hữu hai pipeline; kiểm ranh giới artifact trong [Web/Preview](../engineering/web-preview-boundary.md). Không đưa draft riêng hoặc secrets vào HTML/cache/WASM.

### Giữ Leptos không có nghĩa tự viết editor bằng Rust

Source hiện dùng [CodeMirror 6](../../apps/vink-web/editor/README.md), bridge JS giới hạn phạm vi và [document canonical](../domains/writing/document-source-format.md). UI/layout đọc [Writing](../domains/writing/README.md) và [Design System](../design-system/README.md). [Các ứng viên frontend/editor cũ](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L146-L159).

## 8. Cấu trúc Rust và contracts

Domain độc lập với HTTP, SQL, UI và provider; application điều phối; adapter làm I/O. Ưu tiên module có owner cụ thể trước khi tạo crate/service mới. [Workspace](../../Cargo.toml), [bất biến và dependency boundaries](system-invariants.toml), [feature map](../engineering/feature-map.md) sở hữu cấu trúc thực tế.

Provider sở hữu schema, consumer sở hữu binding/DTO; [ADR Protobuf](protobuf-api-contracts.md) và [inventory](../api/protobuf-inventory.md) mô tả migration dual-codec. Không suy ra mọi operation dùng Protobuf chỉ vì schema tồn tại. [Cấu trúc skeleton và đề xuất JSON ban đầu](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L160-L178).

## 9. Thảo luận do Vink sở hữu

App là owner bình luận hai tầng và quyết định kiểm duyệt; tác giả chỉ có quyền trên tác phẩm và bình luận của mình theo luật miền, không có quyền sửa/xóa bình luận người khác. Quy tắc admission, sửa, ẩn, khôi phục, outbox và bằng chứng theo [Discussion](../domains/discussion/README.md) và [Moderation](../domains/moderation/README.md). [Bối cảnh trước các lát sửa bình luận và moderation sau đó](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L179-L203).

## 10. Identity và liên thông tài khoản

App principal tách khỏi Identity account/subject, username, handle và bút danh. Identity native là service sở hữu credential/session; Web Product và Staff có scope riêng. Đọc [Auth authority](../domains/accounts/authentication-authority.md), [Staff Session](../domains/accounts/staff-session.md), [Accounts](../domains/accounts/README.md) để biết gate và quyền. Không chia sẻ cookie, mật khẩu hoặc database Cantos. [So sánh provider và spike email-only lịch sử](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L204-L227).

## 11. PostgreSQL, jobs, search và assets

### Transactions và schema

PostgreSQL theo owner, SQLx migrations, kiểm quyền/version dưới giao dịch và constraint. [Provisioning](../../services/postgres/README.md), [bất biến](system-invariants.toml), [Publication](../domains/publication/README.md).

### Hàng đợi nền

Job claim/lease, retry, outbox/inbox và provider gates thuộc owner tương ứng: [Moderation](../domains/moderation/README.md), [Notifications](../domains/notifications/README.md). Không đồng nhất receipt với exactly-once delivery. Chỉ cân nhắc broker khi có nhu cầu đo được.

### Tìm kiếm tiếng Việt

[Discovery/Taxonomy](../domains/discovery/README.md) sở hữu hợp đồng tìm kiếm, nguồn catalog và kiểm quyền công khai. Không dùng hướng hashtag/engine tìm kiếm lịch sử làm luật mới.

### Assets

[Design System](../design-system/README.md) và [Web/Preview boundary](../engineering/web-preview-boundary.md) sở hữu token/asset/runtime inventory. Không suy quyền sử dụng audio từ khả năng lưu nội dung. [Nghiên cứu bootstrap PostgreSQL/search/assets](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L228-L253).

## 12. Vận hành và chi phí

[Engineering](../engineering/README.md), [Production](../../infra/production/README.md) và [edge frontend](../engineering/edge-frontend-implementation.md) sở hữu quy trình vận hành, backup/restore và cấu hình. Ba database phải được xét đúng owner khi đối soát. Không suy SLA/RPO/RTO hay trạng thái production từ tài liệu kiến trúc; không log nội dung riêng hoặc secrets. [Giả định chi phí và topology pilot](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L254-L265).

## 13. Verification vừa đủ và có bằng chứng

Đọc [bất biến và lớp bằng chứng](requirements-and-evidence.md), [scoped workflows](../engineering/scoped-workflows.md) và registry miền. Model/unit kiểm logic trong phạm vi; PostgreSQL kiểm giao dịch; Web kiểm UI/interaction; không lấy PASS cũ hoặc CI config làm bằng chứng hiện tại. Giữ command, SHA, profile và giới hạn của lượt đo. [Lập luận verification ban đầu](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L266-L279).

## 14. Khi nào thay đổi stack?

Đổi công nghệ khi có vấn đề đo được, boundary mới rõ, phương án rollback và quyền phê duyệt phù hợp; không đổi owner dữ liệu hoặc quyền tác giả qua chỉnh tài liệu. Tra [decision log](decision-log.md), [registry](../decisions/README.md) và [bất biến](system-invariants.toml). [Tiêu chí bootstrap lịch sử](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/architecture/technology-stack.md#L280-L288).

## Nguồn tham chiếu

Danh mục đầy đủ và giới hạn bằng chứng: [sources.md](../references/sources.md).

[C1]: https://github.com/loveoverflowcom/cantos/blob/a8e2b6f40b58e0e72a2bdab2d4f44240cb6a0330/docs/decisions/0046-service-owned-contracts.md
[C2]: https://github.com/loveoverflowcom/cantos/blob/a8e2b6f40b58e0e72a2bdab2d4f44240cb6a0330/apps/cantos-theatre/web/Cargo.toml
[C2S]: https://github.com/loveoverflowcom/cantos/blob/a8e2b6f40b58e0e72a2bdab2d4f44240cb6a0330/apps/cantos-studio/web/Cargo.toml
[C3]: https://github.com/loveoverflowcom/cantos/blob/a8e2b6f40b58e0e72a2bdab2d4f44240cb6a0330/AGENTS.md
[C4]: https://github.com/loveoverflowcom/cantos/blob/a8e2b6f40b58e0e72a2bdab2d4f44240cb6a0330/docs/architecture/overview.md
[C5]: https://github.com/loveoverflowcom/cantos/blob/a8e2b6f40b58e0e72a2bdab2d4f44240cb6a0330/packages/store-turso/Cargo.toml
[C6]: https://github.com/loveoverflowcom/cantos/blob/a8e2b6f40b58e0e72a2bdab2d4f44240cb6a0330/services/cantos-server/contracts/auth/identity-auth/v1/README.md
[C7]: https://github.com/loveoverflowcom/cantos/blob/a8e2b6f40b58e0e72a2bdab2d4f44240cb6a0330/docs/decisions/0054-publication-generation-and-access.md
[C8]: https://github.com/loveoverflowcom/cantos/blob/a8e2b6f40b58e0e72a2bdab2d4f44240cb6a0330/docs/decisions/0027-quint-executable-behavior.md
[C9]: https://github.com/loveoverflowcom/cantos/blob/a8e2b6f40b58e0e72a2bdab2d4f44240cb6a0330/.github/workflows/repository-checks.yml
[D1]: https://github.com/discourse/discourse/blob/fda60103f6db3ab23431062a930735eff857152d/README.md
[D2]: https://meta.discourse.org/t/introducing-horizon-our-newest-theme/369608
[D3]: https://meta.discourse.org/t/how-to-integrate-a-third-party-moderation-service-with-discourse/415566/2
[D4]: https://github.com/discourse/discourse/blob/fda60103f6db3ab23431062a930735eff857152d/app/controllers/posts_controller.rb
[D5]: https://github.com/discourse/discourse/blob/fda60103f6db3ab23431062a930735eff857152d/lib/post_revisor.rb
[D6]: https://github.com/discourse/discourse/blob/fda60103f6db3ab23431062a930735eff857152d/lib/new_post_manager.rb
[D7]: https://github.com/discourse/discourse/blob/fda60103f6db3ab23431062a930735eff857152d/app/models/reviewable_queued_post.rb
[D8]: https://github.com/discourse/discourse/blob/fda60103f6db3ab23431062a930735eff857152d/app/controllers/reviewables_controller.rb
[D9]: https://meta.discourse.org/t/setup-discourseconnect-official-single-sign-on-for-discourse-sso/13045
[D10]: https://meta.discourse.org/t/create-and-configure-an-api-key/230124
[D11]: https://meta.discourse.org/t/configure-webhooks-that-trigger-on-discourse-events-to-integrate-with-external-services/49045
[D12]: https://github.com/discourse/discourse/blob/fda60103f6db3ab23431062a930735eff857152d/script/import_scripts/base.rb
[D13]: https://github.com/discourse/discourse/blob/fda60103f6db3ab23431062a930735eff857152d/lib/email/receiver.rb
[D14]: https://github.com/discourse/discourse/blob/fda60103f6db3ab23431062a930735eff857152d/docs/INSTALL.md
[D16]: https://github.com/discourse/discourse/blob/fda60103f6db3ab23431062a930735eff857152d/app/models/post_revision.rb
[D17]: https://github.com/discourse/discourse/blob/fda60103f6db3ab23431062a930735eff857152d/app/models/reviewable_post.rb
[T1]: https://book.leptos.dev/ssr/index.html
[T2]: https://book.leptos.dev/ssr/22_life_cycle.html
[T3]: https://book.leptos.dev/islands.html
[T4]: https://prosemirror.net/docs/guide/
[T5]: https://docs.rs/sqlx/latest/sqlx/
[T6]: https://www.postgresql.org/docs/current/sql-select.html
[T7]: https://www.postgresql.org/docs/current/unaccent.html
[T8]: https://quint.sh/docs/checking-properties
[T10]: https://book.leptos.dev/web_sys.html
