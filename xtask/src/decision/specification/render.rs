use super::{
    Document, GENERATED, describe,
    record::{Entry, Key, Kind, Registry},
};
use std::{fmt::Write, fs, path::Path};

fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}
fn in_docs(path: &str) -> Result<&str, String> {
    path.strip_prefix("docs/")
        .ok_or_else(|| format!("{path}: decision file outside docs/"))
}

/// `[r2](proposal) STATUS`, with the status linked to its signoff when there is one.
fn revision(registry: &Registry, key: &Key, entry: &Entry, prefix: &str) -> Result<String, String> {
    let value = describe(registry, key, entry);
    let src = &value["source"];
    let path = src["path"].as_str().ok_or("missing decision source")?;
    let link = match src["commit"].as_str() {
        Some(commit) => format!(
            "https://github.com/loveoverflowcom/vink/blob/{commit}/{path}#L{}",
            src["line"]
        ),
        None => format!("{prefix}{}", in_docs(path)?),
    };
    let status = value["status"].as_str().ok_or("missing decision status")?;
    let status = match src["signoff_path"].as_str() {
        Some(path) => format!("[{status}]({prefix}{})", in_docs(path)?),
        None => status.to_string(),
    };
    Ok(format!("[r{}]({link}) {status}", key.revision))
}

/// One row per ID, so a reader compares the effective and the latest revision side by side.
fn decision_row(
    out: &mut String,
    registry: &Registry,
    id: &str,
    prefix: &str,
) -> Result<(), String> {
    let history: Vec<_> = registry.history(id).collect();
    let (head_key, head) = *history.last().ok_or("decision without a revision")?;
    let current = registry.current(id);
    let (_, shown) = current.unwrap_or((head_key, head));
    let current_cell = match current {
        Some((key, entry)) => revision(registry, key, entry, prefix)?,
        None => "∅".to_string(),
    };
    let head_cell = if current.is_some_and(|(key, _)| key == head_key) {
        "≡".to_string()
    } else {
        let mut cell_text = revision(registry, head_key, head, prefix)?;
        if head.content.title != shown.content.title {
            write!(cell_text, " · {}", cell(&head.content.title)).unwrap();
        }
        cell_text
    };
    let mut earlier = Vec::new();
    for (key, entry) in &history {
        if *key != head_key && current.is_none_or(|(k, _)| k != *key) {
            earlier.push(revision(registry, key, entry, prefix)?);
        }
    }
    let kind = match shown.content.kind {
        Kind::Product => "Sản phẩm",
        Kind::Architecture => "Kiến trúc",
    };
    writeln!(
        out,
        "| `{id}` | {} | {kind} | {current_cell} | {head_cell} | {} |",
        cell(&shown.content.title),
        earlier.join(" · ")
    )
    .unwrap();
    Ok(())
}

pub(super) fn markdown(root: &Path, registry: &Registry, doc: &Document) -> Result<String, String> {
    let s = &doc.data;
    let folder = doc.source.parent().ok_or("missing document folder")?;
    // Pages and decision files both live under docs/, so links stop there.
    let prefix = "../".repeat(folder.components().count() - 1);
    let source = doc
        .source
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid specification path")?;
    let mut out = format!(
        "{GENERATED}; edit {source} and the decision registry. -->\n# {}\n\n{}\n\n[Dữ liệu có cấu trúc]({source}) · [Bản đồ tài liệu]({prefix}README.md)\n",
        s.title, s.scope
    );
    let mut guides = Vec::new();
    for item in fs::read_dir(root.join(folder)).map_err(|e| e.to_string())? {
        let entry = item.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|x| x.to_str()) != Some("md") || path == root.join(&doc.view) {
            continue;
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "invalid document path")?;
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let title = text
            .lines()
            .find_map(|l| l.strip_prefix("# "))
            .ok_or_else(|| format!("{name}: missing Markdown title"))?;
        guides.push((name, title.to_owned()));
    }
    guides.sort();
    if !guides.is_empty() {
        out.push_str("\n## Đặc tả chi tiết, thiết kế và triển khai\n\n");
        for (name, title) in guides {
            writeln!(out, "- [{title}]({name})").unwrap();
        }
    }
    if !s.decision_domains.is_empty() {
        writeln!(
            out,
            "\n## Quyết định theo revision\n\nMỗi ID một dòng. `cur` là revision có hiệu lực, `head` là revision mới nhất, `∅` là chưa có revision hiệu lực, `≡` là head trùng cur. [Ký hiệu]({prefix}README.md#ký-hiệu). Trạng thái duyệt trong brief của một yêu cầu được ghi riêng bên dưới.\n\n| ID | Quyết định | Loại | cur | head | Trước đó |\n| --- | --- | --- | --- | --- | --- |"
        )
        .unwrap();
        let mut ids: Vec<&str> = Vec::new();
        for (key, entry) in &registry.entries {
            if s.decision_domains.contains(&entry.content.domain) && ids.last() != Some(&&*key.id) {
                ids.push(&key.id);
            }
        }
        for id in ids {
            decision_row(&mut out, registry, id, &prefix)?;
        }
    }
    for section in &s.section {
        writeln!(
            out,
            "\n## {}\n\n[Bối cảnh, ngoại lệ và nguồn của mục này]({})",
            section.title, section.context
        )
        .unwrap();
        for r in &section.requirement {
            writeln!(
                out,
                "\n<a name=\"{}\"></a>\n\n### {} · {}\n",
                r.id.to_ascii_lowercase(),
                r.id,
                r.title
            )
            .unwrap();
            if let Some(replacement) = &r.replaced {
                let targets: Vec<String> = replacement
                    .by
                    .iter()
                    .map(|id| format!("[{id}](#{})", id.to_ascii_lowercase()))
                    .collect();
                writeln!(
                    out,
                    "**Lịch sử từ {} · thay bởi {}** — {} Phát biểu gốc bên dưới không còn là đích triển khai; giữ để liên kết cũ vẫn dẫn tới đây.\n",
                    replacement.since_label(),
                    targets.join(", "),
                    replacement.disposition
                )
                .unwrap();
            }
            for reading in s
                .decision_reading
                .iter()
                .filter(|x| x.requirement_id == r.id)
            {
                let k = Key::parse(&reading.revision)?;
                let entry = &registry.entries[&k];
                let d = describe(registry, &k, entry);
                writeln!(
                    out,
                    "**{} · {}** — {}\n",
                    k,
                    d["status"].as_str().unwrap(),
                    reading.explanation
                )
                .unwrap();
            }
            if let Some(text) = &r.statement {
                writeln!(out, "{text}\n").unwrap();
            }
            for exception in &r.exceptions {
                writeln!(out, "- **Ngoại lệ và giới hạn** — {exception}").unwrap();
            }
            for (label, value) in [
                ("Ưu tiên", &r.priority),
                ("Phạm vi của mức ưu tiên", &r.priority_context),
                ("Nghiệm thu", &r.acceptance),
                ("Đề xuất UX và dữ liệu", &r.design_proposal),
                ("Phạm vi lát triển khai gốc", &r.implementation_scope),
                ("Bằng chứng cần có", &r.verification_needed),
                ("Mốc truy vết trong nguồn", &r.source_note),
            ] {
                if let Some(text) = value {
                    writeln!(out, "- **{label}** — {text}").unwrap();
                }
            }
            if let Some(status) = r.brief_status {
                writeln!(out, "- **Trạng thái trong brief** — {}", status.label()).unwrap();
            }
        }
    }
    if !s.dependency_boundary.is_empty() {
        out.push_str("\n## Quy tắc phụ thuộc được kiểm tra\n\n| Quy tắc | Chủ sở hữu | Phụ thuộc bị cấm | Lý do |\n| --- | --- | --- | --- |\n");
        for rule in &s.dependency_boundary {
            writeln!(
                out,
                "| {} · {} | `{}` | {} | {} |",
                rule.id,
                cell(&rule.title),
                rule.package,
                rule.forbidden_dependencies.join(", "),
                cell(&rule.rationale)
            )
            .unwrap();
        }
    }
    if !s.implementation.is_empty() {
        out.push_str("\n<a name=\"trien-khai\"></a>\n\n## Mức triển khai theo yêu cầu\n\n| Yêu cầu | Mức triển khai | Issue sở hữu | Chi tiết và giới hạn |\n| --- | --- | --- | --- |\n");
        for item in &s.implementation {
            writeln!(
                out,
                "| [{}](#{}) | {} | {} | {} |",
                item.requirement_id,
                item.requirement_id.to_lowercase(),
                cell(&item.implemented_scope),
                cell(&item.issue_ownership),
                cell(&item.limitations)
            )
            .unwrap();
        }
    }
    if !s.evidence.is_empty() {
        out.push_str("\n<a name=\"bang-chung\"></a>\n\n## Bằng chứng đã ghi tại nguồn\n\n| Phép kiểm và xuất xứ | Lệnh hoặc lane | Kết quả gốc | Ranh giới |\n| --- | --- | --- | --- |\n");
        for item in &s.evidence {
            writeln!(
                out,
                "| [{}]({}) · {} | {} | **{}** · {} | {} |",
                cell(&item.title),
                item.source,
                item.id,
                cell(&item.command),
                item.result.label(),
                cell(&item.observation),
                cell(&item.boundary_detail)
            )
            .unwrap();
        }
    }
    Ok(out.trim_end().to_owned() + "\n")
}
