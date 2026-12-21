# Ấn — runbook kích hoạt production

Runbook này mô tả cách bật Ấn trên production từ trạng thái hiện tại: code đã có trong release,
producer chưa từng bật, cửa đọc tắt. [Mục 9](#9-bằng-chứng-diễn-tập) ghi phạm vi đã diễn tập
trên PostgreSQL scratch với binary App và Worker thật cùng các ca còn thiếu.
Không chạy runbook trên production khi chưa có đủ phê duyệt ở [mục 2](#2-phê-duyệt-bắt-buộc).

[Registry triển khai](implementation.md) · [Hợp đồng API](../../../services/vink-app/contracts/http/v1/reputation.md) ·
[Vận hành production](../../../infra/production/README.md) · [Chọn cách deploy](../../../infra/production/early-production.md)

## 1. Ba công tắc và owner

| Công tắc | Owner | Mặc định | Cách đổi | Hiệu lực |
| --- | --- | --- | --- | --- |
| Producer (outbox nguồn) | `reputation_activation`, có audit trong `reputation_activation_changes` | Tắt | `vink-app reputation activate\|deactivate <ghi chú>` bằng role runtime | Ngay trong transaction; Thấm/Ưng và trigger vòng đời bắt đầu hoặc ngừng ghi event |
| Consumer trong `vink-worker` | `VINK_WORKER_REPUTATION` | `enabled` | Dòng `VINK_WORKER_REPUTATION=disabled` trong `worker-runtime.env`, recreate worker | Worker chỉ kiểm readiness và ngủ cho tới khi backfill commit; `disabled` để event chờ |
| Cửa đọc và hiển thị | `VINK_REPUTATION_READS` của App | `disabled` | Dòng `VINK_REPUTATION_READS=enabled` trong `app-runtime.env`, recreate App | API `/api/v1/reputation/*` và thẻ meta SSR cùng đọc một cờ |

Topology hiện tại: Pages phục vụ asset, Worker của Pages chuyển SSR và API về App ở origin. Thẻ
`<meta name="vink-reputation-reads">` do chính App render, nên tab Xếp hạng, liên kết Ấn trên hồ sơ
và API luôn theo cùng một cờ. Cờ `VINK_SPA_REPUTATION_READS` chỉ dành cho bản SPA tĩnh sau cutover
#504; khi đó cờ SPA chỉ là gợi ý hiển thị, API vẫn quyết định. Nếu SPA bật mà App tắt, hồ sơ ẩn khối
Ấn và trang Xếp hạng hiện “Xếp hạng chưa mở.”

Không thêm các cờ này vào `infra/production/compose.yaml`: controller phát hành coi mọi thay đổi
file đó là thay đổi topology chưa phân loại. Hai file `*-runtime.env` nằm ở `VINK_PROD_SECRETS_DIR`
(mode 0600). Khi tạo lại runtime file bằng `create-runtime-files.py`, chép lại các dòng cờ đang dùng.

## 2. Phê duyệt bắt buộc

| Phê duyệt | Người có thẩm quyền | Trạng thái |
| --- | --- | --- |
| Xác nhận ngân sách hiệu năng theo mục tiêu nghiên cứu p95 ghi ≤ +5%, hoặc phê duyệt đánh đổi nếu số đo vượt mục tiêu (#648 AC-07, #600 AC-09) | Chủ sản phẩm/rollout | Chưa có |
| Mục tiêu độ tươi khi worker rảnh và tác động khi event vòng đời làm gián đoạn đọc Ấn | Chủ sản phẩm/rollout | Chưa có |
| Bật producer và chạy backfill trên DB production | Chủ vận hành production | Chưa có |
| Mở cửa đọc công khai | Chủ sản phẩm sau khi xem kết quả backfill, coverage và smoke | Chưa có |
| Release chứa SHA của runbook này hoặc mới hơn | Người phát hành theo [Early Production](../../../infra/production/early-production.md) | Chưa có |

Ghi tên người duyệt, thời điểm UTC, release SHA và digest image vào sổ vận hành trước mỗi bước có
ghi “cần duyệt”.

## 3. Phân loại thao tác

| Thao tác | Cần cửa sổ bảo trì | Cần duyệt production | Ghi chú |
| --- | --- | --- | --- |
| Deploy release có migration Ấn | Theo chế độ deploy của release (SCHEMA nếu chỉ mở rộng) | Có | Không bật gì thêm |
| `reputation status`, `coverage`, `reconcile check`, `backfill dry-run`, `recover dry-run` | Không | Không | Chỉ đọc hoặc rollback toàn bộ |
| `reputation activate` | Không | Có | Ghi audit; Thấm/Ưng tiếp tục chạy |
| `backfill apply` | Không | Có | Một transaction REPEATABLE READ; ghi đồng thời vẫn được phục vụ |
| Bật cửa đọc | Không (recreate App ngắn) | Có | Một lần recreate App |
| Tắt cửa đọc khẩn | Không | Người trực có quyền tự làm, báo sau | Recreate App |
| `reputation deactivate` | Không | Có | Kéo theo quy trình phục hồi khi bật lại |
| `reconcile fix`, `correct apply`, `recover apply` | Không | Có | Đọc kết quả dry-run/check trước |
| Rollback schema Ấn | Có, chỉ trên bản restore | Có | Theo [registry §4e–4f](implementation.md#4f-api-đọc-và-vận-hành-s06-648) |

## 4. Trước khi kích hoạt

Trên VPS, dùng biến dưới đây cho mọi lệnh. App container có sẵn `DATABASE_URL` của role runtime.

```bash
vink() { podman exec vink-prod_app_1 vink-app "$@"; }
```

1. Release đang chạy chứa SHA của runbook này. `/health/ready` của App trả `schema=current`,
   `role=restricted`, `recovery=open`. Với Worker, đọc log khởi động để xác nhận `database=current`,
   `recovery_open=true` và `reputation=enabled`.
2. Bộ backup hằng ngày gần nhất đọc được, có `SHA256SUMS`. Ghi timestamp và checksum. Nếu backup quá
   26 giờ, chạy `vink-prod-backup.service` và đợi hoàn tất.
3. `vink reputation status` trả `active false`, không có `owed_*`. `VINK_REPUTATION_READS` không có
   trong `app-runtime.env` hoặc là `disabled`. Worker không có `VINK_WORKER_REPUTATION=disabled`.
4. Chọn thời điểm: kỳ tuần và tháng chỉ có bảng từ ranh giới đầy đủ đầu tiên sau backfill
   ([mục 7](#7-người-dùng-thấy-gì-sau-lần-bật-đầu-tiên)).

## 5. Kích hoạt

1. **Bật producer** (cần duyệt): `vink reputation activate "ops: bật Ấn <release SHA> <người duyệt>"`.
   Kỳ vọng `active=true epoch=1; audited`. Từ đây mọi Thấm/Ưng thật và thay đổi vòng đời ghi event.
2. **Backfill thử**: `vink reputation backfill dry-run`. Đọc `ready_at`, `week_start`, `month_start`,
   số entitlement, số hiệu lực, số hồ sơ và số event đã phản ánh. Lệnh rollback toàn bộ.
3. **Backfill thật** (cần duyệt): `vink reputation backfill apply`. Lệnh chỉ chạy một lần; lần sau trả
   `already ready`.
4. **Worker đuổi kịp**: lặp `vink reputation status` tới khi không còn dòng `owed_*` và `oldest` là `-`.
   Worker đang chạy tự áp event, không cần restart.
5. **Đối soát**: `vink reputation reconcile check` phải báo không lệch. `vink reputation coverage` liệt kê
   kỳ hiện hành `incomplete` cho tới ranh giới đầy đủ đầu tiên.
6. **Kiểm khi cửa đọc còn tắt**: `curl -s https://vink.forum/api/v1/reputation/authors/<handle>` trả
   `503 {"state":"disabled"}`; trang Khám phá không có tab Xếp hạng.
7. **Mở cửa đọc** (cần duyệt): thêm `VINK_REPUTATION_READS=enabled` vào `app-runtime.env`, rồi recreate
   riêng App bằng đúng stack đang chạy:

   ```bash
   export PODMAN_COMPOSE_PROVIDER=/usr/bin/podman-compose
   vink_compose=(podman compose --project-name vink-prod --env-file /etc/vink-prod/release.env
     -f /opt/vink-prod/current/services/postgres/compose.yaml
     -f /opt/vink-prod/current/infra/production/compose.yaml
     -f /opt/vink-prod/current/infra/production/auth-resend.compose.yaml)
   "${vink_compose[@]}" config > /dev/null && "${vink_compose[@]}" up -d --no-deps --force-recreate app
   ```

   Giữ đúng danh sách manifest đang chạy, gồm overlay nếu có. Đợi healthcheck `ready`.

## 6. Smoke, theo dõi và điều kiện dừng

**Smoke sau khi mở đọc** (khách, rồi thành viên):

- `/?mode=ranking` có tab Xếp hạng; `/?mode=ranking&board=growth` và `&calendar=month` mở đúng bảng.
- Hồ sơ một tác giả công khai hiện Ấn hoặc trạng thái lỗi có nút “Thử lại”, không có số giả.
- API điểm trả `200` hoặc trạng thái theo hợp đồng; bảng kỳ chưa đủ trả `409 {"state":"incomplete"}`.
- Back/Forward và tải lại giữa Khám phá, Xếp hạng và hồ sơ giữ đúng chế độ.

**Theo dõi** mỗi 5–15 phút trong giờ đầu, sau đó hằng ngày tuần đầu:

- `vink reputation status`: `oldest` dưới 2 phút, `owed_*` không tăng mãi.
- Log JSON worker: `reputation batch applied`, `reputation statistics refreshed`; không lặp lại
  `reputation consumer pass error` hay `reputation statistics refresh failed`.
- `vink reputation reconcile check` hằng ngày.
- Độ trễ ghi Thấm/Ưng và lỗi 5xx của App so với trước khi bật.

**Dừng ngay** khi gặp một điều kiện sau và làm theo [mục 8](#8-rollback):

- `reconcile check` báo lệch không giải thích được, hoặc bảng hiển thị tác giả bị ẩn, đình chỉ, đã xóa.
- `oldest` vượt 2 phút và còn tăng, hoặc worker lặp lỗi pass.
- Lỗi 5xx hoặc độ trễ ghi Thấm/Ưng tăng rõ rệt so với trước khi bật.
- API trả điểm cho hồ sơ không còn công khai.

## 7. Người dùng thấy gì sau lần bật đầu tiên

| Bề mặt | Ngay sau backfill + mở đọc | Từ ranh giới đầy đủ đầu tiên |
| --- | --- | --- |
| Ấn trên hồ sơ | Điểm hiện hành từ các Thấm/Ưng hợp lệ đã có (backfill tính lại từ nguồn, maturity và quyền hiện hành). Tác giả chưa nhận gì có mốc 1.000. | Không đổi |
| Đánh giá cao (Rating, tuần) | `409 incomplete` → “Chưa đủ dữ liệu để xếp hạng tuần này” | Từ 00:00 thứ Hai (UTC+07) kế tiếp, worker dựng snapshot trong vài phút |
| Đang lên · Tuần này | `incomplete` | Từ 00:00 thứ Hai kế tiếp; bảng có thể rỗng thật cho tới khi tác giả có ít nhất 3 người Thấm/Ưng ròng dương trong kỳ |
| Đang lên · Tháng này | `incomplete` | Từ 00:00 ngày 1 của tháng kế tiếp |

Khi nhận `409 incomplete`, Web giữ bộ lọc và giải thích kỳ thiếu dữ liệu bằng hình lịch, không đề nghị thử lại. Lỗi mạng hoặc `503 unavailable` vẫn cho phép thử lại.

Không có dữ liệu tăng trưởng nào trước activation; kỳ chưa đủ không được hiển thị như kỳ có điểm 0.
Khi còn event của chính tác giả đang chờ worker, API điểm của tác giả đó trả `503 unavailable`. Khi
còn bất kỳ event `work`, `comment` hoặc `principal` nào đang chờ, các hồ sơ đủ quyền và bảng có độ phủ trả
`503 unavailable`. Web hiện trạng thái thử lại thay vì điểm cũ. Worker rảnh giãn nhịp poll tới 10 giây,
nên một Thấm/Ưng hoặc thay đổi vòng đời sau lúc yên tĩnh có thể làm đọc trả `503` tới khoảng 10 giây.
Sau một lô có event, worker lặp ngay và đặt lại thời gian chờ khi rảnh về 500 ms. Độ trễ đọc
còn phụ thuộc số event tồn và thời gian áp từng lô.

## 8. Rollback

| Mức | Khi nào | Thao tác | Dữ liệu |
| --- | --- | --- | --- |
| 1. Tắt đọc | Lỗi hiển thị, privacy hoặc tải đọc | Đặt `VINK_REPUTATION_READS=disabled` (hoặc xóa dòng) trong `app-runtime.env`, recreate App | Producer và worker tiếp tục; bật lại chỉ cần đổi cờ |
| 2. Dừng consumer | Worker lỗi lặp hoặc tốn tài nguyên | `VINK_WORKER_REPUTATION=disabled` trong `worker-runtime.env`, recreate worker | Event chờ trong outbox; đọc trả `unavailable` khi còn nợ |
| 3. Dừng producer | Ghi Thấm/Ưng bị ảnh hưởng | `vink reputation deactivate "ops: <lý do>"` | Coverage dừng tại lúc tắt; bật lại phải theo [phục hồi §4e](implementation.md#4e-phục-hồi-sau-gián-đoạn-producer-665) (`recover dry-run`, `recover apply`). Tuần và tháng chứa khoảng tắt bị ghi gap và vĩnh viễn `incomplete` |
| 4. Schema | Chỉ khi buộc quay về binary trước Ấn | Restore vào DB riêng, theo [registry §4e–4f](implementation.md#4f-api-đọc-và-vận-hành-s06-648) | Không rollback schema theo image trên DB đang phục vụ |

Restore DB App từ backup theo [hàng rào khôi phục của App](../publication/implementation.md#hàng-rào-khôi-phục).
Giữ cửa đọc Ấn tắt trong suốt phục hồi. Với bản dump logic, giữ bản restore sau hàng rào và dừng
toàn bộ writer của nguồn có thẩm quyền trước khi chạy `vink-app recovery export <file>` trên nguồn
đang mở. Chạy `recovery reapply <file> <ghi chú>` rồi `recovery open reapplied <ghi chú>` trên bản
restore. Nếu nguồn đã mất, giữ hàng rào đóng tới khi có bằng chứng đủ theo runbook khôi phục,
ví dụ PITR đã replay tới mốc bắt buộc lưu ngoài bản sao.

Projection và outbox đi cùng dump, nhất quán tại thời điểm snapshot. Đối chiếu các thay đổi nguồn
sau snapshot và độ phủ Ấn với hồ sơ recovery. Trước khi mở lại cửa đọc, kiểm `reputation status`,
`coverage` và `reconcile check`. Giữ cửa đọc tắt nếu còn khoảng thiếu dữ liệu hoặc chưa xác minh
được các thay đổi quyền hiển thị.

## 9. Bằng chứng diễn tập

Diễn tập ngày 06/12/2026 trên runtime `38a6a1ba`, binary debug `vink-app` và `vink-worker`, PostgreSQL
17.11 scratch có role migrator/runtime tách riêng, một App khách trên loopback và bốn App của bốn
độc giả thử (`VINK_DEV_PRINCIPAL`) cùng ghi Thấm vào một tác phẩm. Không chạm production.

| Bước hoặc lỗi gây ra | Kết quả quan sát |
| --- | --- |
| Trước kích hoạt | API điểm `503 disabled`; SSR không có tab Xếp hạng và thẻ meta; `ready` có `role=restricted`, `recovery=open` |
| Backup, migrate bằng migrator, CLI bằng runtime | Dump đọc được; `migrate` không còn migration chờ; mọi lệnh `reputation` chạy bằng role runtime |
| Activate, backfill dry-run, apply có tải Thấm đồng thời | 2.412 Thấm đều `200`; dry-run rollback; apply ghi `week_start` và `month_start` của kỳ đầy đủ đầu tiên, 392 event đã phản ánh; apply lần hai trả `already ready` |
| Đuổi kịp và đối soát | Hàng đợi về 0; `reconcile check` báo 0 hồ sơ lệch; `coverage` liệt kê kỳ hiện hành `incomplete` |
| Mở cửa đọc trên App khách | Điểm `200`; ba bảng `409 incomplete`; SSR có tab `/?mode=ranking` và meta `enabled`; App khác còn tắt cờ vẫn trả `503 disabled` |
| `kill -9` worker giữa tải | 1.016 Thấm đều `200`; hàng đợi lên 639 trong 7 giây; worker mới xả hết; 0 hồ sơ lệch |
| Gửi lại cùng `command_key` ba lần | Ba lần `200`, chỉ một event |
| Drift do sửa tay hồ sơ | Worker áp tiếp trên giá trị lệch; đọc trả số lệch cho tới khi `reconcile check` phát hiện và `reconcile fix` ghi lại đúng |
| Deactivate, Thấm khi tắt, activate | Đọc `503 disabled` khi tắt, Thấm vẫn `200` và không ghi event; sau bật lại điểm `unavailable` cho tới `recover apply`; tuần và tháng hiện hành bị ghi gap vĩnh viễn; `recover apply` lần hai báo `no open coverage gap` |
| Đình chỉ rồi khôi phục tác giả | Điểm `403 forbidden` ngay lần đọc kế tiếp, trở lại `200` sau khôi phục; 0 hồ sơ lệch |
| Mất PostgreSQL 20 giây | App `ready 503`, `live 200`, điểm `503 unavailable`; worker ghi cảnh báo, không thoát, tự áp event khi DB trở lại |
| Ngắt backfill đang chờ khóa (`pg_terminate_backend`) | Lệnh lỗi, không có entitlement hay readiness nào commit; chạy lại thì apply đủ và 0 hồ sơ lệch |
| Dừng consumer bằng `VINK_WORKER_REPUTATION=disabled` | `status` hiện `owed_tham` và `oldest`; điểm `503 unavailable`; bật lại thì xả hết |
| Tắt cửa đọc | Điểm `503 disabled`; SSR mất tab và meta; `/?mode=ranking` vẫn `200` |
| Restore bản dump sau kích hoạt vào DB mới | `serve` bị hàng rào khôi phục chặn; sau `recovery export`/`reapply`/`open reapplied` App `ready`, điểm `200`, 0 hồ sơ lệch, không có gap mới |
| Worker rảnh rồi một Thấm | Điểm `503` trong 0,6–10,5 giây (bốn lượt) theo nhịp poll tối đa 10 giây |
| Chrome trên App khách, cửa đọc bật | Tab Xếp hạng; Đang lên, Đánh giá cao, Tuần này/Tháng này đổi URL đúng; Back/Forward và URL trực tiếp qua SSR giữ chế độ; bảng hiện “Chưa đủ dữ liệu để xếp hạng tuần này”; hồ sơ hiện Ấn, khi `unavailable` hiện “Chưa tải được Ấn lúc này.” và “Thử lại” tải lại được điểm; mobile 375 px, nền tối, chữ 200% không tràn ngang |
| Chrome trên App khách, cửa đọc tắt | Không có tab Xếp hạng; `/?mode=ranking` hiện Tất cả; hồ sơ ẩn Ấn và không gọi API Ấn |

Chưa diễn tập trên runtime thật trong lượt này: bảng có hàng sau ranh giới tuần đầy đủ đầu tiên và
snapshot stale khi đình chỉ trong lúc đọc bảng, rút tác phẩm về riêng tư và xóa tài khoản (có kiểm thử
PostgreSQL trong `cargo xtask verify postgres app --filter reputation`), dữ liệu cỡ production và máy chủ
production.
