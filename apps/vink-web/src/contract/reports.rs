//! Product browser contract for reporting and the Moderator queue.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    ContentWork,
    ContentComment,
    AccountPrivacyTech,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmitReport {
    pub kind: ReportKind,
    pub target_id: Option<String>,
    pub reason: String,
    pub details: Option<String>,
    pub command_key: String,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct ReportReceipt {
    pub report_id: String,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportSummary {
    pub report_id: String,
    pub kind: ReportKind,
    pub work_id: Option<String>,
    pub revision_id: Option<String>,
    pub comment_id: Option<String>,
    pub observed_version: Option<i64>,
    pub reason: String,
    pub status: ReportStatus,
    pub version: i64,
    pub created_at: String,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct ReportQueue {
    pub items: Vec<ReportSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    Open,
    Dismissed,
    Actioned,
    Escalated,
    ContentChanged,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Dismissed,
    Actioned,
    Escalated,
    ContentChanged,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct ResolveReport {
    pub expected_version: i64,
    pub disposition: Disposition,
    pub reason: String,
    pub related_decision_version: Option<i64>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct ReportResolution {
    pub report_id: String,
    pub status: ReportStatus,
    pub version: i64,
}

#[cfg(test)]
#[test]
fn product_reports_use_provider_fixtures_and_reject_staff_detail() {
    use serde_json::{Value, from_value, to_value};
    let fixture = |name: &str| -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../services/vink-app/contracts/http/v1/fixtures")
            .join(name);
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    };
    for (kind, name) in [
        (ReportKind::ContentWork, "work"),
        (ReportKind::ContentComment, "comment"),
        (ReportKind::AccountPrivacyTech, "feedback"),
    ] {
        let wire = fixture(&format!("reports.submit.{name}.json"));
        let decoded: SubmitReport = from_value(wire.clone()).unwrap();
        assert_eq!(decoded.kind, kind);
        assert_eq!(to_value(decoded).unwrap(), wire);
    }
    let receipt: ReportReceipt = from_value(fixture("reports.receipt.json")).unwrap();
    let detail: ReportSummary = from_value(fixture("reports.product.detail.json")).unwrap();
    assert_eq!(receipt.report_id, detail.report_id);
    assert_eq!(detail.status, ReportStatus::Open);
    assert!(detail.revision_id.is_some());
    let page: ReportQueue = from_value(fixture("reports.product.page.json")).unwrap();
    assert_eq!(page.items[0].kind, ReportKind::ContentComment);
    assert_eq!(
        page.next_cursor.as_deref(),
        Some(page.items[0].report_id.as_str())
    );
    assert!(from_value::<ReportSummary>(fixture("reports.staff.escalated.detail.json")).is_err());
    let request = fixture("reports.resolve.request.json");
    let resolve: ResolveReport = from_value(request.clone()).unwrap();
    assert_eq!(resolve.disposition, Disposition::Escalated);
    assert_eq!(to_value(resolve).unwrap(), request);
    let resolution: ReportResolution =
        from_value(fixture("reports.resolve.response.json")).unwrap();
    assert_eq!(resolution.status, ReportStatus::Escalated);
    assert_eq!(resolution.version, 2);
}
