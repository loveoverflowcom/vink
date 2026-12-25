# Kho quyết định Vink

Kho TOML là nguồn sự thật cho trạng thái phê duyệt quyết định:

- **Ba bundle nhập lịch sử:** [DecisionDelta](decision-delta-20261110.toml) (`PRODUCT-DECISIONS-20261110`, `ADMIN-MODERATION-20261111`), [sổ D/ADR](decision-log-20261111.toml) (`DECISION-LOG-20261111`), và [lựa chọn phát triển](decision-dev-20261112.toml) (`DECISION-DEV-20261112`).
- **Revision mới và phê duyệt:** mỗi proposal mới nằm ở `proposals/<domain>/`; signoff của chủ sản phẩm cho đúng revision/SHA-256 nằm ở `signoffs/<domain>/` (`domain` lấy theo trường `content.domain`).
- **Phân biệt owner liên quan:** tra quyết định và tài liệu theo miền ở [bản đồ miền](../domains/README.md), phạm vi cutover và giới hạn ở [bảng kiểm kê](registry-coverage.md), và quyền cập nhật TOML/Markdown ở [hướng dẫn sở hữu đặc tả](../references/specification-ownership.md). PRD giữ ID yêu cầu và tiêu chí nghiệm thu; ADR giữ thiết kế/lý do; registry phát triển giữ mức triển khai và bằng chứng.

## Tra cứu theo phạm vi công việc

Luôn kiểm `current` (revision đang hiệu lực) và `head` (revision mới nhất) trực tiếp từ kho bằng CLI; **code đã merge hoặc review PR không tự cấp signoff**.

```bash
cargo xtask decision --help
cargo xtask decision query --domain publication
cargo xtask decision query O-05
cargo xtask decision query USER-08 --history
cargo xtask decision query USER-08@r1
cargo xtask decision query D-05
cargo xtask decision query D-07
cargo xtask decision query LVE-PR-01-CHOICE-02
cargo xtask decision query ADMIN-MODERATION-20261111
cargo xtask decision query DECISION-LOG-20261111
cargo xtask decision query DECISION-DEV-20261112
cargo xtask decision diff O-12@r1 O-12@r2
cargo xtask decision refs
cargo xtask decision validate
```

- `query ID` trả `current` cho revision đang hiệu lực và `head` cho revision mới nhất của luồng ghi. Revision hiện hành là revision mới nhất trong các revision nhập chưa bị thay hoặc proposal đã có signoff khác `REJECTED`. Số revision lớn hơn không tự thắng. Đọc `record.status` trước khi dùng nội dung: `OPEN` là câu hỏi, `DEFERRED` ghi việc hoãn, `DESIGN_PROPOSED` là phương án để review, còn `PRODUCT_CONFIRMED` là hướng sản phẩm đã chốt. Proposal chưa có signoff mang `PENDING`.
- `query ID@rN` và `--history` đọc được revision lịch sử, pending hoặc bị từ chối. `pending_only` nghĩa là ID chưa có revision hiệu lực và head đang chờ signoff. `no_current` nghĩa là signoff cuối đã từ chối. `group` liệt kê mọi revision một lượt nhập đã chứa, kể cả revision bị thay sau đó. `related_only` liệt kê các record hiện hành nhắc đến D-ID hay requirement ID. D-ID đã chuyển (`D-05`) trả `current`. D-ID mà record DecisionDelta sở hữu trọn vẹn (`historical_alias`) trả `related_only` (ví dụ `D-07` trả cả `USER-03` và `USER-05`; `D-02` trả `D-02-CONTENT` và `D-02-DISCUSSION`). Requirement ID vẫn tra chính ở PRD. `unknown` là kết quả tra cứu hợp lệ cho biết kho chưa có ID/revision đó (ví dụ `D-01` vẫn tra ở sổ D-ID).
- `CHOICE` theo issue luôn mang phạm vi lát trong ID, như `LVE-PR-01-CHOICE-02`, `TAG-PR-01-CHOICE-01`, `DISC-01-CHOICE-01` hay `DISC-04-CHOICE-02`. `query CHOICE-01` trả `unknown`.
- Khi bàn giao, lưu Git SHA, `snapshot_sha256`, `ID@rN` và `source` từ kết quả. `query` không đối số xuất toàn bộ revision dưới dạng JSON; dữ liệu xuất được dựng lại mỗi lần từ TOML.
- Khi CLI lỗi hoặc không chạy được, nêu nguồn và SHA của dữ liệu đã đọc cùng phần chưa xác minh. [DecisionDelta tại commit nhập](https://github.com/loveoverflowcom/vink/blob/af3c34bd624be18d404bd5789620759cae0b0ddb/docs/architecture/product-decisions-20261110.md), [sổ D-ID tại commit nhập](https://github.com/loveoverflowcom/vink/blob/73ab92f0064674833ec31bc7533b210149b26b79/docs/architecture/decisions.md) và các lát phát triển tại commit nhập `630e80a9a1b2790eb4f3c663afb7ad627163d3cb` là bản đối chiếu lịch sử. Record nhập từ sổ D/ADR/lát phát triển ghi `source.path` và dòng nguồn tại commit nhập. Khi phạm vi hiện hành chưa xác định được, ghi `UNKNOWN` và tra owner của miền. Query và validate chạy được ở checkout nông; lệnh `migrate` cần Git object của nguồn.

## Đề xuất một revision

Soạn input TOML tạm với các trường dưới đây. Mọi luận cứ cần lưu phải nằm trong trường dữ liệu. Giữ nội dung riêng, thông tin xác thực và transcript ngoài record.

```toml
kind = "product"
domain = "publication"
title = "Quyền ghi trên trang thay thế"
resolution = """
Ghi phương án đề xuất và phạm vi áp dụng ở đây.
"""
rationale = "Ghi căn cứ và đánh đổi cần chủ sản phẩm xem xét."
requires = ["USER-07@r1"]
related_ids = ["PUB-04"]
```

```bash
# ID mới thuộc namespace VDR-*
cargo xtask decision propose VDR-EXAMPLE new /tmp/decision-proposal.toml

# Bổ sung revision cho ID có sẵn
cargo xtask decision query O-03
cargo xtask decision propose O-03 'REV:SHA256' /tmp/decision-proposal.toml
cargo xtask decision diff O-03@r2 O-03@r3
```

Thay `REV:SHA256` bằng `head.revision:head.sha256` vừa tra. Nếu đã có thêm proposal, so sánh với revision mới nhất tương ứng. Với yêu cầu cùng ID, giữ `kind` và `domain` của revision đầu luồng hiện hành. ID chỉ dùng chữ ASCII viết hoa, chữ số và dấu gạch ngang, tối đa 80 ký tự. Domain dùng tên kebab-case chữ thường, tối đa 48 ký tự. `kind` nhận `product` hoặc `architecture`. `requires` là danh sách tùy chọn, mỗi mục ghim `ID@rN` đang tồn tại. `related_ids` là danh sách tùy chọn các requirement ID hoặc D-ID để truy vết; khi viết revision mới cho ID có sẵn, chép lại liên kết còn đúng để `query` theo ID liên quan vẫn thấy record. Có thể khai báo tùy chọn `work_audiences = ["private", "public"]` cho quyết định sản phẩm miền `publication` (CLI đối chiếu với `USER-02`).

Lệnh ghi tạo file mới trong `docs/decisions/proposals/<domain>/` với trạng thái `PENDING`. Nếu mất kết quả lệnh sau khi ghi, tra lịch sử để nhận diện revision đã xuất hiện. Khi base cũ, đọc head mới và đối chiếu thay đổi trước khi thử lại. File được ghi và đồng bộ trước khi công bố bằng hard link cùng thư mục (filesystem cần hỗ trợ hard link). Writer giữ khóa tại `.proposal-writer.lock` từ lúc kiểm head đến khi công bố; cùng base/cùng ID chỉ một lệnh ghi thành công, giữ file khóa tại chỗ giữa các lần ghi. Khi hợp nhất hai nhánh, nếu hai nhánh tạo cùng ID ở hai miền khác nhau, `decision validate` bắt revision trùng — so sánh payload rồi tạo lại proposal thứ hai từ head đã hợp nhất. Nếu tiến trình bị dừng đột ngột và còn `.tmp-*`, xóa file tạm sau khi xác nhận tiến trình ghi đã dừng.

## Ghi signoff của chủ sản phẩm

Theo [`VDR-DECISION-SIGNOFF@r1`](signoffs/decision-registry/VDR-DECISION-SIGNOFF.r1.toml), một proposal chỉ có hiệu lực khi chủ sản phẩm duyệt, từ chối hoặc ủy quyền quyết định cho đúng revision đó. Agent chạy `signoff` khi lời đó có trong phiên làm việc hiện tại hoặc trong brief/issue do chủ sản phẩm viết. Không suy signoff từ việc chủ sản phẩm giao việc, từ một bản review hay từ lần merge trước đó.

```toml
status = "PRODUCT_CONFIRMED"
decided_on = "2026-11-11"
source = """
Trích nguyên văn lời của chủ sản phẩm, nơi nói (phiên, issue, brief) và phạm vi được quyết.
"""
```

```bash
cargo xtask decision query O-12@r2          # lấy sha256 của đúng payload đã review
cargo xtask decision signoff O-12@r2 SHA256 /tmp/decision-signoff.toml
```

- Quyết định sản phẩm nhận `PRODUCT_CONFIRMED`, `DEFERRED` hoặc `OPEN`. Quyết định kiến trúc nhận `DESIGN_PROPOSED`, `PROVISIONAL` hoặc `ACCEPTED`. Cả hai loại đều nhận `REJECTED`. Revision bị từ chối giữ lại lời từ chối và không bao giờ thành hiện hành.
- `decided_on` là chuỗi `YYYY-MM-DD`; TOML datetime nằm ngoài hợp đồng v1. Signoff không có trường lạ, và mỗi revision chỉ có một signoff.
- Signoff gắn với `ID@rN` và SHA-256 của payload. Khi payload proposal bị đổi, `validate` báo signoff lệch và revision phải được review lại. Không sửa signoff đã ghi; muốn đổi kết quả, viết revision mới rồi signoff revision đó.
- Revision nhập giữ trạng thái của nguồn; không thể signoff revision nhập. Muốn đổi luật đã nhập, viết proposal mới.

## Định dạng và nguồn phê duyệt

- **Format v1.** TOML qua crate `toml` được khóa trong `Cargo.lock`, với kiểu Rust/Serde và kiểm tra ngữ nghĩa. Proposal gồm `version`, ID/revision, payload `content` và `base` khi có. Signoff gồm `version`, ID/revision, `sha256`, `status`, `decided_on` và `source`. Legacy có cấu trúc bundle riêng, kèm nhóm nhập, SHA, path và dòng nguồn. Field lạ, duplicate key/item, kiểu sai hoặc version khác v1 làm CLI dừng. Các field văn bản nhận Unicode và xuống dòng LF; datetime, float, `inf`/`nan` và `null` nằm ngoài hợp đồng v1.
- **Tính ổn định.** Writer dùng thứ tự field của Rust và chuẩn hóa thứ tự các danh sách dạng tập. SHA-256 của proposal tính trên TOML render từ dữ liệu đã validate. Snapshot băm version, digest ba bundle nhập, các digest revision theo thứ tự ID và revision, rồi digest signoff. Khi thay đổi serializer hoặc format, phải thử lại roundtrip, đối chiếu hash cũ và thêm đường nâng phiên bản nếu output đổi.
- **Lịch sử và phê duyệt.** Mỗi bundle nhập có pin SHA-256 độc lập trong `xtask`, đối chiếu được bằng `migrate --dry-run [GROUP]`. SHA của proposal dùng cho so sánh payload, chống ghi đè cùng base và gắn signoff. Các field tự khai như `approval`, `authority` và `status` bị từ chối trong proposal.
- **Ranh giới tin cậy.** Signoff là chứng thực, không phải xác thực. CLI và `verify quick` trên CI kiểm payload khớp hash, signoff không trùng và outcome hợp lệ theo loại quyết định; trust anchor là lời trích của chủ sản phẩm cùng lần merge vào `develop` do chủ sản phẩm thực hiện hoặc yêu cầu. Branch protection, GitHub App và chữ ký chưa được bật. Kiểm thử hiện chứng minh hành vi khi có lỗi I/O và ghi cạnh tranh trên hệ thống file local; độ bền qua mất điện chưa được kiểm chứng.

## Ghim tham chiếu

Đặt marker riêng một dòng trong Markdown thuộc `docs/` hoặc `.agents/skills/` khi consumer cần ghim một revision cụ thể.

<pre><code>&lt;!-- vdr: active O-12@r3 --&gt;
&lt;!-- vdr: historical USER-08@r1 --&gt;</code></pre>

`active` phải trỏ đúng revision hiện hành của ID. `historical` được giữ ở revision cũ có nguồn. Proposal pending hoặc bị từ chối không thể làm nguồn cho marker. Lệnh `refs` chỉ báo phạm vi các marker đã khai báo. Dùng `diff` rồi đối chiếu PRD, spec, code và test có liên quan khi cập nhật pin. Các skill tổng quát dùng tra cứu theo miền ở đầu công việc để tránh ghim một phiên bản cố định ở nhiều nơi.

## Dựng lại import

```bash
cargo xtask decision migrate --dry-run > /tmp/vink-decision-delta.toml
cmp /tmp/vink-decision-delta.toml docs/decisions/decision-delta-20261110.toml
cargo xtask decision migrate --dry-run DECISION-LOG-20261111 > /tmp/vink-decision-log.toml
cmp /tmp/vink-decision-log.toml docs/decisions/decision-log-20261111.toml
cargo xtask decision migrate
cargo xtask decision migrate DECISION-LOG-20261111
```

Dry-run đọc đúng Git object đã ghim và in kết quả ra stdout. DecisionDelta đọc `af3c34b` (sau khi #165 thêm §7; §2–4 giống hệt bản `0c5bb27` của lần nhập đầu). Sổ D/ADR đọc `73ab92f` (sau khi #166 merge kho TOML). Lệnh `migrate` cài bundle nếu thiếu hoặc báo file hiện tại khớp; lỗi khác biệt yêu cầu đối chiếu nguồn và pin trước khi sửa.

Importer sổ D/ADR (`xtask/src/decision/decision_log.rs`) chỉ chép trạng thái nguồn đã ghi tại commit ghim; mỗi câu của record phải xuất hiện nguyên văn trong khối nguồn đã khai báo và trạng thái được trích trong `context.source_status`. Importer không nhận `ACCEPTED` và không ghép trạng thái sai loại quyết định. Luật mới hoặc thay đổi nghĩa sau lượt 11/11 đi qua proposal và signoff; muốn nhập thêm nguồn Markdown mới cần pin riêng, trích nguyên văn và review riêng.

---

## Chỉ mục theo miền (tham khảo nhanh; tra current/head bằng CLI)

> [!NOTE]
> Phần dưới chỉ là chỉ mục nhanh dẫn tới proposal, signoff và đặc tả theo miền; **không** thay thế `cargo xtask decision query <ID>` để đọc `current`, `head` hoặc SHA-256 hiện hành.

### Tài khoản & xác thực

- [#607](https://github.com/loveoverflowcom/vink/issues/607): [VDR-AUTH-VERIFIED-EMAIL@r1](proposals/account/VDR-AUTH-VERIFIED-EMAIL.r1.toml) (`PRODUCT_CONFIRMED`), [O-11@r3](proposals/account/O-11.r3.toml) (`PRODUCT_CONFIRMED`).
- [#703](https://github.com/loveoverflowcom/vink/issues/703): [VDR-AUTH-PASSWORD-ENROLLMENT@r1](proposals/account/VDR-AUTH-PASSWORD-ENROLLMENT.r1.toml) (`PRODUCT_CONFIRMED`).
- Đăng nhập Google ([đặc tả](../domains/accounts/google-sign-in.md)): [VDR-AUTH-GOOGLE-SIGN-IN@r1](proposals/account/VDR-AUTH-GOOGLE-SIGN-IN.r1.toml) (`PRODUCT_CONFIRMED`) và [VDR-AUTH-REGISTRATION-FLOW@r2](proposals/account/VDR-AUTH-REGISTRATION-FLOW.r2.toml) (`PRODUCT_CONFIRMED`; chỉ thêm ngoại lệ cho Google so với r1).

- Tài khoản bot ([#1269](https://github.com/loveoverflowcom/vink/issues/1269), [đặc tả](../domains/accounts/bot-accounts.md)): [VDR-BOT-ACCOUNT@r2](proposals/account/VDR-BOT-ACCOUNT.r2.toml), [VDR-BOT-TOKEN@r1](proposals/account/VDR-BOT-TOKEN.r1.toml) và [VDR-REVIEW-LEVEL@r1](proposals/moderation/VDR-REVIEW-LEVEL.r1.toml) được chủ sản phẩm ký ngày 25/12/2026. VDR-BOT-TOKEN ở `PROVISIONAL` chờ triển khai và kiểm WAF, hai bản kia `PRODUCT_CONFIRMED`. [#1317](https://github.com/loveoverflowcom/vink/pull/1317) bổ sung Q7, N6, ảnh mặc định và ghim bảng §5 kèm trạng thái từng dòng vào phần C của r2. [VDR-REVIEW-LEVEL@r2](proposals/moderation/VDR-REVIEW-LEVEL.r2.toml) (`PRODUCT_CONFIRMED`, hiện hành) thay r1, làm rõ AI gắn chủ đề và bản Admin đã đảo quyết định. Hai quyết định về token và mức duyệt ghi tham chiếu [VDR-BOT-ACCOUNT@r1](proposals/account/VDR-BOT-ACCOUNT.r1.toml) chưa ký.

<a name="điểm-vink-reputation-v1"></a>

### Ấn (Reputation V1)

[VDR-REPUTATION@r1](proposals/reputation/VDR-REPUTATION.r1.toml) (`PRODUCT_CONFIRMED`, [signoff](signoffs/reputation/VDR-REPUTATION.r1.toml)) và [VDR-REPUTATION-CONTRACT@r1](proposals/reputation/VDR-REPUTATION-CONTRACT.r1.toml) (`PROVISIONAL`, [signoff](signoffs/reputation/VDR-REPUTATION-CONTRACT.r1.toml)) ghi kết quả Epic [#600](https://github.com/loveoverflowcom/vink/issues/600).
Xem [PRD §19](../product/requirements.md#19-điểm-vink-reputation-v1), [đặc tả](../domains/reputation/specification.md), [registry](../domains/reputation/implementation.md).
[VDR-REPUTATION-NAMING@r1](proposals/reputation/VDR-REPUTATION-NAMING.r1.toml) (`PRODUCT_CONFIRMED`, [#720](https://github.com/loveoverflowcom/vink/issues/720)).
[VDR-DISCOVERY-REPUTATION-WEB@r2](proposals/discovery/VDR-DISCOVERY-REPUTATION-WEB.r2.toml) (`PRODUCT_CONFIRMED`, dùng tên Ấn; [LayoutSpec R1](../domains/discovery/search-reputation-r1.md) giữ `DESIGN_PROPOSED`).

### Social Graph

- [VDR-DISCOVERY-FOLLOWING-VISIBILITY@r1](proposals/social-graph/VDR-DISCOVERY-FOLLOWING-VISIBILITY.r1.toml) ([#621](https://github.com/loveoverflowcom/vink/issues/621)) và [@r2](proposals/social-graph/VDR-DISCOVERY-FOLLOWING-VISIBILITY.r2.toml) ([#704](https://github.com/loveoverflowcom/vink/issues/704)): r2 `PRODUCT_CONFIRMED` ngày 25/12/2026, r1 là lịch sử; [LayoutSpec hiện hành](../design-system/application-layout.md#4-khám-phá).
- [#288](https://github.com/loveoverflowcom/vink/issues/288) ([PRD §15](../product/requirements.md#15-hồ-sơ-tác-giả-và-theo-dõi-social-graph)): [VDR-SOCIAL-GRAPH@r1](proposals/social-graph/VDR-SOCIAL-GRAPH.r1.toml), [VDR-SOCIAL-CONTRACT@r1](proposals/social-graph/VDR-SOCIAL-CONTRACT.r1.toml), [USER-01@r2](proposals/audience-age/USER-01.r2.toml) (`PENDING`; `USER-01@r1` vẫn `DEFERRED`), [VDR-SOCIAL-GRAPH@r2](proposals/social-graph/VDR-SOCIAL-GRAPH.r2.toml) ([#480](https://github.com/loveoverflowcom/vink/issues/480), [LayoutSpec](../domains/social-graph/author-address-design.md)), [@r3](proposals/social-graph/VDR-SOCIAL-GRAPH.r3.toml) ([#714](https://github.com/loveoverflowcom/vink/issues/714)), [@r4](proposals/social-graph/VDR-SOCIAL-GRAPH.r4.toml) ([#748](https://github.com/loveoverflowcom/vink/issues/748), [đặc tả Profile](../domains/social-graph/README.md#soc-avatar-01)), [@r5](proposals/social-graph/VDR-SOCIAL-GRAPH.r5.toml) (quyền hai chiều, [SOC-PRIV-01](../domains/social-graph/README.md#soc-priv-01)), [@r6](proposals/social-graph/VDR-SOCIAL-GRAPH.r6.toml) (chính chủ dùng lại địa chỉ cũ), [@r7](proposals/social-graph/VDR-SOCIAL-GRAPH.r7.toml) (tên dành riêng không dùng lại được, `PRODUCT_CONFIRMED` ngày 25/12/2026, hiện hành; r1–r6 là lịch sử). [Hợp đồng Social Graph](../domains/social-graph/architecture.md).

### Thông báo (Notifications v1)

- [Epic #305](https://github.com/loveoverflowcom/vink/issues/305) / [#345](https://github.com/loveoverflowcom/vink/issues/345): [PRD §16](../product/requirements.md#16-thông-báo-cộng-đồng-và-danh-sách-thấm-công-khai-notifications-v1), [đặc tả miền](../domains/notifications/architecture.md), [hợp đồng HTTP](../../services/vink-app/contracts/http/v1/notifications.md), [bảng truy vết](../domains/notifications/implementation.md).
- `PRODUCT_CONFIRMED` ngày 25/12/2026: [VDR-NOTIFICATIONS@r3](proposals/notifications/VDR-NOTIFICATIONS.r3.toml) ([#732](https://github.com/loveoverflowcom/vink/issues/732)), kế thừa quy tắc của [r1](proposals/notifications/VDR-NOTIFICATIONS.r1.toml) và [r2](proposals/notifications/VDR-NOTIFICATIONS.r2.toml). `ACCEPTED` cùng ngày: [LVE-PR-02-03-CHOICE-12@r2](proposals/endorsement/LVE-PR-02-03-CHOICE-12.r2.toml).
- Proposals `PENDING`: [VDR-NOTIFICATIONS-CONTRACT@r1](proposals/notifications/VDR-NOTIFICATIONS-CONTRACT.r1.toml), [@r2](proposals/notifications/VDR-NOTIFICATIONS-CONTRACT.r2.toml), [@r3](proposals/notifications/VDR-NOTIFICATIONS-CONTRACT.r3.toml); [VDR-NOTIFICATIONS-DESIGN@r1](proposals/notifications/VDR-NOTIFICATIONS-DESIGN.r1.toml) ([LayoutSpec R4](../domains/notifications/design.md)); [VDR-NOTIFICATIONS-MOBILE-NAV@r1](proposals/notifications/VDR-NOTIFICATIONS-MOBILE-NAV.r1.toml) ([#608](https://github.com/loveoverflowcom/vink/issues/608)).
- **Web Push V1 ([#943](https://github.com/loveoverflowcom/vink/issues/943)):** `VDR-NOTIFICATIONS-WEB-PUSH@r2` (`PRODUCT_CONFIRMED`, [proposal](proposals/notifications/VDR-NOTIFICATIONS-WEB-PUSH.r2.toml), [signoff](signoffs/notifications/VDR-NOTIFICATIONS-WEB-PUSH.r2.toml)) và `VDR-NOTIFICATIONS-WEB-PUSH-CONTRACT@r3` (`ACCEPTED`, [proposal](proposals/notifications/VDR-NOTIFICATIONS-WEB-PUSH-CONTRACT.r3.toml), [signoff](signoffs/notifications/VDR-NOTIFICATIONS-WEB-PUSH-CONTRACT.r3.toml)).

### Nhận xét R4

[VDR-DISCUSSION-R4@r1](proposals/discussion/VDR-DISCUSSION-R4.r1.toml) (`PRODUCT_CONFIRMED`, [signoff](signoffs/discussion/VDR-DISCUSSION-R4.r1.toml)) ghi bốn lựa chọn #359/#360 ngày 20/11/2026. [VDR-DISCUSSION-R4@r3](proposals/discussion/VDR-DISCUSSION-R4.r3.toml) `PRODUCT_CONFIRMED` ngày 25/12/2026 và là bản hiện hành. Đổi nhãn “Hữu ích” → “Ưng” là delta thuật ngữ trong [literary endorsement](../domains/literary-endorsement/architecture.md#delta-thuật-ngữ-20112026--359).

### Lưu bài để đọc lại

[Đọc gần đây và Cài đặt](proposals/account/VDR-PERSONAL-LIBRARY.r2.toml) và
[Đã lưu trong Tài khoản](proposals/saved-works/VDR-SAVED-WORKS.r3.toml) `PRODUCT_CONFIRMED`
ngày 25/12/2026, theo [Epic #1117](https://github.com/loveoverflowcom/vink/issues/1117).
`VDR-PERSONAL-LIBRARY@r2` giữ 16 bài và xem trước 15. Bản
[r1](proposals/account/VDR-PERSONAL-LIBRARY.r1.toml) giữ 15 bài và là lịch sử, chưa từng được ký.
Thay đổi điểm vào kế thừa quy tắc lưu của bản trước.

[VDR-SAVED-WORKS@r3](proposals/saved-works/VDR-SAVED-WORKS.r3.toml) (`PRODUCT_CONFIRMED`) thêm tác giả, mốc đăng đầu tiên và nút Bỏ lưu ở cả hai màn cho bài ẩn và bài đã xóa.
[r1](proposals/saved-works/VDR-SAVED-WORKS.r1.toml) và [r2](proposals/saved-works/VDR-SAVED-WORKS.r2.toml) là lịch sử, chưa từng được ký. Xem [Epic #384 §8](https://github.com/loveoverflowcom/vink/issues/384) và [registry Lưu bài](../domains/saved-works/implementation.md).

### Bàn viết, Giao diện Web, Edge & Phân loại

- **Ảnh trong tác phẩm** ([#1212](https://github.com/loveoverflowcom/vink/issues/1212)) · [VDR-EDITOR-IMAGES@r2](proposals/editor/VDR-EDITOR-IMAGES.r2.toml) `PRODUCT_CONFIRMED` ngày 25/12/2026. [VDR-MEDIA-STORAGE@r1](proposals/content/VDR-MEDIA-STORAGE.r1.toml) `PENDING`. [Đặc tả WR-08](../domains/writing/editor-images.md) · [LayoutSpec R2](../domains/writing/editor-images-layout.md).
- **Bàn viết:** [VDR-AUTHOR-WORK-FEEDBACK@r2](proposals/publication/VDR-AUTHOR-WORK-FEEDBACK.r2.toml) (`PENDING`, [#614](https://github.com/loveoverflowcom/vink/issues/614), [LayoutSpec Desk R5](../design-system/application-layout.md#54-desk-r5-614)); [VDR-EDITOR-R4@r1](proposals/editor/VDR-EDITOR-R4.r1.toml) ([#475](https://github.com/loveoverflowcom/vink/issues/475)) và [@r2](proposals/editor/VDR-EDITOR-R4.r2.toml) ([#526](https://github.com/loveoverflowcom/vink/issues/526)) (`PENDING`, [LayoutSpec delta R4](../domains/writing/editor-layout.md)).
- **Lượt xem tác phẩm:** [VDR-WORK-VIEWS@r6](proposals/work-views/VDR-WORK-VIEWS.r6.toml) (`PRODUCT_CONFIRMED` ngày 18/12/2026, [signoff](signoffs/work-views/VDR-WORK-VIEWS.r6.toml), đang ghim marker `active VDR-WORK-VIEWS@r6`; cách hiện số công khai trên thẻ Khám phá và hồ sơ); [@r5](proposals/work-views/VDR-WORK-VIEWS.r5.toml) ([signoff](signoffs/work-views/VDR-WORK-VIEWS.r5.toml) cùng ngày) mở số công khai trên thẻ Khám phá, giữ các luật khác như r4; [@r1](proposals/work-views/VDR-WORK-VIEWS.r1.toml) có [signoff](signoffs/work-views/VDR-WORK-VIEWS.r1.toml) ngày 21/11/2026; [@r2](proposals/work-views/VDR-WORK-VIEWS.r2.toml), [@r3](proposals/work-views/VDR-WORK-VIEWS.r3.toml) ([#706](https://github.com/loveoverflowcom/vink/issues/706)), [@r4](proposals/work-views/VDR-WORK-VIEWS.r4.toml) ([#894](https://github.com/loveoverflowcom/vink/issues/894)) vẫn `PENDING`. Xem [PRD §17](../product/requirements.md#17-lượt-xem-tác-phẩm-work-views), [đặc tả](../domains/work-views/specification.md), [registry](../domains/work-views/implementation.md).
- **UI System & Tailwind:** [VDR-WEB-TAILWIND-FOUNDATION@r1](proposals/ui-system/VDR-WEB-TAILWIND-FOUNDATION.r1.toml) (`PENDING`, [#417](https://github.com/loveoverflowcom/vink/issues/417), [tài liệu nền](../engineering/tailwind-web-foundation.md)); [VDR-WEB-PREVIEW-BOUNDARY@r1](proposals/ui-system/VDR-WEB-PREVIEW-BOUNDARY.r1.toml) (`PENDING`, [#479](https://github.com/loveoverflowcom/vink/issues/479), [owner](../engineering/web-preview-boundary.md)); [VDR-WEB-APPEARANCE@r1](proposals/ui-system/VDR-WEB-APPEARANCE.r1.toml) ([#413](https://github.com/loveoverflowcom/vink/issues/413)) và [@r2](proposals/ui-system/VDR-WEB-APPEARANCE.r2.toml) ([#576](https://github.com/loveoverflowcom/vink/issues/576)) (`PENDING`, [LayoutSpec](../design-system/appearance-preferences.md)).
- **Edge Cloudflare:** [VDR-EDGE-ASSET-COMPRESSION@r1](proposals/platform/VDR-EDGE-ASSET-COMPRESSION.r1.toml) ([#487](https://github.com/loveoverflowcom/vink/issues/487)), [VDR-EDGE-ASSET-CACHE@r1](proposals/platform/VDR-EDGE-ASSET-CACHE.r1.toml) ([#491](https://github.com/loveoverflowcom/vink/issues/491)), [VDR-EDGE-FRONTEND@r2](proposals/platform/VDR-EDGE-FRONTEND.r2.toml) ([#504](https://github.com/loveoverflowcom/vink/issues/504), `r1` là phương án SSR cũ, chưa có `current` hiệu lực; [ADR](../architecture/edge-frontend.md), [bằng chứng](../engineering/edge-frontend-implementation.md)).
- **Kiến trúc URL lai ([#1123](https://github.com/loveoverflowcom/vink/issues/1123)–[#1126](https://github.com/loveoverflowcom/vink/issues/1126)):** `VDR-CANONICAL-URLS@r2` (`PRODUCT_CONFIRMED`, [proposal](proposals/platform/VDR-CANONICAL-URLS.r2.toml), [signoff](signoffs/platform/VDR-CANONICAL-URLS.r2.toml), [đặc tả URL](../architecture/canonical-urls.md)). r2 cho phép thử giao diện đọc tiếng Anh theo `VDR-READING-LANGUAGE@r1` (`PRODUCT_CONFIRMED`).
- **Xóa tài khoản:** [VDR-ACCOUNT-DELETION@r1](proposals/account/VDR-ACCOUNT-DELETION.r1.toml) (`PRODUCT_CONFIRMED`, [#297](https://github.com/loveoverflowcom/vink/issues/297), [đặc tả](../domains/accounts/account-deletion.md)).
- **Phân loại V2 (thay D-17):** [Epic #734](https://github.com/loveoverflowcom/vink/issues/734) (#735–#740 đã tích hợp trên `develop`, `REAL_AI=NOT_RUN`); ký ngày 25/12/2026: [USER-11@r2](proposals/hashtags/USER-11.r2.toml), [D-15@r2](proposals/taxonomy/D-15.r2.toml), [O-13@r2](proposals/hashtags/O-13.r2.toml), [PRODUCT-DECISIONS-20261110-CHOICE-04@r2](proposals/hashtags/PRODUCT-DECISIONS-20261110-CHOICE-04.r2.toml) (`PRODUCT_CONFIRMED` cho hai quyết định sản phẩm, `ACCEPTED` cho hai quyết định kiến trúc; xem [Phân loại V2](../domains/discovery/taxonomy-v2.md)).

### Bộ sưu tập cá nhân

[Epic #693](https://github.com/loveoverflowcom/vink/issues/693) ghi chấp thuận nghiệp vụ Q1–Q9 ngày 30/11/2026; [đặc tả Collections](../domains/collections/specification.md). [O-01@r2](proposals/collections/O-01.r2.toml) và [O-02@r2](proposals/collections/O-02.r2.toml) `PRODUCT_CONFIRMED` ngày 25/12/2026. [VDR-PERSONAL-COLLECTIONS@r2](proposals/collections/VDR-PERSONAL-COLLECTIONS.r2.toml) là `PRODUCT_CONFIRMED` ngày 22/12/2026 ([signoff](signoffs/collections/VDR-PERSONAL-COLLECTIONS.r2.toml)): đổi trực tiếp Chỉ mình tôi ↔ Công khai, bỏ kiểm duyệt tên/mô tả ([#1201](https://github.com/loveoverflowcom/vink/issues/1201)); [@r1](proposals/collections/VDR-PERSONAL-COLLECTIONS.r1.toml) là lịch sử, chưa từng được ký.

[Epic #981](https://github.com/loveoverflowcom/vink/issues/981) ghi hướng thiết kế owner duyệt ngày 10/12/2026: [VDR-COLLECTIONS-R4@r1](proposals/collections/VDR-COLLECTIONS-R4.r1.toml) (lịch sử, chưa từng được ký). [@r2](proposals/collections/VDR-COLLECTIONS-R4.r2.toml) giữ CHOICE-A..E và là `PRODUCT_CONFIRMED` ngày 22/12/2026 ([signoff](signoffs/collections/VDR-COLLECTIONS-R4.r2.toml)). Xem [LayoutSpec R4](../domains/collections/web-layout-r4.md).

### Quyền tác giả và giới hạn kiểm duyệt

[#690](https://github.com/loveoverflowcom/vink/issues/690) xác nhận hướng ngày 30/11/2026. Ký ngày 25/12/2026, đều `PRODUCT_CONFIRMED`: [O-10@r2](proposals/publication/O-10.r2.toml), [ADM-03@r3](proposals/moderation/ADM-03.r3.toml), [ADM-09@r2](proposals/moderation/ADM-09.r2.toml), [ADM-10@r2](proposals/moderation/ADM-10.r2.toml), [O-17@r3](proposals/publication/O-17.r3.toml). [Ma trận và hợp đồng](../domains/publication/author-authority.md).

Cùng ngày, đều `PRODUCT_CONFIRMED`: [O-04@r2](proposals/publication/O-04.r2.toml) (nhận xét gửi trước khi xóa bài), [O-08@r3](proposals/publication/O-08.r3.toml) (giữ cả nhận xét của chính tác giả), [O-09@r3](proposals/publication/O-09.r3.toml) (trang của bài đã xóa hoặc đã ẩn không lộ tên tác giả) và [VDR-SUBMISSION-POLICY@r2](proposals/publication/VDR-SUBMISSION-POLICY.r2.toml) (một điều kiện gửi chung).

### Kiểm duyệt R8 cho tác giả

[Epic #999](https://github.com/loveoverflowcom/vink/issues/999) ghi hướng sản phẩm ngày 10/12/2026 theo ủy quyền (chưa phải signoff): [VDR-AUTHOR-REVIEW-R8@r1](proposals/publication/VDR-AUTHOR-REVIEW-R8.r1.toml) (`PENDING`). Xem [LayoutSpec R8](../domains/publication/moderation-ux-r8.md) và [luật đọc bản đã gửi](../domains/publication/submitted-revision.md).

### Thống kê quản trị

[Epic #971](https://github.com/loveoverflowcom/vink/issues/971) ghi phạm vi R0–R1 theo ủy quyền ngày 09/12/2026 (chưa phải signoff): [VDR-ADMIN-ANALYTICS@r1](proposals/analytics/VDR-ADMIN-ANALYTICS.r1.toml). [@r2](proposals/analytics/VDR-ADMIN-ANALYTICS.r2.toml) làm rõ Q03 sau khi VIEW-07 mở số trên thẻ Product. Cả hai đều `PENDING`. Xem [từ điển metric](../domains/analytics/metric-dictionary.md) và [registry](../domains/analytics/implementation.md).

### Kiểm duyệt cộng đồng và Vink Admin

- **Mock evaluator bootstrap:** [VDR-WORK-MOCK-EVALUATOR-BOOTSTRAP@r1](proposals/moderation/VDR-WORK-MOCK-EVALUATOR-BOOTSTRAP.r1.toml) ([#536](https://github.com/loveoverflowcom/vink/issues/536)) và [@r2](proposals/moderation/VDR-WORK-MOCK-EVALUATOR-BOOTSTRAP.r2.toml) ([#639](https://github.com/loveoverflowcom/vink/issues/639)) đang `PENDING` ([vận hành](../domains/moderation/implementation.md#31-mock-bootstrap-và-công-tắc-vận-hành-536)).
- **OpenAI omni-moderation:** head [VDR-WORK-OPENAI-MODERATION@r2](proposals/moderation/VDR-WORK-OPENAI-MODERATION.r2.toml) `PRODUCT_CONFIRMED` ngày 25/12/2026: production duyệt tay cho tới khi đủ điều kiện bật OpenAI. [r1](proposals/moderation/VDR-WORK-OPENAI-MODERATION.r1.toml) là bản trước, chưa ký. Evaluator bật bằng cấu hình, mặc định tắt ([cách bật](../domains/moderation/implementation.md#32-openai-omni-moderation)).
- **Khôi phục bình luận (OP-03 A, [#797](https://github.com/loveoverflowcom/vink/issues/797)):** `PRODUCT_CONFIRMED` theo [VDR-MODERATION-COMMENT-RESTORE@r1](signoffs/moderation/VDR-MODERATION-COMMENT-RESTORE.r1.toml).
- **Quản trị Moderator V1 ([#747](https://github.com/loveoverflowcom/vink/issues/747) / [#781](https://github.com/loveoverflowcom/vink/issues/781)):** xem [đặc tả V1](../domains/moderation/community-moderation-v1.md).
  - `ADM-01@r3`: `PRODUCT_CONFIRMED` ngày 04/12/2026 ([signoff](signoffs/moderation/ADM-01.r3.toml), digest `42846cb2d0965908b88625baa7d097c12a18529b0e2da915029b86bced8b5ff7`), bổ nhiệm Works + Comments toàn Vink ([proposal r2 lịch sử](proposals/moderation/ADM-01.r2.toml)).
  - [O-18@r2](proposals/moderation/O-18.r2.toml): `PRODUCT_CONFIRMED` ngày 25/12/2026, không đặt thời hạn bổ nhiệm mặc định.
  - [ADM-04@r4](proposals/moderation/ADM-04.r4.toml): `PRODUCT_CONFIRMED` ngày 25/12/2026, gồm cả Q1–Q5 của [r2](proposals/moderation/ADM-04.r2.toml). r4 chỉ cho Admin chủ động sửa sai với bản đang công khai.
  - [O-15@r4](proposals/moderation/O-15.r4.toml): `PRODUCT_CONFIRMED` ngày 25/12/2026. r4 chỉ cho Admin thu hồi bản mà Admin đã đảo quyết định.
  - `USER-05`: current `r1` `PRODUCT_CONFIRMED`; [r2](proposals/moderation/USER-05.r2.toml) `PENDING`.
  - [VDR-COMMUNITY-MODERATION@r1](proposals/moderation/VDR-COMMUNITY-MODERATION.r1.toml): chưa có current, `PENDING`.
  - [VDR-STAFF-SECURITY@r1](proposals/account/VDR-STAFF-SECURITY.r1.toml): `PRODUCT_CONFIRMED` ngày 25/12/2026.
- **OP-05 · Quyền gửi User Report V1 ([#800](https://github.com/loveoverflowcom/vink/issues/800)):** Mạnh chọn ngày 04/12/2026 (“A — Chỉ thành viên đang đăng nhập, trạng thái Active”, `Sentinel_07e1c98b212081918b5c0d1485b367f3`, picker `Sentinel_851952182fe481918fa1a18010a0cdea`), là căn cứ sản phẩm cho [MOD-16](../domains/moderation/README.md#mod-16). [VDR-USER-REPORT-ADMISSION@r1](proposals/moderation/VDR-USER-REPORT-ADMISSION.r1.toml) `PRODUCT_CONFIRMED` ngày 25/12/2026.
- **Tra SHA-256:** dùng `cargo xtask decision query ID@rN` để lấy SHA-256 chính xác của proposal trước khi signoff ([bảng hash snapshot lịch sử](https://github.com/loveoverflowcom/vink/blob/f03e7916759eae53b48c949ad5916e3586a64f15/docs/decisions/README.md#L291-L303)).
