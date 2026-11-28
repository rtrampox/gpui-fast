use std::{cell::Cell, rc::Rc};

use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, Render, Styled as _, Window, div, point, prelude::*, px,
    rgb, scaled,
};

struct Leaf {
    clicked: Rc<Cell<Option<Point<Pixels>>>>,
}
impl Render for Leaf {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let clicked = self.clicked.clone();
        div()
            .id("leaf")
            .w(px(100.))
            .h(px(80.))
            .flex_shrink_0()
            .bg(rgb(0xff0000))
            .on_mouse_down(MouseButton::Left, move |event, window, _| {
                assert_eq!(event.position, window.mouse_position());
                clicked.set(Some(event.position));
            })
    }
}

struct Example {
    leaf: Entity<Leaf>,
    factor: f32,
    nested: bool,
    deferred: bool,
}
impl Render for Example {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut child = if self.nested {
            scaled(self.leaf.clone(), 0.5).into_any_element()
        } else {
            self.leaf.clone().into_any_element()
        };
        if self.deferred {
            child = gpui::deferred(child).into_any_element();
        }
        div()
            .w(px(200.))
            .h(px(200.))
            .flex()
            .flex_col()
            .items_start()
            .child(scaled(child, self.factor))
            .child(div().size(px(10.)).flex_shrink_0().bg(rgb(0x0000ff)))
    }
}

fn red(window: &Window) -> gpui::Quad {
    window
        .painted_quads()
        .into_iter()
        .find(|quad| quad.background == rgb(0xff0000).into())
        .expect("red subtree was painted")
}
fn near(actual: f32, expected: f32) {
    assert!((actual - expected).abs() <= 0.51, "{actual} != {expected}");
}

#[gpui::test]
fn scale_preserves_layout_and_pointer_coordinates(cx: &mut gpui::TestAppContext) {
    let clicked = Rc::new(Cell::new(None));
    let (view, cx) = cx.add_window_view(|_, cx| {
        let leaf = cx.new(|_| Leaf {
            clicked: clicked.clone(),
        });
        Example {
            leaf,
            factor: 0.5,
            nested: false,
            deferred: false,
        }
    });
    cx.update(|window, cx| {
        window.set_scale_factor(1.);
        window.draw(cx).clear(cx);
        let quad = red(window);
        near(quad.bounds.origin.x.0, 25.);
        near(quad.bounds.origin.y.0, 20.);
        near(quad.bounds.size.width.0, 50.);
        near(quad.bounds.size.height.0, 40.);
        let sibling = window
            .painted_quads()
            .into_iter()
            .find(|quad| quad.background == rgb(0x0000ff).into())
            .unwrap();
        near(sibling.bounds.origin.y.0, 80.);
        assert_eq!(window.scale_factor(), 1.);
    });
    cx.simulate_event(MouseDownEvent {
        position: point(px(10.), px(10.)),
        button: MouseButton::Left,
        ..Default::default()
    });
    assert!(clicked.get().is_none());
    cx.simulate_event(MouseDownEvent {
        position: point(px(30.), px(30.)),
        button: MouseButton::Left,
        ..Default::default()
    });
    assert_eq!(clicked.get(), Some(point(px(60.), px(60.))));
    view.update(cx, |view, cx| {
        view.factor = 0.75;
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        near(red(window).bounds.size.width.0, 75.);
    });
    view.update(cx, |view, cx| {
        view.factor = 1.;
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        near(red(window).bounds.size.width.0, 100.);
    });
}

#[gpui::test]
fn nested_scale_and_deferred_content_use_the_same_transform(cx: &mut gpui::TestAppContext) {
    for deferred in [false, true] {
        let (_, cx) = cx.add_window_view(|_, cx| {
            let leaf = cx.new(|_| Leaf {
                clicked: Rc::new(Cell::new(None)),
            });
            Example {
                leaf,
                factor: 0.5,
                nested: true,
                deferred,
            }
        });
        cx.update(|window, cx| {
            window.set_scale_factor(1.);
            window.draw(cx).clear(cx);
            let quad = red(window);
            near(quad.bounds.origin.x.0, 37.5);
            near(quad.bounds.origin.y.0, 30.);
            near(quad.bounds.size.width.0, 25.);
            near(quad.bounds.size.height.0, 20.);
            assert_eq!(window.scale_factor(), 1.);
        });
    }
}

struct Clipped;
impl Render for Clipped {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size(px(60.)).overflow_hidden().child(scaled(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(100.))
                .h(px(80.))
                .bg(rgb(0xff0000)),
            1.5,
        ))
    }
}

#[gpui::test]
fn ancestor_clip_remains_fixed_under_fractional_display_scaling(cx: &mut gpui::TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Clipped);
    cx.update(|window, cx| {
        window.set_scale_factor(1.5);
        window.draw(cx).clear(cx);
        let quad = red(window);
        near(quad.bounds.size.width.0, 225.);
        near(quad.content_mask.bounds.origin.x.0, 0.);
        near(quad.content_mask.bounds.size.width.0, 90.);
        assert_eq!(window.scale_factor(), 1.5);
    });
}

struct Scrolling {
    delta: Rc<Cell<Option<Point<Pixels>>>>,
    requested: Rc<Cell<Option<gpui::Bounds<Pixels>>>>,
}
impl Render for Scrolling {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let delta = self.delta.clone();
        let requested = self.requested.clone();
        div()
            .p(px(40.))
            .child(scaled(
                div()
                    .id("scrolling")
                    .w(px(100.))
                    .h(px(80.))
                    .on_scroll(move |event, _, _| {
                        if let gpui::ScrollDelta::Pixels(value) = event.delta {
                            delta.set(Some(value));
                        }
                    })
                    .child(
                        gpui::canvas(
                            |bounds, window, _| window.request_autoscroll(bounds),
                            |_, _, _, _| {},
                        )
                        .size_full(),
                    ),
                0.5,
            ))
            .child(gpui::canvas(
                move |_, window, _| requested.set(window.take_autoscroll()),
                |_, _, _, _| {},
            ))
    }
}
#[gpui::test]
fn offset_subtree_normalizes_scroll_and_autoscroll(cx: &mut gpui::TestAppContext) {
    let delta = Rc::new(Cell::new(None));
    let requested = Rc::new(Cell::new(None));
    let (_, cx) = cx.add_window_view(|_, _| Scrolling {
        delta: delta.clone(),
        requested: requested.clone(),
    });
    cx.update(|window, cx| {
        window.set_scale_factor(1.);
        window.draw(cx).clear(cx);
    });
    let bounds = requested.get().expect("ancestor received autoscroll");
    near(f32::from(bounds.origin.x), 65.);
    near(f32::from(bounds.origin.y), 60.);
    near(f32::from(bounds.size.width), 50.);
    near(f32::from(bounds.size.height), 40.);
    cx.simulate_event(gpui::ScrollEvent {
        position: point(px(70.), px(70.)),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(10.))),
        ..Default::default()
    });
    assert_eq!(delta.get(), Some(point(px(0.), px(20.))));
}
