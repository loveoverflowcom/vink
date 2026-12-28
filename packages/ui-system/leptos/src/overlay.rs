//! Where a floating layer goes and what it listens to while it is open. [`place`] is arithmetic on
//! measured boxes, so every rule is tested without a browser; the adapter below reads the DOM,
//! writes the result and ties each window listener to the time the layer is open.

// A native build only renders strings: nothing there is measured, placed or listened to.
#![cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]

/// Margin a layer keeps from every edge of the usable viewport.
pub(crate) const EDGE: f64 = 8.0;
/// Gap between a menu's trigger and its list.
const DROPDOWN_GAP: f64 = 4.0;
/// Gap between a control and the caption beside it.
const BESIDE_GAP: f64 = 8.0;

/// A box in CSS px of the layout viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Edges {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Size {
    pub width: f64,
    pub height: f64,
}

/// The part of the viewport a layer may use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Screen {
    pub width: f64,
    /// The top of a visible bottom navigation bar, or the viewport height.
    pub bottom: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    /// A list under its trigger, end edges aligned, the start edges when the end has no room. It
    /// opens above only when the space below is too short and the space above is larger.
    Dropdown,
    /// A caption centred under its control, or above it where it fits there.
    Caption {
        prefer_above: bool,
        /// Refuse a side that would cover the control; the caller offers another way to read it.
        must_fit: bool,
    },
    /// A caption at the end of its control, centred on the same row.
    Beside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Above,
    Below,
    Beside,
}

impl Side {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    const fn id(self) -> &'static str {
        match self {
            Self::Above => "above",
            Self::Below => "below",
            Self::Beside => "beside",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placed {
    pub left: f64,
    pub top: f64,
    pub side: Side,
}

/// Keep a layer inside the usable room; one that is too large starts at the edge and scrolls.
fn inside(at: f64, length: f64, room: f64) -> f64 {
    at.min(room - length - EDGE).max(EDGE)
}

/// The fixed position of a layer of `size` for `anchor`, or `None` when the rule refuses to cover
/// the anchor and neither side has room.
pub(crate) fn place(anchor: Edges, size: Size, screen: Screen, rule: Rule) -> Option<Placed> {
    let (left, top, side) = match rule {
        Rule::Dropdown => {
            let end = anchor.right - size.width;
            let left = if end < EDGE { anchor.left } else { end };
            let below = screen.bottom - anchor.bottom - DROPDOWN_GAP - EDGE;
            let above = anchor.top - DROPDOWN_GAP - EDGE;
            if size.height > below && above > below {
                (left, anchor.top - DROPDOWN_GAP - size.height, Side::Above)
            } else {
                (left, anchor.bottom + DROPDOWN_GAP, Side::Below)
            }
        }
        Rule::Caption {
            prefer_above,
            must_fit,
        } => {
            let left = (anchor.left + anchor.right - size.width) / 2.0;
            let ends = anchor.bottom + size.height;
            let fits_above = anchor.top >= size.height + EDGE;
            let fits_below = ends <= screen.bottom - EDGE;
            if must_fit && !fits_above && !fits_below {
                return None;
            }
            // Without `must_fit` a caption may slide over the edge margin before it flips.
            let crowded = if must_fit {
                !fits_below
            } else {
                ends > screen.bottom
            };
            if fits_above && (prefer_above || crowded) {
                (left, anchor.top - size.height, Side::Above)
            } else {
                (left, anchor.bottom, Side::Below)
            }
        }
        Rule::Beside => (
            anchor.right + BESIDE_GAP,
            (anchor.top + anchor.bottom - size.height) / 2.0,
            Side::Beside,
        ),
    };
    Some(Placed {
        left: inside(left, size.width, screen.width),
        top: inside(top, size.height, screen.bottom),
        side,
    })
}

#[cfg(target_arch = "wasm32")]
pub(crate) use browser::{Listener, anchor_to, edges, hits, holds, screen, while_open};

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::{Edges, Placed, Rule, Screen, Size, place};
    use leptos::prelude::*;
    use leptos::wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{Element, Event, HtmlElement, Node};

    pub(crate) fn edges(element: &Element) -> Edges {
        let rect = element.get_bounding_client_rect();
        Edges {
            left: rect.left(),
            top: rect.top(),
            right: rect.right(),
            bottom: rect.bottom(),
        }
    }

    /// The only reader of the viewport, and the only owner of “the bottom navigation covers it”.
    pub(crate) fn screen() -> Screen {
        // The layout viewport excludes a classic vertical scrollbar, unlike innerWidth.
        let width = document()
            .document_element()
            .map(|root| f64::from(root.client_width()))
            .filter(|width| *width > 0.0)
            .or_else(|| window().inner_width().ok().and_then(|v| v.as_f64()))
            .unwrap_or(320.0);
        let height = window()
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(600.0);
        let bottom = document()
            .query_selector(".vk-ui-bottom-nav")
            .ok()
            .flatten()
            .map(|bar| edges(&bar))
            .filter(|bar| {
                bar.right > bar.left
                    && bar.top > 0.0
                    && bar.top < height
                    && bar.bottom > bar.top
                    && bar.bottom >= height - 1.0
                    && bar.left <= 0.0
                    && bar.right >= width - 1.0
            })
            .map_or(height, |bar| bar.top);
        Screen { width, bottom }
    }

    /// Measure `layer`, place it and write its fixed position through the CSSOM (a strict style
    /// CSP drops `style` attributes).
    pub(crate) fn anchor_to(layer: &HtmlElement, anchor: Edges, rule: Rule) -> Option<Placed> {
        let rect = layer.get_bounding_client_rect();
        let size = Size {
            width: rect.width(),
            height: rect.height(),
        };
        let placed = place(anchor, size, screen(), rule)?;
        let style = layer.style();
        let write = |left: f64, top: f64| {
            let _ = style.set_property("left", &format!("{left}px"));
            let _ = style.set_property("top", &format!("{top}px"));
        };
        write(placed.left, placed.top);
        // A transform, filter or paint containment on an ancestor becomes the fixed layer's
        // containing block and shifts it. Correct by where the browser put it.
        let shown = layer.get_bounding_client_rect();
        let (dx, dy) = (shown.left() - placed.left, shown.top() - placed.top);
        if dx.abs() > 0.5 || dy.abs() > 0.5 {
            write(placed.left - dx, placed.top - dy);
        }
        let _ = layer.set_attribute("data-side", placed.side.id());
        Some(placed)
    }

    /// Whether the event happened inside `root`.
    pub(crate) fn hits(event: &Event, root: &Node) -> bool {
        event
            .target()
            .and_then(|target| target.dyn_into::<Node>().ok())
            .is_some_and(|target| root.contains(Some(&target)))
    }

    /// Whether the scroller that moved holds `anchor`. The layer's own scrolling and an unrelated
    /// region do not move the anchor.
    pub(crate) fn holds(event: &Event, anchor: &Node) -> bool {
        event
            .target()
            .and_then(|target| target.dyn_into::<Node>().ok())
            .is_some_and(|scroller| scroller.contains(Some(anchor)))
    }

    /// A window listener that ends when it is dropped. `window_event_listener` of Leptos has no
    /// capture option, and scrolling inside a region only reaches the window while capturing.
    pub(crate) struct Listener {
        name: &'static str,
        capture: bool,
        handler: Closure<dyn FnMut(Event)>,
    }

    impl Listener {
        pub(crate) fn window(name: &'static str, handler: impl FnMut(Event) + 'static) -> Self {
            let capture = name == "scroll";
            let handler = Closure::<dyn FnMut(Event)>::new(handler);
            let _ = window().add_event_listener_with_callback_and_bool(
                name,
                handler.as_ref().unchecked_ref(),
                capture,
            );
            Self {
                name,
                capture,
                handler,
            }
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = window().remove_event_listener_with_callback_and_bool(
                self.name,
                self.handler.as_ref().unchecked_ref(),
                self.capture,
            );
        }
    }

    /// Hold the listeners `attach` returns while `open` is true. They end when the layer closes
    /// or its component leaves the page, whichever comes first.
    pub(crate) fn while_open<const N: usize>(
        open: Signal<bool>,
        attach: impl Fn() -> [Listener; N] + 'static,
    ) {
        Effect::new(move |_| {
            if open.get() {
                let held = StoredValue::new_local(Some(attach()));
                on_cleanup(move || drop(held.try_update_value(Option::take)));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(left: f64, top: f64, size: f64) -> Edges {
        Edges {
            left,
            top,
            right: left + size,
            bottom: top + size,
        }
    }

    fn at(anchor: Edges, size: (f64, f64), screen: (f64, f64), rule: Rule) -> Option<Placed> {
        let (width, height) = size;
        let (screen_width, bottom) = screen;
        place(
            anchor,
            Size { width, height },
            Screen {
                width: screen_width,
                bottom,
            },
            rule,
        )
    }

    fn placed(left: f64, top: f64, side: Side) -> Option<Placed> {
        Some(Placed { left, top, side })
    }

    /// `place_menu` before #1368, kept verbatim as the oracle.
    fn former_menu(
        anchor: Edges,
        (width, height): (f64, f64),
        (viewport_width, usable_bottom): (f64, f64),
    ) -> Option<Placed> {
        let mut left = anchor.right - width;
        if left < 8.0 {
            left = anchor.left;
        }
        let left = left.min(viewport_width - width - 8.0).max(8.0);
        let below = usable_bottom - anchor.bottom - 4.0 - 8.0;
        let above_space = anchor.top - 4.0 - 8.0;
        let above = height > below && above_space > below;
        let top = if above {
            anchor.top - 4.0 - height
        } else {
            anchor.bottom + 4.0
        };
        let top = top.min(usable_bottom - height - 8.0).max(8.0);
        placed(left, top, if above { Side::Above } else { Side::Below })
    }

    #[test]
    fn a_dropdown_keeps_the_positions_the_menu_had() {
        let trigger = |left, top| square(left, top, 44.0);
        for (case, anchor, size, screen, expected) in [
            (
                "below, end edges aligned",
                trigger(330.0, 100.0),
                (208.0, 160.0),
                (390.0, 764.0),
                placed(166.0, 148.0, Side::Below),
            ),
            (
                "above, when the bottom navigation leaves too little room",
                trigger(330.0, 660.0),
                (208.0, 160.0),
                (390.0, 764.0),
                placed(166.0, 496.0, Side::Above),
            ),
            (
                "the start edge near the start of a narrow screen",
                trigger(4.0, 100.0),
                (208.0, 160.0),
                (320.0, 600.0),
                placed(EDGE, 148.0, Side::Below),
            ),
            (
                "wider than the room at 200% text",
                trigger(150.0, 100.0),
                (400.0, 160.0),
                (320.0, 600.0),
                placed(EDGE, 148.0, Side::Below),
            ),
            (
                "taller than both sides",
                trigger(150.0, 280.0),
                (200.0, 700.0),
                (320.0, 600.0),
                placed(112.0, EDGE, Side::Above),
            ),
        ] {
            assert_eq!(
                former_menu(anchor, size, screen),
                expected,
                "{case}: oracle"
            );
            assert_eq!(at(anchor, size, screen, Rule::Dropdown), expected, "{case}");
        }
        for screen in [(320.0, 568.0), (390.0, 764.0), (1440.0, 900.0)] {
            for size in [(208.0, 160.0), (304.0, 420.0), (400.0, 700.0)] {
                for left in (0..=1400).step_by(50).map(f64::from) {
                    for top in (0..=880).step_by(4).map(f64::from) {
                        let anchor = trigger(left, top);
                        assert_eq!(
                            at(anchor, size, screen, Rule::Dropdown),
                            former_menu(anchor, size, screen),
                            "{anchor:?} {size:?} {screen:?}"
                        );
                    }
                }
            }
        }
    }

    /// The tooltip arithmetic before #1368, kept verbatim as the oracle.
    fn former_tooltip(
        rect: Edges,
        (width, height): (f64, f64),
        (screen_width, usable): (f64, f64),
        prefer_above: bool,
        strict_fit: bool,
    ) -> Option<Placed> {
        let x = (rect.left + (rect.right - rect.left - width) / 2.0)
            .max(8.0)
            .min((screen_width - width - 8.0).max(8.0));
        let fits_above = rect.top >= height + 8.0;
        let fits_below = rect.bottom + height <= usable - 8.0;
        if strict_fit && !fits_above && !fits_below {
            return None;
        }
        let above = fits_above
            && (prefer_above || (strict_fit && !fits_below) || rect.bottom + height > usable);
        let y = if above {
            rect.top - height
        } else {
            rect.bottom
        };
        placed(
            x,
            y.max(8.0).min((usable - height - 8.0).max(8.0)),
            if above { Side::Above } else { Side::Below },
        )
    }

    #[test]
    fn a_caption_keeps_every_position_the_tooltip_had() {
        let steps = |last: i32, by: usize| (0..=last).step_by(by).map(f64::from);
        let mut compared = 0;
        for prefer_above in [false, true] {
            for must_fit in [false, true] {
                for screen in [(320.0, 568.0), (390.0, 764.0), (1440.0, 900.0)] {
                    for size in [(80.0, 32.0), (320.0, 120.0), (400.0, 700.0)] {
                        for left in steps(1400, 100) {
                            for top in steps(880, 4) {
                                let anchor = square(left, top, 48.0);
                                let rule = Rule::Caption {
                                    prefer_above,
                                    must_fit,
                                };
                                let former =
                                    former_tooltip(anchor, size, screen, prefer_above, must_fit);
                                assert_eq!(
                                    at(anchor, size, screen, rule),
                                    former,
                                    "{anchor:?} {size:?} {screen:?} {rule:?}"
                                );
                                compared += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(compared > 100_000, "{compared}");
    }

    #[test]
    fn a_caption_that_must_fit_refuses_to_cover_its_control() {
        let anchor = square(100.0, 100.0, 48.0);
        let rule = |must_fit| Rule::Caption {
            prefer_above: false,
            must_fit,
        };
        assert_eq!(at(anchor, (200.0, 160.0), (320.0, 260.0), rule(true)), None);
        assert!(at(anchor, (200.0, 160.0), (320.0, 260.0), rule(false)).is_some());
    }

    #[test]
    fn a_caption_beside_the_rail_toggle_stays_centred_on_its_row() {
        // The former CSS: 8 px after the toggle's end edge, translated up by half its height.
        let toggle = Edges {
            left: 24.0,
            top: 16.0,
            right: 72.0,
            bottom: 64.0,
        };
        assert_eq!(
            at(toggle, (150.0, 26.0), (1440.0, 900.0), Rule::Beside),
            placed(80.0, 27.0, Side::Beside)
        );
        // Enlarged text grows past the top edge; the caption stays on screen.
        assert_eq!(
            at(toggle, (150.0, 120.0), (1440.0, 900.0), Rule::Beside),
            placed(80.0, EDGE, Side::Beside)
        );
    }
}
