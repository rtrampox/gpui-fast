//! Uniform, layout-preserving subtree scaling. Rendering uses the existing
//! device-density path; input coordinates are converted back to layout space.

use std::{
    any::Any,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
};

use crate::{
    AnyElement, App, Bounds, ContentMask, DispatchPhase, Element, ElementId, GlobalElementId,
    Hitbox, InspectorElementId, IntoElement, LayoutId, MouseEvent, Pixels, Point, Window,
};

#[derive(Clone, Copy)]
pub(crate) struct State {
    pub(crate) factor: f32,
}
impl Default for State {
    fn default() -> Self {
        Self { factor: 1. }
    }
}

/// Scale an element and all its descendants around the element's center,
/// without changing the space it occupies in layout.
///
/// The factor must be finite and positive. Nested factors compose. Pointer
/// events and text-input geometry remain in each descendant's layout space.
pub fn scaled(element: impl IntoElement, factor: f32) -> ScaledElement {
    assert!(
        factor.is_finite() && factor > 0.,
        "subtree scale must be finite and positive"
    );
    ScaledElement {
        child: element.into_any_element(),
        factor,
    }
}

/// An element whose final layout is rendered at a uniform scale.
pub struct ScaledElement {
    child: AnyElement,
    factor: f32,
}

impl Element for ScaledElement {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let offset = bounds.center() * (1. / self.factor - 1.);
        scope(window, self.factor, |window| {
            window.with_element_offset(offset, |window| {
                self.child.prepaint(window, cx);
            });
        });
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        scope(window, self.factor, |window| self.child.paint(window, cx));
    }
}

pub(crate) fn scope<R>(window: &mut Window, factor: f32, f: impl FnOnce(&mut Window) -> R) -> R {
    if factor == 1. {
        return f(window);
    }
    let previous = window.fast_subtree_scale;
    let density = window.scale_factor;
    let refreshing = window.refreshing;
    let masks = window.content_mask_stack.len();
    let offsets = window.element_offset_stack.len();
    let mask = window.content_mask();
    window.content_mask_stack.push(ContentMask {
        bounds: Bounds {
            origin: mask.bounds.origin / factor,
            size: mask.bounds.size / factor,
        },
    });
    window.scale_factor *= factor;
    window.fast_subtree_scale.factor *= factor;
    window.refreshing = true;
    let result = catch_unwind(AssertUnwindSafe(|| f(window)));
    window.refreshing = refreshing;
    window.fast_subtree_scale = previous;
    window.scale_factor = density;
    window.content_mask_stack.truncate(masks);
    window.element_offset_stack.truncate(offsets);
    match result {
        Ok(result) => result,
        Err(panic) => resume_unwind(panic),
    }
}

pub(crate) fn input_bounds(window: &Window, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds {
        origin: bounds.origin * window.fast_subtree_scale.factor,
        size: crate::size(
            bounds.size.width * window.fast_subtree_scale.factor,
            bounds.size.height * window.fast_subtree_scale.factor,
        ),
    }
}

pub(crate) fn layout_scale(window: &Window) -> f32 {
    window.scale_factor / window.fast_subtree_scale.factor
}

pub(crate) fn store_hitbox(window: &mut Window, mut hitbox: Hitbox) {
    hitbox.bounds = input_bounds(window, hitbox.bounds);
    hitbox.content_mask.bounds = input_bounds(window, hitbox.content_mask.bounds);
    window.next_frame.hitboxes.push(hitbox);
}

pub(crate) fn mouse_position(window: &Window) -> Point<Pixels> {
    window.mouse_position / window.fast_subtree_scale.factor
}

pub(crate) fn a11y_bounds(
    window: &mut Window,
    id: crate::accesskit::NodeId,
    bounds: Bounds<Pixels>,
) {
    let bounds = input_bounds(window, bounds);
    window.a11y.node_bounds.insert(id, bounds);
}

pub(crate) fn dispatch<Event: MouseEvent>(
    event: &Event,
    phase: DispatchPhase,
    window: &mut Window,
    cx: &mut App,
    factor: f32,
    listener: &mut impl FnMut(&Event, DispatchPhase, &mut Window, &mut App),
) {
    if factor == 1. {
        listener(event, phase, window, cx);
        return;
    }
    let event = mapped_event(event, factor);
    let previous = window.fast_subtree_scale;
    window.fast_subtree_scale.factor = factor;
    let result = catch_unwind(AssertUnwindSafe(|| {
        listener(
            event
                .downcast_ref::<Event>()
                .expect("same mouse event type"),
            phase,
            window,
            cx,
        )
    }));
    window.fast_subtree_scale = previous;
    if let Err(panic) = result {
        resume_unwind(panic);
    }
}

fn mapped_event(event: &dyn Any, factor: f32) -> Box<dyn Any> {
    macro_rules! map {
        ($type:ty, $value:ident, $body:block) => {
            if let Some(original) = event.downcast_ref::<$type>() {
                let mut $value = original.clone();
                $body
                return Box::new($value);
            }
        };
    }
    map!(crate::MouseDownEvent, value, {
        value.position = value.position / factor;
    });
    map!(crate::MouseUpEvent, value, {
        value.position = value.position / factor;
    });
    map!(crate::MouseMoveEvent, value, {
        value.position = value.position / factor;
    });
    map!(crate::MousePressureEvent, value, {
        value.position = value.position / factor;
    });
    map!(crate::MouseExitEvent, value, {
        value.position = value.position / factor;
    });
    map!(crate::PinchEvent, value, {
        value.position = value.position / factor;
    });
    map!(crate::ScrollEvent, value, {
        value.position = value.position / factor;
        if let crate::ScrollDelta::Pixels(delta) = &mut value.delta {
            *delta = *delta / factor;
        }
    });
    map!(crate::TouchDragEvent, value, {
        value.position = value.position / factor;
        value.start_position = value.start_position / factor;
    });
    map!(crate::LongPressEvent, value, {
        value.position = value.position / factor;
        value.start_position = value.start_position / factor;
    });
    map!(crate::BackGestureEvent, value, {
        value.start_position = value.start_position / factor;
    });
    map!(crate::FileDropEvent, value, {
        match &mut value {
            crate::FileDropEvent::Entered { position, .. }
            | crate::FileDropEvent::Pending { position }
            | crate::FileDropEvent::Submit { position } => *position = *position / factor,
            _ => {}
        }
    });
    unreachable!("all sealed mouse event types are mapped")
}

pub(crate) fn handle_input(
    window: &mut Window,
    focus: &crate::FocusHandle,
    handler: impl crate::InputHandler,
    cx: &App,
) {
    window.invalidator.debug_assert_paint();
    if focus.is_focused(window) {
        let factor = window.fast_subtree_scale.factor;
        let handler: Box<dyn crate::InputHandler> = if factor == 1. {
            Box::new(handler)
        } else {
            Box::new(ScaledInput {
                inner: Box::new(handler),
                factor,
            })
        };
        let asynchronous = window.to_async(cx);
        window.next_frame.input_handlers.push(Some(
            crate::PlatformInputHandler::new(asynchronous, handler).with_focus(focus.id),
        ));
    }
}

struct ScaledInput {
    inner: Box<dyn crate::InputHandler>,
    factor: f32,
}

impl ScaledInput {
    fn bounds(&self, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        Bounds {
            origin: bounds.origin * self.factor,
            size: crate::size(
                bounds.size.width * self.factor,
                bounds.size.height * self.factor,
            ),
        }
    }
}

impl crate::InputHandler for ScaledInput {
    fn selected_text_range(
        &mut self,
        ignore: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<crate::UTF16Selection> {
        self.inner.selected_text_range(ignore, window, cx)
    }
    fn marked_text_range(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<std::ops::Range<usize>> {
        self.inner.marked_text_range(window, cx)
    }
    fn text_for_range(
        &mut self,
        range: std::ops::Range<usize>,
        adjusted: &mut Option<std::ops::Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<String> {
        self.inner.text_for_range(range, adjusted, window, cx)
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<std::ops::Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner.replace_text_in_range(range, text, window, cx);
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<std::ops::Range<usize>>,
        text: &str,
        selection: Option<std::ops::Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner
            .replace_and_mark_text_in_range(range, text, selection, window, cx);
    }
    fn unmark_text(&mut self, window: &mut Window, cx: &mut App) {
        self.inner.unmark_text(window, cx);
    }
    fn paste(&mut self, item: crate::ClipboardItem, window: &mut Window, cx: &mut App) {
        self.inner.paste(item, window, cx);
    }
    fn bounds_for_range(
        &mut self,
        range: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        let bounds = self.inner.bounds_for_range(range, window, cx)?;
        Some(self.bounds(bounds))
    }
    fn selection_bounds_for_range(
        &mut self,
        range: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        self.inner
            .selection_bounds_for_range(range, window, cx)
            .into_iter()
            .map(|bounds| self.bounds(bounds))
            .collect()
    }
    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<usize> {
        self.inner
            .character_index_for_point(position / self.factor, window, cx)
    }
    fn set_selected_text_range(
        &mut self,
        range: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner.set_selected_text_range(range, window, cx);
    }
    fn element_bounds(&mut self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        let bounds = self.inner.element_bounds(window, cx)?;
        Some(self.bounds(bounds))
    }
    fn text_length_utf16(&mut self, window: &mut Window, cx: &mut App) -> Option<usize> {
        self.inner.text_length_utf16(window, cx)
    }
    fn apple_press_and_hold_enabled(&mut self) -> bool {
        self.inner.apple_press_and_hold_enabled()
    }
    fn accepts_text_input(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.inner.accepts_text_input(window, cx)
    }
    fn text_input_editable_range(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<std::ops::Range<usize>> {
        self.inner.text_input_editable_range(window, cx)
    }
    fn prefers_ime_for_printable_keys(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.inner.prefers_ime_for_printable_keys(window, cx)
    }
    fn text_input_configuration(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> crate::TextInputConfiguration {
        self.inner.text_input_configuration(window, cx)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn prepaint_deferred(
    window: &mut Window,
    element: &mut AnyElement,
    view: crate::EntityId,
    rem_size: Pixels,
    offset: Point<Pixels>,
    state: State,
    cx: &mut App,
) {
    scope(
        window,
        state.factor / window.fast_subtree_scale.factor,
        |window| {
            window.with_rendered_view(view, |window| {
                window.with_rem_size(Some(rem_size), |window| {
                    window.with_absolute_element_offset(offset, |window| {
                        element.prepaint(window, cx);
                    });
                });
            });
        },
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_deferred(
    window: &mut Window,
    element: &mut AnyElement,
    view: crate::EntityId,
    rem_size: Pixels,
    mask: Option<ContentMask<Pixels>>,
    state: State,
    cx: &mut App,
) {
    scope(
        window,
        state.factor / window.fast_subtree_scale.factor,
        |window| {
            window.with_rendered_view(view, |window| {
                window.with_content_mask(mask, |window| {
                    window.with_rem_size(Some(rem_size), |window| element.paint(window, cx));
                });
            });
        },
    );
}

pub(crate) fn request_autoscroll(window: &mut Window, bounds: Bounds<Pixels>) {
    window.requested_autoscroll = Some(input_bounds(window, bounds));
}

pub(crate) fn take_autoscroll(window: &mut Window) -> Option<Bounds<Pixels>> {
    let bounds = window.requested_autoscroll.take()?;
    Some(Bounds {
        origin: bounds.origin / window.fast_subtree_scale.factor,
        size: bounds.size / window.fast_subtree_scale.factor,
    })
}
