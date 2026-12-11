//! ANL-M-02/03 (#1031): the views block's tables by main group (form) and by root theme.
//!
//! A table counts the days its period's site number counts ([`Summed`]), from the group rows the
//! job wrote in the same statement as the site rows. Per group, the views add up over the days;
//! the distinct works and authors of the period are judged by the busiest day, a lower bound like
//! the site total's (see `views`).
//!
//! **Main groups.** Every work has exactly one, “Chưa phân loại” included, so the groups are a
//! partition of the site total and go through [`disclose_views`]: a hidden group has no row, and
//! the hidden groups together form one `hidden` row whose value is the total minus the other rows
//! (the rule only hides sets whose remainder is safe to reveal).
//!
//! **Themes** overlap and never add up to the total, so they have no share and no `hidden` row.
//! [`disclose_overlapping`] shows a theme only when every number that follows from the total, the
//! visible main groups and the shown themes covers enough works and authors.
//!
//! **Comparison.** A group's change is shown only when the group is visible in both periods: the
//! change and the current value give the previous value, so the previous period's partition is
//! judged by the same rules. Publishing fewer groups of a safe partition stays safe.

use std::collections::{BTreeMap, BTreeSet};

use time::Date;
use uuid::Uuid;

use super::dto::{
    ChangeDto, CountDto, GroupKindDto, GroupRowDto, ReasonDto, SourceFacts, StatusDto, TableDto,
};
use super::views::Summed;
use crate::domain::analytics::compare::compare;
use crate::domain::analytics::disclosure::{
    Atom, Disclosure, DisclosureError, ViewsCell, disclose_overlapping, disclose_views,
};
use crate::domain::analytics::period::Period;
use crate::domain::analytics::reading::{Cell, Status};
use crate::persistence::analytics::{GroupKey, ViewsRead};

/// The views block's two tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Tables {
    pub(super) by_form: TableDto,
    pub(super) by_theme: TableDto,
}

impl Tables {
    /// Both tables carry `status`, without rows.
    pub(super) fn uniform(status: Status, facts: SourceFacts) -> Self {
        let status = Cell::<u64>::without_value(status).status();
        let table = TableDto::empty(StatusDto::new(status, facts));
        Self {
            by_form: table.clone(),
            by_theme: table,
        }
    }
}

const EMPTY: ViewsCell = ViewsCell {
    views: 0,
    works: 0,
    authors: 0,
};

/// One period's cells: the site total, the main groups, the themes and the atoms.
struct Partition {
    total: ViewsCell,
    forms: BTreeMap<Option<Uuid>, ViewsCell>,
    themes: BTreeMap<Uuid, ViewsCell>,
    atoms: BTreeMap<(Option<Uuid>, Vec<Uuid>), ViewsCell>,
}

/// Add one day of a cell to a period's: views add up, works and authors keep the busiest day.
fn add_day(period: &mut ViewsCell, day: ViewsCell) -> Option<()> {
    period.views = period.views.checked_add(day.views)?;
    period.works = period.works.max(day.works);
    period.authors = period.authors.max(day.authors);
    Some(())
}

fn partition(read: &ViewsRead, summed: &Summed) -> Option<Partition> {
    let days: BTreeSet<Date> = summed
        .days
        .iter()
        .filter_map(|&(date, _, cell)| cell.map(|_| date))
        .collect();
    let mut forms = BTreeMap::new();
    let mut themes = BTreeMap::new();
    for row in read.groups.iter().filter(|row| days.contains(&row.day)) {
        let cell = ViewsCell {
            views: row.views,
            works: row.works,
            authors: row.authors,
        };
        let period = match row.group {
            GroupKey::Form(form) => forms.entry(form).or_insert(EMPTY),
            GroupKey::Theme(theme) => themes.entry(theme).or_insert(EMPTY),
        };
        add_day(period, cell)?;
    }
    let mut atoms = BTreeMap::new();
    for row in read.atoms.iter().filter(|row| days.contains(&row.day)) {
        let cell = ViewsCell {
            views: row.views,
            works: row.works,
            authors: row.authors,
        };
        add_day(
            atoms.entry((row.form, row.themes.clone())).or_insert(EMPTY),
            cell,
        )?;
    }
    // The job writes a day's site, group and atom rows in one statement, so the main groups add
    // up to the total; a day computed before the group rows existed (an upgrade) does not.
    let grouped = forms
        .values()
        .try_fold(0_u64, |sum, cell: &ViewsCell| sum.checked_add(cell.views))?;
    if grouped != summed.total.views {
        return None;
    }
    Some(Partition {
        total: summed.total,
        forms,
        themes,
        atoms,
    })
}

/// What a period may publish of its groups.
struct Shown {
    forms: Disclosure<Option<Uuid>>,
    themes: BTreeSet<Uuid>,
}

impl Shown {
    fn form(&self, partition: &Partition, form: Option<Uuid>) -> Option<u64> {
        let cell = partition.forms.get(&form)?;
        self.forms.group_visible(&form).then_some(cell.views)
    }

    fn theme(&self, partition: &Partition, theme: Uuid) -> Option<u64> {
        let cell = partition.themes.get(&theme)?;
        self.themes.contains(&theme).then_some(cell.views)
    }
}

fn disclose(partition: &Partition) -> Result<Shown, DisclosureError> {
    let forms: Vec<(Option<Uuid>, ViewsCell)> =
        partition.forms.iter().map(|(k, c)| (*k, *c)).collect();
    let disclosure = disclose_views(partition.total, &forms)?;
    let themes: Vec<(Uuid, ViewsCell)> = partition.themes.iter().map(|(k, c)| (*k, *c)).collect();
    // The class of an atom: its main group when that group is visible; the hidden rest otherwise.
    let atoms: Vec<Atom<Option<Option<Uuid>>, Uuid>> = partition
        .atoms
        .iter()
        .map(|((form, cells), views)| Atom {
            class: disclosure.group_visible(form).then_some(*form),
            cells: cells.iter().copied().collect(),
            views: *views,
        })
        .collect();
    // Empty when the total itself is hidden.
    let themes = disclose_overlapping(partition.total, &themes, &atoms)?;
    Ok(Shown {
        forms: disclosure,
        themes,
    })
}

/// A period and what it may publish; `None` when its group rows contradict its site rows.
type Judged<'a> = (&'a Summed, &'a Option<(Partition, Shown)>);

/// The previous period's view of one group: its value when visible there, hidden when it was
/// below the threshold (a group without views there included), or the period's own state.
fn previous_cell(
    previous: Option<Judged<'_>>,
    value: impl Fn(&Partition, &Shown) -> Option<u64>,
) -> Cell<u64> {
    let Some((summed, judged)) = previous else {
        return Cell::without_value(Status::NotCollected {
            collecting_from: None,
        });
    };
    if !summed.status.shows_value() {
        return Cell::without_value(summed.status);
    }
    match judged {
        None => Cell::without_value(Status::Unavailable),
        Some((partition, shown)) => match value(partition, shown) {
            Some(views) => Cell::new(summed.status, views),
            None => Cell::new(summed.status, 0).suppress(),
        },
    }
}

struct Labels<'a>(BTreeMap<Uuid, (&'a str, &'a str)>);

impl<'a> Labels<'a> {
    fn of(read: &'a ViewsRead) -> Self {
        Self(
            read.labels
                .iter()
                .map(|l| (l.tag, (l.label.as_str(), l.slug.as_str())))
                .collect(),
        )
    }
}

/// A row and its sort key: views, most first; on a tie, tags before “Chưa phân loại”, by slug
/// and identity; the hidden rest last.
type Sorted = (
    (bool, std::cmp::Reverse<u64>, GroupKindDto, String, Uuid),
    GroupRowDto,
);

fn row(
    period: Period,
    summed: &Summed,
    facts: SourceFacts,
    kind: GroupKindDto,
    tag: Option<(Uuid, &str, &str)>,
    views: u64,
    previous: Option<Cell<u64>>,
) -> Option<Sorted> {
    let current = Cell::new(summed.status, views);
    let change = match previous {
        Some(previous) => Some(ChangeDto::new(compare(period, &current, &previous))?),
        None => None,
    };
    let key = (
        kind == GroupKindDto::Hidden,
        std::cmp::Reverse(views),
        kind,
        tag.map_or(String::new(), |(_, _, slug)| slug.to_owned()),
        tag.map_or(Uuid::nil(), |(id, _, _)| id),
    );
    Some((
        key,
        GroupRowDto {
            kind,
            tag_id: tag.map(|(id, _, _)| id.to_string()),
            label: tag.map(|(_, label, _)| label.to_owned()),
            views: CountDto::new(&current, facts, change)?,
        },
    ))
}

fn sorted(mut rows: Vec<Sorted>) -> Vec<GroupRowDto> {
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows.into_iter().map(|(_, row)| row).collect()
}

/// The tables of `period` at its site sums `current` (and `previous`, the period it is compared
/// with). The site rows decide which days count; a group row that contradicts them makes both
/// tables `unavailable` (`inconsistent`) without touching the site numbers.
pub(super) fn tables(
    period: Period,
    current: &Summed,
    previous: Option<&Summed>,
    read: &ViewsRead,
    facts: SourceFacts,
) -> Tables {
    if !current.status.shows_value() {
        return Tables::uniform(current.status, facts);
    }
    published(period, current, previous, read, facts).unwrap_or_else(|| {
        let facts = SourceFacts {
            reason: Some(ReasonDto::Inconsistent),
            ..facts
        };
        Tables::uniform(Status::Unavailable, facts)
    })
}

fn published(
    period: Period,
    current: &Summed,
    previous: Option<&Summed>,
    read: &ViewsRead,
    facts: SourceFacts,
) -> Option<Tables> {
    let now = partition(read, current)?;
    let shown = disclose(&now).ok()?;
    let before = previous.map(|summed| {
        let judged = summed
            .status
            .shows_value()
            .then(|| partition(read, summed))
            .flatten()
            .and_then(|p| disclose(&p).ok().map(|s| (p, s)));
        (summed, judged)
    });
    let before = before.as_ref().map(|(summed, judged)| (*summed, judged));
    let labels = Labels::of(read);
    let suppressed = || TableDto::empty(StatusDto::new(Status::Suppressed, facts));
    let observed = |rows| TableDto {
        groups: rows,
        ..TableDto::empty(StatusDto::new(current.status, facts))
    };

    let by_form = match &shown.forms {
        Disclosure::Hidden | Disclosure::TotalOnly => suppressed(),
        Disclosure::Groups { hidden } => {
            let mut rows = Vec::new();
            let mut visible: u64 = 0;
            for (&form, cell) in &now.forms {
                if hidden.contains(&form) {
                    continue;
                }
                visible = visible.checked_add(cell.views)?;
                let previous = previous_cell(before, |p, s| s.form(p, form));
                let (kind, tag) = match form {
                    Some(id) => {
                        let &(label, slug) = labels.0.get(&id)?;
                        (GroupKindDto::Tag, Some((id, label, slug)))
                    }
                    None => (GroupKindDto::Unclassified, None),
                };
                rows.push(row(
                    period,
                    current,
                    facts,
                    kind,
                    tag,
                    cell.views,
                    Some(previous),
                )?);
            }
            if !hidden.is_empty() {
                let rest = now.total.views.checked_sub(visible)?;
                rows.push(row(
                    period,
                    current,
                    facts,
                    GroupKindDto::Hidden,
                    None,
                    rest,
                    None,
                )?);
            }
            observed(sorted(rows))
        }
    };

    let by_theme = if matches!(shown.forms, Disclosure::Hidden) {
        suppressed()
    } else if now.themes.is_empty() {
        observed(Vec::new())
    } else if shown.themes.is_empty() {
        suppressed()
    } else {
        let mut rows = Vec::new();
        for &theme in &shown.themes {
            let cell = now.themes.get(&theme)?;
            let &(label, slug) = labels.0.get(&theme)?;
            let previous = previous_cell(before, |p, s| s.theme(p, theme));
            rows.push(row(
                period,
                current,
                facts,
                GroupKindDto::Tag,
                Some((theme, label, slug)),
                cell.views,
                Some(previous),
            )?);
        }
        observed(sorted(rows))
    };
    Some(Tables { by_form, by_theme })
}
