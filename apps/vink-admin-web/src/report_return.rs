//! The way from an escalated report to a moderation page and back (#1459, CHOICE-01). The report's
//! address travels in `?from=`; on the way back one note says which report the Admin returns to.
//! Feedback and moderation both use this and know nothing of each other.

use leptos::prelude::*;

use crate::api::encode_query_component;

/// The report a `?from=` names. Only an escalated report of Vink Admin qualifies, so a link can
/// never lead a moderation page anywhere else.
pub fn report_id(from: &str) -> Option<&str> {
    let (_, id) = from.rsplit_once('/')?;
    let plain = !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    (plain && from == format!("/feedback/escalated/{id}")).then_some(id)
}

/// A moderation address that remembers the report it was opened from, when there is one.
pub fn with_report_return(target: &str, from: Option<&str>) -> String {
    match from.filter(|from| report_id(from).is_some()) {
        Some(from) => format!("{target}?from={}", encode_query_component(from)),
        None => target.to_owned(),
    }
}

/// The report this page was opened from: `None` without `?from=`, with a doubtful one or with two.
pub fn report_return() -> Memo<Option<String>> {
    let query = leptos_router::hooks::use_query_map();
    Memo::new(move |_| {
        query.with(|q| {
            let values = q.get_all("from")?;
            let [from] = values.as_slice() else {
                return None;
            };
            report_id(from).map(|_| from.clone())
        })
    })
}

/// Which report the Admin is on the way back to. The shell holds one: the moderation page writes
/// it, the report page reads it, and it lasts until that report shows or the Admin goes elsewhere.
#[derive(Clone, Copy)]
pub struct ReportReturn(RwSignal<Option<String>>);

impl ReportReturn {
    pub fn provide() -> Self {
        let note = Self(RwSignal::new(None));
        provide_context(note);
        note
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    /// The Admin leaves for the report at `from`.
    pub fn expect(self, from: &str) {
        self.0.set(report_id(from).map(str::to_owned));
    }

    /// The Admin is now at `path`. `true` when it is the report they return to: that page puts
    /// focus where it belongs once it knows what it can show. Any other page ends the way back.
    pub fn arrived(self, path: &str) -> bool {
        let here = report_id(path).is_some_and(|id| self.expects(id));
        if !here {
            self.0.set(None);
        }
        here
    }

    pub fn expects(self, report: &str) -> bool {
        self.0.with_untracked(|id| id.as_deref() == Some(report))
    }

    /// `report` shows: the way back is over.
    pub fn take(self, report: &str) -> bool {
        let expected = self.expects(report);
        if expected {
            self.0.set(None);
        }
        expected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_escalated_report_of_this_host_is_a_way_back() {
        let from = "/feedback/escalated/0194b1a2-7c00-7abc-8def-11223344a001";
        assert_eq!(
            report_id(from),
            Some("0194b1a2-7c00-7abc-8def-11223344a001")
        );
        assert_eq!(
            with_report_return("/moderation/works/w1", Some(from)),
            "/moderation/works/w1?from=%2Ffeedback%2Fescalated%2F0194b1a2-7c00-7abc-8def-11223344a001"
        );
        assert_eq!(
            with_report_return("/moderation/works/w1", None),
            "/moderation/works/w1"
        );
        for rejected in [
            "",
            "/feedback/escalated/",
            "/feedback/accounts/r1",
            "/feedback",
            "/moderation",
            "https://evil.example/feedback/escalated/r1",
            "//evil.example/feedback/escalated/r1",
            "javascript:alert(1)",
            "/feedback/escalated/../members/1",
            "/feedback/escalated/a/b",
            "/feedback/escalated/r1?x=1",
            "/feedback/escalated/r1#frag",
            "/feedback/escalated/r1%2f..",
            "/feedback/escalated/a\\b",
            "/feedback/escalated/..",
            "/feedback/escalated/a\nb",
        ] {
            assert_eq!(report_id(rejected), None, "{rejected}");
            assert_eq!(
                with_report_return("/moderation/works/w1", Some(rejected)),
                "/moderation/works/w1"
            );
        }
    }

    #[test]
    fn the_way_back_ends_at_its_report_or_anywhere_else() {
        let owner = Owner::new();
        owner.set();
        let note = ReportReturn(RwSignal::new(None));
        note.expect("https://evil.example/feedback/escalated/r1");
        assert!(!note.expects("r1"));
        note.expect("/feedback/escalated/r1");
        assert!(note.arrived("/feedback/escalated/r1"));
        assert!(!note.take("r2"), "another report does not take its focus");
        assert!(note.take("r1"));
        assert!(!note.take("r1"), "a second read is no return");

        // Left before that report answered: the next one is an ordinary visit.
        for elsewhere in [
            "/feedback",
            "/feedback/accounts/r1",
            "/feedback/escalated/r2",
        ] {
            note.expect("/feedback/escalated/r1");
            assert!(!note.arrived(elsewhere), "{elsewhere}");
            assert!(!note.take("r1"), "{elsewhere}");
        }
    }
}
