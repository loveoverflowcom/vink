---
name: vink-git-workflow
description: Name Vink branches, write commits with verified source trailers, push, and open or update pull requests with an honest Vietnamese body. Use when requested work reaches one of these Git actions; for the reason behind a past change use vink-why.
---

# Vink Git workflow

Dùng base, worktree, tên nhánh và phạm vi commit/push/PR người dùng đã giao. Kiểm
`git status --short --branch` trước khi thao tác. Với PR đang có, đối chiếu head trên GitHub
với checkout. [Quy ước của repo](../../../AGENTS.md#work-and-verification)

Chỉ dùng phần của việc đang làm. Nhánh và commit thông thường chỉ cần trang này.

## Nhánh

Đặt `<type>/<issue>-<slug>`, bỏ `<issue>-` khi không có issue; type là `feat`, `fix`, `hotfix`,
`refactor`, `perf`, `chore`, `docs` hoặc `test`. Dùng đúng tên người dùng chỉ định. Tạo với
`--no-track` từ `origin/develop` vừa fetch nếu người dùng chưa chỉ định base. Kiểm remote, PR và
thay đổi cục bộ trước khi đổi tên. Mở [quy ước nhánh và worktree](references/conventions.md#nhánh)
khi phân vân type, đổi tên, ở detached HEAD hoặc nhánh đã có trên remote.

## Commit

1. Stage đường dẫn của task, đọc `git diff --cached` và tách mục đích độc lập.
2. Subject `type(scope): mô tả`, ≤ 72 ký tự: tiếng Việt, mở đầu bằng động từ viết thường, nêu kết quả
   hành vi, không dấu chấm cuối. Type như nhánh, thêm `revert`; nhánh `hotfix/` dùng `fix`.
3. Body nêu vì sao, rồi 3–6 thay đổi gom theo hành vi. Commit nhỏ chỉ cần subject và trailer.
4. Trailer `Refs`, `Decision`, `Spec`, `Design`, `Evidence` ở đoạn cuối, chỉ từ nguồn đã xác minh. Không có
   nguồn thì bỏ và nêu trong báo cáo. Không đặt `Closes`/`Fixes`/`Resolves` trong commit.
5. Sau commit, đọc lại `git log -1 --format=%B` và status.

Mở [mẫu commit](references/conventions.md#ví-dụ-commit), [trailer](references/conventions.md#trailer) hoặc
[tra nguồn](references/conventions.md#tra-nguồn) khi phá tương thích, chưa rõ nguồn, hoặc cần dẫn quyết
định, thiết kế và bằng chứng.

## Push và PR

Push đúng nhánh đã giao. Viết từ toàn bộ diff so với base, ghi SHA và kết quả kiểm chứng thực tế.
Dùng trạng thái draft/ready người dùng yêu cầu; khi mở mới mà chưa được chỉ định, mặc định draft.
Đọc [mẫu và lệnh PR](references/pull-request.md) trước khi viết tiêu đề và body. Sau thao tác, kiểm lại
base, head SHA và trạng thái trên GitHub.

## Nguồn của một thay đổi

Theo trailer và số PR về issue, quyết định hoặc đặc tả; với commit squash, tìm cả nội dung message.
[Đọc lịch sử](references/history.md)

Có thể kiểm máy tên nhánh, commit hoặc tiêu đề PR bằng
`.agents/skills/vink-git-workflow/scripts/git-lint.sh branch | message FILE | title "…"`
([chi tiết và hook tuỳ chọn](references/conventions.md#kiểm-máy-tuỳ-chọn)). Khi bàn giao, ghi nhánh,
commit, link và trạng thái PR nếu đã mở.
