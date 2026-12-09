//! Layout primitives: named spacing, measure and tone only — no per-screen numbers.

use leptos::prelude::*;

/// Spacing from `space.*`; `Density` follows the scope's `density.stack-gap`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Space {
    None,
    S1,
    S2,
    S3,
    #[default]
    S4,
    S6,
    S8,
    S12,
    Density,
}

impl Space {
    pub const fn var(self) -> &'static str {
        match self {
            Self::None => "0",
            Self::S1 => "var(--vk-space-1)",
            Self::S2 => "var(--vk-space-2)",
            Self::S3 => "var(--vk-space-3)",
            Self::S4 => "var(--vk-space-4)",
            Self::S6 => "var(--vk-space-6)",
            Self::S8 => "var(--vk-space-8)",
            Self::S12 => "var(--vk-space-12)",
            Self::Density => "var(--vk-density-stack-gap)",
        }
    }

    /// The `data-gap`/`data-padding` value `vink-ui.css` maps back to [`Self::var`]. Hosts whose
    /// CSP has no `'unsafe-inline'` (Vink Admin) drop inline `style=`, so layout values travel as
    /// attributes.
    pub const fn id(self) -> &'static str {
        match self {
            Self::None => "0",
            Self::S1 => "1",
            Self::S2 => "2",
            Self::S3 => "3",
            Self::S4 => "4",
            Self::S6 => "6",
            Self::S8 => "8",
            Self::S12 => "12",
            Self::Density => "density",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SurfaceTone {
    #[default]
    Base,
    Low,
    Container,
    High,
    Highest,
    /// `primary-container` with its own content colour.
    Primary,
}

impl SurfaceTone {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Low => "low",
            Self::Container => "container",
            Self::High => "high",
            Self::Highest => "highest",
            Self::Primary => "primary",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Radius {
    None,
    Sm,
    #[default]
    Md,
    Lg,
    Xl,
}

impl Radius {
    pub const fn var(self) -> &'static str {
        match self {
            Self::None => "0",
            Self::Sm => "var(--vk-radius-sm)",
            Self::Md => "var(--vk-radius-md)",
            Self::Lg => "var(--vk-radius-lg)",
            Self::Xl => "var(--vk-radius-xl)",
        }
    }

    /// The `data-radius` value `vink-ui.css` maps back to [`Self::var`].
    pub const fn id(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SurfaceTag {
    #[default]
    Div,
    Section,
    Article,
}

/// A toned area. It is not interactive; put a Link or Button inside instead of making it one.
#[component]
pub fn Surface(
    #[prop(optional)] tone: SurfaceTone,
    #[prop(optional)] radius: Radius,
    #[prop(optional)] padding: Space,
    #[prop(optional)] tag: SurfaceTag,
    #[prop(optional, into)] label: Option<String>,
    children: Children,
) -> impl IntoView {
    let class = format!(
        "vk-ui-surface vk-ui-surface--{} box-border [min-inline-size:0]",
        tone.id()
    );
    let (radius, padding) = (radius.id(), padding.id());
    match tag {
        SurfaceTag::Div => view! {
            <div class=class data-radius=radius data-padding=padding aria-label=label>{children()}</div>
        }
        .into_any(),
        SurfaceTag::Section => view! {
            <section class=class data-radius=radius data-padding=padding aria-label=label>{children()}</section>
        }
        .into_any(),
        SurfaceTag::Article => view! {
            <article class=class data-radius=radius data-padding=padding aria-label=label>{children()}</article>
        }
        .into_any(),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Measure {
    /// `measure` (42rem): long-form reading.
    #[default]
    Reading,
    /// `measure-wide` (70rem): page layouts.
    Wide,
    Full,
}

impl Measure {
    const fn classes(self) -> &'static str {
        match self {
            Self::Reading => {
                "vk-ui-container vk-ui-container--reading box-border mx-auto [inline-size:100%] [max-inline-size:var(--vk-measure)]"
            }
            Self::Wide => {
                "vk-ui-container vk-ui-container--wide box-border mx-auto [inline-size:100%] [max-inline-size:var(--vk-measure-wide)]"
            }
            Self::Full => {
                "vk-ui-container vk-ui-container--full box-border mx-auto [inline-size:100%]"
            }
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Reading => "reading",
            Self::Wide => "wide",
            Self::Full => "full",
        }
    }
}

/// Centres content at a named measure; it never adds side padding (the caller's layout does).
#[component]
pub fn Container(#[prop(optional)] measure: Measure, children: Children) -> impl IntoView {
    view! {
        <div class=measure.classes()>{children()}</div>
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Direction {
    #[default]
    Column,
    Row,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    #[default]
    Stretch,
    Start,
    Center,
    End,
    Baseline,
}

impl Align {
    pub const fn css(self) -> &'static str {
        match self {
            Self::Stretch => "stretch",
            Self::Start => "flex-start",
            Self::Center => "center",
            Self::End => "flex-end",
            Self::Baseline => "baseline",
        }
    }

    /// The `data-align` value `vink-ui.css` maps back to [`Self::css`].
    pub const fn id(self) -> &'static str {
        match self {
            Self::Stretch => "stretch",
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
            Self::Baseline => "baseline",
        }
    }
}

/// Children in DOM order with a named gap. Rows may wrap; reading order never changes.
#[component]
pub fn Stack(
    #[prop(optional)] direction: Direction,
    #[prop(optional)] gap: Space,
    #[prop(optional)] align: Align,
    #[prop(optional)] wrap: bool,
    children: Children,
) -> impl IntoView {
    let class = match direction {
        Direction::Column => {
            "vk-ui-stack flex flex-col [min-inline-size:0] [gap:var(--vk-ui-gap)] [align-items:var(--vk-ui-align,stretch)]"
        }
        Direction::Row => {
            "vk-ui-stack vk-ui-stack--row flex flex-row [min-inline-size:0] [gap:var(--vk-ui-gap)] [align-items:var(--vk-ui-align,stretch)]"
        }
    };
    view! {
        <div class=class data-gap=gap.id() data-align=align.id() data-wrap=wrap.then_some("")>
            {children()}
        </div>
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GridMin {
    Small,
    #[default]
    Medium,
}

impl GridMin {
    pub const fn var(self) -> &'static str {
        match self {
            Self::Small => "var(--vk-size-grid-min-sm)",
            Self::Medium => "var(--vk-size-grid-min-md)",
        }
    }

    /// The `data-min` value `vink-ui.css` maps back to [`Self::var`].
    pub const fn id(self) -> &'static str {
        match self {
            Self::Small => "sm",
            Self::Medium => "md",
        }
    }
}

/// As many columns of at least `min` as fit; one column when even that does not.
#[component]
pub fn Grid(
    #[prop(optional)] min: GridMin,
    #[prop(optional)] gap: Space,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="vk-ui-grid grid [gap:var(--vk-ui-gap)] [grid-template-columns:repeat(auto-fill,minmax(min(100%,var(--vk-ui-min)),1fr))]" data-gap=gap.id() data-min=min.id()>
            {children()}
        </div>
    }
}

/// `<hr>` separates content; a decorative divider is hidden from assistive technology.
#[component]
pub fn Divider(#[prop(optional)] decorative: bool) -> impl IntoView {
    let class = "vk-ui-divider m-0 [inline-size:100%]";
    if decorative {
        view! { <div class=class aria-hidden="true"></div> }.into_any()
    } else {
        view! { <hr class=class /> }.into_any()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::render;

    #[test]
    fn container_preserves_all_three_measures_without_side_padding() {
        for (measure, max_inline) in [
            (
                Measure::Reading,
                Some("[max-inline-size:var(--vk-measure)]"),
            ),
            (
                Measure::Wide,
                Some("[max-inline-size:var(--vk-measure-wide)]"),
            ),
            (Measure::Full, None),
        ] {
            let html =
                render(move || view! { <Container measure>"Nội dung"</Container> }.into_any());
            let hook = format!("vk-ui-container--{}", measure.id());
            assert!(
                html.contains(&hook) && html.contains("[inline-size:100%]"),
                "{html}"
            );
            assert!(
                html.contains("box-border") && html.contains("mx-auto"),
                "{html}"
            );
            assert!(!html.contains("px-") && !html.contains("padding"), "{html}");
            match max_inline {
                Some(max_inline) => assert!(html.contains(max_inline), "{html}"),
                None => assert!(!html.contains("max-inline-size"), "{html}"),
            }
        }
    }

    #[test]
    fn stack_and_grid_keep_their_layout_inputs_in_ssr() {
        let column =
            render(|| view! { <Stack><span>"A"</span><span>"B"</span></Stack> }.into_any());
        assert!(column.contains("flex-col"), "{column}");
        let (_, after_first) = column.split_once("<span>A</span>").expect("first child");
        assert!(after_first.contains("<span>B</span>"), "{column}");
        assert!(!column.contains("data-wrap"), "{column}");
        assert!(
            column.contains(r#"data-gap="4""#) && column.contains(r#"data-align="stretch""#),
            "{column}"
        );

        let row = render(|| {
            view! { <Stack direction=Direction::Row align=Align::End gap=Space::Density wrap=true>"A"</Stack> }
                .into_any()
        });
        for token in [
            "vk-ui-stack--row",
            "flex-row",
            "[align-items:var(--vk-ui-align,stretch)]",
            r#"data-align="end""#,
            r#"data-gap="density""#,
            "data-wrap",
        ] {
            assert!(row.contains(token), "{token}: {row}");
        }

        let grid =
            render(|| view! { <Grid min=GridMin::Small gap=Space::S3>"A"</Grid> }.into_any());
        for token in [
            "vk-ui-grid grid",
            "[gap:var(--vk-ui-gap)]",
            "[grid-template-columns:repeat(auto-fill,minmax(min(100%,var(--vk-ui-min)),1fr))]",
            r#"data-gap="3""#,
            r#"data-min="sm""#,
        ] {
            assert!(grid.contains(token), "{token}: {grid}");
        }
    }

    #[test]
    fn layout_uses_named_tokens_only() {
        let html = render(|| {
            view! {
                <Stack direction=Direction::Row gap=Space::Density wrap=true>
                    <Surface tone=SurfaceTone::Primary radius=Radius::Lg padding=Space::S6>"x"</Surface>
                </Stack>
            }
            .into_any()
        });
        assert!(html.contains(r#"data-gap="density""#), "{html}");
        assert!(html.contains("data-wrap"), "{html}");
        assert!(html.contains("vk-ui-surface--primary"), "{html}");
        assert!(
            html.contains(r#"data-radius="lg""#) && html.contains(r#"data-padding="6""#),
            "{html}"
        );
        // Vink Admin's CSP (`style-src 'self'`) drops inline style attributes.
        assert!(!html.contains("style="), "{html}");
        let divider = render(|| view! { <Divider decorative=true /> }.into_any());
        assert!(divider.contains("aria-hidden=\"true\""), "{divider}");
        assert!(
            divider.contains("vk-ui-divider m-0 [inline-size:100%]"),
            "{divider}"
        );
        let rule = render(|| view! { <Divider /> }.into_any());
        assert!(
            rule.starts_with("<hr") && !rule.contains("aria-hidden"),
            "{rule}"
        );
        assert!(
            rule.contains("vk-ui-divider m-0 [inline-size:100%]"),
            "{rule}"
        );
    }

    /// Each attribute value must resolve, in `vink-ui.css`, to the token the enum names.
    #[test]
    fn every_layout_attribute_has_its_token_rule() {
        let css = include_str!("../style/vink-ui.css");
        let has = |rule: String| assert!(css.contains(&rule), "missing {rule}");
        let spaces = [
            Space::None,
            Space::S1,
            Space::S2,
            Space::S3,
            Space::S4,
            Space::S6,
            Space::S8,
            Space::S12,
            Space::Density,
        ];
        for space in spaces {
            let (id, var) = (space.id(), space.var());
            has(format!(
                r#".vk-ui-surface[data-padding="{id}"] {{ --vk-ui-padding: {var}; }}"#
            ));
            has(format!(
                r#":is(.vk-ui-stack, .vk-ui-grid)[data-gap="{id}"] {{ --vk-ui-gap: {var}; }}"#
            ));
        }
        for radius in [Radius::None, Radius::Sm, Radius::Md, Radius::Lg, Radius::Xl] {
            let (id, var) = (radius.id(), radius.var());
            has(format!(
                r#".vk-ui-surface[data-radius="{id}"] {{ --vk-ui-radius: {var}; }}"#
            ));
        }
        let aligns = [
            Align::Stretch,
            Align::Start,
            Align::Center,
            Align::End,
            Align::Baseline,
        ];
        for align in aligns {
            let (id, css_value) = (align.id(), align.css());
            has(format!(
                r#".vk-ui-stack[data-align="{id}"] {{ --vk-ui-align: {css_value}; }}"#
            ));
        }
        for min in [GridMin::Small, GridMin::Medium] {
            let (id, var) = (min.id(), min.var());
            has(format!(
                r#".vk-ui-grid[data-min="{id}"] {{ --vk-ui-min: {var}; }}"#
            ));
        }
        has(".vk-ui-stack[data-wrap] { flex-wrap: wrap; }".into());
    }
}
