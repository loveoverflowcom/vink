//! ANL-M-04..06 (#1031): new works and authors, older works still read. No source yet.

use super::dto::{ComparisonDto, ContentBlockDto, CountDto};

pub(super) fn block(compared: ComparisonDto) -> ContentBlockDto {
    ContentBlockDto {
        new_works: CountDto::not_implemented(Some(compared)),
        new_authors: CountDto::not_implemented(Some(compared)),
        old_works_viewed: CountDto::not_implemented(Some(compared)),
        old_works_views: CountDto::not_implemented(Some(compared)),
    }
}
