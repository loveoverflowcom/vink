# Đọc lịch sử Git của Vink

Tham chiếu cho [vink-git-workflow](../SKILL.md): tìm issue, quyết định và PR đứng sau một thay đổi.
Đọc hết trang này là đủ; quy ước viết commit nằm ở [conventions.md](conventions.md#trailer).

- Trailer của các commit trên một nhánh hoặc PR:
  `git log --format='%(trailers:only,unfold)' origin/develop..<branch>`. Mục Liên kết của PR body gom
  cùng các nguồn đó.
- Liệt kê issue/quyết định sau một đường dẫn:
  `git log --format='%h %s%n%(trailers:key=Refs,key=Decision,key=Spec,valueonly)' -- <path>`.
- Nếu body squash giữ trailer của từng commit bên trong danh sách `*`, Git có thể không
  nhận chúng là trailer. Tìm bằng chuỗi cố định:
  `git log origin/develop -F --grep='Decision: O-17'`, `git log origin/develop -F --grep='#328'`.
- Số PR ở cuối subject (` (#332)`) mở được bằng `gh pr view 332`. Commit trước skill này dùng
  `Refs #328` (không dấu `:`) và tiêu đề tiếng Việt không có `type(scope)`; tìm theo `#328`.
- Trailer chỉ là con trỏ. Lý do và hành vi vẫn phải đọc từ nguồn được trỏ tới.
