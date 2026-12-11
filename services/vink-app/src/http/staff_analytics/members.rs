//! ANL-M-10 (#1034, Identity) and ANL-M-11/12 (#1033): new accounts, contributors and their
//! return. No source yet. Contributor windows and return rates are not compared.

use super::dto::{ComparisonDto, CountDto, MembersBlockDto, RateDto};

pub(super) fn block(compared: ComparisonDto) -> MembersBlockDto {
    MembersBlockDto {
        new_accounts: CountDto::not_implemented(Some(compared)),
        contributors_day: CountDto::not_implemented(None),
        contributors_week: CountDto::not_implemented(None),
        contributors_month: CountDto::not_implemented(None),
        return_day_1: RateDto::not_implemented(),
        return_day_7: RateDto::not_implemented(),
        return_day_30: RateDto::not_implemented(),
    }
}
