use super::*;
use crate::decision::specification_model::Outcome;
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
fn decision_trace_distinguishes_signed_current_and_pending_head() {
    let mut out = Vec::new();
    run(&crate::root(), &["query", "VIEW-01"], &mut out).unwrap();
    let value: Value = serde_json::from_slice(&out).unwrap();
    let records = value["decisions"].as_array().unwrap();
    let pick = |revision| records.iter().find(|v| v["revision"] == revision).unwrap();
    let old = pick("VDR-WORK-VIEWS@r1");
    let pending = pick("VDR-WORK-VIEWS@r2");
    assert_eq!(
        (old["current"].as_bool(), old["head"].as_bool()),
        (Some(true), Some(false))
    );
    assert_eq!(old["record"]["status"], "PRODUCT_CONFIRMED");
    assert_eq!(
        (pending["current"].as_bool(), pending["head"].as_bool()),
        (Some(false), Some(true))
    );
    assert_eq!(pending["record"]["status"], "PENDING");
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
