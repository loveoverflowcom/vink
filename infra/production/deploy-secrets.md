# Vink · Lấy khóa phát hành trên máy quản trị

Ngày kiểm tra 14/12/2026. Project Google Cloud `vink-d0846`, repo `loveoverflowcom/vink`.
Dùng phiên gcloud đã được cấp quyền đọc từng secret. Không gửi khóa qua chat. Không chạy với xtrace.
Đọc [bàn giao](production-handoff.md), [chế độ phát hành](early-production.md) và [controller](cloudflare-edge.md) trước khi chuyển traffic.

## Chọn đường truy cập

- `admin` hiện dùng được. `VINK_OPS_SSH_SECRET_REF` chứa đường dẫn đến phiên bản khóa quản trị dùng chung. Máy cần quyền đọc cả secret nguồn. Tham chiếu không cấp thêm quyền. Không chuyển khóa này vào GitHub.
- `receiver` chỉ kiểm fingerprint. Khóa riêng đã có trong Secret Manager. Tài khoản VPS `vink-release` đang khóa và chưa cài receiver. Chưa dùng chế độ này để deploy.
- Nếu host, DNS hoặc fingerprint lệch, dừng và xác minh qua quản trị VPS. Không thay pin theo kết quả quét mạng.

## Pull và kiểm tra

Chạy nguyên khối trên Mac có Bash, gcloud, dig và OpenSSH. Đổi `admin` thành `receiver` ở dòng đầu để kiểm khóa mới. Lệnh admin chỉ in checkout hiện tại. Nếu có pending, lệnh trả mã khác 0. Đọc journal bằng controller trước khi resume. Khóa được xóa khi Bash thoát. Để gọi controller, chạy trong cùng phiên Bash trước khi thoát theo hướng dẫn truyền token qua stdin trong production-handoff.md.

```bash
bash -s -- admin <<'VINK_PULL'
set -euo pipefail
set +x
umask 077
p=vink-d0846
tmp=$(mktemp -d)
trap 'rm -f "$tmp/key" "$tmp/known_hosts"; rmdir "$tmp"' EXIT
pull_vink() {
  gcloud secrets versions access 1 --project="$p" --secret="$1" --out-file="$2"
}
host=$(gcloud secrets versions access 1 --project="$p" --secret=VINK_RELEASE_SSH_HOST)
test "$host" = 42.96.18.245
test "$(dig +short origin-prod.vink.forum A)" = "$host"
pull_vink VINK_RELEASE_KNOWN_HOSTS "$tmp/known_hosts"
test "$(ssh-keygen -lf "$tmp/known_hosts" | awk '{print $2}')" = 'SHA256:HBappJTKJE954NqMOSDvS8iUFeidPl/8yHYebERcZs4'
opts=(-F /dev/null -i "$tmp/key" -o BatchMode=yes -o IdentitiesOnly=yes
  -o IdentityAgent=none -o ForwardAgent=no -o StrictHostKeyChecking=yes
  -o UserKnownHostsFile="$tmp/known_hosts" -o GlobalKnownHostsFile=/dev/null
  -o HostKeyAlgorithms=ssh-ed25519 -o UpdateHostKeys=no -o ConnectTimeout=12)
case "$1" in
admin)
ref=$(gcloud secrets versions access 1 --project="$p" --secret=VINK_OPS_SSH_SECRET_REF)
[[ "$ref" =~ ^projects/([a-z0-9-]+)/secrets/([a-zA-Z0-9_-]+)/versions/([0-9]+)$ ]]
gcloud secrets versions access "${BASH_REMATCH[3]}" --project="${BASH_REMATCH[1]}" \
  --secret="${BASH_REMATCH[2]}" --out-file="$tmp/key"
chmod 600 "$tmp/key"
ssh -T "${opts[@]}" "root@$host" 'readlink -f /opt/vink-prod/current && test ! -e /var/lib/vink-production-release/pending.json'
;;
receiver)
pull_vink VINK_RELEASE_SSH_KEY "$tmp/key"
chmod 600 "$tmp/key"
test "$(ssh-keygen -y -f "$tmp/key" | ssh-keygen -lf - | awk '{print $2}')" = 'SHA256:BFrie7T1jBxIXCncvhDWICZKptbwO1yXkXHHJX2t3j8'
echo 'Đúng khóa của receiver Vink'
;;
*) exit 2 ;;
esac
VINK_PULL
```

## Kiểm kê phiên bản

Các lệnh trên ghim phiên bản 1. Sau khi xoay khóa, đối chiếu lại phiên bản và fingerprint trước khi cập nhật hướng dẫn. Chỉ đọc metadata bằng lệnh dưới đây.

```bash
for name in VINK_RELEASE_SSH_HOST VINK_RELEASE_KNOWN_HOSTS VINK_RELEASE_SSH_KEY \
  VINK_OPS_SSH_SECRET_REF VINK_PAGES_API_TOKEN VINK_RELEASE_DISPATCH_TOKEN \
  VINK_PROD_ORIGIN_KEY VINK_PROD_RESEND_API_KEY; do
  gcloud secrets versions describe 1 --project=vink-d0846 --secret="$name" --format='value(name,state)'
done
```

| Secret | Nơi dùng |
| --- | --- |
| VINK_PAGES_API_TOKEN | Cloudflare Pages của Vink. Kiểm preflight-pages với deployment hiện hành trước khi ghi. |
| VINK_RELEASE_DISPATCH_TOKEN | Chỉ truyền vào GH_TOKEN trong tiến trình gh workflow run theo bàn giao. |
| VINK_PROD_ORIGIN_KEY | Xác thực giữa edge và origin, chỉ dùng khi khôi phục hoặc xoay khóa. |
| VINK_PROD_RESEND_API_KEY | Mail production, không cần tải cho release thông thường. |

## Khóa OpenAI cho kiểm duyệt

Chỉ lấy khóa mới cấp riêng cho project Vink, giới hạn quyền vào Moderations. Nếu khóa từng
xuất hiện trong chat hoặc log, thu hồi ở OpenAI và thêm phiên bản mới vào
`VINK_PROD_OPENAI_API_KEY`. `ENABLED` chỉ cho biết phiên bản đang bật. Quyền đọc do IAM
quyết định; hiệu lực của khóa do OpenAI xác nhận. Không mặc định dùng phiên bản `1` hoặc `latest`.

Trên máy quản trị đã đăng nhập gcloud, lấy số phiên bản mới đã xác minh trong Console.
Cấp quyền [Secret Manager Secret Accessor](https://docs.cloud.google.com/secret-manager/docs/access-secret-version)
trên đúng secret. Chạy bằng Bash, sau khi đặt `VINK_OPENAI_SECRET_VERSION` thành số đó:

```bash
(
  set +x
  set -euo pipefail
  case "${VINK_OPENAI_SECRET_VERSION:-}" in
    ''|0*|*[!0-9]*) printf '%s\n' 'Cần số phiên bản OpenAI đã xác minh.' >&2; exit 2 ;;
  esac
  umask 077
  tmp=$(mktemp -d)
  trap 'rm -f "$tmp/api-key"; rmdir "$tmp"' EXIT
  gcloud secrets versions access "$VINK_OPENAI_SECRET_VERSION" \
    --project=vink-d0846 --secret=VINK_PROD_OPENAI_API_KEY --out-file="$tmp/api-key"
  chmod 600 "$tmp/api-key"
  test -s "$tmp/api-key"
  # Dùng tệp này trong cùng subshell, chỉ khi chạy bước cài khóa đã được duyệt.
)
```

Không in nội dung tệp hoặc đưa vào Git, TOML, log hay biến môi trường. Cách cài tệp chỉ
cho worker, kiểm proxy/TLS và quay lui nằm trong [runbook OpenAI](../../docs/domains/moderation/implementation.md#32-openai-omni-moderation).
Lấy khóa không bật evaluator. Bản sao khóa quản trị dùng chung trong
`VINK_OPS_SSH_PRIVATE_KEY` không phải đường deploy mặc định; không tự động tải hoặc đồng bộ sang CI.

## GitHub Actions

Workflow publish-images.yml lấy `vars.VINK_RELEASE_SSH_HOST`, `secrets.VINK_RELEASE_KNOWN_HOSTS` và `secrets.VINK_RELEASE_SSH_KEY` từ Environment `vink-production`. Hiện Environment chưa có. Job publish dùng quyền GHCR của workflow. Không cần đưa token Pages hoặc khóa quản trị vào repo secrets.

Trước khi bật website, bảo vệ Environment cho riêng nhánh develop và người duyệt phù hợp. Cài receiver root-owned theo cloudflare-edge.md, chỉ cho phép forced command, không PTY, forwarding hoặc sudo tùy ý. Đăng ký public key lấy bằng `ssh-keygen -y -f "$tmp/key"` trong nhánh receiver. Kiểm tra giới hạn trước khi cho phép job chạy.

Khi Environment được bảo vệ và đã xác nhận chưa có biến hoặc secret cùng tên, người quản trị có quyền Environments write có thể đồng bộ một lần như sau. Dừng nếu đã có giá trị để tránh ghi đè.

```bash
(
  set -euo pipefail
  set +x
  repo=loveoverflowcom/vink
  envname=vink-production
  gh api "repos/$repo/environments/$envname" --jq '{deployment_branch_policy,protection_rules}'
  vars=$(gh variable list -R "$repo" -e "$envname" --json name --jq '.[].name')
  secrets=$(gh secret list -R "$repo" -e "$envname" --json name --jq '.[].name')
  if printf '%s\n' "$vars" "$secrets" | grep -Eq '^VINK_RELEASE_(SSH_HOST|KNOWN_HOSTS|SSH_KEY)$'; then exit 1; fi
  gcloud secrets versions access 1 --project=vink-d0846 --secret=VINK_RELEASE_SSH_HOST |
    gh variable set VINK_RELEASE_SSH_HOST -R "$repo" -e "$envname"
  for name in VINK_RELEASE_KNOWN_HOSTS VINK_RELEASE_SSH_KEY; do
    gcloud secrets versions access 1 --project=vink-d0846 --secret="$name" |
      gh secret set "$name" -R "$repo" -e "$envname"
  done
  gh secret list -R "$repo" -e "$envname"
)
```

Thu hồi bằng cách gỡ public key tương ứng trên VPS, vô hiệu phiên bản Secret Manager và xóa bản sao Environment nếu đã đồng bộ. Không thu hồi khóa quản trị dùng chung trong quy trình này.
