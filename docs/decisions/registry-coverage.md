# Kho quyết định: nguồn nhập và giới hạn

Trạng thái `cur`/`head` tra bằng [CLI](README.md) hoặc [bảng theo miền](README.md#chỉ-mục-theo-miền).
Trang này chỉ giữ nguồn của ba lượt nhập, cách tra ID cũ và phần kho chưa kiểm được. Kiểm kê từng
nguồn, phương án đã cân nhắc, số đo và cách hoàn tác của đợt 10–16/11/2026 nằm ở
[bản ghim](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/decisions/registry-coverage.md).

## Lượt nhập

Mỗi bundle đọc một commit ghim và có pin SHA-256 trong `xtask`. Đối chiếu bằng
`cargo xtask decision migrate --dry-run <NHÓM>`.

| Nhóm | Bundle | Commit nguồn | Revision |
| --- | --- | --- | --- |
| `PRODUCT-DECISIONS-20261110` | [decision-delta](decision-delta-20261110.toml) | `af3c34b` | 36 |
| `ADMIN-MODERATION-20261111` | [decision-delta](decision-delta-20261110.toml) | `af3c34b` | 16 |
| `DECISION-LOG-20261111` | [decision-log](decision-log-20261111.toml) | `73ab92f` | 32 |
| `DECISION-DEV-20261112` | [decision-dev](decision-dev-20261112.toml) | `630e80a` | 27 |

Record nhập giữ trạng thái của nguồn. Đổi nội dung phải qua proposal và signoff.

## Tra ID cũ

`cargo xtask decision query <ID>` trả `related_only` cho D-ID đã được ID khác thay.

| ID cũ | Tra tại |
| --- | --- |
| `D-02` | `D-02-CONTENT`, `D-02-DISCUSSION` |
| `D-06` | `USER-02` |
| `D-07` | `USER-03`, `USER-05` |
| `D-09` | `USER-10` |
| `D-10` | `USER-09` |
| `D-11` | `USER-01` |
| `D-16` | `USER-09`, `O-01`, `O-02` |
| `D-17` | `USER-11`, `PRODUCT-DECISIONS-20261110-CHOICE-04` |
| `D-18` | `USER-12`, `USER-13`, `PRODUCT-DECISIONS-20261110-CHOICE-02`, `PRODUCT-DECISIONS-20261110-CHOICE-03`, `O-14` |
| `D-19` | `USER-06`, `USER-14`, `ADM-01` đến `ADM-10` |
| CHOICE-02 của #120 | `DISC-02-03-CHOICE-02` |
| CHOICE-05 của #120 | `DISC-04-CHOICE-02` |
| CHOICE-07 của #73 | `LVE-WP-04-CHOICE-07` |

`CHOICE` không kèm phạm vi lát, như `CHOICE-01`, trả `unknown`.

## Chưa có trong kho

- D-01 và Quyết định 2 của [sổ D](../architecture/decision-log.md).
- CHOICE-06 của #73 (xếp hạng), CHOICE-03 và CHOICE-04 của #120.
- `OPEN-R4`, danh tính người ghi nhận, ở [LVE runtime](../domains/literary-endorsement/implementation.md).

## Kho không kiểm được

- Marker `vdr` chỉ quét Markdown. Rust, SQL, Quint, JSON và contract cần test của miền.
- `requires` kiểm tồn tại và chu trình. Chưa có quan hệ `supersedes` giữa hai ID. Tra
  `query <ID yêu cầu>` để thấy mọi record hiện hành liên quan. Ví dụ `ADM-04` đổi luật của `USER-06`
  và `O-15` nhưng chỉ nối qua `MOD-10`.
- CLI so xung đột có cấu trúc cho tập audience của bài viết, chưa so các luật khác.
- Signoff chứng thực lời trích, không xác thực danh tính người ký.
