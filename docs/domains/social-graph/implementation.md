# Social Graph · truy vết và bàn giao #288

[PRD §15](../../product/requirements.md#15-hồ-sơ-tác-giả-và-theo-dõi-social-graph) sở hữu các yêu cầu
từ R1–R9 theo R10 §2. [Hợp đồng liên miền r1](architecture.md) sở hữu chuyển
trạng thái và quyền. [Hợp đồng HTTP r1](../../../services/vink-app/contracts/http/v1/social-graph.md)
là đầu vào chung cho API, Design và Web. Các mã SOC-INV và SOC-AC giữ nguyên nghĩa trong
[§7 và §10 của Epic](https://github.com/loveoverflowcom/vink/issues/284).

### Revision registry dùng khi bàn giao

Query ở base `e0551edf` cho snapshot `3f7687488cdb5906a2850dea4b363a67ba8bf4e61b0a781908b7486f99c8c11c`.
Sau khi thêm ba proposal, snapshot của r1 là `43865e626ee7ce88e8f453140666e10d3b5f3ecf5fe6c52d7a44b6887300fb22`.
Hash dưới đây là SHA-256 của payload do CLI xuất, dùng để review đúng revision.

| Revision | Trạng thái | SHA-256 |
| --- | --- | --- |
| USER-01@r1 | DEFERRED | `2c982184d1470d7d7163556a5e8e27936842689647f77cbfe90b6a51d51fcec5` |
| USER-01@r2 | PENDING | `6b02829e85d36b66d36f55b1a72c55f07142397cfed82ff5fa78fbc4d1280163` |
| VDR-SOCIAL-CONTRACT@r1 | PENDING | `a514d2c8d78873eb5fee4a935623e5ec4e6c8e6d5d7ca5141124defb60f0c005` |
| VDR-SOCIAL-GRAPH@r1 | PENDING | `bdafefdcb99524bd09de5b872292efaa63cf8136a271b629714c9bb190380595` |

## Từ yêu cầu đến bất biến

| Bất biến | Yêu cầu PRD | Owner chịu trách nhiệm và điều phải giữ |
| --- | --- | --- |
| SOC-INV-01 | SOC-ID-01..06 | Principal giữ binding và ownership qua đổi credential, bút danh và Handle. |
| SOC-INV-02 | SOC-HDL-01, SOC-LIFE-02 | Profile giữ duy nhất khóa tên giữa current/alias/tombstone, resolve đúng chủ. |
| SOC-INV-03 | SOC-HDL-01 | Profile giữ quota qua duplicate, no-op, conflict, rollback và mất ACK. |
| SOC-INV-04 | SOC-FOL-01 | Graph cấm self-follow, tối đa một cạnh có hướng/cặp, count bằng cạnh hợp lệ. |
| SOC-INV-05 | SOC-ID-04, SOC-PRIV-01, SOC-FOL-01, SOC-LIFE-01 | App kiểm actor, capability, standing và validity của đích ở server, kiểm lại tại commit. |
| SOC-INV-06 | SOC-PRIV-01, SOC-FOL-01, SOC-FIND-01 | App chỉ serialize facts có quyền. Private facts tách theo phiên, public projection độc lập viewer. |
| SOC-INV-07 | SOC-PRIV-01, SOC-FEED-01, SOC-LIFE-02 | Owner đường đọc kiểm quyền hiện tại trước validator. Web bỏ dữ liệu vừa bị thu hồi và ACK/response cũ. |
| SOC-INV-08 | SOC-FEED-01 | Publication cấp snapshot hiện hành và mốc đầu bền. Discovery dùng duy nhất một dòng/WorkId đúng thứ tự. |
| SOC-INV-09 | SOC-HDL-01, SOC-FOL-01 | Owner của lệnh giữ thứ tự đã nhận và kết quả để reconcile. Retry cũ không đảo ý định mới. |
| SOC-INV-10 | SOC-LIFE-02, SOC-ID-03 | Account điều phối xóa. App kết thúc cạnh hai chiều, giữ tombstone, dừng public identity link và đối soát số đếm. |
| SOC-INV-11 | SOC-LIFE-01 | App kiểm capability hạn chế nội dung riêng với full suspension/Identity disable. |
| SOC-INV-12 | COM-06, UX-04, ACC-01..03, PRD §15 | Từng fact có một owner, theo bảng ranh giới liên miền. PRD/registry/spec/Web/evidence truy ngược cùng revision. |

## Tiêu chí và phép kiểm theo ranh giới

Mỗi dòng nối với SOC-INV ở bảng trên qua số cuối. Đây là **kế hoạch kiểm**. Tại #288
chỉ kiểm tài liệu, TOML, liên kết và dữ liệu minh họa. Runtime Social và model tương ứng
là `NOT_RUN`. Khi nhận lát, ghi command, fixture, SHA thực chạy, kết quả và giới hạn vào
feature-map/PR của owner. Với state machine cần model, thêm tại owner và replay intent qua
production seam. Race bền vững cần PostgreSQL thật.

| AC của Epic | INV | Owner / lát | Phép kiểm phân biệt kết quả |
| --- | --- | --- | --- |
| SOC-AC-01 | 01, 02, 05 | Principal #290 | PG hai provision cùng subject + backfill hai lần, đếm đúng một Profile/Handle, không tạo cho principal kỹ thuật. |
| SOC-AC-02 | 01, 02 | Profile #290 | Pure generator với collision/exhaustion, không dùng credential. PG từ chối trùng sau chuẩn hóa xuyên cả ba trạng thái. |
| SOC-AC-03 | 03, 09 | Profile #290 | Hai tab cùng version, cả hai cách setup, no-op, lỗi, mất ACK và retry. Đọc lại đúng quota và receipt. Reclaim theo OPEN-03. |
| SOC-AC-04 | 02, 07, 10 | Resolver #290/#297 | HTTP + browser qua hai rename rồi delete với 301 đã dùng. Kiểm Location cùng origin, query, fragment, không vòng, không tái cấp. |
| SOC-AC-05 | 01, 10 | Profile → Web #293 | Đổi bút danh, đọc card/Reader/root/reply/context, kể cả hai người cùng tên. Đúng current ref, hash revision và quan hệ giữ nguyên. |
| SOC-AC-06 | 05, 06 | Profile #292 | Bảng test tám mặc định, đổi một trường rồi so bảy trường khác. Bút danh luôn public. |
| SOC-AC-07 | 06, 07 | Profile #292 / media #298 | So hai hồ sơ có/không có cùng trường self qua API, SSR/no-JS, hydration, head, tìm/gợi ý, cursor. Kiểm bytes URL cũ/thumbnail nếu có upload. |
| SOC-AC-08 | 06, 07 | App/Web #292 | Hai request hai phía của commit everyone→self, validator cũ, tab khác và response muộn sau invalidation. Không phục hồi giá trị đã thu hồi. |
| SOC-AC-09 | 06, 07 | Profile/Graph #292/#294 | Dùng hai phiên, đổi A→B→A rồi thử list public/count self và ngược lại. Không lộ total/phiên trước, không giả 0 khi bị ẩn hoặc lỗi. |
| SOC-AC-10 | 05, 06 | Profile #292 | Kiểm gate USER-01 và OPEN-01. Khi đủ gate thử bỏ trống, giữ self, hủy xác nhận, công khai đầy đủ khi chủ chấp thuận. |
| SOC-AC-11 | 04, 05, 09 | Graph #294 | PG/HTTP từ chối self/sai actor. Follow mất ACK → Unfollow → retry cũ, cạnh vẫn tắt, không đếm đôi khi đua. |
| SOC-AC-12 | 04, 10 | Graph #294/#297 | Đối chiếu count và list độc lập sau duplicate, rollback, unfollow, delete hai chiều. Rebuild nếu có counter. |
| SOC-AC-13 | 04, 06 | Graph #294 | Hai đầu cạnh nhận Mutual trong view riêng. Người thứ ba/SSR public không nhận Mutual dù cả hai list công khai. |
| SOC-AC-14 | 01, 04, 05 | Profile/Graph #290/#294 | Tạo tác giả không bài, tìm đúng người, đọc hồ sơ và Follow thành công. |
| SOC-AC-15 | 05, 11 | Account/App #294/#297 | Khi có capability DEP-02, so quyền hạn chế nội dung với full suspension/disable ở HTTP và commit bị chặn sau khi chờ khóa. |
| SOC-AC-16 | 04, 08 | Discovery #296 | PG query plan trên tác giả có nhiều bài, gồm bài trước Follow. Kiểm lọc trước LIMIT, unique WorkId, snapshot mới, số query hữu hạn. |
| SOC-AC-17 | 08 | Publication #291 | Hai writer đua lần đầu, rút/thay revision/duyệt lại/restore. Mốc exact giữ nguyên, legacy có provenance, unknown không thành exact khi tái đăng. |
| SOC-AC-18 | 05, 07, 08 | Feed #296 | Giữa hai trang rút/private/xóa/unfollow, thử cursor cũ/sai scope và response muộn. Đọc mới cùng Back chỉ chứa bài còn quyền. |
| SOC-AC-19 | 06, 12 | Discovery #295 | Cố định dữ liệu public rồi thay cạnh/field private và kiểm tra candidate, score, thứ tự và bytes public bất biến. Hồ sơ không bài có row trung tính. |
| SOC-AC-20 | 02, 04, 05, 09, 10 | Social lifecycle #297 | PG race delete ↔ Follow/rename. Crash và retry từng bước, đối chiếu cả hai hướng, quota, tombstone. Đóng AC ở Epic còn cần DEP-01. |
| SOC-AC-21 | 01, 07, 10 | Account #297 | E2E Identity/App hai DB, phiên cũ, URL tác phẩm/alias, comment/reply context, search và cache. Chỉ còn đúng projection sau xóa. |
| SOC-AC-22 | 06, 07, 12 | Web #289 và từng child UI | Browser 320/390/834/1024/1440, hai theme, chữ 100/200%, phím/focus/IME/a11y. Thử SSR không JS, pending→empty/error, Reader→Back. |
| SOC-AC-23 | 12 | Từng child, Epic #284 | Đối chiếu SHA, fixture, lệnh với boundary pure/model/PG/HTTP/browser. Nêu phần chưa chạy. |
| SOC-AC-24 | 12 | PRD/Design #288/#289 | So roadmap PRD §15 với UI dự kiến. Không có placeholder cho tính năng ngoài Epic hay claim native từ preview. |
| SOC-AC-25 | 12 | SSOT #288, Design #289 | Kiểm PRE-01..08 qua PRD, query registry, owner/contract, LayoutSpec và feature-map. PRE-04 thuộc #289, PRE-07 theo lần tích hợp. |
| SOC-AC-26 | 01, 02, 03, 12 | PRD/registry #288 | Tra USER-01 --history và proposal/hash riêng. R9 giữ Identity, ASCII, một setup + hai đổi. Phần còn lại của age policy vẫn hoãn. |
| SOC-AC-27 | 06, 07, 12 | Design #289 | So 9 bề mặt với projection, state, viewport, focus và Interaction của revision tích hợp. Ghi phạm vi mock/đã chọn. |
| SOC-AC-28 | 12 | SSOT #288 | Đối chiếu issue thật, owner, base r1, phụ thuộc và gate cục bộ trong bảng dưới. |
| SOC-AC-29 | 01, 06 | Tìm tác giả #295 | Exact Handle, tên tiếng Việt trùng, alias theo OPEN-05, tác giả chưa có bài/vừa xóa, page tiếp. Kiểm hành trình tìm và Back. |
| SOC-AC-30 | 02, 03, 07, 09, 10 | Từng writer/reader | Chạy bản cũ và mới cùng lúc, dừng rollout sau revoke/rename/unfollow. Alias, quota, cạnh, receipt, fact và privacy vẫn đúng sau restart. |

## Bàn giao theo issue

Mọi child bên dưới tiêu thụ **contract r1 của #288**. Khi gộp, ghi SHA tích hợp thực tế trên
develop cùng revision thiết kế của bề mặt. PRE-01/05/08 có discovery, issue và kế hoạch ở
Epic. #288 bàn giao PRE-02/03/06. PRE-07 được đáp ứng theo từng lát sau khi contract và
các phụ thuộc tương ứng đã tích hợp. PRE-04 và bằng chứng UI thuộc #289/child.

| Child và owner đầu ra | Đầu vào ngoài r1 | Gate cục bộ / bằng chứng cần bàn giao |
| --- | --- | --- |
| [#289 · Design](https://github.com/loveoverflowcom/vink/issues/289) | LayoutSpec r2, hướng điều hướng preview v4 đã chọn ở #289 | Chín bề mặt dùng ma trận quyền/lỗi ở HTTP r1. Kiểm nguồn/cỡ chữ. LayoutSpec chưa có trong base #288. |
| [#290 · Principal/Handle](https://github.com/loveoverflowcom/vink/issues/290) | #289, preview Handle r2 đã duyệt | OPEN-02 đã chốt, OPEN-03 chỉ chặn reclaim. CHOICE-01 cần PG + HTTP/browser 301. |
| [#291 · Publication](https://github.com/loveoverflowcom/vink/issues/291) | Preview r2 (#291), độc lập với UI | CHOICE-04 đã có [fact PostgreSQL theo WorkId và view chỉ nhận exact còn công khai](../publication/implementation.md#mốc-công-khai-đầu-tiên-291). Fixture kiểm writer, seed, backfill và rollback. #296 nhận mốc cùng revision/metadata hiện hành. |
| [#292 · Profile](https://github.com/loveoverflowcom/vink/issues/292) | #290, LayoutSpec vùng Tôi/Profile | Public ref, DTO và quyền tám trường. OPEN-01/04 và USER-01 chỉ giữ phần tương ứng. CHOICE-05 kiểm HTTP trước 304 + browser. |
| [#293 · Attribution](https://github.com/loveoverflowcom/vink/issues/293) | #292, ref công khai | Card, Reader, comment và reply context cùng đúng ref. Kiểm fixture provider/consumer, SSR và hai link độc lập. |
| [#294 · Graph](https://github.com/loveoverflowcom/vink/issues/294) | #292, policy list/count | CHOICE-02/03 cần race/receipt thật, đối soát và query plan. DEP-02 chỉ giữ claim hạn chế nội dung. |
| [#295 · Tìm/gợi ý](https://github.com/loveoverflowcom/vink/issues/295) | #292, thêm #294 cho nút/lọc theo viewer | OPEN-05/06 chọn A. So bytes public, pagination và query plan trên hai viewer. |
| [#296 · Following Feed](https://github.com/loveoverflowcom/vink/issues/296) | #291 + #293 + #294 | Chỉ nhận exact khi mở thử. CHOICE-05/06 kiểm query, cursor, đổi phiên, graph và Back. |
| [#297 · Lifecycle](https://github.com/loveoverflowcom/vink/issues/297) | #293 + #294, DEP-01 từ Account/Identity | Kiểm Social fence và resume cục bộ. E2E xóa cần cả hai DB, old session, Publication và Discussion. |
| [#298 · Media](https://github.com/loveoverflowcom/vink/issues/298) | #292, chỉ khi OPEN-04 chọn upload | Chứng minh quyền đến URL cũ/bytes/variants/validator sau revoke, thay ảnh và xóa. |

Ở Epic, ghép signup → hồ sơ → Follow → Feed → thu hồi với fixture và SHA cuối. Phạm vi chứng
cứ của preview #289/#290/#291 là bản thiết kế đã ghi trong từng issue.

## Địa chỉ tác giả #290

Trong **Chỉnh hồ sơ** → **Liên kết**, @handle mở trang tác giả ở tab mới.
Nút bút mở hộp thoại đổi liên kết theo [#480](author-address-design.md).
`/toi/dia-chi` chỉ chuyển hướng tới hàng đó. Tài khoản đã có binding nhận hồ sơ ngay khi
lưu bút danh. Xác nhận tên gợi ý hoặc tên tự nhập đều kết thúc thiết lập và giữ hai lượt
đổi. Khi mất phản hồi, Web giữ nguyên tên đã gửi, tra receipt rồi đọc lại địa chỉ và số lượt
hiện hành. Phiên khác không thể dùng principal trong payload để chọn chủ của lệnh.

| Chiều | Trạng thái và nguồn |
| --- | --- |
| Sản phẩm | SOC-ID-02/04/05/06, SOC-HDL-01 và SOC-OPEN-02 theo #288, #290. SOC-OPEN-03 chỉ còn quyền chính chủ tái dùng alias. |
| Kiến trúc | CHOICE-01 trong phạm vi #290 dùng một registry tên bất biến và một con trỏ hiện hành cho mỗi PrincipalId. VDR-SOCIAL-CONTRACT@r1 vẫn PENDING. |
| Triển khai | `core`, `persistence-api`, `web`. [Luật tên](../../../services/vink-app/src/domain/handle.rs), [giao dịch và resolver](../../../services/vink-app/src/persistence/handle.rs), [hợp đồng HTTP](../../../services/vink-app/contracts/http/v1/social-graph.md#địa-chỉ-tác-giả-290), [controller Handle](../../../apps/vink-web/src/pages/profile/browser/handle.rs), [public resolver Web](../../../apps/vink-web/src/pages/handle.rs). |
| Kiểm chứng | [PG và HTTP](../../../services/vink-app/tests/postgres/handle.rs), [đua provision](../../../services/vink-app/tests/postgres/principal.rs), [Chrome với phiên thật](../../../apps/vink-web/e2e/author-handle-smoke.mjs). Lệnh tương ứng là `verify postgres` và `verify web --scenario password`. |

**Cấp tên và nâng schema.** Chạy migration bổ sung, chuyển sang writer mới, rồi chạy
`vink-app principal backfill-handles` bằng role runtime App. Mỗi batch khóa tối đa
100 principal theo UUID. Các hồ sơ đã commit là checkpoint cho lần chạy lại. Báo cáo
gồm `created`, `existing`, `attempts`, `unbound` (kể cả seed/fixture kỹ thuật) và
`invalid` (binding có bút danh cần xử lý). Bút danh cũ được trim/NFC qua cùng parser.
Mỗi lần cấp thử tối đa 16 tên. Địa chỉ chỉ mở đọc sau đối soát binding đủ điều kiện.
Writer cũ còn hoạt động mà tạo binding thiếu hồ sơ sẽ đóng lại cổng đọc đến lần backfill
kế tiếp. Khi quay lui phiên bản ứng dụng, giữ nguyên migration, reservations, quota và receipts.

**Bàn giao lifecycle.** Dùng [Social adapter #297](#social-adapter-thu-hồi-tài-khoản-297)
để ghi fence bằng operation ID đã xác minh. Adapter áp dụng cả với binding legacy chưa có
hồ sơ tác giả.

## Avatar preset #748

| Chiều | Trạng thái và nguồn |
| --- | --- |
| Sản phẩm | [SOC-AVATAR-01](README.md#soc-avatar-01) theo quyết định 02/12/2026 ở [Epic #748](https://github.com/loveoverflowcom/vink/issues/748). [#292](https://github.com/loveoverflowcom/vink/issues/292) là nền Profile và policy cũ, [#662](https://github.com/loveoverflowcom/vink/issues/662) là nền lưu riêng từng trường. [#298](https://github.com/loveoverflowcom/vink/issues/298) chỉ áp dụng nếu có quyết định mở upload cá nhân. |
| Registry | [VDR-SOCIAL-GRAPH@r4](../../decisions/proposals/social-graph/VDR-SOCIAL-GRAPH.r4.toml) bổ sung điều khoản avatar. [Bản mới nhất r5](../../decisions/proposals/social-graph/VDR-SOCIAL-GRAPH.r5.toml) giữ điều khoản này, đang `PENDING`. Chưa có revision hiệu lực. |
| Thiết kế | Pilot B r1 được chủ sản phẩm duyệt ngày 02/12/2026. 16 mẫu pilot cho tuyển chọn, hướng V1 32. [Hồ sơ r1](https://drive.google.com/drive/folders/1x4E1hQ-Rpd-6THY54uJPxOyXWWVYH3wy), [prototype](https://claude.ai/artifact/16HzTPLUYaVs8ii6LBLuiz) và [bàn giao LayoutSpec/D-01–D-16](https://docs.google.com/document/d/1xNyad5SmIogfv-zQzgmRmPkSLGvEAVJKS4IuqvTzm_Q/edit) cung cấp đầu vào cho các lát tương ứng. Revision package SHA-256 `733bb539130ea5ccb76eb7eb164bcd46a03d48889d646a428ae3cdb7752d0868`, catalogue metadata SHA-256 `f4f717e3bad886502c1ba6136bd0d78794a46896f1a583ba2f488b3714d7a60d`. Các nhãn CANDIDATE trong hồ sơ là nội dung lịch sử của r1. ID phát hành cần được xác lập riêng. |
| Triển khai | `persistence-api` và `web` cho chọn, bỏ và hiển thị preset theo [hợp đồng](../../../services/vink-app/contracts/http/v1/social-graph.md#chuyển-tiếp-avatar-preset-748) và [LayoutSpec Compact](avatar-picker-design.md). [Danh mục r2](../../../infra/cloudflare/production/avatar-catalogue/README.md) giữ 16 mẫu Pilot B, thêm 13 mẫu **Robot văn chương** cho cả thành viên. Người vận hành bot chọn từ nhóm này bằng `vink-app bot avatar`. Chưa chọn hoặc bỏ ảnh thì hiển thị chữ theo bút danh. Loại tài khoản quyết định nhãn Bot. |
| Bằng chứng | `test_avatar_catalogue.py` kiểm 58 WebP bằng Pillow/libwebp và HTTP localhost qua gói Pages trong workerd. 128 px tổng 66.114 B, 256 px tổng 202.454 B. URL của 32 WebP Pilot B giữ nguyên. Fixture hai phiên bản kiểm cập nhật và rollback. Hiệu năng edge cần đo trên hạ tầng thật. |

| Lát và owner | AC của Epic #748 và bằng chứng cần thu |
| --- | --- |
| [#759](https://github.com/loveoverflowcom/vink/issues/759) · Social Graph / Profile contract | AC-04/06: so schema, DTO, CAS, attribution và hành vi legacy. Render và validate bản đọc. Ghi trạng thái registry riêng với quyết định sản phẩm. |
| [#760](https://github.com/loveoverflowcom/vink/issues/760) · Catalogue và pipeline asset hiện có | AC-01/02/04/07: [bộ kiểm catalogue](../../../infra/cloudflare/production/test_avatar_catalogue.py) xác thực ID, variant, digest, GET/404/cache và rollback. Manifest tra được theo ID. WebP thật và fixture hai phiên bản chạy trong cùng lane kiểm, với bằng chứng riêng cho từng nguồn. |
| [#761](https://github.com/loveoverflowcom/vink/issues/761) · App Profile / PostgreSQL / HTTP | AC-04/05/07: kiểm migration nâng cấp, transaction/CAS/receipt, client cũ sửa Bio, owner/non-owner, đọc công khai và redaction. Kiểm giữ/đặt/bỏ, legacy self, retire, forced removal và fallback bằng API thật với scratch PostgreSQL. |
| [#762](https://github.com/loveoverflowcom/vink/issues/762) · Leptos Profile và các consumer thực | AC-03/05/07: kiểm picker Compact, thông báo và việc bỏ control quyền. Kiểm full stack SSR/hydration/CSR, bàn phím, touch, focus và capture. Đo tải bài/picker cold/warm rồi đối chiếu gói Pages/rollback local. Hiệu năng edge cần đo riêng khi có phiên chạy edge. |

## Hồ sơ và bút danh #292/#293

- **Sản phẩm.** Các mặc định và ownership SOC theo #288. `USER-01@r3` có hiệu lực từ 28/12/2026
  và vẫn hoãn ngày sinh. Phần ngày sinh tự nguyện của r2 cần một revision mới. SOC-OPEN-01 chọn xác nhận từng mục khi công khai (15/12/2026, [r5](../../decisions/proposals/social-graph/VDR-SOCIAL-GRAPH.r5.toml) còn `PENDING`).
  SOC-OPEN-04 đã chốt [preset công khai](#avatar-preset-748) theo #748. Hồ sơ chưa chọn dùng fallback.
- **Kiến trúc.** CHOICE-05 dùng SSR công khai và reads riêng sau hydrate vì cả Reader và
  Tôi đã có hai ranh giới này. App chiếu một snapshot cho API và SSR. Version hồ sơ riêng
  bao bọc Bio, tám policy và bút danh. Giao dịch lấy khóa Principal trước, cùng fence dùng
  bởi rename Handle, suspension và thu hồi Profile. VDR-SOCIAL-CONTRACT vẫn `PENDING`.
- **Triển khai.** `core`, `persistence-api`, `web` cho phần đã chốt. Kho App sở hữu
  [ghi/đọc Profile](../../../services/vink-app/src/persistence/profile.rs) và
  [projection attribution](../../../services/vink-app/migrations/20261125010000_public_author_attribution.sql).
  Mọi tên hiển thị lấy từ `principals.display_name`.
  [ProfilePolicies](../../../services/vink-app/src/domain/profile.rs) kiểm chung list/count Đang
  theo dõi và kiểm độc lập list/count Người theo dõi. [Hợp đồng và fixtures](../../../services/vink-app/contracts/http/v1/social-graph.md#hồ-sơ-và-bút-danh-292293)
  định nghĩa cả projection công khai lẫn phiên bản được chủ sửa.
- **Web.** [Tôi → Chỉnh hồ sơ](../../../apps/vink-web/src/pages/profile.rs) giữ nháp trong RAM
  của generation đang xác nhận. Theo [#609/#724](../accounts/account-profile-design.md),
  mỗi lần người dùng xác nhận đưa riêng một trường vào PUT và giữ nguyên chữ đang gõ ở các ô khác. Rời ô không gửi. App trả 409
  khi phiên bản cũ. Web đọc hồ sơ hiện hành rồi thử lại đúng trường nội dung tối đa một lần.
  Ẩn lưu ngay. Công khai cần xác nhận đúng mục trên phiên bản hiện hành. Khi mất phản hồi ghi, Web đọc lại trong
  đúng phiên và giữ chữ để thử lại. Phiên riêng dừng ngay khi có dấu hiệu đổi cookie.
  [Hồ sơ công khai](../../../apps/vink-web/src/pages/handle.rs)
  đưa Bio và danh sách bài vào cùng read. Focus, Back và thông báo đổi hồ sơ làm mới quyền
  đọc. Generation của read loại response đã cũ. READ-02 tính thêm byte của attribution,
  ẩn bút danh ở snapshot chưa xác minh, kiểm lại ngay khi snapshot có liên kết hồ sơ,
  làm hết hiệu lực response đang bay và gỡ attribution khỏi snapshot RAM khi nhận đổi hồ sơ.
  HTML Khám phá và Reader dùng
  `no-store` để native Back đọc lại projection. History của tab giữ scope và đích focus,
  chờ byline đáp ứng quyền hiện tại. Cổng IndexedDB vẫn đóng.
- **UI.** [LayoutSpec Social r2](social-profile-design.md) là nguồn của quyền, trạng thái và
  hành trình. `fidelity: NO_APPROVED_REFERENCE`. [Ghi chú Khám phá r1](https://drive.google.com/file/d/1HH4FOCWNHjLbsJJ4Mhpv_f14qhhOXvb0/view)
  bổ sung phép kiểm bàn phím và Back trong query/tag trên WorkCard.
  [Focused browser test](../../../apps/vink-web/e2e/author-profile-smoke.mjs) chạy trong
  `verify web --scenario password` và seed hai tác giả bằng phiên thật cùng corpus bài/bình luận
  kiểm soát trong database tạm.
- **Item tác phẩm trên hồ sơ #587.** CHOICE-02 (#587) = B (`DESIGN_PROPOSED`: agent chọn khi
  triển khai, chưa phải quyết định của owner): giữ endpoint hồ sơ, thêm field tùy chọn thay vì
  tái dùng renderer Khám phá. Mức `persistence-api`:
  [trang hồ sơ](../../../services/vink-app/src/persistence/profile.rs) đọc cùng `CardRow` và
  `project_cards` của Discovery, gồm một query trang (lọc chủ, pointer, keyset trước `LIMIT 13`)
  rồi hai lượt đọc batched snapshot/catalog. Item thêm `excerpt`, `first_published_at` (chỉ
  mốc `exact`) và `tags` ([hợp đồng](../../../services/vink-app/contracts/http/v1/social-graph.md#hồ-sơ-và-bút-danh-292293)),
  không có byline. `stats` mang số Thấm, nhận xét và lượt xem khi đọc được (#1191). Kiểm chứng `postgres` (`cargo xtask verify
  postgres app --filter profile_items_carry`, cây làm việc chưa commit trên `74757cb2`):
  [profile_works.rs](../../../services/vink-app/tests/postgres/profile_works.rs) kiểm metadata
  đầy đủ, bài legacy, nháp sửa sau khi công khai, set-private qua đường thật, gỡ pointer bằng
  fixture SQL (chưa đi qua đường ẩn của kiểm duyệt) và trang 2. Khẳng định `EXPLAIN` và tập
  khóa của item thêm sau lần chạy đó còn `NOT_RUN`.
- **Vùng Tác phẩm Web #587.** Mức `web` ([hồ sơ công khai](../../../apps/vink-web/src/pages/handle.rs)).
  Khi trang đầu thực sự rỗng, [#1117](../accounts/personal-library.md) dùng
  `EmptyState region` với biểu tượng `EditOutline` và một câu, không có thao tác.
  Giữ mục trong luồng của trang, loại khỏi chuỗi căn giữa toàn trang ([LayoutSpec #258](../../design-system/empty-state-artwork.md)). Trang
  continuation rỗng, restart và lỗi đọc giữ nhánh riêng, không artwork. Item là một link nhan đề
  phủ cả hàng, dòng meta (thẻ đầu, ngày công khai lần đầu) và trích đoạn chỉ hiện khi API có.

### Mở và quay lui

Triển khai hai migration bổ sung trên schema App đã qua #290. Dùng App có ledger hiện hành
để phục vụ các route và projection. Khi tạm dừng tính năng, giữ columns, dữ liệu, version,
reservation và receipts. Có thể ẩn form/link hoặc ngừng phục vụ projection mở rộng trong bản
App vẫn kiểm quyền mới. Giữ authz và redaction tại provider cùng header revalidate. Tiếp tục
xóa các snapshot đã được biết là cũ. Build trước migration không qua readiness trên ledger
mở rộng, và provider byline cũ có thể phục vụ tên trước thu hồi nếu cố chạy lại. Backout an
toàn dùng bản có cả migration lẫn redaction, ưu tiên tắt entry form/links.

## Theo dõi tác giả và danh sách quan hệ #294

- **Sản phẩm.** `SOC-FOL-*` / `SOC-REL-*` theo #288 và #294: chủ động Follow/Unfollow theo desired state (`expected_order` + `command_id`), giữ độc lập `followers_list` và `followers_count`; với [#714](https://github.com/loveoverflowcom/vink/issues/714),
  `following_list` và `following_count` cùng thuộc một quyền Private/Public, Mutual chỉ lộ cho đúng hai chủ thể trong cặp, không self-follow/blind toggle. `SOC-DEP-02` (tách hạn chế đăng/bình luận khỏi full suspension) vẫn là phụ thuộc ngoài thuộc Account/Identity.
- **Kiến trúc.** `CHOICE-02 = A`: lưu bảng cặp bền `author_follows` (trigger giữ hàng, parity `active == ((version % 2) = 1)`, tăng đơn điệu `accepted_order`) kèm ledger `author_follow_receipts` append-only. `CHOICE-03 = A`: tính live aggregate qua partial index `WHERE active` và join `author_profiles.current_handle IS NOT NULL` trong snapshot `REPEATABLE READ`. Thứ tự khóa chuẩn hóa theo cặp `PrincipalId` tăng dần giúp `set_follow` hai chiều và `persistence::handle::retire` (`retire_edges`) không deadlock. `VDR-SOCIAL-GRAPH@r1` và `VDR-SOCIAL-CONTRACT@r1` vẫn ở trạng thái `DESIGN_PROPOSED` / `PENDING`.
- **Triển khai.** `core` ([domain/follow.rs](../../../services/vink-app/src/domain/follow.rs)), `persistence-api` ([20261126000000_author_follows.sql](../../../services/vink-app/migrations/20261126000000_author_follows.sql), [persistence/follow.rs](../../../services/vink-app/src/persistence/follow.rs), [http/follow.rs](../../../services/vink-app/src/http/follow.rs)), và `web` ([follow_state.rs](../../../apps/vink-web/src/follow_state.rs), [pages/follow.rs](../../../apps/vink-web/src/pages/follow.rs), route `/@{handle}/followers` và `/@{handle}/following`, `/me?next=…`). Bàn giao seam batch membership (`followed_in_tx`, `followed_principals_in`, `GET /api/v1/me/follows/membership`) cho #295/#296 và hook `retire_edges`/`retire_edges_batch` trong `handle::retire` cho #297.
- **Kiểm chứng.** PostgreSQL thật, Web password với Follow/Profile/Handle/Auth và ma trận responsive. Cursor danh sách riêng bị ràng buộc theo phiên; response cũ không vượt rào A→B→A. Quyền hiện hành được kiểm trước cursor, HTTP validator và hiển thị danh sách/số đếm.
- **Header hồ sơ R6 #714, tiếp nối #588 / #606.** Avatar và hành động ở hàng trên; bút danh
  Literata, handle và số được phép đọc nằm phía dưới trong surface tonal. Người đã xác nhận Mutual
  có thể thấy “Theo dõi lẫn nhau”. Khách có link **Theo dõi** đến `/me?next=…` ở cả hai trạng thái
  cổng Auth. Auth giải thích cổng đóng tại đích. Quay về hồ sơ không tự theo dõi. Khách và thành viên chưa theo dõi dùng kiểu filled
  với icon person-add. Sau ACK, nút outlined trung tính hiện **Đang theo dõi** với icon check.
  Rê chuột hoặc focus bàn phím hiện **Bỏ theo dõi** với icon person-remove. Kích hoạt nút mở hộp
  xác nhận có focus ban đầu ở **Hủy**. Chỉ xác nhận mới gửi Unfollow. Controller hiện có tiếp tục
  sở hữu trạng thái pending, ACK, lỗi và đối chiếu.

## Đang theo dõi trong Khám phá #296

- **Lựa chọn triển khai.** CHOICE-05 dùng SSR độc lập với actor và tải Feed riêng
  sau hydrate, cùng hướng với #292. CHOICE-06 dùng membership hiện hành ở từng snapshot đọc.
  Cách này dùng index/cạnh có sẵn, tránh cập nhật graph revision cho mọi writer. Cạnh mới
  có thể đưa bài vào phía trên cursor cũ. Refresh và ACK Follow được xác nhận mở lại trang
  đầu. Publication giữ mốc `exact` theo #291. [Hợp đồng r1](architecture.md)
  và LayoutSpec Social r2 tiếp tục theo trạng thái ghi trong registry.
- **PostgreSQL và HTTP.** [Provider](../../../services/vink-app/src/persistence/feed.rs)
  lấy WorkId từ view Publication, lọc tác giả/cạnh/readable pointer trước `ORDER BY/LIMIT`
  và đọc nhiều nhất 13 ID/trang. Chỉ dựng trích đoạn sau khi chọn ID; thẻ dùng cùng projection
  và các query batched của Discovery. Các lượt đọc dùng `REPEATABLE READ, READ ONLY`.
  [Hợp đồng Feed](../../../services/vink-app/contracts/http/v1/social-graph.md#đang-theo-dõi-296)
  ghi giới hạn batch, thứ tự, lý do restart và quyền tại lần đọc.
- **Web và #295.** Khám phá tiếp tục ở `/`. `ExploreMode` và trình chọn mode ở
  [route owner](../../../apps/vink-web/src/pages/discovery.rs) định tuyến `Works` và
  `Following` (`/?mode=following`). [Module Feed](../../../apps/vink-web/src/pages/discovery/feed.rs)
  sở hữu status, owner phiên và append. `FollowingAccess` ở [discovery.rs](../../../apps/vink-web/src/discovery.rs)
  quyết định link, mode hiệu lực và URL cùng một lần: người chưa đủ quyền nhận Tất cả công khai,
  Feed chỉ mount cho thành viên (#704). Thêm mode Tác giả ở route chung bằng module và
  query/cursor riêng. Khi chưa theo dõi ai, Feed hiện nút tonal “Khám phá tác giả”
  đến `/?mode=authors` theo [LayoutSpec R1](social-profile-design.md#following-empty-cta-r1--355).
  Feed v1 giữ query cố định và mẫu WorkCard
  Lavender R3. Tìm kiếm/lọc thẻ tiếp tục ở mode Tất cả.
- **Vòng đời.** `ReadOwner` và `PageChain` xét ticket theo generation phiên. Khi append,
  revalidate các thẻ đã hiển thị và trả lại projection còn hợp lệ. Khi nhận ACK Follow,
  xóa chain và đọc lại. Wake/Back đọc lại từ server. Mỗi history entry giữ anchor
  công khai và dấu điều hướng mờ của phiên, không giữ thẻ hay cursor. Sau lần đọc
  được chấp nhận, Back trả về link nhan đề hoặc bút danh còn hợp lệ, kể cả qua
  document mới. Khi anchor mất, focus về H2 của trạng thái đang hiện. Các trạng thái
  Feed dùng tiêu đề “Đang theo dõi”, riêng trạng thái chưa theo dõi ai dùng tiêu đề
  “Bạn chưa theo dõi tác giả nào.” Khi đã theo dõi nhưng danh sách tác phẩm rỗng, Feed báo
  “Chưa có tác phẩm từ các tác giả bạn theo dõi.”
  Lỗi mạng giữ ý định quay lại để thử đọc mới. Thay đổi Follow trong lúc chờ focus cần một
  lần đọc mới. Thay phiên loại dữ liệu và kết quả đang bay; dấu cũ mất hiệu lực.
  Khi Back nhanh đổi entry trước hydrate, Web đối chiếu mã băm tuyến SSR rồi tải
  đúng địa chỉ đang mở.
- **Quay lui.** Đặt `VINK_FOLLOWING_FEED=disabled` rồi khởi động lại App. Link mode ẩn,
  đường dẫn đã lưu có trạng thái tạm tắt và lối về Khám phá. Route API trả 404.
  Giữ migration index, fact Publication và cả cạnh/receipt. Chuyển lại `enabled`
  rồi khởi động lại để mở Feed từ dữ liệu hiện hành.

## Tìm và gợi ý tác giả #295

- **Sản phẩm.** SOC-OPEN-05/06 chọn A theo [#295](https://github.com/loveoverflowcom/vink/issues/295).
  Mode **Tác giả** riêng trong Khám phá. Kết quả lấy bút danh/Handle hiện hành. Handle cũ
  dùng resolver khi mở URL. Gợi ý và thứ tự dùng chung, nút Theo dõi cập nhật theo phiên.
- **Kiến trúc.** Dùng Handle công khai làm khóa sắp trang. Dùng hai nhánh prefix rời nhau
  theo Handle và bút danh gập dấu. Mỗi nhánh lấy tối đa một trang cộng một và kết quả
  chung cũng giữ giới hạn này. Hai index dùng projection hiện hành của Profile.
  `VDR-SOCIAL-CONTRACT@r1` giữ trạng thái `PENDING`.
- **Triển khai.** [Provider](../../../services/vink-app/src/persistence/author_discovery.rs),
  [hợp đồng HTTP](../../../services/vink-app/contracts/http/v1/social-graph.md#tìm-và-gợi-ý-tác-giả-295),
  [Web](../../../apps/vink-web/src/pages/author_discovery.rs). Kết quả và nút Theo dõi có
  các request riêng. Lỗi tải thêm giữ hàng đang hiển thị. History lưu vị trí công khai đã
  mở và Web đọc lại trang trước khi phục hồi focus. Có thể ẩn mode và ngừng phục vụ
  đường đọc mới cùng lúc, giữ nguyên bảng tên, tombstone và các giới hạn Profile.
- **Kiểm chứng.** [PG](../../../services/vink-app/tests/postgres/author_discovery.rs) so bytes
  công khai sau thay đổi Bio riêng và quan hệ hai chiều, kiểm NFC/NFD, Handle, alias và
  truy vấn có dữ liệu lệch. [Chrome](../../../apps/vink-web/e2e/author-search-smoke.mjs) có
  scenario `cargo xtask verify web --scenario author-search` dùng App và Identity scratch.
  Giá trị ngày sinh chưa có trong runtime. Scope Chrome IME dùng sự kiện mô phỏng.

## Trình bày tìm tác giả #354 và #622

- **Web.** [LayoutSpec R5](social-profile-design.md#author-search) sở hữu tiêu đề
  “Tác giả đề xuất” và hàng tác giả phẳng theo #622. Truy vấn bút danh tô phần
  khớp trong tên và truy vấn exact `@handle`
  tô Handle. Kết quả rỗng có lối tìm cùng từ khóa trong tác phẩm và xóa tìm kiếm.
  Chờ lần đầu, lỗi lần đầu và lỗi tải thêm có phản hồi riêng trong vùng kết quả.
- **Phiên và Back.** Lớp hydrate dùng Handle từ một lượt đọc hồ sơ của phiên hiện hành
  cho mỗi vùng tìm tác giả đang mở để hiện “Bạn” ở hàng chính mình. Khi revalidate
  trên đường Back và hàng đã mở đã mất, Web thông báo cập nhật danh sách rồi đặt
  focus ở tiêu đề vùng kết quả.
- **Kiểm chứng.** Scenario `author-search` kiểm trình bày R5 cùng luồng hồ sơ và
  Follow.
  Các khung 295-01..04 có trạng thái `DESIGN_PROPOSED / NO_APPROVED_REFERENCE`.

## Social adapter thu hồi tài khoản #297

- **Sản phẩm.** SOC-LIFE-02 yêu cầu thu hồi mọi địa chỉ và quan hệ của tài khoản đã
  xác minh xóa. [Account Deletion](../accounts/account-deletion.md) cấp biên nhận đã
  xác minh cho adapter theo SOC-DEP-01. Phân loại full suspension vẫn dùng guard hiện hành.
  Hạn chế riêng cho đăng bài và nhận xét thuộc SOC-DEP-02.
- **Kiến trúc.** [Adapter App](../../../services/vink-app/src/persistence/social_retirement.rs)
  nhận PrincipalId đã binding và operation ID ổn định qua retry. Transaction thứ nhất
  khóa Principal trước Profile, ghi fence và bỏ con trỏ Handle. Từ commit này, các alias
  và Handle hiện hành trả 410. Count/list loại cạnh theo Profile, kể cả khi batch dọn
  cạnh chưa chạy. Với principal legacy chưa có Profile, fence che attribution và chặn
  backfill cấp tên. Transaction batch khóa checkpoint và cạnh theo cặp có thứ tự,
  tối đa 100 cạnh mỗi lượt và ghi hoàn tất trong cùng commit với batch cuối.
- **Tích hợp và quay lui.** Account tiếp tục cùng operation ID sau lỗi hoặc mất ACK.
  Existing binding, lịch sử order/receipt và reservation Handle tồn tại qua các lượt
  dọn. Có thể dừng gọi adapter giữa hai batch và tiếp tục từ checkpoint. Duy trì schema,
  fence và projection có redaction khi quay lui. `Complete` biểu thị hoàn tất Social
  Profile/Graph trong App. Luồng xác minh, revoke phiên, Publication, retention và
  điều phối hai DB thuộc Account/owner tương ứng.
- **Kiểm chứng.** [Fixture adapter trên PostgreSQL](../../../services/vink-app/tests/postgres/social_retirement.rs)
  kiểm fence trước cleanup, fault trong batch, restart, replay, alias và ghi đua.
  [Feed và tìm tác giả](../../../services/vink-app/tests/postgres/feed.rs) đọc lại sau fence
  trong khi cạnh còn active trong bảng. [Reader và Discussion](../../../services/vink-app/tests/postgres/discussion.rs)
  kiểm validator cũ, attribution và ngữ cảnh trả lời.
  Tại PR #371, kiểm chứng Account E2E và SOC-AC-20/21 cấp Epic còn ở trạng thái `NOT_RUN`. Theo dõi
  kết quả tích hợp mới tại [#297](https://github.com/loveoverflowcom/vink/issues/297).
