# Thống kê quản trị — từ điển metric và thiết kế R1

Trang này là nguồn chi tiết cho các ID `ANL-*` trong [đặc tả miền](domain-specification.toml) (README sinh từ TOML). Nó cho người làm các lát #1026–#1036 tra một số trên trang **Hệ thống → Thống kê**: tính từ đâu, ai được xem, giữ bao lâu và hiển thị gì khi thiếu. Phạm vi gốc là [Epic #971](https://github.com/loveoverflowcom/vink/issues/971), Q01–Q11. Proposal [VDR-ADMIN-ANALYTICS@r1](../../decisions/proposals/analytics/VDR-ADMIN-ANALYTICS.r1.toml) và [r2 về Q03](../../decisions/proposals/analytics/VDR-ADMIN-ANALYTICS.r2.toml) đều `PENDING`.

Thiết kế gốc dựa trên `develop@4003dc3c` ngày 10/12/2026. Xem [registry triển khai](implementation.md) để tra phần đã có trong mã và bằng chứng từng lát.

## Trạng thái dữ liệu

Mỗi khối trên wire và UI mang đúng một trạng thái. Không trạng thái nào ngoài `observed` được trình bày bằng số 0 (ANL-INV-02).

| Trạng thái | Nghĩa | Khi nào | UI |
| --- | --- | --- | --- |
| `observed` | Có số, kể cả 0 thật | Đã quan sát trọn phạm vi kỳ, watermark còn tươi | Số + đơn vị + kỳ |
| `partial` | Có số nhưng thiếu một phần phạm vi | Kỳ bắt đầu trước `coverage_from`, hoặc có khoảng thiếu phủ ghi nhận (Search khởi động lại, mẫu bị mất) | Số + “thiếu một phần” + khoảng phủ |
| `not_collected` | Chưa thu (no data) | Toàn bộ kỳ trước `coverage_from`, hoặc nguồn chưa từng chạy | “Chưa có dữ liệu” + ngày bắt đầu thu nếu có |
| `suppressed` | Bị ẩn vì mẫu nhỏ | Dưới ngưỡng ANL-03 (5 tác phẩm hoặc 3 tác giả), ANL-07 (10 người), ANL-08 (20 request), hoặc ẩn bổ sung chống suy ngược | “Ẩn vì mẫu nhỏ”, không số |
| `stale` | Số cũ, còn an toàn để hiện | Watermark cũ hơn ngưỡng tươi; số vẫn qua kiểm vòng đời | Số + “cập nhật lúc …” |
| `unavailable` | Lỗi nguồn | Nguồn trả lỗi, timeout, Identity mất kết nối | “Không đọc được nguồn” |
| `disabled` | Analytics bị tắt bằng cấu hình | Cờ server tắt job/thu Search hoặc ngừng phục vụ số cũ | “Đang tắt” |
| `not_implemented` | Khối chưa có nguồn trong giai đoạn triển khai | Lát của khối chưa merge | “Chưa có nguồn” |

Ngưỡng tươi đề xuất là ba nhịp job (15 phút) cho nguồn App; Identity và Search dùng watermark riêng. Đây là giá trị kỹ thuật có thể chỉnh theo số đo của #1026/#1036, không phải SLA.

`as_of` là watermark thật của nguồn (thời điểm dữ liệu đã được phản ánh), không phải giờ trả response. `coverage_from` là thời điểm sớm nhất mà nguồn có dữ liệu đầy đủ.

## Quy ước chung

Áp dụng cho mọi metric, trừ khi bảng của metric ghi khác.

| Thuộc tính | Quy ước |
| --- | --- |
| Múi giờ | `Asia/Ho_Chi_Minh` (UTC+7, không có giờ mùa hè). Ngày D = `[D 00:00, D+1 00:00)` giờ Việt Nam, khớp cách ghi `work_view_days.day` ([migration](../../../services/vink-app/migrations/20261130000000_work_views.sql#L18-L19)). |
| Kỳ | 7 ngày trọn, 30 ngày trọn (kết thúc ở ngày đã chốt gần nhất) và “Hôm nay · tạm tính” (từ 00:00 tới watermark). Ngày chưa kết thúc không bao giờ được coi là ngày trọn. |
| Kỳ so sánh | Kỳ trọn liền kề trước, cùng độ dài. “Hôm nay” không so. Chênh lệch tuyệt đối luôn có; % chỉ khi nền > 0. Nền = 0 và kỳ sau > 0 → “mới phát sinh”. Hai kỳ cùng 0 → không đổi. Kỳ trước thiếu (`not_collected`/`partial`) → không so, ghi lý do. |
| Thiếu dữ liệu | Theo bảng trạng thái. Kỳ cắt qua `coverage_from` là `partial`; không ngoại suy. |
| Độ trễ | Nguồn App: mục tiêu 95% lô phản ánh trong 5 phút ở tải đại diện, đo từ watermark thật. Nhịp job 5 phút. |
| Lưu giữ | Rollup ≤ 90 ngày; trung gian theo người ≤ 35 ngày (ANL-11). Kỳ 30 ngày + kỳ so sánh 30 ngày = 60 ngày, nằm trong 90. |
| Quyền | Chỉ Staff Admin (ANL-01). Số tổng không gắn được với một người đọc hay một bài. |
| Backfill | Chỉ từ dữ liệu thật trong phạm vi lưu giữ của nguồn và sau mốc thu của nguồn; theo lô, dừng được, ngoài giờ cao điểm. Không suy số từ nguồn khác. |

**Tài khoản bot.** Theo [bảng quy tắc từng chỉ số](../accounts/bot-accounts.md#5-số-liệu-ấn-và-phân-phối),
tập E của M-01 đến M-08 gồm các bài đọc công khai của thành viên (`principals.kind = 'member'`).
Worker loại bài bot trước khi tính tổng, tỷ trọng, tổ hợp nhóm, cửa sổ thời gian và ngưỡng ẩn bổ sung.
M-09, M-11 và M-12 xét người viết nhận xét độc lập với chủ bài. Số trên trang tác phẩm giữ nguyên.

## Từ điển metric

### ANL-M-01 · Lượt xem toàn site

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Bao nhiêu lượt đọc hợp lệ các tác phẩm còn công khai nhận được trong kỳ. |
| Công thức | `Σ work_view_days.views` với `day ∈ kỳ`, `work_id ∈ E` (tập đủ điều kiện ANL-10 tại snapshot đọc), `day ≥ ngày(work_view_counting.started_at)`. |
| Đơn vị | lượt xem |
| Nguồn sự thật | `work_view_days` + `work_view_counting` ([migration](../../../services/vink-app/migrations/20261130000000_work_views.sql#L20-L63)) |
| Owner | Lượt xem (App) — luật đếm VIEW-01..12 giữ nguyên |
| Quần thể | Bài đọc công khai của thành viên tại thời điểm tính |
| Loại trừ | Bài bot và tác phẩm nháp, riêng tư, ẩn, bị rút, đã xóa. Bỏ cả lượt bị loại ở nguồn (tự xem, trong cửa sổ 24h) |
| Mốc thời gian | Ngày quyết định đếm do owner ghi (`day`) |
| Múi giờ | Chung |
| Chống trùng | Do owner: cửa sổ 24h trượt theo (tác phẩm, người đọc). Analytics không chống trùng thêm và không tính unique liên bài. |
| Kỳ so sánh | Chung |
| Thiếu dữ liệu | Không có hàng `work_view_counting` → `not_collected`. Kỳ cắt qua ngày bắt đầu → `partial`. |
| Riêng tư / ẩn ô | Mức toàn site hiện khi tập đóng góp ≥ 5 tác phẩm **và** ≥ 3 tác giả; ngược lại `suppressed`. |
| Độ trễ | Chung |
| Backfill | Từ `work_view_days` sau mốc thu, tối đa 90 ngày. |
| Giới hạn | Lượt hợp lệ theo luật hiện hành, không phải số người. Khi một tác phẩm rời E, mọi ngày của nó rời tổng ở lần tính lại kế tiếp. |

### ANL-M-02 · Lượt xem theo nhóm chính

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Tỷ trọng lượt xem theo thể loại của tác phẩm. |
| Công thức | Như ANL-M-01, nhóm theo `nhóm_chính(work)`: tag facet `form` của taxonomy công khai của revision hiện hành; không có hoặc không xác định → “Chưa phân loại”. |
| Đơn vị | lượt xem; tỷ trọng % = nhóm / toàn site cùng kỳ |
| Nguồn sự thật | ANL-M-01 + taxonomy V2 ([facet](../../../services/vink-app/migrations/20261217000000_taxonomy_v2_catalog.sql#L30-L39)) |
| Owner | Lượt xem (số), Khám phá và phân loại (nhóm) |
| Quần thể | Như ANL-M-01 |
| Loại trừ | Như ANL-M-01 |
| Mốc thời gian | Ngày đếm; nhóm lấy tại snapshot (phân loại lại áp lên cả lịch sử, ghi rõ trên UI) |
| Múi giờ | Chung |
| Chống trùng | Mỗi tác phẩm đúng một nhóm chính, nên tổng các nhóm = toàn site |
| Kỳ so sánh | Chung; dùng cùng phép gán nhóm cho cả hai kỳ |
| Thiếu dữ liệu | Như ANL-M-01 |
| Riêng tư / ẩn ô | Ô dưới 5 tác phẩm hoặc dưới 3 tác giả → `suppressed`; ẩn bổ sung ít nhất một ô khác khi chỉ một ô bị ẩn (tổng − các ô hiện = ô ẩn). Áp cho từng ngày của chuỗi. Thiếu nhóm độc lập thì chỉ trả mức toàn site. |
| Độ trễ | Chung |
| Backfill | Như ANL-M-01 |
| Giới hạn | Snapshot metadata giữ tối đa một tag `form` (slot 0, khóa của snapshot), nên không cần chọn giữa nhiều `form`. Tag đã gộp đi theo chuỗi gộp; tag cuối đã ngừng dùng thì tác phẩm là “Chưa phân loại” ([quy tắc của #1031](implementation.md#nhóm-và-xu-hướng-nội-dung-1031)). |

### ANL-M-03 · Lượt xem theo chủ đề

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Chủ đề nào đang được đọc. |
| Công thức | Như ANL-M-01, cho mỗi chủ đề gốc (facet `theme`; chủ đề con quy về gốc qua `parent_id`) mà tác phẩm mang. |
| Đơn vị | lượt xem |
| Nguồn sự thật | ANL-M-01 + taxonomy V2 |
| Owner | Lượt xem, Khám phá và phân loại |
| Quần thể | Như ANL-M-01 |
| Loại trừ | Như ANL-M-01; tag đã gộp/ngừng dùng theo catalog hiện hành |
| Mốc thời gian | Như ANL-M-02 |
| Múi giờ | Chung |
| Chống trùng | Một tác phẩm có thể ở nhiều chủ đề; **không** cộng các ô và không vẽ tỷ trọng. |
| Kỳ so sánh | Chung |
| Thiếu dữ liệu | Như ANL-M-01 |
| Riêng tư / ẩn ô | Như ANL-M-02. Vì các ô chồng nhau, chống suy ngược xét cả hiệu giữa các ô có cùng tập tác phẩm. |
| Độ trễ | Chung |
| Backfill | Như ANL-M-01 |
| Giới hạn | Không chứng minh “sở thích” của độc giả; chỉ là lượt trên tác phẩm mang nhãn. |

### ANL-M-04 · Tác phẩm mới

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Bao nhiêu tác phẩm lần đầu công khai trong kỳ. |
| Công thức | `count(work)` với `work_first_publications.provenance = 'exact'`, `first_published_at ∈ kỳ`, `work ∈ E`. |
| Đơn vị | tác phẩm |
| Nguồn sự thật | `work_first_publications` ([migration](../../../services/vink-app/migrations/20261123000000_first_publication.sql#L5-L19)) |
| Owner | Xuất bản (App) |
| Quần thể | Bài của thành viên còn công khai tại thời điểm tính |
| Loại trừ | Bài bot (kể cả khi tính số bài thiếu mốc), bài đã rời E và mốc `legacy`, `unknown`, `never_public` |
| Mốc thời gian | `first_published_at` |
| Múi giờ | Chung |
| Chống trùng | Một hàng mỗi WorkId |
| Kỳ so sánh | Chung |
| Thiếu dữ liệu | Độ phủ = số tác phẩm `legacy/unknown` bị loại; khác 0 → nêu trên UI. |
| Riêng tư / ẩn ô | Số toàn site không ẩn (không định danh). Theo nhóm áp ANL-03. |
| Độ trễ | Chung |
| Backfill | Toàn bộ 90 ngày từ bảng owner (không TTL ở nguồn). |
| Giới hạn | Tác phẩm công khai rồi bị ẩn trong kỳ không vào số ở snapshot sau. |

### ANL-M-05 · Tác giả có tác phẩm mới

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Bao nhiêu tác giả công khai tác phẩm đầu tiên của một WorkId trong kỳ. |
| Công thức | `count(DISTINCT works.owner_id)` trên tập của ANL-M-04. |
| Đơn vị | tác giả |
| Nguồn sự thật | ANL-M-04 + `works.owner_id` |
| Owner | Xuất bản (App) |
| Quần thể | Thành viên có bài thuộc ANL-M-04 |
| Loại trừ | Như ANL-M-04; tác giả đã xóa tài khoản |
| Mốc thời gian | Như ANL-M-04 |
| Múi giờ | Chung |
| Chống trùng | DISTINCT trên toàn kỳ |
| Kỳ so sánh | Chung |
| Thiếu dữ liệu | Như ANL-M-04 |
| Riêng tư / ẩn ô | Như ANL-M-04 |
| Độ trễ | Chung |
| Backfill | Như ANL-M-04 |
| Giới hạn | “Tác giả tiếp tục viết” (WorkId khác ở kỳ sau) thuộc R2. |

### ANL-M-06 · Bài cũ còn được quan tâm

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Tác phẩm công khai lâu vẫn được đọc. |
| Công thức | Số tác phẩm `w ∈ E` có `views(w, kỳ) > 0` và lần công khai đầu chứng minh được ≤ đầu kỳ − 90 ngày; kèm Σ lượt của tập. |
| Đơn vị | tác phẩm; lượt xem |
| Nguồn sự thật | ANL-M-01 + `work_first_publications` |
| Owner | Lượt xem, Xuất bản |
| Quần thể | Như ANL-M-01 |
| Loại trừ | Bài bot và lượt xem tương ứng, bài có mốc `unknown` hoặc `never_public` |
| Mốc thời gian | `first_published_at` (`exact`) hoặc `legacy_published_at` (`legacy`) |
| Múi giờ | Chung |
| Chống trùng | Mỗi tác phẩm một lần |
| Kỳ so sánh | Chung |
| Thiếu dữ liệu | Như ANL-M-01 |
| Riêng tư / ẩn ô | Áp ANL-03 cho tập và cho Σ lượt |
| Độ trễ | Chung |
| Backfill | Như ANL-M-01 |
| Giới hạn | **Đề xuất kỹ thuật, chờ review:** `legacy_published_at` là thời điểm của con trỏ hiện có, nên lần công khai đầu thật không muộn hơn mốc đó. Mốc legacy đủ cũ vì thế chứng minh được điều kiện “ít nhất 90 ngày”, dù không cho ngày chính xác. Nếu owner muốn chỉ dùng `exact`, đổi ở #1031. |

### ANL-M-07 · Top Thấm hiện tại

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Tác phẩm đang được ghi nhận văn học nhiều nhất. |
| Công thức | 10 `w ∈ E` có `count(work_endorsements)` với `selected` trên revision đang là publication hiện hành cao nhất; hòa → WorkId tăng dần. |
| Đơn vị | Thấm |
| Nguồn sự thật | `work_endorsements` ([migration](../../../services/vink-app/migrations/20261105000000_literary_endorsement.sql#L22-L45)); Thấm đếm khi đọc, **không có counter** |
| Owner | Ghi nhận văn học (App) |
| Quần thể | Như ANL-M-01 |
| Loại trừ | Bài bot trước khi lấy 50 ứng viên và khi đọc lại, tác phẩm rời E và Thấm trên bản không còn công khai |
| Mốc thời gian | Số hiện tại tại watermark (không theo kỳ) |
| Múi giờ | Không áp dụng |
| Chống trùng | Một Thấm mỗi (revision, người) theo owner |
| Kỳ so sánh | Không so (số tồn hiện tại không làm tử của tỷ lệ theo kỳ) |
| Thiếu dữ liệu | Danh sách rỗng khi không có tác phẩm đủ điều kiện có Thấm → `observed` với 0 dòng |
| Riêng tư / ẩn ô | Định danh tác phẩm nhưng không lộ lượt xem; kiểm lại vòng đời theo batch trước mỗi lần trả |
| Độ trễ | Ứng viên tính mỗi nhịp job; vòng đời kiểm ở mỗi lần đọc |
| Backfill | Không cần (số hiện tại) |
| Giới hạn | Có thể giảm khi rút Thấm, đổi revision hay ẩn bài. Ứng viên giới hạn K (đề xuất 50); nếu hơn K − 10 ứng viên bị loại giữa hai nhịp, bảng có thể thiếu dòng tới nhịp kế (ghi `partial`). |

### ANL-M-08 · Top nhận xét công khai

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Tác phẩm nhận nhiều phản hồi công khai nhất. |
| Công thức | 10 `w ∈ E` có nhiều nhận xét gốc + phản hồi đang hiển thị công khai nhất (luật hiển thị của Thảo luận: đã duyệt, không bị gỡ); hòa → WorkId. Trả kèm số gốc và số phản hồi. |
| Đơn vị | nhận xét |
| Nguồn sự thật | `comments` ([migration](../../../services/vink-app/migrations/20261103000000_discussion.sql#L22-L40)) qua `discussion_threads` |
| Owner | Thảo luận (App) |
| Quần thể | Như ANL-M-01 |
| Loại trừ | Bài bot trước khi lấy 50 ứng viên và khi đọc lại, tác phẩm rời E, nhận xét bị gỡ hoặc chưa được duyệt |
| Mốc thời gian | Số hiện tại tại watermark |
| Múi giờ | Không áp dụng |
| Chống trùng | Mỗi comment một lần |
| Kỳ so sánh | Không so |
| Thiếu dữ liệu | Như ANL-M-07 |
| Riêng tư / ẩn ô | Như ANL-M-07; không trả nội dung hay người viết |
| Độ trễ | Như ANL-M-07 |
| Backfill | Không cần |
| Giới hạn | Tác giả tắt nhận xét không xóa nhận xét cũ; áp đúng luật hiển thị hiện hành của Thảo luận. |

### ANL-M-09 · Nhận xét công khai trong kỳ

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Hoạt động phản hồi trong kỳ. |
| Công thức | Số nhận xét gốc và phản hồi hiện còn công khai có `created_at ∈ kỳ` trên mọi tác phẩm đọc công khai. |
| Đơn vị | nhận xét (gốc, phản hồi tách riêng) |
| Nguồn sự thật | `comments` |
| Owner | Thảo luận (App) |
| Quần thể | Nhận xét gốc và phản hồi của thành viên, kể cả dưới bài bot |
| Loại trừ | Người viết là bot, nhận xét chưa được duyệt hoặc đã bị gỡ, bài không còn đọc công khai |
| Mốc thời gian | `created_at` |
| Múi giờ | Chung |
| Chống trùng | Mỗi comment một lần |
| Kỳ so sánh | Chung; nhãn “còn công khai” vì số kỳ cũ có thể giảm |
| Thiếu dữ liệu | Không có mốc thu riêng; nguồn có lịch sử đầy đủ |
| Riêng tư / ẩn ô | Số toàn site không ẩn |
| Độ trễ | Chung |
| Backfill | 90 ngày từ bảng owner |
| Giới hạn | Không phải số nhận xét đã từng được đăng. |

### ANL-M-10 · Tài khoản mới

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Bao nhiêu tài khoản được tạo thành công mỗi ngày. |
| Công thức | `count(accounts)` có `created_at ∈ ngày D` tại DB Identity, do Identity tính và xuất theo ngày. |
| Đơn vị | tài khoản |
| Nguồn sự thật | `accounts.created_at` ([migration](../../../services/vink-identity/migrations/20261107000000_email_code_authority.sql#L7-L11)) |
| Owner | Identity |
| Quần thể | Tài khoản thành viên đã ghi vào `accounts`. Identity không biết ghế Staff, nên số này gồm cả tài khoản sau đó được bổ nhiệm Staff. |
| Loại trừ | Chủ thể và token automation nằm ngoài `accounts`. Bỏ hàng bị xóa trong cùng giao dịch đăng ký. Giữ đăng ký lịch sử khi về sau tài khoản bị vô hiệu hóa hoặc xóa theo **ANL-OD-01**. Dữ liệu mẫu chỉ nạp ở local, không suy loại tài khoản từ principal. |
| Mốc thời gian | `created_at` (giờ bắt đầu transaction tạo tài khoản) |
| Múi giờ | Identity cắt ngày theo `Asia/Ho_Chi_Minh` |
| Chống trùng | Một hàng mỗi tài khoản |
| Kỳ so sánh | Chung |
| Thiếu dữ liệu | Identity không trả lời → `unavailable`. Trước lần thu đầu tiên → `not_collected`. |
| Riêng tư / ẩn ô | Chỉ số theo ngày, không account/session; không ẩn ô |
| Độ trễ | Watermark riêng; mục tiêu như nguồn App |
| Backfill | 90 ngày qua RPC theo cửa sổ giới hạn |
| Giới hạn | Không suy tỷ lệ chuyển đổi hay quay lại sau đăng ký. |

### ANL-M-11 · Người đóng góp DAU/WAU/MAU

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Bao nhiêu thành viên khác nhau đóng góp nội dung công khai trong 1/7/30 ngày. |
| Công thức | `|⋃_{d ∈ cửa sổ} S(d)|`, S(d) = principal có trong ngày d ít nhất một lần công khai đầu `exact` của tác phẩm của mình **hoặc** một nhận xét/phản hồi hiện công khai có `created_at` thuộc d. |
| Đơn vị | người |
| Nguồn sự thật | `work_first_publications` + `works.owner_id`; `comments.author_id` |
| Owner | Xuất bản, Thảo luận (App) |
| Quần thể | Thành viên còn đủ điều kiện, kể cả khi nhận xét hoặc phản hồi dưới bài bot |
| Loại trừ | Bot, tài khoản đã xóa hoặc đã rút khỏi hoạt động xã hội. Bỏ cả đọc, refresh, login, autosave, Thấm/Ưng, lưu bài, thao tác Staff (không thuộc hai nguồn trên). Seed/test: xem **ANL-OD-02**. |
| Mốc thời gian | `first_published_at`; `comments.created_at` |
| Múi giờ | Chung |
| Chống trùng | DISTINCT principal trên **toàn** cửa sổ; WAU ≠ Σ DAU |
| Kỳ so sánh | Chung |
| Thiếu dữ liệu | Trung gian giữ 35 ngày; cửa sổ vượt phạm vi có dữ liệu → `partial` |
| Riêng tư / ẩn ô | Trung gian `(day, principal_id)` chỉ cho job; chỉ trả số tổng, không ẩn ô. Ngưỡng 10 người của ANL-07 chỉ áp cho cohort. |
| Độ trễ | Chung |
| Backfill | 35 ngày từ nguồn owner (đủ cho MAU và D30 của cohort gần) |
| Giới hạn | Không đo người đọc, người đăng nhập hay người online. |

### ANL-M-12 · Quay lại đóng góp D1/D7/D30

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Người đã đóng góp ngày D có đóng góp lại đúng ngày D+n không. |
| Công thức | Với n ∈ {1, 7, 30}, chọn D còn dữ liệu sao cho **ngày quay lại D+n đã chốt và nằm trong kỳ**. Tỷ lệ bằng tổng số người thuộc cả S(D) và S(D+n) chia tổng số người trong S(D) trên cùng các ngày D. |
| Đơn vị | % kèm tử, mẫu |
| Nguồn sự thật | Trung gian của ANL-M-11 |
| Owner | Analytics (tính), Xuất bản và Thảo luận (nguồn) |
| Quần thể | Mỗi thành viên của M-11 được tính một lần cho mỗi ngày D có đóng góp (người-ngày). |
| Loại trừ | Như ANL-M-11. Bỏ bot ở cả tử và mẫu trước khi xét ngưỡng 10 người. |
| Mốc thời gian | Ngày D và đúng ngày D+n (không phải “trong vòng n ngày”) |
| Múi giờ | Chung |
| Chống trùng | Một người nhiều hành động trong một ngày tính một lần |
| Kỳ so sánh | R1 chỉ hiện tỷ lệ của kỳ chọn, không tính chênh lệch |
| Thiếu dữ liệu | Ngày quay lại chưa chốt → `not_collected` kèm lý do và ngày đầu đọc được nếu đã biết. Thiếu đầu kỳ do giới hạn 35 ngày → `partial` kèm khoảng ngày quay lại được phủ. Mẫu 0 → “Không có cohort trong kỳ”. |
| Riêng tư / ẩn ô | Mẫu có từ 1 đến 9 người khác nhau → `suppressed`. Ẩn cả ô lân cận có thể suy ngược. |
| Độ trễ | Cohort lưu gộp ngay khi D+n chốt |
| Backfill | Cohort D30 cần D và D+30 trong 35 ngày trung gian |
| Giới hạn | Không suy quay lại đọc hay quay lại sau đăng ký. |

Ví dụ, ngày 10/12/2026, kỳ 7 ngày trọn từ 03 đến 09/12 lấy D7 của những người đóng góp từ 26/11 đến 02/12. Người đóng góp ngày 01/12 chỉ vào tử D7 nếu quay lại ngày 08/12. Với D30, dữ liệu giữ từ 06/11 nên chỉ tính được các ngày quay lại từ 06 đến 09/12, kể cả khi chọn kỳ 30 ngày.

### ANL-M-13 · Tìm tác phẩm không có kết quả

| Thuộc tính | Giá trị |
| --- | --- |
| Ý nghĩa | Bao nhiêu lần người tìm tác phẩm không thấy gì. |
| Công thức | Tử = mẫu có kết quả rỗng; mẫu = mẫu quan sát được (ANL-08); kèm số mẫu bị mất. |
| Đơn vị | request tại origin |
| Nguồn sự thật | Bộ đếm thụ động sau `discover_works` thành công ([api.rs](../../../services/vink-app/src/http/api.rs#L357-L377)), trong bộ nhớ của `vink-app serve`, flush mỗi phút vào `analytics_search_*` ([chi tiết](implementation.md#tìm-kiếm-không-có-kết-quả-1035)) |
| Owner | Khám phá (App); Analytics giữ rollup |
| Quần thể | Trang đầu thành công có `q`. Theo đề xuất hiện tại, giữ mọi loại chủ bài. |
| Loại trừ | Feed mặc định, trang sau cursor, lỗi, tìm bản thảo/tác giả, kết quả CDN cache không tới origin, `HEAD`, prefetch/prerender trình duyệt đã báo (`Sec-Purpose`, `Purpose`, `X-Purpose`, `X-Moz`) |
| Mốc thời gian | Thời điểm handler hoàn tất |
| Múi giờ | Chung |
| Chống trùng | Không (đơn vị là request) |
| Kỳ so sánh | Không so: tỷ lệ, số mẫu mất và các nhóm không có `change` |
| Thiếu dữ liệu | Tiến trình dừng trước flush cuối, hoặc thu mẫu đang tắt → khoảng thiếu phủ; kỳ chạm khoảng đó là `partial` không khoảng phủ. Thu mẫu tắt (`VINK_ANALYTICS_SEARCH=disabled`) → `disabled`, lý do `collection_disabled` |
| Riêng tư / ẩn ô | Không text, hash của text, URL hay Referer ở bất kỳ đâu; nhóm < 20 request không hiện. Nhóm là tag lọc của request (chủ đề con tính dưới chủ đề gốc); một request lọc nhiều nhóm tính ở mỗi nhóm |
| Độ trễ | Flush theo lô; mục tiêu như nguồn App |
| Backfill | Không có (không giữ sự kiện thô) |
| Giới hạn | Best-effort: mẫu rơi khi bộ đếm đầy được đếm, không ngoại suy. Chỉ request tới API: lần render SSR đầu của trang Khám phá gọi use case trực tiếp nên không là mẫu. |

## Phân loại R0

| Metric | Nhóm | Căn cứ |
| --- | --- | --- |
| ANL-M-01, M-04, M-05, M-06, M-07, M-08, M-09, M-11, M-12 | Làm được từ dữ liệu có sẵn | Bảng owner hiện có trong DB App; chỉ cần job và rollup `analytics_*` |
| ANL-M-02, M-03 | Có sẵn, cần chốt quy tắc gán | Taxonomy V2 có `form`/`theme`; quy tắc gán ghi ở [#1031](implementation.md#nhóm-và-xu-hướng-nội-dung-1031) |
| ANL-M-10 | RPC private | App nhận số theo ngày từ Identity (#1034) |
| ANL-M-13 | Cần tín hiệu mới | Không có nguồn bền; cần bộ đếm thụ động (#1035) |
| Traffic (ANL-09) | Không đủ quyền / chưa xác minh | Zone/dataset Cloudflare `UNKNOWN`; R1 chỉ là liên kết tùy chọn |
| Lượt xem theo tên tác phẩm, Thấm/xem từng bài | Không đủ quyền | [VIEW-07](../work-views/README.md#view-07) mở tổng trên thẻ Product cho mọi độc giả. Q03 không cấp quyền xem số theo bài trong Thống kê, kể cả với bài đang công khai. |
| Funnel, độ sâu đọc, khách quay lại | Ngoài R1 | R2/R3 của epic |

## Các lựa chọn triển khai R1

| ID | Câu hỏi | Phương án | Trạng thái |
| --- | --- | --- | --- |
| ANL-OD-01 | “Tài khoản mới” có tính tài khoản về sau bị vô hiệu/xóa không? Identity xóa tài khoản bằng `disabled_at` và giữ hàng ([deletion.rs](../../../services/vink-identity/src/accounts/deletion.rs#L222)). | Giữ số đăng ký lịch sử: đếm theo `created_at`, không trừ tài khoản vô hiệu về sau. Số này chỉ là số tổng nên không giữ thêm dữ liệu cá nhân. Không dùng số tài khoản còn hiệu lực thay cho số đăng ký. | Áp dụng ở #1034 theo phương án R1. VDR vẫn chờ ký. |
| ANL-OD-02 | Loại seed/test thế nào khi `principals` không có metadata nhận diện ([migration](../../../services/vink-app/migrations/20261030000000_literary_core.sql#L6-L10))? | R1 không loại theo từng principal và không suy từ email, tên hay ID. [Lệnh `dev-seed`](../../../services/vink-app/src/main.rs#L663-L670) từ chối chạy ngoài profile local. Ở local, đóng góp công khai hợp lệ từ dữ liệu mẫu vẫn được tính và Admin ghi rõ giới hạn này. | Áp dụng cho #1033 theo phương án R1. VDR vẫn chờ ký. |

CHOICE-01 (nguồn lượt xem, #1026) và CHOICE-02 (bộ đếm Search, #1035) là lựa chọn kỹ thuật, chốt bằng số đo trong lát tương ứng. CHOICE-02 chọn A, bộ đếm hữu hạn trong bộ nhớ ([số đo](implementation.md#choice-02--bộ-đếm-search)).

## Bất biến và ranh giới

ANL-INV-01..04 trong đặc tả là nguồn chuẩn. Các sơ đồ dưới đây là thiết kế đề xuất cho #1027–#1035.

### Sơ đồ logic

```text
Owner (nghiệp vụ, giữ nguyên)                Analytics (đọc và tổng hợp)
  Lượt xem: work_view_days, counting ─┐
  Xuất bản: first_publications, works ┤
  Phân loại: tags, revision taxonomy  ├─> nguồn (adapter đọc theo lô) ─> rollup analytics_* ─┐
  Ghi nhận: work_endorsements         ┤                                                       │
  Thảo luận: comments                 ┘                                                       │
  Khám phá: discover_works ─> cờ rỗng + nhóm allowlist ─> rollup Search ──────────────────────┤
  Identity: accounts ─> số theo ngày (RPC private) ─> rollup tài khoản ───────────────────────┤
                                                                                              v
  Luật thuần (kỳ, so sánh, trạng thái, ẩn ô, Top-K) ─────────────> overview Staff ─> Admin UI
```

Analytics không ghi vào bảng owner và không đổi luật đếm của owner.

### Sơ đồ vật lý (dự kiến, không crate mới)

```text
services/vink-app
  domain/analytics/            luật thuần; chỉ phụ thuộc `time` và std          (#1027)
  persistence/analytics/       adapter theo nguồn + bảng analytics_*; sqlx     (#1028, #1031–#1035)
  http/staff_analytics/        handler theo khối; StaffAdmin; DTO đã lọc       (#1029, #1031–#1035)
  identity/client/             thêm lời gọi số tài khoản theo ngày              (#1034)
contracts/http/v1/proto/vink/staff/analytics/v1/analytics.proto                 (#1029)
  -> binding sinh cho vink-app và apps/vink-admin-web (callers), không cho vink-web
services/vink-worker/src/analytics_worker.rs  vòng job gọi persistence::analytics (#1028, #1091)
services/vink-identity         RPC số tài khoản theo ngày                       (#1034)
apps/vink-admin-web/src/system/ trang Thống kê                                   (#1030)
apps/vink-web                  không đổi
```

Cạnh phụ thuộc đi xuống: `http/staff_analytics` → `persistence/analytics` → `domain/analytics`. `domain/analytics` không phụ thuộc SQLx, Axum, Leptos, worker runtime hay Identity client.

### Luồng runtime và lan truyền lỗi

| Bước | Ở đâu | Giới hạn | Khi lỗi |
| --- | --- | --- | --- |
| Request Product (đọc, ghi, tìm) | `vink-app serve` | Không thêm SQL hay `await` vì Analytics | Không bị ảnh hưởng |
| Mẫu Search | Bộ đếm trong bộ nhớ của `vink-app serve`, flush theo lô | Hàng đợi hữu hạn (khởi điểm 1.024) | Rơi mẫu, tăng `dropped_total`; tìm kiếm không đổi |
| Job Analytics | `vink-worker`, mỗi 5 phút, không chạy chồng | 1 connection, lô ≤ 500 khóa, `statement_timeout` 2 s, `lock_timeout` 100 ms | Ghi lỗi vào trạng thái nguồn; khối đó `stale`/`unavailable`; job khác chạy tiếp |
| RPC Identity | Socket private, peer UID của App | Timeout ngắn, cửa sổ ngày giới hạn | Khối tài khoản `unavailable` |
| Đọc Staff | `GET /api/v1/staff/analytics/overview` | Pool ≤ 2 connection, đọc rollup + kiểm vòng đời ứng viên theo batch | Lỗi quyền chặn cả response; lỗi một khối chỉ đổi khối đó |

## Ma trận fixture dùng chung

| Ca | Dữ liệu | Kỳ vọng |
| --- | --- | --- |
| Qua nửa đêm Việt Nam | Lượt lúc 16:59:59Z và 17:00:00Z cùng ngày UTC | Hai ngày Việt Nam khác nhau |
| Ngày chưa chốt | Đang ở giữa ngày D | D chỉ vào “Hôm nay · tạm tính”, không vào kỳ 7 ngày |
| Kỳ trước bằng 0 | Kỳ trước 0, kỳ này 5 | “mới phát sinh”, không % |
| Ngày trước mốc thu | Kỳ bắt đầu trước `coverage_from` của nguồn (Lượt xem: ngày của `work_view_counting.started_at`) | `partial` hoặc `not_collected`, không 0 |
| Mẫu bằng 0 | Không cohort nào trong kỳ | Lý do “không có cohort”, không 0% |
| Mẫu nhỏ | 4 tác phẩm hoặc 2 tác giả trong nhóm | `suppressed` + ẩn bổ sung |
| Vòng đời | Ẩn, rút, xóa tác phẩm; xóa tài khoản; replay job cũ | Không xuất hiện lại |
| Năm nhuận | Kỳ chứa 29/02 | Đúng số ngày trong kỳ |

## Truy vết AC của epic

| AC | Lát | Bằng chứng cần có |
| --- | --- | --- |
| AC-01 | #1025, #1027, #1029 | Từ điển (trang này), unit luật, contract fixture |
| AC-02 | #1028, #1031 | PostgreSQL thật |
| AC-03 | #1027, #1031, #1032 | Property test ẩn ô, PostgreSQL thật |
| AC-04 | #1033, #1034 | PostgreSQL App và Identity |
| AC-05 | #1035 | PostgreSQL + đo handler |
| AC-06 | #1028, #1031–#1033 | Hai worker, lỗi giữa lô, replay sau xóa |
| AC-07 | #1029, #1030, #1032 | HTTP Staff, Admin thật |
| AC-08 | #1030 | Admin thật, bàn phím, 390 px, zoom 200% |
| AC-09 | #1026, #1029, #1035, #1036 | Manifest, ledger, SQL, phân phối độ trễ |
| AC-10 | #1026, #1028, #1036 | EXPLAIN, pool/lô/lag |
| AC-11 | #1025, #1036 | SSOT; kịch bản đầu cuối |

Trạng thái triển khai từng lát ở [registry](implementation.md).
