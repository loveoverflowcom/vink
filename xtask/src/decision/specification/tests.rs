use super::*;
use crate::decision::{legacy::Status, specification_model::Outcome};
use serde_json::Value;

fn setup() -> (PathBuf, Registry) {
    let root = crate::root().canonicalize().unwrap();
    let registry = Registry::load(&root).unwrap();
    (root, registry)
}

#[test]
fn all_owners_round_trip_without_losing_scope_status_or_evidence() {
    let (root, registry) = setup();
    let docs = load(&root, &registry).unwrap();
    for doc in docs.values() {
        let encoded = toml::to_string(&doc.data).unwrap();
        assert_eq!(toml::from_str::<Specification>(&encoded).unwrap(), doc.data);
        assert_eq!(
            render::markdown(&root, &registry, doc).unwrap(),
            fs::read_to_string(root.join(&doc.view)).unwrap()
        );
    }
    let rep = &docs["reputation"].data;
    assert!(
        rep.evidence
            .iter()
            .any(|e| matches!(e.result, Outcome::NotRun))
    );
}

#[test]
fn invalid_schema_and_meaning_are_rejected_at_the_owning_record() {
    let (root, registry) = setup();
    let folder = root.join("docs/domains/work-views");
    let file = folder.join("domain-specification.toml");
    let text = fs::read_to_string(&file).unwrap();
    for (from, to) in [
        ("schema_version = 1", "schema_version = ["),
        (
            "schema_version = 1",
            "schema_version = 1\nschema_version = 1",
        ),
        ("schema_version = 1", "schema_version = 1\nunowned = true"),
        ("kind = \"requirement\"", "kind = \"guidance\""),
        ("source_note =", "short_code ="),
    ] {
        assert!(
            toml::from_str::<Specification>(&text.replacen(from, to, 1)).is_err(),
            "{to}"
        );
    }
    for (from, to, error) in [
        (
            "schema_version = 1",
            "schema_version = 2",
            "unsupported specification version",
        ),
        ("id = \"VIEW-02\"", "id = \"VIEW-01\"", "duplicate ID"),
        (
            "title = \"Lượt xem\"",
            "title = \" \"",
            "missing descriptive metadata",
        ),
        (
            "requirement_id = \"VIEW-01\"",
            "requirement_id = \"NO-SUCH-ID\"",
            "invalid implementation reference",
        ),
        (
            "VDR-WORK-VIEWS@r1",
            "VDR-WORK-VIEWS@r999",
            "invalid decision reading",
        ),
        ("../../product/requirements.md", "absent.md", "absent.md"),
        (
            "#17-lượt-xem-tác-phẩm-work-views",
            "#dangling",
            "missing source heading",
        ),
    ] {
        let d: Specification = toml::from_str(&text.replacen(from, to, 1)).unwrap();
        let problem = d
            .validate(&root, &folder, &registry, &mut BTreeSet::new())
            .unwrap_err();
        assert!(problem.contains(error), "{problem}");
    }
}

#[test]
fn decision_trace_distinguishes_current_from_head_across_revisions() {
    let (root, registry) = setup();
    let docs = load(&root, &registry).unwrap();
    // Derive expectations from revision numbers and signoffs, independently of the projection.
    // Pick a proposal-only decision whose head is still pending after its signed current
    // revision, so a projection that swaps current and head cannot pass once data changes.
    let ids: BTreeSet<_> = registry.entries.keys().map(|key| key.id.as_str()).collect();
    let (scope, id, revisions, current, head) = ids
        .into_iter()
        .find_map(|id| {
            let revisions: Vec<_> = registry
                .entries
                .iter()
                .filter(|(key, _)| key.id == id)
                .collect();
            if !revisions
                .iter()
                .all(|(_, entry)| matches!(entry.origin, record::Origin::Proposal(_)))
            {
                return None;
            }
            let head = revisions.iter().map(|(key, _)| key.revision).max()?;
            let current = revisions
                .iter()
                .filter(|(_, entry)| {
                    entry
                        .signoff
                        .as_ref()
                        .is_some_and(|signed| signed.record.status != Status::Rejected)
                })
                .map(|(key, _)| key.revision)
                .max()?;
            let domain = &revisions[0].1.content.domain;
            let (scope, _) = docs
                .iter()
                .find(|(_, doc)| doc.data.decision_domains.contains(domain))?;
            (current < head).then_some((scope.clone(), id, revisions, current, head))
        })
        .expect("no signed decision has a later pending proposal; add a fixture that keeps current and head apart");

    // A requirement query can omit revisions that do not trace to that requirement.
    let mut out = Vec::new();
    run(&root, &["query", &scope], &mut out).unwrap();
    let value: Value = serde_json::from_slice(&out).unwrap();
    let records: Vec<_> = value["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|trace| trace["record"]["id"] == id)
        .collect();
    assert_eq!(records.len(), revisions.len());
    for (key, entry) in revisions {
        let revision = key.to_string();
        let trace = records
            .iter()
            .find(|trace| trace["revision"] == revision)
            .unwrap_or_else(|| panic!("missing trace for {revision}"));
        assert_eq!(trace["current"], key.revision == current, "{revision}");
        assert_eq!(trace["head"], key.revision == head, "{revision}");
        let status = match &entry.signoff {
            Some(signed) => json!(signed.record.status),
            None => json!("PENDING"),
        };
        assert_eq!(trace["record"]["status"], status, "{revision}");
    }
}

#[test]
fn requirement_query_returns_each_revision_linked_to_that_requirement() {
    let (root, registry) = setup();
    let docs = load(&root, &registry).unwrap();
    let id = "VIEW-01";
    let readings: BTreeSet<_> = docs["work-views"]
        .data
        .decision_reading
        .iter()
        .filter(|reading| reading.requirement_id == id)
        .map(|reading| reading.revision.clone())
        .collect();
    let expected: BTreeSet<_> = registry
        .entries
        .iter()
        .filter(|(key, entry)| {
            entry.related_ids().any(|related| related == id) || readings.contains(&key.to_string())
        })
        .map(|(key, _)| key.to_string())
        .collect();
    // The fixture must both include linked revisions and exclude unrelated ones.
    assert!(!readings.is_empty() && !expected.is_empty());
    assert!(expected.len() < registry.entries.len());

    let mut out = Vec::new();
    run(&root, &["query", id], &mut out).unwrap();
    let value: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(value["requirement"]["id"], id);
    assert_eq!(
        value["decision_readings"].as_array().unwrap().len(),
        readings.len()
    );
    let actual: BTreeSet<_> = value["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|trace| trace["revision"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn a_decision_domain_without_an_owner_is_rejected() {
    let (root, registry) = setup();
    let mut docs = load(&root, &registry).unwrap();
    docs.get_mut("writing")
        .unwrap()
        .data
        .decision_domains
        .retain(|domain| domain != "writing");
    let problem = check_decision_owners(&registry, &docs).unwrap_err();
    assert!(problem.contains("decision domain writing"), "{problem}");
}

#[test]
fn a_decision_row_keeps_effective_latest_and_earlier_revisions_apart() {
    let (root, registry) = setup();
    let docs = load(&root, &registry).unwrap();
    let mut shapes = [false; 3];
    for doc in docs.values() {
        let page = render::markdown(&root, &registry, doc).unwrap();
        for (key, entry) in &registry.entries {
            if !doc.data.decision_domains.contains(&entry.content.domain) {
                continue;
            }
            let row: Vec<_> = page
                .lines()
                .filter(|line| line.starts_with(&format!("| `{}` |", key.id)))
                .collect();
            assert_eq!(row.len(), 1, "{key}");
            let cells: Vec<_> = row[0].split(" | ").collect();
            let link = format!("[r{}](", key.revision);
            let head = registry.history(&key.id).next_back().unwrap().0 == key;
            let current = registry.current(&key.id).map(|(k, _)| k);
            // Columns: ID, title, kind, cur, head, earlier.
            let column = if current == Some(key) {
                3
            } else if head {
                4
            } else {
                5
            };
            assert!(cells[column].contains(&link), "{key}: {}", row[0]);
            match current {
                None => {
                    assert_eq!(cells[3], "∅", "{key}");
                    shapes[0] = true;
                }
                Some(k) if k == key && head => {
                    assert_eq!(cells[4], "≡", "{key}");
                    shapes[1] = true;
                }
                Some(_) if head => {
                    assert_ne!(cells[4], "≡", "{key}");
                    shapes[2] = true;
                }
                Some(_) => {}
            }
        }
    }
    assert_eq!(shapes, [true; 3], "every table shape needs a real record");
}

#[test]
fn stale_projection_and_invalid_package_are_rejected() {
    let (root, registry) = setup();
    let mut docs = load(&root, &registry).unwrap();
    docs.get_mut("reputation")
        .unwrap()
        .data
        .title
        .push_str(" (drift)");
    assert!(
        views(&root, &registry, &docs, false)
            .unwrap_err()
            .contains("stale")
    );
    let rule = &mut docs
        .get_mut("architecture")
        .unwrap()
        .data
        .dependency_boundary[0];
    rule.forbidden_dependencies.push("missing-crate".into());
    assert!(
        check_packages(&root, &docs)
            .unwrap_err()
            .contains("invalid dependency")
    );
    let rule = &mut docs
        .get_mut("architecture")
        .unwrap()
        .data
        .dependency_boundary[0];
    *rule.forbidden_dependencies.last_mut().unwrap() = "vink-web".into();
    assert!(
        check_packages(&root, &docs)
            .unwrap_err()
            .contains("must not depend on vink-web")
    );
}

#[test]
fn an_unsigned_reading_is_bound_to_the_reviewed_payload() {
    let (root, registry) = setup();
    let folder = root.join("docs/domains/work-views");
    let mut data: Specification =
        toml::from_str(&fs::read_to_string(folder.join("domain-specification.toml")).unwrap())
            .unwrap();
    data.decision_reading
        .iter_mut()
        .find(|r| r.revision == "VDR-WORK-VIEWS@r2")
        .unwrap()
        .payload_sha256 = "0".repeat(64);
    assert!(
        data.validate(&root, &folder, &registry, &mut BTreeSet::new())
            .unwrap_err()
            .contains("digest mismatch")
    );
}

#[test]
fn a_manifest_mention_is_a_whole_crate_name_including_aliases() {
    let own = "[package]\nname = \"vink-web-auth\"\n[dependencies]\nserde.workspace = true\n";
    assert!(
        !mentions(own, "vink-web"),
        "the owner's own longer name is not a dependency"
    );
    for manifest in [
        "[dependencies]\nvink-web = { path = \"../../apps/vink-web\" }\n",
        "[dependencies]\nweb = { package = \"vink-web\", path = \"x\" }\n",
        "[dev-dependencies]\nvink-web = { path = \"x\", optional = true }\n",
        "[target.'cfg(target_arch = \"wasm32\")'.dependencies]\nleptos = \"0.8\"\n",
    ] {
        let name = if manifest.contains("leptos") {
            "leptos"
        } else {
            "vink-web"
        };
        assert!(mentions(manifest, name), "{manifest}");
    }
    assert!(!mentions("leptos_meta = \"0.8\"", "leptos"));
}

#[test]
fn a_replaced_requirement_keeps_its_id_and_points_at_live_owners() {
    let (root, registry) = setup();
    let folder = root.join("docs/domains/discovery");
    let text = fs::read_to_string(folder.join("domain-specification.toml")).unwrap();
    let valid: Specification = toml::from_str(&text).unwrap();
    valid
        .validate(&root, &folder, &registry, &mut BTreeSet::new())
        .unwrap();
    let htg = valid
        .section
        .iter()
        .flat_map(|s| &s.requirement)
        .find(|r| r.id == "HTG-03")
        .unwrap();
    assert_eq!(htg.replaced.as_ref().unwrap().since_label(), "01/12/2026");
    for (from, to, error) in [
        (
            "since = \"2026-12-01\"",
            "since = \"01/12/2026\"",
            "invalid replacement",
        ),
        ("by = [\"TAG-FR-03\"]", "by = []", "invalid replacement"),
        (
            "by = [\"TAG-FR-03\"]",
            "by = [\"NO-SUCH-ID\"]",
            "invalid replacement target",
        ),
        (
            "by = [\"TAG-FR-03\"]",
            "by = [\"HTG-01\"]",
            "invalid replacement target",
        ),
        (
            "by = [\"TAG-FR-03\"]",
            "by = [\"HTG-03\"]",
            "invalid replacement target",
        ),
    ] {
        assert!(text.contains(from), "{from}");
        let d: Specification = toml::from_str(&text.replacen(from, to, 1)).unwrap();
        let problem = d
            .validate(&root, &folder, &registry, &mut BTreeSet::new())
            .unwrap_err();
        assert!(problem.contains(error), "{to}: {problem}");
    }
    assert!(
        toml::from_str::<Specification>(&text.replacen("disposition =", "reason =", 1)).is_err()
    );
}
