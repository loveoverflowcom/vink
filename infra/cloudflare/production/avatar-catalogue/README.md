# Catalogue avatar preset

[Pilot B r1](pilot-b-r1.json) ghim 16 ID logic và hai WebP vuông 128/256 px cho mỗi ID.
Mục `sources` ghi nguồn đã duyệt của Pilot. Mỗi mục liên kết tới SVG master trên Drive và ghim
SHA-256 của master trong [bảng digest r1](https://drive.google.com/file/d/1OgeFeuHjePYXZG1k8RosAAqRicPxes57/view).
Nguồn derivative lấy từ [thư mục WebP đã duyệt](https://drive.google.com/drive/folders/1IfZtKFdylL0YmWYctekObe8t13WK55Tu).

## Chạy local

Bản WebP được duyệt nằm trong [asset runtime của Web](../../../../apps/vink-web/assets/avatars/).
Dùng Python 3.10+, Pillow có codec WebP,
Node 22+ và bộ Miniflare trong lockfile của `infra/cloudflare`.

```sh
mkdir -p target/avatar-760
python3 -m venv target/avatar-760/venv
target/avatar-760/venv/bin/python -m pip install Pillow==11.3.0
npm ci --prefix infra/cloudflare

manifest=infra/cloudflare/production/avatar-catalogue/pilot-b-r1.json
tool=infra/cloudflare/production/avatar_catalogue.py
python=target/avatar-760/venv/bin/python
"$python" -B "$tool" "$manifest" lookup literary-fountain-nib
"$python" -B "$tool" "$manifest" validate apps/vink-web/assets/avatars
"$python" -B "$tool" "$manifest" stage apps/vink-web/assets/avatars target/avatar-760/pages
node infra/cloudflare/production/local-edge.mjs target/avatar-760/pages http://127.0.0.1:1/ 8788
```

Lấy `url` từ `lookup` và nối với origin loopback `http://127.0.0.1:8788` để GET ảnh. Worker dùng
asset binding của gói Pages trên đĩa. Cổng scratch trong lệnh là vị trí upstream dự phòng của
runner. Request avatar đi thẳng vào inventory. Phép kiểm độc lập với tài khoản Cloudflare.

```sh
VINK_AVATAR_ARTWORK="$PWD/apps/vink-web/assets/avatars" "$python" -B -m unittest discover \
  -s infra/cloudflare/production -p test_avatar_catalogue.py -v
```

## Thêm mẫu, sửa ảnh và rollback

- Tạo manifest release kế tiếp từ manifest liền trước. Thêm mục mới với `id` và `artwork_key`
  duy nhất, tên tiếng Việt, tên tiếp cận, chủ đề, trạng thái, nguồn, master và hai WebP.
  `artwork_key` nhận diện cùng một chủ thể qua các revision. Giữ mọi ID từng cấp, kể cả mục
  `retired: true` có `selectable: false`. Mục đã nghỉ vẫn tra được cho hồ sơ từng chọn.
- Khi chỉnh ảnh cùng chủ thể, tăng `revision`, tạo derivative từ master, đặt file theo
  `<id>.r<revision>.<size>.webp` và ghim lại số bytes, kích thước, SHA-256. Kiểm manifest mới
  với `validate ... --retain <manifest-liền-trước>` từ Git. Duyệt nội dung master để xác nhận
  chủ thể vẫn đúng với `artwork_key` đã cấp.
- Gói giữ các URL của hai phiên bản khi `stage ... --retain <manifest-liền-kề>` và có đủ file
  của cả hai. Để rollback, chọn manifest cũ trong `lookup` và đặt manifest mới ở `--retain`
  khi dựng lại gói. So từng file qua đường dẫn `/_h/<sha256>/avatars/<id>-<size>.webp`. Cùng ID,
  kích thước và bytes giữ nguyên path, kể cả khi release mới hoặc derivative còn lại đổi.
- Khi chuyển nơi phân phối, giữ nguyên path, bytes và `Content-Type: image/webp` cùng cache
  immutable. Thay nơi Worker hoặc host đọc file. Ứng dụng tiếp tục dùng URL tương đối gốc và
  hồ sơ lưu ID logic. Công bố asset trước khi consumer tham chiếu tới URL mới.

Lệnh `stage` dựng gói kiểm riêng. `cargo xtask build web` và `build spa` kiểm digest
manifest, đóng WebP vào `pkg/avatars` và tạo đường dẫn `/_h/` trên local.
Pages tính đường dẫn cùng digest từ gói và giữ URL của các phiên bản được giữ lại để rollback.
`selectable: false, retired: false` giữ chỗ ID và chuyển hồ sơ sang fallback.
Master và artwork tham chiếu ở Drive. [Ranh giới Web/Preview](../../../../docs/engineering/web-preview-boundary.md)
· [Registry Social Graph](../../../../docs/domains/social-graph/implementation.md#avatar-preset-748).
