//! ANL-M-07..09 (#1032): Top Thấm, Top public comments, public comments of the period. No
//! source yet.

use super::dto::{ComparisonDto, CountDto, ResponsesBlockDto, TableDto};

pub(super) fn block(compared: ComparisonDto) -> ResponsesBlockDto {
    ResponsesBlockDto {
        top_endorsed: TableDto::not_implemented(),
        top_commented: TableDto::not_implemented(),
        root_comments: CountDto::not_implemented(Some(compared)),
        replies: CountDto::not_implemented(Some(compared)),
    }
}
