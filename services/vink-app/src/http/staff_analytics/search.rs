//! ANL-M-13 (#1035): searches without results and the samples lost. No source yet.

use super::dto::{CountDto, RateDto, SearchBlockDto};

pub(super) fn block() -> SearchBlockDto {
    SearchBlockDto {
        empty_results: RateDto::not_implemented(),
        dropped_samples: CountDto::not_implemented(None),
    }
}
