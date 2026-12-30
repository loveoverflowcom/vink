//! Vink compositions: no fetch, route lookup, account resolution or write authority.
#![recursion_limit = "256"]
// A panic in the browser build stops the whole page, so library code has no way to raise one.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::unreachable,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]

mod author;
mod author_work;
mod discussion;
mod endorsement;
#[cfg(feature = "markdown")]
pub mod markdown;
mod notification;
mod save;
mod save_slot;
mod tags;
mod timestamp;
mod work_card;
pub mod writing_history;

pub use author::{Author, AuthorIdentity, ProfileLink};
pub use author_work::{
    AuthorWorkDates, AuthorWorkLabel, AuthorWorkLabelKind, AuthorWorkLabelTone, AuthorWorkNote,
    AuthorWorkNoteLink, AuthorWorkNoteTone, AuthorWorkPublic, AuthorWorkReview, AuthorWorkRow,
    AuthorWorkSummary, AuthorWorkViews,
};
pub use discussion::{
    CommentEndorsements, DiscussionComment, DiscussionContext, DiscussionThread,
    DiscussionThreadFacts, FeedbackComposer, FeedbackIntent, OwnRemoveAction, RemoveConfirmation,
};
pub use endorsement::{EndorsementAction, EndorsementBlock, EndorsementFacts, EndorsementKind};
pub use notification::{
    NotificationGroup, NotificationLeading, NotificationRow, NotificationRowFacts, NotificationTime,
};
pub use save::{
    ActionPair, ActionPairPlaceholder, SaveAction, SaveFacts, SaveOutcome, SaveRefusal,
};
pub use save_slot::{SaveSlot, SaveSlotProblem, SaveSlotState};
pub use tags::{
    CatalogFacts, THEME_LIMIT, TagChip, TagFacts, TagLink, TagOption, TagOptions, TagSelector,
};
pub use timestamp::{
    TimeMode, Timestamp, day_heading, inbox_day_group, provide_display_clock, viewer_calendar_day,
    viewer_clock_time, viewer_day_start, viewer_today,
};
pub use work_card::{PublicWorkStats, ReaderHeader, WorkCard, WorkStatsVariant};
