# Vink Admin tại `admin.vink.forum` — chuẩn bị edge, chưa kích hoạt

Runbook này chuẩn bị bề mặt quản trị theo [#747](https://github.com/loveoverflowcom/vink/issues/747)
Q01/Q14 và [VDR-STAFF-SECURITY@r2](../../docs/decisions/proposals/account/VDR-STAFF-SECURITY.r2.toml)
(`PRODUCT_CONFIRMED`, 30/12/2026). **Không bước nào dưới đây đã chạy trên production.** Mỗi lượt kích hoạt cần lệnh riêng
của chủ sản phẩm/vận hành. Bối cảnh phiên, rollback và gate: [Phiên Product và Staff](../../docs/domains/accounts/staff-session.md).

## Lớp bảo vệ

| Lớp | Owner | Kiểm gì | Trạng thái |
| --- | --- | --- | --- |
| Cloudflare Access | Edge (account Cloudflare của Vink) | Người truy cập thuộc danh sách nhân sự của policy, qua IdP có MFA của Access | Chuẩn bị, chưa bật |
| Origin chỉ nhận qua Cloudflare | Caddy/VPS | Request tới origin phải đến từ edge (khóa riêng hoặc Tunnel), không gọi thẳng IP | Chuẩn bị, chưa bật |
| Phiên Staff | Identity | Hai yếu tố (mật khẩu + mã email), 8 giờ, purpose `staff` | Đã có trong code, mặc định đóng |
| Quyền | App | Ghế Admin và standing ở mỗi request, xác thực lại 5 phút cho thao tác nhạy cảm, kiểm lại tại commit | Đã có trong code |

Access là lớp thêm ở edge. App **không đọc** header hay JWT của Access ở lát này và không coi việc
đi qua Access là bằng chứng quyền. Việc App xác minh `Cf-Access-Jwt-Assertion` (aud, team, JWKS)
để mở cho lát kích hoạt.

## Gói ứng dụng

`cargo xtask build admin --release` dựng gói của package `vink-admin-web` tại `target/admin/site`:
`index.html`, `vink-admin-web-boot.js`, `vink-admin-web.js`, `vink-admin-web_bg.wasm`,
`vink-admin-web.css`, `vink-admin-web-brand-{light,dark}.svg`, `snippets/`, `fonts/` và `vink-admin-web-manifest.json` (SHA-256 từng file,
profile, phiên bản wasm-bindgen). Manifest không phục vụ công khai. Packager Pages của Product từ
chối mọi file `vink-admin*`. Tên build theo package; host `admin.vink.forum`, thư mục phát hành
`/opt/vink-admin` và định danh phiên Staff giữ vòng đời riêng.

Host phục vụ:

- File có phần mở rộng: đúng file trong gói, không fallback HTML.
  Gói có cả ảnh đại diện ở `/_h/<sha256>/avatars/<file>.webp` (`image/webp`), nên `img-src 'self'` là đủ.
- Sau kiểm Access và trước fallback, GET/HEAD theo [bảng E](../../docs/architecture/canonical-urls.md)
  trả một 301 tương đối cùng host, giữ UUID, lane, last-seat và query hợp lệ. Root giữ 200.
  Phương thức ghi ngoài API trả 405. Host kiểm thử dùng [matcher](../../xtask/fixtures/admin-host/serve.mjs)
  và [fixture](../../docs/architecture/canonical-urls-fixtures.json). Mẫu Caddy bên dưới **chưa có**
  matcher này. Trước kích hoạt phải lắp quy tắc tương đương và chạy lại toàn bộ fixture trên candidate.
- Các trang `/members`, `/moderation`, `/feedback`, `/system` và URL lạ trả `index.html` để Admin tự định tuyến.
- `/api/v1/staff/*`: chuyển tới App, giữ nguyên `Origin`, cookie và body. Không chuyển
  `/api/v1/*` của Product qua host này.
- Header cho HTML và asset:

  ```text
  Content-Security-Policy: default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; font-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'
  X-Content-Type-Options: nosniff
  Referrer-Policy: no-referrer
  X-Frame-Options: DENY
  X-Robots-Tag: noindex, nofollow
  Strict-Transport-Security: max-age=31536000
  Cache-Control: no-store
  ```

  `index.html` không có script inline; bootstrap là `vink-admin-web-boot.js`. Host kiểm thử loopback
  [`xtask/fixtures/admin-host/serve.mjs`](../../xtask/fixtures/admin-host/serve.mjs) dùng cùng
  quy tắc và được chạy trong `cargo xtask verify web --scenario publication`.

## Cấu hình App

```text
VINK_STAFF_ORIGIN=https://admin.vink.forum
VINK_STAFF_SIGN_IN=disabled   # chỉ đổi sang enabled sau khi kiểm chứng mọi gate bên dưới
```

`VINK_STAFF_ORIGIN` phải khác host `VINK_PUBLIC_ORIGIN`; cần `VINK_IDENTITY_SOCKET`. Identity phải
chạy authority `native` (cả mật khẩu và mã email) và đã chạy migration
`20261211000000_staff_second_factor` trên **mọi** process trước khi mở đăng nhập Staff.

## Mẫu origin (Caddy, chưa nạp)

Vhost dưới đây là mẫu cho máy origin dùng chung; chỉ nạp vào bản candidate của Caddy khi được giao.
Khóa `VINK_ADMIN_ORIGIN_KEY` là giá trị ngẫu nhiên tối thiểu 32 byte, đặt ở secret store của
Caddy và ở rule edge (Transform Rule hoặc Worker) gắn vào mọi request đi qua Access. Không ghi giá
trị vào Git, manifest hay lịch sử shell.

```caddyfile
admin.vink.forum {
	@edge expression `size({env.VINK_ADMIN_ORIGIN_KEY}) >= 32 && {http.request.header.X-Vink-Admin-Origin-Key} == {env.VINK_ADMIN_ORIGIN_KEY}`
	handle @edge {
		header {
			Content-Security-Policy "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; font-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
			X-Content-Type-Options nosniff
			Referrer-Policy no-referrer
			X-Frame-Options DENY
			X-Robots-Tag "noindex, nofollow"
			Strict-Transport-Security "max-age=31536000"
			Cache-Control no-store
			-Server
		}
		handle /api/v1/staff/* {
			reverse_proxy 10.89.4.10:3000 {
				header_up -X-Vink-Admin-Origin-Key
				header_up X-Forwarded-For {http.request.header.CF-Connecting-IP}
				header_up -Forwarded
				header_up -X-Real-IP
			}
		}
		handle /vink-admin-web-manifest.json {
			respond 404
		}
		handle {
			root * /opt/vink-admin/current
			try_files {path} /index.html
			file_server
		}
	}
	handle {
		respond 403
	}
}
```

`/opt/vink-admin/current` trỏ tới một thư mục phát hành bất biến chứa đúng gói đã kiểm manifest;
rollback là đổi trỏ về thư mục trước. App chỉ tin `X-Forwarded-For` từ peer đã khai trong
`VINK_TRUSTED_PROXIES`.

## Cloudflare Access (chuẩn bị)

1. Zero Trust → Access → Applications: tạo **self-hosted application** cho `admin.vink.forum`
   (mọi đường dẫn), session duration không dài hơn phiên Staff (8 giờ).
2. Policy **Allow** chỉ cho danh sách email nhân sự đang giữ ghế Admin (nhóm Access riêng), bắt
   buộc IdP có MFA. Không có policy Bypass hay Service Auth cho đường dẫn nào.
3. DNS `admin.vink.forum` proxied qua Cloudflare. Rule edge gắn `X-Vink-Admin-Origin-Key` chỉ sau
   Access.
4. Đối chiếu danh sách Access với `vink-app admin list` mỗi lần cấp/thu hồi ghế. Access không thay
   ghế: người có trong Access nhưng không có ghế vẫn nhận `staff_ineligible`.

## Kiểm trước khi bật (NOT_RUN)

- [ ] Gọi thẳng origin không có khóa: `403`. Gọi `https://admin.vink.forum/` chưa qua Access: chuyển
  tới màn đăng nhập Access.
- [ ] Qua Access: `GET /` có đủ header ở trên; `GET /api/v1/staff/auth/session` trả `anonymous`.
- [ ] Đăng nhập hai yếu tố với tài khoản có ghế: phiên 8 giờ; tài khoản không ghế: `staff_ineligible`.
- [ ] Sau 5 phút, bật lại tự động duyệt yêu cầu xác thực lại; dừng tự động duyệt không yêu cầu.
- [ ] `/api/v1/*` của Product không đi qua host admin; cookie Staff không có `Domain`.
- [ ] Đường phục hồi: `vink-app admin add|remove|list` chạy được khi Access hoặc UI không dùng được.

## Dừng và rollback

- Dừng đăng nhập mới: `VINK_STAFF_SIGN_IN=disabled`, khởi động lại App, rồi
  `vink-identity sessions revoke staff`. Product không bị ảnh hưởng.
- Đóng hẳn bề mặt: bỏ `VINK_STAFF_ORIGIN`; vhost admin trả `403`; tắt application Access.
- Rollback binary: theo [mục 5 của Staff Session](../../docs/domains/accounts/staff-session.md#5-nâng-cấp-dừng-phát-hành-rollback),
  chạy down migration `20261211000000` trước `20261210000000`.
