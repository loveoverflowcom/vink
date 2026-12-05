//! The Admin draft's in-memory history. The Preview has no router, so the host keeps its own
//! stack of routes; the browser's Back button is bridged to it (see `mod.rs`). Pure and
//! testable without a DOM.

use vink_ui::IconName;

use super::backend::Id;

/// The four administrative groups, in the order of the rail and the bottom bar (Q13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Members,
    Moderation,
    Feedback,
    System,
}

impl Group {
    pub const ALL: [Self; 4] = [
        Self::Members,
        Self::Moderation,
        Self::Feedback,
        Self::System,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Members => "members",
            Self::Moderation => "moderation",
            Self::Feedback => "feedback",
            Self::System => "system",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.key() == key)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Members => "Thành viên",
            Self::Moderation => "Kiểm duyệt & AI",
            Self::Feedback => "Phản hồi",
            Self::System => "Hệ thống",
        }
    }

    pub const fn icon(self) -> IconName {
        match self {
            Self::Members => IconName::Person,
            Self::Moderation => IconName::VerifiedUser,
            Self::Feedback => IconName::ChatBubbleOutline,
            Self::System => IconName::Devices,
        }
    }

    /// The gallery scenario that opens this group (a real link: copy it, open it in a new tab).
    pub const fn scenario(self) -> &'static str {
        match self {
            Self::Members => "default",
            Self::Moderation => "moderation",
            Self::Feedback => "feedback",
            Self::System => "system",
        }
    }

    pub const fn route(self) -> Route {
        match self {
            Self::Members => Route::Members,
            Self::Moderation => Route::Moderation,
            Self::Feedback => Route::Feedback,
            Self::System => Route::System,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Members,
    Profile(Id),
    LastSeat(Id),
    Moderation,
    ModerationWork(Id),
    ModerationAppeal(Id),
    ModerationComment(Id),
    Feedback,
    FeedbackDetail(Id),
    System,
    Audit,
    AuditEvent(&'static str),
}

impl Route {
    /// The group a route belongs to: a profile is still "Thành viên"; moderation details stay
    /// under "Kiểm duyệt & AI"; a report's detail stays under "Phản hồi".
    pub fn group(&self) -> Group {
        match self {
            Self::Members | Self::Profile(_) | Self::LastSeat(_) => Group::Members,
            Self::Moderation
            | Self::ModerationWork(_)
            | Self::ModerationAppeal(_)
            | Self::ModerationComment(_) => Group::Moderation,
            Self::Feedback | Self::FeedbackDetail(_) => Group::Feedback,
            Self::System | Self::Audit | Self::AuditEvent(_) => Group::System,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History {
    entries: Vec<Route>,
    index: usize,
}

impl History {
    pub fn new(start: Route) -> Self {
        Self {
            entries: vec![start],
            index: 0,
        }
    }

    pub fn current(&self) -> &Route {
        &self.entries[self.index]
    }

    pub fn index(&self) -> usize {
        self.index
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Navigating to the page already shown adds no entry; anything ahead of the current entry
    /// is discarded, as in a browser.
    pub fn push(&mut self, route: Route) -> bool {
        if *self.current() == route {
            return false;
        }
        self.entries.truncate(self.index + 1);
        self.entries.push(route);
        self.index += 1;
        true
    }

    /// Jump to an entry (the browser's Back/Forward). Unknown positions change nothing.
    pub fn go(&mut self, index: usize) -> Option<&Route> {
        (index < self.entries.len()).then(|| {
            self.index = index;
            self.current()
        })
    }

    /// The entry Back would reach.
    pub fn previous_route(&self) -> Option<&Route> {
        self.previous().map(|index| &self.entries[index])
    }

    pub fn previous(&self) -> Option<usize> {
        self.index.checked_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_groups_keep_their_order_and_scenarios() {
        let labels: Vec<_> = Group::ALL.iter().map(|g| g.label()).collect();
        assert_eq!(
            labels,
            ["Thành viên", "Kiểm duyệt & AI", "Phản hồi", "Hệ thống"]
        );
        for group in Group::ALL {
            assert_eq!(Group::parse(group.key()), Some(group));
            assert_eq!(group.route().group(), group);
        }
        assert_eq!(Route::Profile("x".into()).group(), Group::Members);
        assert_eq!(Route::LastSeat("x".into()).group(), Group::Members);
        assert_eq!(Route::FeedbackDetail("x".into()).group(), Group::Feedback);
    }

    #[test]
    fn push_and_go_behave_like_a_browser_stack() {
        let mut h = History::new(Route::Members);
        assert!(!h.push(Route::Members), "same page adds nothing");
        assert!(h.push(Route::Profile("a".into())));
        assert!(h.push(Route::LastSeat("a".into())));
        assert_eq!((h.index(), h.len()), (2, 3));
        assert_eq!(h.go(1), Some(&Route::Profile("a".into())));
        assert_eq!(h.previous(), Some(0));
        assert!(
            h.push(Route::System),
            "pushing after Back drops the forward entries"
        );
        assert_eq!((h.index(), h.len()), (2, 3));
        assert_eq!(h.go(9), None);
        assert_eq!(h.current(), &Route::System);
        assert_eq!(History::new(Route::Members).previous(), None);
    }
}
