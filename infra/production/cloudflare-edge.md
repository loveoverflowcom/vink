# Phát hành frontend Vink production

`https://vink.forum` là URL chính thức. Pages Advanced Mode phục vụ asset từ image Web đã qua qualification. Worker gửi SSR, deep link, health và API đến `https://origin-prod.vink.forum`. Caddy chuyển tiếp đến App. Identity, session và các database nghiệp vụ ở VPS. Mỗi đợt phát hành cần một lệnh riêng.

[Runbook SPA #504](../../docs/engineering/edge-frontend-implementation.md) mô tả artifact CSR, đóng gói A+B, diễn tập và rollback frontend độc lập. Controller ghép image/asset dưới đây phục vụ topology trước cutover.

Chọn chế độ và lệnh cho từng lượt ở [quy trình Early Production](early-production.md). Các mục dưới đây mô tả tham số controller, điều kiện của từng đường và cách phục hồi.

## Mốc triển khai ngày 22/11/2026

- `vink.forum` và `www.vink.forum` chạy trên Pages `vink-production`, nhánh `main`. Bản
  `69fff7eb-88ce-40e9-a3a5-1dc9207f3bd7` chứa 82 asset byte-for-byte từ image
  `a9d6a4f9fb0a35b1e0e56f843132d4e3fe5dbb20` và bản vá riêng của Worker để giữ strong ETag.
  Bản vá `no-transform` được giữ trong source của Worker production.
- Nameserver là `carlane.ns.cloudflare.com` và `drew.ns.cloudflare.com`. DS `2371/13/2` đã
  được cả bốn máy chủ `.forum` công bố. Cloudflare DNS, Google Public DNS và Quad9 đều xác
  thực bản ghi apex. Caddy trả `403` khi gọi thẳng apex qua IP VPS hoặc khi gọi origin riêng
  thiếu khóa. Origin có HTTPS hợp lệ và vẫn giữ SSR/API trên VPS.
- Receipt thủ công và bản Caddy trước cutover nằm trong
  `/opt/vink-prod/pages-bootstrap/a9d6a4f9fb0a35b1e0e56f843132d4e3fe5dbb20/` trên VPS.
  Chưa có receipt qua controller. URL Preview riêng báo lỗi TLS và alias Pages trả về bị rút
  ngắn so với SHA đầy đủ mà controller đang dùng. Production chưa có tác phẩm công khai để
  chạy kịch bản Reader `200`.
- App và Identity hiện mở [đăng nhập bằng mật khẩu và mã email](../../docs/domains/accounts/authentication-operations.md#31-production-username-mật-khẩu-và-mã-email).
  Xem [bàn giao cấu hình production](production-handoff.md) để đọc lại DNS/Pages/VPS, lấy khóa
  phát hành, khôi phục khóa Resend và giữ overlay qua lần đổi image.

## Khóa gọi workflow thủ công

`VINK_RELEASE_DISPATCH_TOKEN` là GitHub Actions secret ở repo `loveoverflowcom/vink` và là
secret cùng tên trong Google Cloud Secret Manager của project `vink-d0846`. Secret Manager
đã xác minh nội dung phiên bản đang dùng. Dùng tài khoản vận hành được cấp quyền và truyền
giá trị qua stdin hoặc cơ chế nạp secret của môi trường chạy. Khi kiểm kê, đọc tên và trạng thái
phiên bản. `publish-images.yml` dùng `GITHUB_TOKEN` riêng để đẩy GHCR sau qualification.

Lần dispatch [45017318350](https://github.com/loveoverflowcom/vink/actions/runs/45017318350) của
`e60593c0798ebce582ba050749b004be00f76920` đã build image. Qualification PostgreSQL dừng vì
fixture thiếu mật khẩu khi provision role `vink_notifications_migrator`. Cần sửa fixture và
qualify lại trước khi có receipt image mới.

## Nguồn và kích thước

| Thành phần | Trước thay đổi | Cách phát hành |
| --- | --- | --- |
| Vink #207 | Pages test gắn noindex toàn site, WASM lớn quay về origin, inventory GCS ghi auth disabled | Project production riêng, inventory từ OCI, asset cùng origin, bản preview chỉ phục vụ asset công khai |
| #304, #338 | Ba image GHCR, Caddy và checkpoint DNS riêng | Giữ workflow build/qualify, PostgreSQL và runtime. Containerfile chung ở `infra/Containerfile` |
| Cantos | Checkout tham khảo `e70714c530e1cd9075f9e8dd778df8cbe72efc1c` tách build, upload và receipt. Remote develop đọc được `a1fca178f9a284c8177d60601d856fc64dae1953`; chưa đối chiếu nội dung tại SHA remote | Vink giữ SSR/Router và origin riêng. Merge vào develop chỉ cung cấp source cho release |
| #357, #358 | Resend transport và overlay theo môi trường ở hai PR riêng | Packager chỉ đọc asset công khai. Origin giữ env hiện tại và tập Compose đang chạy. Thử Auth trên loopback với database riêng, password hoặc mail sink theo lane. Chủ dự án kiểm thư thật |

Trên Mac arm64, base `5efa25e43565fbc9da2cd8f10a5ce7e740aae07b` (#356), đúng profile `wasm-release` và wasm-bindgen đã pin cho 143.625.523 byte. Section debug `name` chiếm 136.631.833 byte. Thêm `--remove-name-section` cho cùng input cho 6.993.685 byte. Hai bundle qualification với namespace A/B sau thay đổi mỗi bản có 82 file, tổng 10.849.181 byte, hydration WASM 6.998.878 byte. Các số này là kích thước file trước nén HTTP. Mỗi release thật đo lại từ digest image Linux. Mốc 125.610.054 byte thuộc release production lịch sử.

Pages và Workers Static Assets giới hạn 25 MiB/file. Đường build tối ưu thực tế đủ nhỏ để chọn Pages; R2 riêng tư theo release sẽ thêm binding, credential, storage và vận hành. Nếu file mới vượt trần, packager dừng trước upload. [Pages limits](https://developers.cloudflare.com/pages/platform/limits/) · [Workers limits](https://developers.cloudflare.com/workers/platform/limits/) · [Pages Advanced Mode](https://developers.cloudflare.com/pages/functions/advanced-mode/) · [R2](https://developers.cloudflare.com/r2/).

## Chuẩn bị target

1. Kiểm registrar, zone/account, toàn bộ provider export, NS và DNSSEC/DS tại parent, SSL, cache/transform rules, Pages custom domains/routes và các caller VPS. Lưu export, TTL và giá trị rollback ở kho vận hành riêng. HEAD/DNS công khai ngày 20/11 từ Mac cho NS `launch1/2.spaceship.net`, DS 25485/13/2, apex 200, www 301 về apex, test 200 có CF-Ray/noindex và origin-test 200/noindex. Readback này chưa xác nhận quyền quản trị hay image digest đang chạy. [Checkpoint #338 và cách kiểm DS/TTL](cloudflare-dns-20261119.md).
2. Chuẩn bị Pages **Direct Upload** project `vink-production`, nhánh production `main`, subdomain `vink-production.pages.dev` trong đúng account. Compatibility date ít nhất `2026-10-01`, fail closed ở cả hai môi trường. Preview branch `r-<sha>` cần truy cập được các byte công khai qua HTTPS. URL provider trả 404/noindex cho HTML/API. Đặt secret `ORIGIN_KEY` **chỉ** ở deployment config production. Chọn một giá trị ngẫu nhiên từ ít nhất 32 byte, đặt cùng giá trị vào environment `VINK_ORIGIN_KEY` của Caddy qua secret store. Không ghi token/giá trị binding vào manifest hoặc lệnh shell lưu history.
3. Origin DNS-only có chứng chỉ tin cậy cho chính `origin-prod.vink.forum`, renew bằng HTTP-01/DNS-01 phù hợp. Import [vhost dành cho Worker](origin-prod.caddy.example) vào bản candidate của Caddy dùng chung. Validate toàn bộ, reload theo lịch, kiểm yêu cầu thiếu secret trả 403 và TLS hostname hợp lệ. Worker lấy IP từ `CF-Connecting-IP` do Cloudflare cấp, thay các header forwarding từ client. Caddy chỉ chuyển IP qua hop đã xác thực, App chỉ tin peer `10.89.4.2/32`. Tắt Pseudo IPv4 overwrite, kiểm Managed Transforms và IPv6 ở zone thật. Sau cutover bỏ ingress trực tiếp đến App ở vhost apex/www cũ (deny, giữ challenge/renewal cần thiết). Giữ đường khôi phục Caddy private đã kiểm.
4. Cố định repo sạch ở `/opt/vink-prod/releases/<sha>` cho current và candidate. Trên **một** VPS/controller chạy rootful Linux Podman, cài Python 3.11+, Podman Compose 1.3, GNU coreutils, curl, OpenSSL, Node 22+ và npm. Cài `npm ci --prefix infra/cloudflare --ignore-scripts --no-audit --no-fund` từ lock của release. Chuẩn bị `/var/lib/vink-production-release` root:root, mode 0700, đủ chỗ cho archive giữ lại và một bộ staging. Sao lưu các manifest, byte asset và receipt. Đường thủ công có thể dùng [Chrome trên máy kiểm qua SSH](#browser-trên-máy-kiểm-riêng). Đường receiver dùng Chrome cục bộ trên controller với tài khoản không đặc quyền `vink-release-check` có quyền đọc source. Chỉ controller có quyền cập nhật project/runtime trong cửa sổ phát hành.
5. Chọn chính sách backup theo [chế độ phát hành](early-production.md). Với MAINTENANCE, đặt `VINK_VERIFIED_BACKUP` trỏ tới bộ dump đã kiểm trong 24 giờ. Khi đổi schema, dùng `--schema-review /secure/rehearsal.json` với cùng nội dung cho plan/apply/resume. File có `from`, `to` là hai SHA, `action` là `expand` (chạy migrator), `keep` (quay image, giữ schema) hoặc `maintenance`. Mỗi owner liên quan (`vink-app`, `vink-identity`, thêm `vink-notifications` khi hiện diện) có kết quả `old_on_result`, `new_on_result` và `rehearsal` trỏ đến phép kiểm. Với rolling cả hai kết quả phải đạt. Khi review xác nhận expand thuần bổ sung, đặt `changes_existing_data: false` ở cấp cao nhất để dùng backup timer theo SCHEMA. Báo cáo expand cũ vẫn dùng cổng backup trước đây.

## Preflight Pages chỉ đọc

Cloudflare giữ deployment canonical của project Direct Upload `vink-production`, nhánh `main`,
trong account Vink `8339afe44b4e8cd2b633a38a77f1db41`. Người vận hành được cấp quyền nạp
`VINK_PAGES_API_TOKEN` từ project Secret Manager `vink-d0846` bằng
[hook credential hiện có](production-handoff.md#kiểm-pages-trước-mỗi-release). Chạy trên host
đã có quyền đọc credential. Sau khi nạp `CLOUDFLARE_API_TOKEN` cho tiến trình, chạy từ checkout Vink:

```sh
python3 -B infra/cloudflare/production/release.py preflight-pages \
  --account "$CLOUDFLARE_ACCOUNT_ID"
```

Thêm `--previous-edge "$OLD_EDGE"` khi đã có canonical ID cần đối chiếu. Lệnh chỉ làm HTTPS
GET, kiểm account, project và deployment đang phục vụ. Nó không cần receipt image, journal,
Podman hay Wrangler. Ghi project, deployment ID và kết quả đọc. `plan` tạo archive cục bộ và
`--preview-only` ghi Pages Preview, nên dùng đúng lệnh trên khi chỉ cần đọc.

Trước khi cutover, chủ credential đối chiếu bản ghi cấp quyền **Pages Edit** cho đúng account
và số phiên bản Secret Manager đã nạp. GET thành công xác nhận quyền đọc. OAuth Wrangler
cá nhân có thể dùng để đối chiếu chỉ đọc trên chính máy có phiên đã cấp. Release dùng token
dịch vụ do người có quyền cấp. Khi xoay token, chủ credential ghi phạm vi và hạn dùng ở kho
vận hành, thêm phiên bản mới, kiểm trạng thái phiên bản và chạy lại GET. Thu hồi phiên bản cũ
sau khi đã đối chiếu phiên bản thay thế và lượt đang chạy. Giữ giá trị token ngoài argv, log,
receipt và Git. Thiếu secret, quyền Secret Manager, xác nhận Pages Edit hoặc GET thất bại đều
chặn cutover.

## Từ build đến receipt

Chạy [Publish OCI images manually](../../.github/workflows/publish-images.yml) từ `develop` tại revision đã duyệt với platform VPS. Workflow build từ git archive sạch, qualify image cùng PostgreSQL scratch; `publish=true` push bốn digest rồi in JSON. Lưu nguyên JSON làm `release.json`. `publish=false` chỉ qualify. Với `website=false` (mặc định), workflow kết thúc ở GHCR. Để thực hiện toàn luồng từ SHA, dispatch với `publish=true, website=true`, previous_origin, previous_edge và reader UUID đã quan sát. Job website dùng GitHub Environment `vink-production`, khóa concurrency, host key pin và receipt từ chính job publish. SSH forced command nhận JSON hữu hạn qua stdin rồi gọi plan → apply; không tự chạy khi merge.

Chuẩn bị receiver một lần. Khi chưa có tree, receiver clone riêng develop từ URL Vink cố định, kiểm HEAD đúng SHA đã qualify rồi cài Wrangler từ lock và rename vào releases. Nếu develop đã chạy trước, dừng và qualify lại. Các tree đã giữ dùng cho rollback. Host cần GitHub read nếu repo private. Cài [receive.py](../cloudflare/production/receive.py) và artifacts.py cùng thư mục root-owned. User SSH riêng `vink-release` có key với `restrict,command="sudo -n /usr/local/sbin/vink-release-receive"`; sudoers chỉ cho wrapper cố định không có argv. Wrapper root-owned tải env từ file mode 0600 ngoài repo và exec Python receiver ở đường dẫn tuyệt đối. Chỉ root được ghi tree, phụ thuộc và schema-reviews. Environment cần var `VINK_RELEASE_SSH_HOST` và secrets `VINK_RELEASE_KNOWN_HOSTS`, `VINK_RELEASE_SSH_KEY`; token Pages, GHCR read và secret origin nằm trên host/binding. Nếu khác migration, đặt báo cáo đã duyệt trong `/opt/vink-prod/schema-reviews/<old>-<new>.json`. Cấu hình protection của Environment theo quyền vận hành. Mất SSH không dispatch lại; đọc journal và dùng resume ở controller.

Trong checkout candidate trên controller, hoàn tất [preflight Pages](#preflight-pages-chỉ-đọc). Nạp `VINK_VERIFIED_BACKUP` khi đường đã chọn yêu cầu backup bắt buộc và `VINK_RELEASE_CHROME` khi dùng browser cục bộ. `OLD_SHA` là revision của current tree và các container ứng dụng, `OLD_EDGE` là ID deployment canonical quan sát ở Pages (`none` nếu project mới), `READER` là UUID của một tác phẩm công khai thật.

```sh
r=infra/cloudflare/production/release.py
set -- /secure/release.json --account "$CLOUDFLARE_ACCOUNT_ID" \
  --previous-origin "$OLD_SHA" --previous-edge "$OLD_EDGE" --reader "$READER"
python3 "$r" plan "$@"
python3 "$r" apply "$@"
python3 "$r" status "$@"
```

`plan` kiểm API read-only, predecessor, backup/schema, platform, repo và revision label của từng digest. Nó pull image, tạo container export chưa start, lấy riêng `/opt/vink/site/pkg`, lưu archive cục bộ và tính SHA-256/MIME/byte của từng file. Mọi tệp phải thuộc inventory public của build; sai target, symlink, thiếu artifact, khác bytes cùng SHA hay vượt trần đều dừng. Nó không publish hoặc thay runtime. Tách credential khỏi bước build.

`apply` giữ host lock qua toàn bộ đợt đổi. Stage nhánh `r-` cộng 26 ký tự đầu Git SHA. API Pages phải trả
đúng SHA đầy đủ, marker, deployment ID, URL bất biến và alias dự kiến. Kiểm HTTP 200, MIME, revision
đầy đủ và SHA-256 của từng asset ở URL bất biến lẫn alias. HTML/API trả 404 trên preview theo thiết kế.
Nếu có predecessor, kiểm marker đường phục vụ trên asset của chính deployment đó, rồi kiểm từng asset
candidate tại apex qua Worker đang phục vụ. Chỉ sau đó mới publish bundle giữ cả hai bộ asset lên
`main`. Đọc lại deployment ID, commit và marker, kiểm lại URL deployment, alias và apex trước khi thay
image hoặc drain App, Worker, Identity. Kiểm lại alias và apex trước khi tiếp tục một lượt bảo trì
đang dừng trước mở ghi. Từng thay thế file/link là riêng lẻ; nhật ký ghi pha trước mutation. HTTP smoke kiểm HTML có SHA của release, ETag/304, canonical/index và lỗi; Chrome khách đọc trang chủ, Reader, Bàn viết, Tài khoản và reload/navigation. Receipt ghi riêng origin revision sau khi đối chiếu ID container/image, ba digest, asset digest, worker digest và Pages deployment ID.

HTML/JS/CSS/WASM và lazy imports giữ namespace `/_v/<sha>/pkg/`. Cả A và B tồn tại khi activate B hoặc khi quay lại A. Nếu request đến PoP còn Worker tiền nhiệm đã hỗ trợ alias ngắn, nó lấy asset ở alias
`r-<26 ký tự>` và yêu cầu `X-Vink-Asset-Revision` khớp SHA đầy đủ. Fallback chỉ chuyển request asset,
không gửi cookie hay Authorization. Kiểm `X-Vink-Asset-Route: fallback/r26` để phân biệt lần đọc qua
alias với `inventory/r26` khi Worker có sẵn asset. Alias `/pkg/` tương thích cũ trỏ bộ asset bootstrap với revalidation. Khi lần đầu thay HTML **chưa có namespace**, kiểm tab của release cũ và chờ cửa sổ chuyển đổi trước khi tháo origin cũ. Giữ archive và alias còn caller; khi gần giới hạn file/worker, dừng, đo và duyệt chính sách retention trước release tiếp. [Preview aliases](https://developers.cloudflare.com/pages/configuration/preview-deployments/).

Asset `/_v/<sha>/pkg/` trả `public, max-age=31536000, immutable`. Với loại nén được (JS, CSS,
WASM, SVG, manifest/JSON và text), Worker bỏ `no-transform` và thêm `Vary: Accept-Encoding` để zone
nén Brotli hoặc gzip theo `Accept-Encoding` của trình duyệt. Worker không tự nén và không chuyển
header của client sang Pages, nên một byte inventory phục vụ mọi biến thể; byte sau giải nén vẫn có
SHA-256 bằng ETag. Khi nén, Cloudflare đổi ETag thành `W/"<sha256>"`. Worker so `If-None-Match`
theo phép so yếu nên vẫn trả 304. Font và ảnh đã nén sẵn giữ `no-transform` để byte không đổi.
Đo ngày 24/11/2026 trên live `e9872556`, cùng nhánh Worker: `no-transform` là thứ duy nhất chặn
nén, còn việc không gửi `Accept-Encoding` tới Pages không ảnh hưởng
([#487](https://github.com/loveoverflowcom/vink/issues/487)). Mức nén do zone quyết định
(quan sát tương đương Brotli q4, cửa sổ 128 KiB). `smoke-edge.sh edge --release <sha>` kiểm ba biến
thể `identity`, `gzip`, `br` của `vink.js`, `vink.css` và `vink_bg.wasm`: `Content-Encoding`,
`Cache-Control`, `Vary`, ETag bằng SHA-256 của byte giải nén và 304 với ETag vừa nhận. Font phải giữ
`no-transform` và không có `Content-Encoding`. Đổi cấu hình nén hoặc ETag của zone thì chạy lại
lệnh này. Muốn quay lại hành vi cũ, phát hành lại tree trước theo [rollback](#cutover-và-khôi-phục).
Bản cache cũ ở trình duyệt vẫn dùng được vì URL và byte giải nén không đổi.

### Asset theo nội dung và tiền nén ([#491](https://github.com/loveoverflowcom/vink/issues/491))

Ba nhóm tĩnh `brand`, `empty` và `fonts` nằm ở `/_h/<digest nhóm>/<nhóm>/<file>`. Digest là
SHA-256 của các dòng `<sha256>  <tên>` đã sắp theo tên, tính trên đúng các file được đóng gói.
Build có namespace release (`build spa`, image OCI) nhúng digest vào SSR, bundle hydrate, `vink.css`
và `index.html`. Nhóm nào không đổi giữa hai bản thì giữ URL, nên trình duyệt dùng lại cache sau phát
hành. Các file trong cùng nhóm dùng chung thư mục, nên icon tương đối trong Web manifest và đổi
manifest theo theme vẫn đúng. JS, CSS, WASM và lazy import vẫn ở `/_v/<sha>/pkg/`. Packager dựng
`/_h/` từ inventory SHA-256 của từng release, không cần thêm trường vào receipt. Hai release có cùng
digest dùng chung một file, và packager dừng nếu cùng một path có byte khác nhau. Packager cũng dừng
khi `index.html` hoặc `vink.css` của một release trỏ tới `/_h/` chưa có trong inventory. Worker chỉ
phục vụ path `/_h/` có trong inventory, với `public, max-age=31536000, immutable`, MIME,
`X-Vink-Asset-Revision` bằng digest nhóm và ETag bằng SHA-256. Font, PNG và WebP giữ `no-transform`.
Path `/_h/` lạ trả 404 và không đi qua fallback `r26`.

Packager tạo bản Brotli q11, cửa sổ 16 MiB, bằng Node cho mọi asset nén được từ 1 KiB trở lên. File
lưu một lần theo nội dung ở `/_z/<sha256 bản gốc>.br`. Node chỉ ghi bản nén khi giải nén lại cho đúng
SHA-256 bản gốc và bản nén nhỏ hơn. Packager kiểm lại số byte và SHA-256 của file rồi ghi
`br: {bytes, sha256}` vào inventory. Client gửi `Accept-Encoding` có `br` (q khác 0) nhận đúng file
này với `Content-Encoding: br`, `ETag: W/"<sha256 bản gốc>"`, `Vary: Accept-Encoding` và thêm
`no-transform` để zone không nén lại. Worker trả body với `encodeBody: "manual"`. Client không nhận
`br` nhận byte gốc, và zone vẫn nén gzip như #487. `/_z/` không phục vụ trực tiếp. Pages tính mỗi path
`/_h/` và `/_z/` là một file. Packager đếm cả hai loại khi kiểm trần 20.000 file.

`release.py` kiểm `/_h/` của candidate trên URL deployment, alias preview, canonical và apex sau khi
promote. Với mỗi asset nén được từ 1 KiB, controller còn gửi `Accept-Encoding: br`, giải nén câu trả
lời bằng Node và đối chiếu SHA-256 với inventory, nên lỗi biến thể `br` dừng phát hành trước promote.
Trước promote, Worker tiền nhiệm chưa biết các path và biến thể này, nên controller chỉ kiểm `/_v/`
identity qua apex. `smoke-edge.sh edge --release <sha>` đọc font `/_h/` từ HTML trang chủ và `vink.css` của
release rồi kiểm MIME, `Cache-Control`, digest, ETag và việc giữ nguyên byte. Shared cache
(`CF-Cache-Status` HIT/MISS) được chấp nhận cho `/_v/<sha>/pkg/` và `/_h/`. Với `vink.js`, `vink.css` và `vink_bg.wasm`,
biến thể `br` phải có `no-transform`.

Đo ngày 29/11/2026 trong lab: hai SPA release thật A→B, dựng từ develop `14859513` (trước) và từ nhánh #491 (sau).
Phép đo dùng cách `after_release` của #487: Worker và Pages bundle thật chạy trong workerd, zone stand-in
Brotli q4 cửa sổ 128 KiB, Chrome 158, 10 Mbps/60 ms, n=5, trung vị. "Sẵn sàng" là lúc shell CSR đã
mount. Lab loopback chưa phải Cloudflare thật.

| Lần tải | Byte qua mạng trước → sau | Asset tải lại | Sẵn sàng desktop CPU 1× (ms) | Sẵn sàng mobile CPU 4× (ms) |
| --- | ---: | ---: | ---: | ---: |
| Lần đầu sau phát hành | 2.222.566 → 1.379.446 | 15 → 7 | 1.940 → 1.636 | 2.225 → 1.899 |
| Cold | 2.222.566 → 1.758.056 | 15 → 15 | 1.954 → 1.673 | 2.236 → 1.939 |
| Reload, mở lại tab/trình duyệt | khoảng 1,7 KB, 100% từ cache | 0 → 0 | không đổi | không đổi |

WASM 6.931.421 byte: zone khoảng 1.776.947 byte, q11 1.326.479 byte. Sau phát hành chỉ còn tải lại
`vink.js`, `vink.css`, `vink_bg.wasm` và bốn snippet JS. Bốn font (khoảng 372 KB), manifest và SVG
brand vẫn lấy từ cache.

Giới hạn đã biết:

- Nếu một PoP còn chạy Worker cũ trong lúc Pages lan truyền, HTML mới có thể trỏ tới digest `/_h/`
  mà Worker đó chưa có. Request khi đó trả 404. Font chuyển sang font dự phòng, ảnh empty-state không
  hiện. Lỗi chỉ xảy ra khi nhóm tĩnh vừa đổi. Từ lần phát hành thứ hai trở đi, các digest không đổi
  vẫn được phục vụ.
- Khi rollback lần đầu về một tree **trước #491**, packager cũ không dựng `/_h/`. Tab đang mở của bản
  #491 mất font và ảnh tĩnh cho tới khi tải lại; JS, CSS và WASM vẫn ở `/_v/`. Với SPA (#504),
  packager hiện hành đóng gói rollback, nên không gặp giới hạn này.
- Bước stage nén Brotli q11 cho mọi release giữ lại. Với hai release SPA (WASM khoảng 6,9 MB mỗi bản),
  stage mất khoảng 19 giây trên máy kiểm, so với dưới 1 giây trước đây.
- Miniflare/workerd ở loopback giải nén và nén lại phản hồi theo `Accept-Encoding` của client, rồi báo
  bằng `mf-content-encoding`. Vì vậy `local-edge.mjs` trả byte gốc cho trình duyệt. Chỉ edge thật
  mới kiểm được việc truyền nguyên byte `/_z/`, bằng `smoke-edge.sh` sau khi deploy.

SSR/API dùng fetch bypass cache. Phản hồi riêng tư, có session hoặc có Set-Cookie dùng
`no-store`. Chỉ các route READ-01 có `private, no-cache` từ App mới giữ revalidation.
Worker thêm `no-transform` vào các phản hồi này để Pages giữ strong ETag khi trình duyệt
chấp nhận gzip hoặc Brotli. Smoke so body, ETag và 304 qua `identity`, `gzip` và `br`, rồi kiểm
`no-store` với request có cookie thử. Giữ rule nén của zone theo cấu hình API. Range chưa
được bật ở asset adapter. GET trả toàn bộ file và HEAD không có body. Bypass cache cho SSR/API,
không áp Cache Everything, Always Online hoặc HTML fallback. Kiểm cookie, 304, TTL và header
tại domain thật. Chrome/workerd ở loopback chỉ kiểm hợp đồng cục bộ.

Khi origin trả `404` cho `/robots.txt`, Cloudflare Free có thể trả `200` với thông báo Content Signals chỉ chứa dòng chú thích. Smoke qua edge chấp nhận thông báo này nếu không có chỉ dẫn crawler. [Content Signals Policy](https://developers.cloudflare.com/bots/additional-configurations/managed-robots-txt/#content-signals-policy).

Rule ở zone giữ redirect `308` cho HTTP apex, giữ đường dẫn và query. Phản hồi HTTPS apex giữ HSTS `max-age=31536000`, `X-Content-Type-Options: nosniff` và `Referrer-Policy: strict-origin-when-cross-origin` như cấu hình Caddy trực tiếp trước cutover.

## Thử token bot qua edge

Chỉ dùng host qualification được phép, trỏ tới DB thử, một bot tổng hợp và cổng mở riêng ở cụm thử.
Không đưa token vào URL, argv, trình duyệt, trace hoặc access log. Xác nhận cả hai đầu không ghi
Authorization, Cookie và body. Bắt đầu với [App](../../docs/domains/accounts/bot-operations.md#cấp-và-xoay-token),
sau đó lặp cùng phép thử qua từng chặng. Dừng nếu gặp redirect, challenge hoặc cache hit.

```bash
# Bash trong terminal riêng. BASE là origin đã xác minh, không có dấu / cuối.
set +x
set -o pipefail
probe_account() {
  printf 'Authorization: Bearer %s\n' "$1" |
    curl -q -sS --max-time 10 -H @- -o /dev/null \
      -w '%{http_code} %header{cache-control} %header{cf-cache-status} %header{cf-ray}\n' \
      "$BASE/api/v1/auth/session/account"
}
unset trial
read -r -s -p 'Nhập token thử ' trial || exit 1
probe_account "$trial"
probe_account "${trial}x"
probe_account "$trial"
unset trial
```

Dùng curl hỗ trợ `%header`, Bash builtin `printf` và biến shell không export. Thử đúng → sai → đúng,
đối chiếu `token_id` trong log xác minh của Identity với sổ. Ghi UTC, chặng, status, cache và Ray ID.
Thu hồi ID thử rồi kiểm `401`. Không xuất nguyên header hoặc body. Kiểm POST bằng chương trình thử
tạo nháp chữ tổng hợp, `201`, không cookie, không Origin. So với `403` khi gửi Origin lạ.

| Chặng và lệnh | Điều kiện đạt | Phạm vi #1296 |
| --- | --- | --- |
| App, `BASE` là HTTP loopback. Sau đó `node --test infra/cloudflare/production/worker.test.mjs` | App `200/401`, cả hai `no-store`. [Worker](../cloudflare/production/worker.mjs) chuyển Authorization nguyên vẹn tới origin giả và không cache, kể cả lỗi | Đã thử cục bộ với origin giả và Miniflare → App → Identity trên loopback. Kết quả theo SHA trong PR |
| Bản sao [Caddy trực tiếp](vink-prod.caddy) ở mạng thử, cùng lệnh với `BASE` HTTPS riêng | Giữ Authorization và status như App. So log ID ở Identity, không theo redirect | `NOT_RUN`, chưa có vhost qualification |
| Pages Worker → [Caddy origin](origin-prod.caddy.example) → App, cùng lệnh với `BASE` HTTPS của zone thử | `200/401`, `no-store`, không `HIT` hoặc trả nhầm phiên. Chỉ Worker thêm khóa và header hop. `curl -q -sS -o /dev/null -w '%{http_code}' "$ORIGIN/api/v1/auth/session/account"` trực tiếp không có khóa phải `403` | `NOT_RUN`, chưa được giao quyền zone |
| WAF và chống bot, lặp phép GET/POST qua Pages bằng client máy không có trình duyệt | Kiểm Security Events theo Ray ID, luật, action và thời điểm. Không có trang HTML, challenge, chặn nhầm hoặc đổi mã. Nếu có, ghi luật để chủ zone xem xét rồi thử lại, không tắt bảo vệ hay thêm bypass | `NOT_RUN`, chưa được giao quyền Cloudflare |

Không dùng kết quả local để mở cổng production. Xem [điều kiện phát hành](README.md#nâng-cấp-và-quay-lui-bot).

## Chuyển Worker cũ sang alias ngắn

Worker đã phát hành dùng hostname `r-<40 ký tự>.vink-production.pages.dev`. Stage lại cùng nhánh vẫn
tạo alias rút ngắn. Đọc `aliases` từ API Pages và kiểm byte của URL thực tế, kể cả khi URL deployment
bất biến đã đạt. [Tài liệu preview Pages](https://developers.cloudflare.com/pages/configuration/preview-deployments/#preview-aliases) ·
[Trường aliases của API Pages](https://developers.cloudflare.com/api/resources/pages/subresources/projects/subresources/deployments/methods/get/).

Nếu Worker đang phục vụ còn gọi alias dài, cần một lần phát hành **chỉ đổi Pages** được duyệt trong
lúc origin cũ tiếp tục phục vụ. Bundle cầu nối giữ toàn bộ archive còn caller, alias `/pkg/`, SSR/API
proxy và cache policy hiện hành. Để thử đường fallback thật, stage một SHA ứng dụng mới chưa có trong
inventory của cầu nối. Trước bảo trì, đối chiếu deployment ID/marker và thử qua apex từ nhiều PoP thực,
ghi `CF-Ray`, SHA đầy đủ, marker `fallback/r26`, MIME và hash ở các asset tải muộn, WASM và CSS.
Giữ một tab từ bản cũ để kiểm lazy-load sau khi chuyển Pages. Các mẫu PoP không xác nhận toàn bộ mạng.
Dừng nếu còn PoP chạy Worker cũ hoặc chưa xác nhận được chuyển đổi theo quy trình của nhà cung cấp.

Với `origin_rolled_back`, đọc `status` bằng controller và input gốc. So VPS, ledger, marker và canonical
Pages ID với journal. `resume` của lượt rollback giữ nguyên kết quả rollback. Khi deployment cũ thiếu
asset đã công bố, dùng lệnh riêng `bridge <qualified.json>` từ checkout cầu nối sạch. Truyền
`--account`, `--previous-origin` là SHA origin đã khôi phục, `--previous-edge` là Pages ID của lần
rollback và `--schema-review` là báo cáo gốc. Lệnh xác minh origin và ledger cũ, giữ A+B,
publish Pages với commit metadata của origin đang phục vụ, rồi kiểm asset và HTTP. Receipt
`edge_bridge_verified` ghi ID mới và hash của journal rollback được lưu nguyên byte vào `incidents/`.
Lệnh chỉ tác động Pages và receipt. Nếu mất ACK thì đọc lại đúng marker trước khi tiếp tục với cùng
input. Không tự upload lại khi chưa rõ kết quả. SHA ứng dụng mới phải khác SHA đã rollback để bảo
toàn journal và hai DB giữ lại gắn với SHA cũ.

Với lần bảo trì kế tiếp dùng `apply --maintenance --preview-only` để stage mà chưa promote. Nếu mất
ACK khi stage thì dùng `resume --maintenance --preview-only`. Thu kết quả GET của một asset đã có
trong manifest tại apex từ ít nhất hai hậu tố `CF-Ray` khác nhau. Receipt JSON gồm `predecessor`,
`preview_deployment`, `revision`, `measured_at` (Unix giây), `asset` và `observations`. Mỗi quan sát
gồm `cf_ray`, `status`, `route`, `sha256`, `mime`, `revision`; chỉ nhận HTTP 200 từ
`fallback/r26`, hash của body và revision khớp. Truyền `--fallback-proof` vào `resume` trong 15 phút.
Receipt không thay bước controller tự tải đủ asset từ alias và apex. Khi catalog thật rỗng,
`--empty-catalog` giữ smoke Chrome khách cho /, /ban-viet và /toi, ghi Reader tác phẩm công khai
`NOT_RUN`. Controller dùng chính tài khoản smoke để kiểm browser trước stage.

## Browser trên máy kiểm riêng

Sau khi người vận hành chuẩn bị endpoint SSH cho máy kiểm, truyền cùng
`--browser-host <ssh-alias>` vào `plan`, `apply --preview-only` và `resume`.
Đường thủ công dùng Chrome trên Mac mini cho rolling cùng schema và maintenance tường minh.
VPS giữ controller, khóa, journal, kiểm digest origin và đối chiếu Cloudflare. Mac kiểm
guest apex của revision origin đang phục vụ trước stage và ngay trước khi promote Pages.
Sau khi promote, controller kiểm lại Chrome có mở DevTools và render được trang cục bộ trước
khi đổi origin. Trước khi mở ghi trong maintenance cũng dùng phép kiểm cục bộ này khi origin
còn đóng. Lần bootstrap chưa có canonical chỉ kiểm khả năng launch trước cutover.

Guest smoke dùng profile tạm, chỉ cho GET/HEAD tới apex. Nó kiểm SSR, hydration, JS, WASM,
CSS theo SHA đã quan sát và Reader khi có tác phẩm công khai. Sau khi origin mới và HTTP đạt,
Mac chạy lại smoke trên revision mới. Preview chỉ phục vụ asset, nên bước xác minh Preview
đọc byte công khai từ deployment và alias.

Trên controller, đặt `VINK_RELEASE_BROWSER_SSH_CONFIG` và
`VINK_RELEASE_BROWSER_KNOWN_HOSTS` trỏ đến hai file root-owned ngoài repo, dưới các
thư mục chỉ root được ghi. Cấu hình alias, endpoint SSH, user riêng, identity riêng
và host key pin đã kiểm độc lập. Controller kết nối trực tiếp đến endpoint trong
config, hoặc đến đầu loopback của tunnel do operator quản lý. Cấu hình SSH và host
key pin phải giữ nguyên trong suốt lượt. File cấu hình có một `Host` đúng alias,
`HostName`, `User` và `IdentityFile` tuyệt đối, có thể thêm `Port` và `HostKeyAlias`.
Mỗi dòng chứa một chỉ thị và một giá trị. Controller chỉ gửi request kiểm tra đã
đóng schema qua stdin. Credential Pages/GHCR và config origin ở controller.

Trên máy kiểm, dùng tài khoản không đặc quyền, checkout sạch đúng SHA do người vận
hành quản lý và không ghi được bằng tài khoản smoke, Chrome và Node tuyệt đối.
Trong `authorized_keys`, dùng `restrict,command="…"` cho key với lệnh dưới đây
và các path tuyệt đối cố định do người vận hành chọn. Dùng trực tiếp script từ revision đã duyệt. Tài khoản này chỉ
cần truy cập public HTTPS, không cần secret hoặc quyền deploy. Chuẩn bị endpoint
và quyền mạng qua quy trình vận hành trước khi chọn chế độ SSH.
Trên macOS, runner dùng profile tạm và keychain thử trong bộ nhớ để chạy tự động.

```sh
python3 -I -B /secure/browser_runner.py \
  --repo /secure/qualified-checkout --chrome /secure/chrome --node /secure/node
```

Controller từ chối reply sai nonce, revision checkout, revision đang phục vụ, preview,
deployment hoặc Reader. Chuẩn bị cùng phiên bản controller và runner cho dạng request mới.
Nếu runner mất kết nối trước promote, bản cũ tiếp tục phục vụ. Nếu runner chưa
xác nhận sau khi origin/HTTP đạt, journal giữ `http_verified`. Đọc `status` rồi dùng
`resume` với cùng runner và input để kiểm tiếp. Controller kiểm lại Pages và origin
sau smoke, sau đó lưu digest reply trong receipt. Nếu mất ACK từ Pages hoặc VPS, giữ nguyên
journal và đối chiếu provider/origin trước khi gửi lại lệnh.

Trong maintenance, truyền cùng `--browser-host` và bộ input cho `open` và `rollback-origin`.
Controller kiểm lại runner ngay trước khi ghi `origin_opening`. Nếu runner mất kết nối tại
`origin_prepared`, origin vẫn đóng và `rollback-origin` vẫn dùng được với cấu hình SSH đã ghim.
Sau `origin_opening`, phục hồi theo chiều tiến. Guest browser kiểm ứng viên qua apex thật sau
`open` và HTTP smoke. Probe riêng khi origin đóng, schema review, backup/restore và bằng chứng
fallback hai PoP vẫn áp dụng. Preview Pages chỉ phục vụ asset.

## Rolling chỉ dùng HTTP smoke

Người vận hành trực tiếp có thể chọn `--http-only 'lý do đã duyệt'` cho một lượt rolling
khi đã có Pages predecessor. Nếu migration thay đổi, truyền thêm schema review rolling đã kiểm. Truyền cùng lý do và bộ
input cho `plan`, `apply --preview-only` và `resume`. Dùng `--reader` với tác phẩm công khai hoặc
`--empty-catalog` nếu catalog thật rỗng. Giữ quy trình `--resume-with-reader` nếu catalog có tác
phẩm trong lúc chờ. Ghi lý do vận hành ngắn, không chứa bí mật.

Controller áp dụng chính sách backup theo chế độ, kiểm image/digest, asset ở preview, alias, apex, origin và HTTP smoke
của release. Với Reader đã chọn, controller kiểm API công khai trả đúng tác phẩm `published`.
Chỉ khi các kiểm tra đạt, receipt mới có pha `http_only_verified` và trường `browser_coverage`
ghi `NOT_RUN` kèm lý do. Coverage này không xác nhận hydration hoặc thao tác trình duyệt.
Nếu kiểm tra lỗi hoặc mất ACK, dùng `status` và `resume` với mode đã ghi. Quy trình rolling giữ
asset của cả hai bản khi rollback. Trước promote, giữ bản sao receipt image của predecessor và
các archive đã đối chiếu. Receiver SSH tự động, Pages chưa có predecessor và bảo trì dùng đường browser hiện hành.

### Quay lại predecessor của lượt HTTP-only

Chạy controller từ checkout sạch của bản đang cần quay lại, kể cả khi predecessor chưa có
`--http-only`. Dùng `--rollback-predecessor` cùng một `--http-only 'lý do đã duyệt'` cho `plan`,
`apply --preview-only` và `resume`. File release là receipt image của predecessor cần khôi phục;
`--previous-origin` và `--previous-edge` là SHA và Pages ID của lượt đang cần đảo chiều. Chọn
Reader công khai hoặc catalog rỗng như khi phát hành. Controller chỉ nhận predecessor ghi trong
receipt hoặc journal của lượt HTTP-only cùng schema, rồi kiểm SHA/digest, điều kiện backup, schema và cả hai bộ asset.

Lượt còn journal phải đã đi tới bước đổi origin. Nếu origin chưa đổi đủ ba container, `plan`
dừng để đối soát. Khi bắt đầu rollback từ journal đó, controller lưu nguyên bản journal vào
`incidents/` trước khi ghi lượt rollback. Sau khi khôi phục origin cũ, Pages vẫn phục vụ cả hai bộ
asset qua Worker đóng gói từ controller hiện hành. Rollback này khôi phục image ứng dụng và byte
asset, giữ Worker hiện hành để tiếp tục phục vụ các tab đã mở.

## Rolling khi catalog công khai rỗng

Với hai cây migration App và Identity giống hệt predecessor, người vận hành trực tiếp có thể dùng
`--empty-catalog` thay cho `--reader` trong lệnh `plan` ở trên. Sau khi plan đạt, chạy
`apply --preview-only`, kiểm URL preview bất biến và alias, rồi dùng `resume` với cùng input và
`--empty-catalog`. Controller vẫn giữ asset cả hai bản và kiểm đường phục vụ ở apex trước khi
promote Pages và trước khi đổi origin. Đường rolling với browser và catalog rỗng dùng `schema=same`. Với HTTP-only, catalog rỗng cũng dùng được cùng schema review rolling.

Controller xác nhận API catalog trả `works: []` và `next_cursor: null` trước preview, ngay trước
promote và trước khi đổi origin. Nếu catalog không còn rỗng hoặc API không xác nhận được, dừng tại
pha đang ghi. Dùng `status` đối chiếu Pages và origin trước khi quyết định tiếp tục. `resume` giữ
chế độ smoke đã ghi trong journal. Smoke cuối kiểm trang chủ, Bàn viết và Tài khoản trên Chrome
khách, với Reader tác phẩm công khai ghi `NOT_RUN`. Receiver SSH tiếp tục dùng UUID công khai thật.

Nếu xuất hiện tác phẩm công khai giữa các pha, trước tiên dùng `status` đọc lại journal, Pages và
origin. Giữ bộ input của lượt và dùng `resume --empty-catalog --resume-with-reader <UUID>` với UUID
đã quan sát từ catalog thật. Controller chỉ chấp nhận Reader có trạng thái `published` và đúng
`work_id`, ghi UUID vào journal rồi tiếp tục từ pha đã xác nhận. Nếu origin đã đổi, controller
đối chiếu digest và readiness rồi chạy smoke, không chạy lại phép đổi origin. Receipt ghi Reader
`PASS` sau khi API và Chrome cùng đạt. Nếu tác phẩm bị rút, chọn Reader công khai khác cho lần
`resume` sau hoặc bỏ `--resume-with-reader` nếu catalog đã rỗng trở lại.

## Nâng cấp trong cửa sổ bảo trì

Dùng đường local trên controller khi migration sửa dữ liệu hiện có hoặc image cũ không đạt trên ledger mới. Chế độ mặc định vẫn yêu cầu `old_on_result=PASS` và `new_on_result=PASS`. Cửa sổ bảo
trì phải có lệnh `--maintenance`, báo cáo `--schema-review` khớp đúng SHA/digest và người vận
hành trực tiếp. Receiver SSH không tự vào chế độ này. Lên lịch cho phép HTTP động gián đoạn
trong khi origin đóng. Asset hai SHA đã stage sẵn vẫn được phục vụ trên Pages.

1. Trước cửa sổ, cài và đọc lại `ExecStartPre` trong unit Vink từ release đã duyệt. Chốt cấm
   unit khởi động lại trong lúc có `/var/lib/vink-production-release/origin-maintenance.json`.
   Giữ `podman-restart.service` bất hoạt trên host và xác nhận không có job khác khởi động App,
   Worker hay Identity ngoài controller. Kiểm PostgreSQL và volume riêng của Vink, đủ các owner đang có trên volume. Hai cây dưới `/opt/vink-prod/releases/<sha>` cần là checkout Git sạch, có đủ migrations.
   Với cây bootstrap chỉ chứa file vận hành, đối chiếu và chuẩn bị cây cũ ở đúng SHA trong một
   bước riêng trước cửa sổ. Giữ manifest đang dùng và đọc lại container, overlay và readiness.
   Chuẩn bị browser cục bộ hoặc máy kiểm SSH đã ghim, tài khoản smoke và UUID Reader theo quy
   trình trên. Catalog rỗng vẫn chạy được smoke READ-01 qua `/api/v1/works`. Bài Chrome Reader
   có dữ liệu cần tác phẩm công khai thật.
2. Diễn tập với backup đã kiểm checksum trong 24 giờ, đúng cặp digest và schema sở hữu. Báo cáo
   dùng `action: "maintenance"`, `from` và `to` theo SHA, `images: {"from": {...}, "to": {...}}`
   theo đúng map image của hai receipt, và `backup_sha256` là SHA-256 của
   `SHA256SUMS` trong `VINK_VERIFIED_BACKUP`. Mỗi owner cần `new_on_result: "PASS"`,
   `old_on_restored: "PASS"` và `rehearsal` trỏ tới kết quả đọc/ghi và phục hồi. Ghi
   `old_on_result` theo kết quả thực đo được, ít nhất một owner phải là `FAIL` hoặc báo cáo khai `changes_existing_data: true` vì migration tác động dữ liệu hiện có. Controller so
   phiên bản và checksum SHA-384 của ledger trước/sau, rồi so backup với báo cáo.
3. Với mốc Pages thủ công chưa có `active.json`, giữ nguyên receipt đã xác nhận ở kho riêng
   và truyền `--bootstrap-receipt <file>`. Controller so ID canonical, metadata SHA và kiểm
   từng byte ở URL deployment và apex trước khi chấp nhận archive của predecessor. Sau khi
   Pages đã chuyển, resume giữ cùng hash receipt trong journal. Chỉ ghi `active.json` mới
   sau khi các kiểm tra cuối đạt. Đối soát TLS preview, asset retained và marker ở Pages
   theo [quy trình khôi phục](#cutover-và-khôi-phục).
4. Dùng đúng cùng bộ tham số cho `plan` rồi `apply`, thêm `--maintenance` và báo cáo schema.
   Sau khi Pages có asset cả hai bản, controller ghi chốt trước khi dừng App, Worker và
   Identity. Chỉ tiếp tục khi các service đã thoát sạch và DB của các owner hết kết nối. Controller tạo bộ dump
   mới sau drain, kiểm checksum, giữ một bản sao PostgreSQL của từng owner với kết nối bị
   khóa, rồi mới migrate. Candidate chạy probe App trên loopback và Identity trên socket
   riêng với password authority, Worker vẫn dừng. Kiểm ledger và readiness phải đạt trước
   khi journal báo `origin_prepared`. Ở pha này `resume` vẫn giữ origin đóng.
5. Sau khi xem trạng thái và quyết định mở ghi, dùng `open` với cùng bộ tham số. Controller
   ghi `origin_opening` trước khi đổi manifest/image và bắt đầu service công khai. Nếu mất ACK
   từ lúc này, coi ghi có thể đã mở. Dùng `status`, đối chiếu container và ledger rồi
   `resume` theo chiều tiến. Không dùng bản sao trước cửa sổ để thay dữ liệu mới.
6. Trước `origin_opening`, dùng `rollback-origin` để quay về image cũ. Nếu controller đã ghi
   `origin_switch_started` còn origin chưa có journal, lệnh chỉ ghi nhận rollback khi đã xác
   minh môi trường, ledger và readiness của predecessor. Nếu thấy chốt hoặc dấu vết khác
   của bảo trì, lệnh dừng và giữ pha cũ để đối soát. Nếu đã bắt đầu migration, một transaction đổi tên các bản sao về tên canonical, giữ riêng các DB
   đã migrate với kết nối bị khóa. Đối chiếu OID, ledger và readiness private trước khi mở
   lại App cũ. Mất ACK ở đây dùng `resume` để hoàn tất đúng ý định rollback, kiểm lại OID
   trước khi làm thêm. Controller ghi `origin_rolled_back` và giữ journal vì Pages vẫn chứa
   asset của cả hai SHA. Đối soát lại provider/receipt trước khi bắt đầu lượt mới. Giữ cặp
   backup, cả hai DB giữ lại và journal đến khi người vận hành quyết định vòng đời của chúng.

Chốt systemd ngăn khởi động sau reboot trong lúc bảo trì. Backup timer thường không chạy qua
chốt; cặp dump mới nằm trong thư mục maintenance riêng dưới archive controller. Giữ chốt khi
kiểm tra bất kỳ lệnh nào có kết quả chưa rõ. Nếu probe private bị ngắt, xác minh container
`vink-release-probe-<16 ký tự đầu SHA>` là probe của lượt này rồi dừng nó trước khi resume.
Nếu service dừng cưỡng bức, ledger sai hoặc cặp OID không khớp, giữ nguyên journal và điều tra.
Cổng đăng nhập và transport được đối chiếu với cả ba process và unit. Cấu hình đã xác minh ở
mốc hiện tại có nhãn Compose nền trên App/Worker, nhãn overlay trên Identity và unit dùng
overlay Resend. Lệnh mở dùng đúng tập Compose của unit đã đối chiếu.

## Cutover và khôi phục

**Ngoại lệ cho schema bot.** Không dùng tree A để chạy controller cũ qua mốc migration bot.
Khi chưa mở ghi, dùng `rollback-origin` của lượt MAINTENANCE theo [chốt trước khi đổi image](README.md#chặn-quay-lui-trước-khi-đổi-image).
Khi đã có thể ghi, giữ DB và sửa tiến. Receiver SSH phải được cập nhật cùng `artifacts.py` hoặc giữ tắt trước khi nâng.

- Trước đổi delegation, export cả hai zone, đối chiếu từng record kể cả MX, SPF, DKIM (từng selector), DMARC, CAA, TXT xác minh và mọi dịch vụ ngoài Web. Query MX hoặc TXT ở apex không đủ để kết luận không có mail. Hạ TTL có thời gian hiệu lực. Gỡ DS cũ tại registrar, đợi parent và resolver cho thấy DS vắng mặt sau TTL; chỉ đổi NS khi hai zone trả dữ liệu tương đương. Xác minh delegation và TLS; sau khi ổn định mới bật signing mới và thêm DS mới. Nếu quay NS, gỡ DS mới và đợi cache trước khi phục hồi NS rồi signing/DS cũ. Giữ registrar Spaceship. [Quy trình DNS chi tiết](cloudflare-dns-20261119.md).
- Đưa direct origin và versioned HTML vào trạng thái ready. Kiểm preview asset, private origin, bản sao session/DB, Caddy và chứng chỉ. Đính apex/www bằng **Pages custom domains** ở đúng zone/account, xác minh certificate, route và origin. Đổi record theo diff đã duyệt, không để CNAME trỏ tới project chưa claim. Smoke qua HTTPS riêng cho apex/www. Khi bootstrap chưa chuyển DNS thì smoke `edge` sẽ dừng ở `origin_ready`; sau cutover chạy `resume` để hoàn tất. [Pages custom domains](https://developers.cloudflare.com/pages/configuration/custom-domains/).
- Nếu lỗi hoặc mất ACK, chạy `status`, đối chiếu Pages canonical ID/marker, alias và bytes với archive, `readlink -f /opt/vink-prod/current`, image ID/revision từng container, readiness, release.env và backup đã giữ. `resume` với **cùng input** nhận lại kết quả đã thực hiện rồi chạy phần còn lại. Với upload chưa đến provider, deployment khác marker hoặc origin chỉ đổi một phần, controller dừng. Đối chiếu request/deployment tại provider và dữ liệu VPS. Chỉ sau khi chứng minh thao tác chưa thực hiện hoặc đã khôi phục **cả hai** predecessor, lưu nhật ký cũ vào hồ sơ sự cố rồi mở lượt mới. Không tự retry khi kết quả chưa rõ.
- Rollback ứng dụng bằng cùng entry point từ tree A với receipt image A và predecessor B thực tế. Vẫn đóng gói A+B. Không rollback riêng deployment Pages cũ thiếu asset B. Nếu lỗi ở chính edge bootstrap, khôi phục vhost canonical trước đó, validate/reload, kiểm trực tiếp bằng `--resolve`, rồi phục hồi record apex/www theo snapshot mới đọc. Backup và restore khi có writes mới cần đối soát trên database riêng.

## Tương thích đăng nhập khi phát hành và rollback (#824)

Product Web mới gửi `POST /api/v1/auth/login`. Bản App chứa [#824](https://github.com/loveoverflowcom/vink/issues/824)
giữ `POST /api/v1/auth/password/login` cho bundle cũ. Cả hai đường dẫn trỏ thẳng tới cùng handler Product,
dùng chung kiểm Origin, gate xác thực, bộ đếm đăng nhập và cookie phiên. `GET /api/v1/auth/session`
đọc phiên trên cùng origin sau một lần gửi mật khẩu.

### Kiểm kê revision

Quan sát công khai ngày 04/12/2026. HTML apex trả `no-store` và trỏ tới `/_v/2f5cacfc…/pkg/`.
JS và WASM của cả hai bản Web lịch sử bên dưới trả `200`, `X-Vink-Asset-Revision` khớp SHA và
`Cache-Control: public, max-age=31536000, immutable`. SHA-256 của WASM tải về khớp ETag và cả hai
binary chứa URL cũ. `OPTIONS` qua apex trả `405` với `Allow: POST` và `no-store` cho cả hai route.
Revision App đang chạy, digest OCI, deployment ID, lượt gọi URL cũ và danh sách rollback còn chờ
đối chiếu qua receipt và access log của môi trường trước đợt phát hành.

| Web và nguồn | URL đăng nhập Web | App lịch sử có cả hai route (source `a9d6a4f9`, `2f5cacfc`) | App [#823](https://github.com/loveoverflowcom/vink/commit/4ac6c9b3d013b4c2ab487e2e3c14349ec3343dac) chỉ có route mới | App chứa #824 |
| --- | --- | --- | --- | --- |
| [`2f5cacfc6e810828422391cec654ec40e0464130`](https://github.com/loveoverflowcom/vink/blob/2f5cacfc6e810828422391cec654ec40e0464130/apps/vink-web/src/api.rs#L136-L147), HTML apex đang trỏ tới. ETag identity của WASM `cba3855785aae4a9560aa67de419cfae47fa5690cac318e52945c77df5bb90ed` | `/api/v1/auth/password/login` | Tương thích đường dẫn | `404 not_found`, chặn cặp này | Tương thích đường dẫn |
| [`a9d6a4f9fb0a35b1e0e56f843132d4e3fe5dbb20`](https://github.com/loveoverflowcom/vink/blob/a9d6a4f9fb0a35b1e0e56f843132d4e3fe5dbb20/apps/vink-web/src/api.rs#L136-L147), asset bootstrap còn truy cập được. ETag identity của WASM `e00ebff36d29ba60c0e1cc7dd60b674948a9c94e6022d9a4c8103a0c6fe02fa8` | `/api/v1/auth/password/login` | Tương thích đường dẫn | `404 not_found`, chặn cặp này | Tương thích đường dẫn |
| [`4ac6c9b3d013b4c2ab487e2e3c14349ec3343dac`](https://github.com/loveoverflowcom/vink/blob/4ac6c9b3d013b4c2ab487e2e3c14349ec3343dac/packages/web-auth/src/browser.rs#L154-L159), đại diện Web mới theo source, chưa có receipt artifact | `/api/v1/auth/login` | Tương thích đường dẫn | Tương thích đường dẫn | Tương thích đường dẫn |

Ma trận ghi tương thích **đường dẫn** theo source. Asset còn tải được cho biết có khả năng tồn tại
caller cũ, còn tư cách rollback được xác định theo receipt và lần diễn tập tương ứng. Giữ archive,
alias và asset của các revision còn trong cửa sổ hỗ trợ. Cache một năm là thời gian freshness,
tab đã nạp WASM có thể chạy lâu hơn. Với HTML cũ còn dùng `/pkg/`, đọc lại header revalidation và
đối chiếu alias với archive bootstrap.

### Điều kiện chuyển bản và khôi phục

1. Ghi SHA, digest/receipt, đường dẫn login, tình trạng hỗ trợ và ngày giữ đến của Web/API đích,
   bản đang phục vụ, predecessor được phép quay lại và các bundle cũ còn có thể hoạt động. Dùng
   `release.py plan` với đường ghép image hoặc inventory và packager của [đường SPA](../../docs/engineering/edge-frontend-implementation.md#đóng-gói-phát-hành-và-rollback-fe).
   Dừng promote nếu thiếu receipt của cặp sẽ phục vụ hoặc một tổ hợp chuyển tiếp, cache hay rollback
   chưa xác minh được. Với lượt đổi API trước, kiểm API đích phục vụ cả hai URL trước khi đổi HTML.
   Với controller đưa asset lên trước, giữ HTML của origin cũ cho tới khi đủ asset hai bản và xác nhận
   App đích hiểu URL của HTML cũ lẫn HTML mới.
2. Diễn tập trên App/Identity và PostgreSQL scratch. `cargo xtask verify api live --scenario staff-session`
   kiểm hai URL qua HTTP, đọc lại phiên và đếm đúng một bản ghi phiên Product mỗi POST. Với các artifact
   đã chốt, đóng gói hai chiều bằng `artifacts.py` và `--retain` như runbook SPA. Dùng host loopback
   cùng origin với API cho từng pha forward và rollback. Giữ cùng địa chỉ browser khi đổi bản phục vụ.
   Thử tab mới cache lạnh, tab mới với cache đã làm ấm, tab cũ đã mở trước khi chuyển và cả hai thế hệ
   tab sau rollback. Ở mỗi ca, ghi SHA của HTML, JS/WASM, header cache và kết quả đăng nhập bằng tài
   khoản scratch. Kiểm một `POST` tới URL bundle dùng, một lần tạo phiên, `GET /api/v1/auth/session`
   trả cùng principal và cookie chỉ thuộc origin đang thử. Một lần đọc phiên lúc tải trang có thể
   diễn ra trước khi gửi mật khẩu. Lưu số đếm và trạng thái, bỏ dữ liệu đăng nhập và cookie khỏi trace.
3. Nếu cặp không tương thích, giữ hoặc phục hồi bản App phục vụ cả hai URL với schema đã xác minh.
   Chọn lại cặp Web/API đã diễn tập trước khi mở phục vụ. Khi rollback Web độc lập, dùng artifact A+B
   để tab B còn tải được import, rồi đọc lại deployment ID, SHA/digest App, HTML `no-store`, revision
   và ETag của asset hai bản. Lặp kiểm cache lạnh, cache ấm và tab cũ ở scratch cho đúng cặp rollback.
4. Chỉ gỡ alias sau khi Web hiện hành và mọi artifact được phép rollback đã chuyển sang URL mới,
   không còn HTML phục vụ bundle cũ, cửa sổ cache đã hết tính từ lần cuối có thể nhận bundle cũ và
   telemetry method/path xác nhận hết caller cũ trong cửa sổ quan sát ghi ở receipt. Tính cả tab đã
   mở lâu khi đánh giá các lượt gọi còn lại. Giữ alias nếu thiếu nguồn xác nhận và chốt mốc gỡ trong
   lượt phát hành kế tiếp sau khi đủ bằng chứng.

## Ngừng public test sau qualification

1. Lập bảng JSON riêng với `public_origin`, `production_receipt` và `resources`. Mỗi dòng gồm `kind, id, owner, callers, action, evidence`. Danh sách loại bắt buộc thuộc [retirement.py](../cloudflare/production/retirement.py). Inventory cả deployment hash, preview alias và `pages.dev`, DNS record kể cả origin-test, Caddy vhost, systemd/container/network, volume/DB/backup, GCS bucket, config-reader, credentials, CI, build và Auth qualification. Với tài nguyên đã vắng, lưu readback và dùng `gone`. Đối chiếu access log/caller trong cửa sổ vận hành; xóa dependency từng caller trước khi ghi danh sách rỗng.
2. Sau receipt production đạt và xác nhận cutover, deploy [Worker retirement](../cloudflare/production/test-retired.mjs) dưới tên `_worker.js` trong thư mục Pages trống dành riêng cho project test cũ để trả **410 Gone cho mọi method** ở test host, không forward body hoặc redirect path sang dữ liệu production. Chặn truy cập công khai project test (cả hostname provider, preview và deployment bất biến có app cũ) bằng Access hoặc vô hiệu endpoint theo inventory. Một deployment 410 mới không tự khóa các URL deployment trước. Kiểm GET/HEAD và một POST rỗng vô hại tới host đã nghỉ; URL provider phải trả 410/403/404 hoặc Access challenge, không còn SSR/API của test.
3. Gỡ record DNS test trong khi Pages vẫn giữ claim, đợi TTL/resolver hết CNAME, sau đó detach custom domain/routes. Với origin-test, kiểm hết caller, chặn vhost và kiểm truy cập trực tiếp rồi tháo DNS/vhost. Kiểm không còn direct App qua IP/Host. Retire chỉ systemd/service/network và quyền đọc config dành riêng cho test sau khi xác định owner. Dùng stop/disable; giữ volume, database, backup và bucket. Tách quyền token nếu dùng chung, giữ Containerfile và test Compose để chạy scratch. Qualification #358 dùng host riêng tư và proxy/sink cô lập; test gửi mail thật thuộc chủ dự án.
4. Chạy `python3 infra/cloudflare/production/retirement.py /secure/test-retirement.json`, lưu kết quả cùng readback HTTP, DNS, Pages và xác nhận các dịch vụ còn lại. Validator kiểm inventory khai báo; chỉ quan sát live mới nghiệm thu AC-10. Nếu phải phục hồi, giữ dữ liệu tách riêng, phục hồi service/vhost từ cấu hình cũ vào private network, kiểm lại quyền và backup, claim project/domain trước khi khôi phục DNS đã snapshot. Mọi bước cutover, retirement và phục hồi này do operator thực thi trong cửa sổ được phê duyệt.
