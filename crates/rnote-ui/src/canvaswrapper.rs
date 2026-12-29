// Imports
use crate::{RnAppWindow, RnCanvas, RnContextMenu, canvas::reject_pointer_input};
use adw::prelude::AdwApplicationWindowExt;
use gtk4::{
    CompositeTemplate, CornerType, EventControllerKey, EventControllerLegacy,
    EventControllerMotion, EventControllerScroll, EventControllerScrollFlags, EventSequenceState,
    GestureClick, GestureDrag, GestureLongPress, GestureZoom, PropagationPhase, ScrolledWindow,
    Widget, gdk, glib, glib::clone, graphene, prelude::*, subclass::prelude::*,
};
use once_cell::sync::Lazy;
use rnote_compose::builders::ShapeBuilderType;
use rnote_compose::penevent::ShortcutKey;
use rnote_engine::Camera;
use rnote_engine::ext::GraphenePointExt;
use rnote_engine::pens::PenStyle;
use rnote_engine::pens::pensconfig::selectorconfig::SelectorStyle;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
struct Connections {
    appwindow_block_pinch_zoom_bind: Option<glib::Binding>,
    appwindow_show_scrollbars_bind: Option<glib::Binding>,
    appwindow_inertial_scrolling_bind: Option<glib::Binding>,
    appwindow_righthanded_bind: Option<glib::Binding>,
}

mod imp {
    use super::*;

    #[derive(Debug, CompositeTemplate)]
    #[template(resource = "/com/github/flxzt/rnote/ui/canvaswrapper.ui")]
    pub(crate) struct RnCanvasWrapper {
        pub(super) connections: RefCell<Connections>,
        pub(crate) canvas_touch_drawing_handler: RefCell<Option<glib::SignalHandlerId>>,
        pub(crate) show_scrollbars: Cell<bool>,
        pub(crate) block_pinch_zoom: Cell<bool>,
        pub(crate) inertial_scrolling: Cell<bool>,
        pub(crate) pointer_pos: Cell<Option<na::Vector2<f64>>>,
        pub(crate) last_contextmenu_pos: Cell<Option<na::Vector2<f64>>>,

        pub(crate) pointer_motion_controller: EventControllerMotion,
        pub(crate) canvas_key_controller: EventControllerKey,
        pub(crate) canvas_drag_gesture: GestureDrag,
        pub(crate) canvas_zoom_gesture: GestureZoom,
        pub(crate) canvas_multi_press_gesture: GestureClick,
        pub(crate) canvas_zoom_scroll_controller: EventControllerScroll,
        pub(crate) canvas_mouse_drag_middle_gesture: GestureDrag,
        pub(crate) canvas_mouse_drag_secondary_controller: EventControllerLegacy,
        pub(crate) canvas_alt_drag_gesture: GestureDrag,
        pub(crate) canvas_alt_shift_drag_gesture: GestureDrag,
        pub(crate) touch_two_finger_long_press_gesture: GestureLongPress,
        pub(crate) touch_long_press_gesture: GestureLongPress,

        #[template_child]
        pub(crate) scroller: TemplateChild<ScrolledWindow>,
        #[template_child]
        pub(crate) canvas: TemplateChild<RnCanvas>,
        #[template_child]
        pub(crate) contextmenu: TemplateChild<RnContextMenu>,
    }

    impl Default for RnCanvasWrapper {
        fn default() -> Self {
            let pointer_motion_controller = EventControllerMotion::builder()
                .name("pointer_motion_controller")
                .propagation_phase(PropagationPhase::Capture)
                .build();

            let canvas_key_controller = EventControllerKey::builder()
                .name("canvas_key_controller")
                .propagation_phase(PropagationPhase::Capture)
                .build();

            // This allows touch dragging and dragging with pointer in the empty space around the canvas.
            // All relevant pointer events for drawing are captured and denied for propagation before they arrive at this gesture.
            let canvas_drag_gesture = GestureDrag::builder()
                .name("canvas_drag_gesture")
                .button(gdk::BUTTON_PRIMARY)
                .exclusive(true)
                .propagation_phase(PropagationPhase::Bubble)
                .build();

            let canvas_zoom_gesture = GestureZoom::builder()
                .name("canvas_zoom_gesture")
                .propagation_phase(PropagationPhase::Capture)
                .build();

            let canvas_multi_press_gesture = GestureClick::builder()
                .name("canvas_multi_press_gesture")
                .button(gdk::BUTTON_PRIMARY)
                .exclusive(true)
                .propagation_phase(PropagationPhase::Capture)
                .build();

            let canvas_zoom_scroll_controller = EventControllerScroll::builder()
                .name("canvas_zoom_scroll_controller")
                .propagation_phase(PropagationPhase::Capture)
                .flags(EventControllerScrollFlags::BOTH_AXES)
                .build();

            let canvas_mouse_drag_middle_gesture = GestureDrag::builder()
                .name("canvas_mouse_drag_middle_gesture")
                .button(gdk::BUTTON_MIDDLE)
                .exclusive(true)
                .propagation_phase(PropagationPhase::Bubble)
                .build();

            // Right mouse button (non-stylus) for panning.
            let canvas_mouse_drag_secondary_controller = EventControllerLegacy::builder()
                .name("canvas_mouse_drag_secondary_controller")
                .propagation_phase(PropagationPhase::Capture)
                .build();

            // alt + drag for panning with pointer
            let canvas_alt_drag_gesture = GestureDrag::builder()
                .name("canvas_alt_drag_gesture")
                .button(gdk::BUTTON_PRIMARY)
                .exclusive(true)
                .propagation_phase(PropagationPhase::Capture)
                .build();

            // alt + shift + drag for zooming with pointer
            let canvas_alt_shift_drag_gesture = GestureDrag::builder()
                .name("canvas_alt_shift_drag_gesture")
                .button(gdk::BUTTON_PRIMARY)
                .exclusive(true)
                .propagation_phase(PropagationPhase::Capture)
                .build();

            let touch_two_finger_long_press_gesture = GestureLongPress::builder()
                .name("touch_two_finger_long_press_gesture")
                .touch_only(true)
                .n_points(2)
                // activate a bit quicker
                .delay_factor(0.8)
                .propagation_phase(PropagationPhase::Capture)
                .build();

            let touch_long_press_gesture = GestureLongPress::builder()
                .name("touch_long_press_gesture")
                .touch_only(true)
                .build();

            Self {
                connections: RefCell::new(Connections::default()),
                canvas_touch_drawing_handler: RefCell::new(None),
                show_scrollbars: Cell::new(false),
                block_pinch_zoom: Cell::new(false),
                inertial_scrolling: Cell::new(true),
                pointer_pos: Cell::new(None),
                last_contextmenu_pos: Cell::new(None),

                pointer_motion_controller,
                canvas_key_controller,
                canvas_drag_gesture,
                canvas_zoom_gesture,
                canvas_multi_press_gesture,
                canvas_zoom_scroll_controller,
                canvas_mouse_drag_middle_gesture,
                canvas_mouse_drag_secondary_controller,
                canvas_alt_drag_gesture,
                canvas_alt_shift_drag_gesture,
                touch_two_finger_long_press_gesture,
                touch_long_press_gesture,

                scroller: TemplateChild::<ScrolledWindow>::default(),
                canvas: TemplateChild::<RnCanvas>::default(),
                contextmenu: TemplateChild::<RnContextMenu>::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RnCanvasWrapper {
        const NAME: &'static str = "RnCanvasWrapper";
        type Type = super::RnCanvasWrapper;
        type ParentType = Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for RnCanvasWrapper {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            // Add input controllers
            self.scroller
                .add_controller(self.pointer_motion_controller.clone());
            self.scroller
                .add_controller(self.canvas_key_controller.clone());
            self.scroller
                .add_controller(self.canvas_drag_gesture.clone());
            self.scroller
                .add_controller(self.canvas_zoom_gesture.clone());
            self.scroller
                .add_controller(self.canvas_multi_press_gesture.clone());
            self.scroller
                .add_controller(self.canvas_zoom_scroll_controller.clone());
            self.scroller
                .add_controller(self.canvas_mouse_drag_middle_gesture.clone());
            self.scroller
                .add_controller(self.canvas_mouse_drag_secondary_controller.clone());
            self.scroller
                .add_controller(self.canvas_alt_drag_gesture.clone());
            self.scroller
                .add_controller(self.canvas_alt_shift_drag_gesture.clone());
            self.scroller
                .add_controller(self.touch_two_finger_long_press_gesture.clone());
            self.canvas
                .add_controller(self.touch_long_press_gesture.clone());

            // group
            self.touch_two_finger_long_press_gesture
                .group_with(&self.canvas_zoom_gesture);

            self.setup_input();

            let canvas_touch_drawing_handler = self.canvas.connect_notify_local(
                Some("touch-drawing"),
                clone!(
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |_canvas, _pspec| {
                        // Disable the zoom gesture and kinetic scrolling when touch drawing is enabled.
                        canvaswrapper.imp().canvas_kinetic_scrolling_update();
                        canvaswrapper.imp().canvas_zoom_gesture_update();
                    }
                ),
            );

            self.canvas_touch_drawing_handler
                .replace(Some(canvas_touch_drawing_handler));
        }

        fn dispose(&self) {
            self.obj().disconnect_connections();

            if let Some(handler) = self.canvas_touch_drawing_handler.take() {
                self.canvas.disconnect(handler);
            }

            // the engine task handler needs to be be aborted here,
            // else a reference of the canvas is held forever in the handler causing a memory leak.
            self.canvas.abort_engine_task_handler();

            self.dispose_template();
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }

        fn properties() -> &'static [glib::ParamSpec] {
            static PROPERTIES: Lazy<Vec<glib::ParamSpec>> = Lazy::new(|| {
                vec![
                    glib::ParamSpecBoolean::builder("show-scrollbars")
                        .default_value(false)
                        .build(),
                    glib::ParamSpecBoolean::builder("block-pinch-zoom")
                        .default_value(false)
                        .build(),
                    glib::ParamSpecBoolean::builder("inertial-scrolling")
                        .default_value(true)
                        .build(),
                ]
            });
            PROPERTIES.as_ref()
        }

        fn property(&self, _id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            match pspec.name() {
                "show-scrollbars" => self.show_scrollbars.get().to_value(),
                "block-pinch-zoom" => self.block_pinch_zoom.get().to_value(),
                "inertial-scrolling" => self.inertial_scrolling.get().to_value(),
                _ => unimplemented!(),
            }
        }

        fn set_property(&self, _id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            match pspec.name() {
                "show-scrollbars" => {
                    let show_scrollbars = value
                        .get::<bool>()
                        .expect("The value needs to be of type `bool`");
                    self.show_scrollbars.replace(show_scrollbars);

                    self.scroller.hscrollbar().set_visible(show_scrollbars);
                    self.scroller.vscrollbar().set_visible(show_scrollbars);
                }
                "block-pinch-zoom" => {
                    let block_pinch_zoom = value
                        .get::<bool>()
                        .expect("The value needs to be of type `bool`");
                    self.block_pinch_zoom.replace(block_pinch_zoom);
                    self.canvas_zoom_gesture_update();
                }
                "inertial-scrolling" => {
                    let inertial_scrolling = value
                        .get::<bool>()
                        .expect("The value needs to be of type `bool`");

                    self.inertial_scrolling.replace(inertial_scrolling);
                    self.canvas_kinetic_scrolling_update();
                }
                _ => unimplemented!(),
            }
        }
    }

    impl WidgetImpl for RnCanvasWrapper {}

    impl RnCanvasWrapper {
        fn canvas_zoom_gesture_update(&self) {
            if !self.block_pinch_zoom.get() && !self.canvas.touch_drawing() {
                self.canvas_zoom_gesture
                    .set_propagation_phase(PropagationPhase::Capture);
            } else {
                self.canvas_zoom_gesture
                    .set_propagation_phase(PropagationPhase::None);
            }
        }

        fn canvas_kinetic_scrolling_update(&self) {
            self.scroller.set_kinetic_scrolling(
                !self.canvas.touch_drawing() && self.inertial_scrolling.get(),
            );
        }

        fn workaround_disable_kinetic_scrolling(&self) {
            let scroller = self.scroller.get();
            self.canvas
                .workaround_disable_kinetic_scrolling(Some(&scroller));
        }

        fn workaround_restore_kinetic_scrolling(&self) {
            let scroller = self.scroller.get();
            self.canvas
                .workaround_restore_kinetic_scrolling(Some(&scroller));
        }

        pub(super) fn workaround_cancel_kinetic_scrolling_for_zoom(&self) {
            self.workaround_disable_kinetic_scrolling();
            self.workaround_restore_kinetic_scrolling();
        }

        fn setup_input(&self) {
            let obj = self.obj();

            // Single-key tool switching shortcuts on the canvas key event controller:
            // B -> brush (pen), V -> selector (intersecting path by default, toggles with rectangle),
            // T -> typewriter (text), E -> toggle eraser / brush (pen),
            // R -> shaper (rectangle), O -> shaper (ellipse),
            // L -> shaper (line), A -> shaper (arrow), G -> shaper (grid),
            // ` -> code block.
            // Runs in capture phase on the scroller (before RnCanvas's IM context) so shortcuts can
            // switch away from an idle Typewriter tool, while still letting keys pass through
            // whenever Typewriter is actively editing text or a text entry/dialog has focus.
            {
                enum CanvasToolShortcut {
                    PenStyle(&'static str),
                    ToggleEraser,
                    ToggleSelector,
                    Shaper(ShapeBuilderType),
                }

                self.canvas_key_controller.connect_key_pressed(clone!(
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    #[upgrade_or]
                    glib::Propagation::Proceed,
                    move |_, key, _keycode, modifiers| {
                        let disallowed_modifiers = gdk::ModifierType::CONTROL_MASK
                            | gdk::ModifierType::ALT_MASK
                            | gdk::ModifierType::SUPER_MASK
                            | gdk::ModifierType::META_MASK;
                        if modifiers.intersects(disallowed_modifiers) {
                            return glib::Propagation::Proceed;
                        }

                        let shortcut = match key {
                            gdk::Key::b | gdk::Key::B => CanvasToolShortcut::PenStyle("brush"),
                            gdk::Key::v | gdk::Key::V => CanvasToolShortcut::ToggleSelector,
                            gdk::Key::t | gdk::Key::T => CanvasToolShortcut::PenStyle("typewriter"),
                            gdk::Key::e | gdk::Key::E => CanvasToolShortcut::ToggleEraser,
                            gdk::Key::grave | gdk::Key::dead_grave => {
                                CanvasToolShortcut::PenStyle("codeblock")
                            }
                            gdk::Key::r | gdk::Key::R => {
                                CanvasToolShortcut::Shaper(ShapeBuilderType::Rectangle)
                            }
                            gdk::Key::o | gdk::Key::O => {
                                CanvasToolShortcut::Shaper(ShapeBuilderType::Ellipse)
                            }
                            gdk::Key::l | gdk::Key::L => {
                                CanvasToolShortcut::Shaper(ShapeBuilderType::Line)
                            }
                            gdk::Key::a | gdk::Key::A => {
                                CanvasToolShortcut::Shaper(ShapeBuilderType::Arrow)
                            }
                            gdk::Key::g | gdk::Key::G => {
                                CanvasToolShortcut::Shaper(ShapeBuilderType::Grid)
                            }
                            _ => return glib::Propagation::Proceed,
                        };

                        let Some(appwindow) = canvaswrapper.root().and_downcast::<RnAppWindow>()
                        else {
                            return glib::Propagation::Proceed;
                        };

                        if !appwindow.is_active() || appwindow.visible_dialog().is_some() {
                            return glib::Propagation::Proceed;
                        }

                        if let Some(focus_widget) = GtkWindowExt::focus(&appwindow)
                            && widget_is_text_input_or_dialog(&focus_widget)
                        {
                            return glib::Propagation::Proceed;
                        }

                        let canvas = canvaswrapper.canvas();
                        if canvas.engine_ref().is_typewriter_editing() {
                            return glib::Propagation::Proceed;
                        }

                        match shortcut {
                            CanvasToolShortcut::PenStyle(target_pen_style) => {
                                if let Err(e) = canvaswrapper.activate_action(
                                    "win.pen-style",
                                    Some(&target_pen_style.to_variant()),
                                ) {
                                    tracing::error!(
                                        "Activating win.pen-style::{target_pen_style} failed, Err: {e:?}"
                                    );
                                    return glib::Propagation::Proceed;
                                }
                            }
                            CanvasToolShortcut::ToggleEraser => {
                                let target_pen_style =
                                    if canvas.engine_ref().current_pen_style_w_override()
                                        == PenStyle::Eraser
                                    {
                                        "brush"
                                    } else {
                                        "eraser"
                                    };
                                if let Err(e) = canvaswrapper.activate_action(
                                    "win.pen-style",
                                    Some(&target_pen_style.to_variant()),
                                ) {
                                    tracing::error!(
                                        "Activating win.pen-style::{target_pen_style} failed, Err: {e:?}"
                                    );
                                    return glib::Propagation::Proceed;
                                }
                            }
                            CanvasToolShortcut::ToggleSelector => {
                                let already_selector =
                                    canvas.engine_ref().current_pen_style_w_override()
                                        == PenStyle::Selector;
                                let target_style = if already_selector
                                    && appwindow
                                        .engine_config()
                                        .read()
                                        .pens_config
                                        .selector_config
                                        .style
                                        == SelectorStyle::IntersectingPath
                                {
                                    SelectorStyle::Rectangle
                                } else {
                                    SelectorStyle::IntersectingPath
                                };

                                appwindow
                                    .engine_config()
                                    .write()
                                    .pens_config
                                    .selector_config
                                    .style = target_style;
                                appwindow
                                    .overlays()
                                    .penssidebar()
                                    .selector_page()
                                    .set_selector_style(target_style);

                                if let Err(e) = canvaswrapper.activate_action(
                                    "win.pen-style",
                                    Some(&"selector".to_variant()),
                                ) {
                                    tracing::error!(
                                        "Activating win.pen-style::selector failed, Err: {e:?}"
                                    );
                                    return glib::Propagation::Proceed;
                                }
                            }
                            CanvasToolShortcut::Shaper(builder_type) => {
                                appwindow
                                    .engine_config()
                                    .write()
                                    .pens_config
                                    .shaper_config
                                    .builder_type = builder_type;
                                appwindow
                                    .overlays()
                                    .penssidebar()
                                    .shaper_page()
                                    .set_shapebuildertype(builder_type);

                                let already_shaper =
                                    canvas.engine_ref().current_pen_style_w_override()
                                        == PenStyle::Shaper;

                                if let Err(e) = canvaswrapper
                                    .activate_action("win.pen-style", Some(&"shaper".to_variant()))
                                {
                                    tracing::error!(
                                        "Activating win.pen-style::shaper failed, Err: {e:?}"
                                    );
                                    return glib::Propagation::Proceed;
                                }

                                if already_shaper {
                                    let widget_flags =
                                        canvas.engine_mut().reinstall_pen_current_style();
                                    appwindow.handle_widget_flags(widget_flags, &canvas);
                                }
                            }
                        }

                        glib::Propagation::Stop
                    }
                ));
            }

            {
                self.pointer_motion_controller.connect_motion(clone!(
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |_, x, y| {
                        canvaswrapper.imp().pointer_pos.set(Some(na::vector![x, y]));
                    }
                ));

                self.pointer_motion_controller.connect_leave(clone!(
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |_| {
                        canvaswrapper.imp().pointer_pos.set(None);
                    }
                ));
            }

            // Zoom on plain discrete mouse wheel scroll; let touchpad two-finger scrolling
            // navigate the board via ScrolledWindow; scroll vertically with <ctrl> + mouse wheel
            // (and horizontally with <shift> + scroll or <ctrl> + <shift> + scroll).
            {
                const TOUCHPAD_SCROLL_GRACE: Duration = Duration::from_millis(250);
                let in_touchpad_sequence = Rc::new(Cell::new(false));
                let last_touchpad_scroll: Rc<Cell<Option<Instant>>> = Rc::new(Cell::new(None));

                self.canvas_zoom_scroll_controller
                    .connect_scroll_begin(clone!(
                        #[strong]
                        in_touchpad_sequence,
                        #[strong]
                        last_touchpad_scroll,
                        move |_| {
                            in_touchpad_sequence.set(true);
                            last_touchpad_scroll.set(Some(Instant::now()));
                        }
                    ));

                self.canvas_zoom_scroll_controller
                    .connect_scroll_end(clone!(
                        #[strong]
                        in_touchpad_sequence,
                        #[strong]
                        last_touchpad_scroll,
                        move |_| {
                            in_touchpad_sequence.set(false);
                            last_touchpad_scroll.set(Some(Instant::now()));
                        }
                    ));

                self.canvas_zoom_scroll_controller.connect_scroll(clone!(
                    #[strong]
                    in_touchpad_sequence,
                    #[strong]
                    last_touchpad_scroll,
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    #[upgrade_or]
                    glib::Propagation::Proceed,
                    move |controller, dx, dy| {
                        let modifiers = controller.current_event_state();
                        let unit = controller.unit();
                        let event = controller.current_event();
                        let is_touchpad_device = event
                            .as_ref()
                            .and_then(|e| e.device())
                            .is_some_and(|d| d.source() == gdk::InputSource::Touchpad);
                        let is_scroll_stop = event
                            .as_ref()
                            .and_then(|e| e.downcast_ref::<gdk::ScrollEvent>())
                            .is_some_and(|se| se.is_stop());
                        let has_fractional_delta = (dx != 0.0 && dx.fract().abs() > 1e-4)
                            || (dy != 0.0 && dy.fract().abs() > 1e-4);
                        let has_horizontal_delta = dx != 0.0;
                        let now = Instant::now();

                        let is_touchpad_event = in_touchpad_sequence.get()
                            || is_touchpad_device
                            || unit == gdk::ScrollUnit::Surface
                            || is_scroll_stop
                            || has_fractional_delta
                            || has_horizontal_delta;

                        if is_touchpad_event {
                            last_touchpad_scroll.set(Some(now));
                        }

                        let in_touchpad_grace = last_touchpad_scroll.get().is_some_and(|t| {
                            now.saturating_duration_since(t) <= TOUCHPAD_SCROLL_GRACE
                        });

                        if is_touchpad_event || in_touchpad_grace {
                            return glib::Propagation::Proceed;
                        }

                        if dy == 0.0 {
                            return glib::Propagation::Proceed;
                        }

                        if modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
                            let adj = if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
                                canvaswrapper.scroller().hadjustment()
                            } else {
                                canvaswrapper.scroller().vadjustment()
                            };
                            let delta = match unit {
                                gdk::ScrollUnit::Surface => dy,
                                _ => dy * adj.page_size().powf(2.0 / 3.0),
                            };
                            let max_value = (adj.upper() - adj.page_size()).max(adj.lower());
                            let new_value = (adj.value() + delta).clamp(adj.lower(), max_value);
                            adj.set_value(new_value);

                            return glib::Propagation::Stop;
                        }

                        if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
                            return glib::Propagation::Proceed;
                        }

                        // workaround for https://gitlab.gnome.org/GNOME/gtk/-/issues/187
                        canvaswrapper
                            .imp()
                            .workaround_cancel_kinetic_scrolling_for_zoom();

                        let canvas = canvaswrapper.canvas();
                        let old_zoom = canvas.engine_ref().camera.total_zoom();
                        let new_zoom = if dy < 0.0 {
                            old_zoom * (1.0 - dy * RnCanvas::ZOOM_SCROLL_STEP)
                        } else {
                            old_zoom * (1.0 / (1.0 + dy * RnCanvas::ZOOM_SCROLL_STEP))
                        };

                        if (Camera::ZOOM_MIN..=Camera::ZOOM_MAX).contains(&new_zoom) {
                            let camera_offset = canvas.engine_ref().camera.offset();
                            let camera_size = canvas.engine_ref().camera.size();
                            let screen_offset = canvaswrapper
                                .imp()
                                .pointer_pos
                                .get()
                                .map(|p| {
                                    let p = canvaswrapper
                                        .compute_point(&canvas, &graphene::Point::from_na_vec(p))
                                        .unwrap();
                                    p.to_na_vec()
                                })
                                .unwrap_or_else(|| camera_size * 0.5);
                            let new_camera_offset = (((camera_offset + screen_offset) / old_zoom)
                                * new_zoom)
                                - screen_offset;

                            let mut widget_flags = canvas.engine_mut().zoom_w_timeout(new_zoom);
                            widget_flags |= canvas
                                .engine_mut()
                                .camera_set_offset_expand(new_camera_offset);
                            canvas.emit_handle_widget_flags(widget_flags);
                        }

                        glib::Propagation::Stop
                    }
                ));
            }

            // Drag canvas gesture
            {
                let touch_drag_start = Rc::new(Cell::new(na::vector![0.0, 0.0]));

                self.canvas_drag_gesture.connect_drag_begin(clone!(
                    #[strong]
                    touch_drag_start,
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |_, _, _| {
                        // We don't claim the sequence, because we we want to allow touch zooming.
                        // When the zoom gesture is recognized, it claims it and denies this touch drag gesture.

                        touch_drag_start.set(canvaswrapper.canvas().engine_ref().camera.offset());
                    }
                ));
                self.canvas_drag_gesture.connect_drag_update(clone!(
                    #[strong]
                    touch_drag_start,
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |_, x, y| {
                        let canvas = canvaswrapper.canvas();
                        let new_offset = touch_drag_start.get() - na::vector![x, y];
                        let widget_flags = canvas.engine_mut().camera_set_offset_expand(new_offset);
                        canvas.emit_handle_widget_flags(widget_flags);
                    }
                ));
                self.canvas_drag_gesture.connect_drag_end(clone!(
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |_, _, _| {
                        let widget_flags = canvaswrapper
                            .canvas()
                            .engine_mut()
                            .update_rendering_current_viewport();
                        canvaswrapper
                            .canvas()
                            .emit_handle_widget_flags(widget_flags);
                    }
                ));
            }

            // Move Canvas with middle mouse button
            {
                let mouse_drag_start = Rc::new(Cell::new(na::vector![0.0, 0.0]));

                self.canvas_mouse_drag_middle_gesture
                    .connect_drag_begin(clone!(
                        #[strong]
                        mouse_drag_start,
                        #[weak(rename_to=canvaswrapper)]
                        obj,
                        move |_, _, _| {
                            mouse_drag_start
                                .set(canvaswrapper.canvas().engine_ref().camera.offset());
                        }
                    ));
                self.canvas_mouse_drag_middle_gesture
                    .connect_drag_update(clone!(
                        #[strong]
                        mouse_drag_start,
                        #[weak(rename_to=canvaswrapper)]
                        obj,
                        move |_, x, y| {
                            let canvas = canvaswrapper.canvas();
                            let new_offset = mouse_drag_start.get() - na::vector![x, y];
                            let widget_flags =
                                canvas.engine_mut().camera_set_offset_expand(new_offset);
                            canvas.emit_handle_widget_flags(widget_flags);
                        }
                    ));
                self.canvas_mouse_drag_middle_gesture
                    .connect_drag_end(clone!(
                        #[weak(rename_to=canvaswrapper)]
                        obj,
                        move |_, _, _| {
                            let widget_flags = canvaswrapper
                                .canvas()
                                .engine_mut()
                                .update_rendering_current_viewport();
                            canvaswrapper
                                .canvas()
                                .emit_handle_widget_flags(widget_flags);
                        }
                    ));
            }

            // Pan with right mouse button (non-stylus; stylus secondary button keeps its shortcut role)
            {
                #[derive(Clone, Copy)]
                struct SecondaryDragState {
                    start_pos: na::Vector2<f64>,
                    start_offset: na::Vector2<f64>,
                }

                let drag_state: Rc<Cell<Option<SecondaryDragState>>> = Rc::new(Cell::new(None));

                self.canvas_mouse_drag_secondary_controller
                    .connect_event(clone!(
                        #[strong]
                        drag_state,
                        #[weak(rename_to=canvaswrapper)]
                        obj,
                        #[upgrade_or]
                        glib::Propagation::Proceed,
                        move |_, event| {
                            // Do not intercept stylus buttons
                            if event.device_tool().is_some() {
                                return glib::Propagation::Proceed;
                            }

                            match event.event_type() {
                                gdk::EventType::ButtonPress => {
                                    let Some(button_event) =
                                        event.downcast_ref::<gdk::ButtonEvent>()
                                    else {
                                        return glib::Propagation::Proceed;
                                    };
                                    if button_event.button() == gdk::BUTTON_SECONDARY {
                                        let Some((x, y)) = event.position() else {
                                            return glib::Propagation::Proceed;
                                        };
                                        let start_offset =
                                            canvaswrapper.canvas().engine_ref().camera.offset();
                                        drag_state.set(Some(SecondaryDragState {
                                            start_pos: na::vector![x, y],
                                            start_offset,
                                        }));
                                        glib::Propagation::Stop
                                    } else {
                                        drag_state.set(None);
                                        glib::Propagation::Proceed
                                    }
                                }
                                gdk::EventType::MotionNotify => {
                                    let Some(state) = drag_state.get() else {
                                        return glib::Propagation::Proceed;
                                    };
                                    let Some((x, y)) = event.position() else {
                                        return glib::Propagation::Proceed;
                                    };
                                    let canvas = canvaswrapper.canvas();
                                    let delta = na::vector![x, y] - state.start_pos;
                                    let new_offset = state.start_offset - delta;
                                    let widget_flags =
                                        canvas.engine_mut().camera_set_offset_expand(new_offset);
                                    canvas.emit_handle_widget_flags(widget_flags);
                                    glib::Propagation::Stop
                                }
                                gdk::EventType::ButtonRelease => {
                                    if drag_state.get().is_none() {
                                        return glib::Propagation::Proceed;
                                    }
                                    let Some(button_event) =
                                        event.downcast_ref::<gdk::ButtonEvent>()
                                    else {
                                        return glib::Propagation::Proceed;
                                    };
                                    if button_event.button() == gdk::BUTTON_SECONDARY {
                                        drag_state.set(None);
                                        let widget_flags = canvaswrapper
                                            .canvas()
                                            .engine_mut()
                                            .update_rendering_current_viewport();
                                        canvaswrapper
                                            .canvas()
                                            .emit_handle_widget_flags(widget_flags);
                                        glib::Propagation::Stop
                                    } else {
                                        glib::Propagation::Proceed
                                    }
                                }
                                gdk::EventType::GrabBroken => {
                                    if drag_state.take().is_some() {
                                        let widget_flags = canvaswrapper
                                            .canvas()
                                            .engine_mut()
                                            .update_rendering_current_viewport();
                                        canvaswrapper
                                            .canvas()
                                            .emit_handle_widget_flags(widget_flags);
                                    }
                                    glib::Propagation::Proceed
                                }
                                _ => glib::Propagation::Proceed,
                            }
                        }
                    ));
            }

            // Canvas gesture zooming with dragging
            {
                let prev_scale = Rc::new(Cell::new(1_f64));
                let zoom_begin = Rc::new(Cell::new(1_f64));
                let new_zoom = Rc::new(Cell::new(1.0));
                let bbcenter_begin: Rc<Cell<Option<na::Vector2<f64>>>> = Rc::new(Cell::new(None));
                let offset_begin = Rc::new(Cell::new(na::vector![0.0, 0.0]));

                self.canvas_zoom_gesture.connect_begin(clone!(
                    #[strong]
                    zoom_begin,
                    #[strong]
                    new_zoom,
                    #[strong]
                    prev_scale,
                    #[strong]
                    bbcenter_begin,
                    #[strong]
                    offset_begin,
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |gesture, _| {
                        gesture.set_state(EventSequenceState::Claimed);

                        // workaround for https://gitlab.gnome.org/GNOME/gtk/-/issues/187
                        canvaswrapper.imp().workaround_disable_kinetic_scrolling();

                        let current_zoom = canvaswrapper.canvas().engine_ref().camera.total_zoom();

                        zoom_begin.set(current_zoom);
                        new_zoom.set(current_zoom);
                        prev_scale.set(1.0);

                        bbcenter_begin.set(
                            gesture
                                .bounding_box_center()
                                .map(|(x, y)| na::vector![x, y]),
                        );
                        offset_begin.set(canvaswrapper.canvas().engine_ref().camera.offset());
                    }
                ));

                self.canvas_zoom_gesture.connect_scale_changed(clone!(
                    #[strong]
                    zoom_begin,
                    #[strong]
                    new_zoom,
                    #[strong]
                    prev_scale,
                    #[strong]
                    bbcenter_begin,
                    #[strong]
                    offset_begin,
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |gesture, scale| {
                        let canvas = canvaswrapper.canvas();

                        if (Camera::ZOOM_MIN..=Camera::ZOOM_MAX)
                            .contains(&(zoom_begin.get() * scale))
                        {
                            new_zoom.set(zoom_begin.get() * scale);
                            prev_scale.set(scale);
                        }

                        let mut widget_flags = canvas.engine_mut().zoom_w_timeout(new_zoom.get());

                        if let Some(bbcenter_current) = gesture
                            .bounding_box_center()
                            .map(|(x, y)| na::vector![x, y])
                        {
                            let bbcenter_begin = if let Some(bbcenter_begin) = bbcenter_begin.get()
                            {
                                bbcenter_begin
                            } else {
                                // Set the center if not set by gesture begin handler
                                bbcenter_begin.set(Some(bbcenter_current));
                                bbcenter_current
                            };
                            let bbcenter_delta =
                                bbcenter_current - bbcenter_begin * prev_scale.get();
                            let new_offset = offset_begin.get() * prev_scale.get() - bbcenter_delta;
                            widget_flags |=
                                canvas.engine_mut().camera_set_offset_expand(new_offset);
                        }

                        canvas.emit_handle_widget_flags(widget_flags);
                    }
                ));

                self.canvas_zoom_gesture.connect_end(clone!(
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |_gesture, _event_sequence| {
                        // workaround for https://gitlab.gnome.org/GNOME/gtk/-/issues/187
                        canvaswrapper.imp().workaround_restore_kinetic_scrolling();

                        let widget_flags = canvaswrapper
                            .canvas()
                            .engine_mut()
                            .update_rendering_current_viewport();
                        canvaswrapper
                            .canvas()
                            .emit_handle_widget_flags(widget_flags);
                    }
                ));

                self.canvas_zoom_gesture.connect_cancel(clone!(
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |gesture, _event_sequence| {
                        gesture.set_state(EventSequenceState::Denied);

                        // workaround for https://gitlab.gnome.org/GNOME/gtk/-/issues/187
                        canvaswrapper.imp().workaround_restore_kinetic_scrolling();

                        let widget_flags = canvaswrapper
                            .canvas()
                            .engine_mut()
                            .update_rendering_current_viewport();
                        canvaswrapper
                            .canvas()
                            .emit_handle_widget_flags(widget_flags);
                    }
                ));
            }

            // Pan with alt + drag
            {
                let offset_start = Rc::new(Cell::new(na::Vector2::<f64>::zeros()));

                self.canvas_alt_drag_gesture.connect_drag_begin(clone!(
                    #[strong]
                    offset_start,
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |gesture, _, _| {
                        let modifiers = gesture.current_event_state();

                        // At the start BUTTON1_MASK is not included
                        if modifiers.contains(gdk::ModifierType::ALT_MASK)
                            && !modifiers.contains(gdk::ModifierType::SHIFT_MASK)
                        {
                            gesture.set_state(EventSequenceState::Claimed);
                            offset_start.set(canvaswrapper.canvas().engine_ref().camera.offset());
                        } else {
                            gesture.set_state(EventSequenceState::Denied);
                        }
                    }
                ));

                self.canvas_alt_drag_gesture.connect_drag_update(clone!(
                    #[strong]
                    offset_start,
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |_, offset_x, offset_y| {
                        let canvas = canvaswrapper.canvas();
                        let new_offset = offset_start.get() - na::vector![offset_x, offset_y];
                        let widget_flags = canvas.engine_mut().camera_set_offset_expand(new_offset);
                        canvas.emit_handle_widget_flags(widget_flags);
                    }
                ));

                self.canvas_alt_drag_gesture.connect_drag_end(clone!(
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |_, _, _| {
                        let widget_flags = canvaswrapper
                            .canvas()
                            .engine_mut()
                            .update_rendering_current_viewport();
                        canvaswrapper
                            .canvas()
                            .emit_handle_widget_flags(widget_flags);
                    }
                ));
            }

            // Double press to select word, triple press to select line
            {
                self.canvas_multi_press_gesture.connect_pressed(clone!(
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |signal, n_press, _, _| {
                        // cycle through 0, 1, 2 - single, double, triple press
                        let action = (n_press - 1) % 3;

                        if action <= 0 {
                            // Single press or invalid press count
                            return;
                        }

                        let canvas = canvaswrapper.canvas();

                        if signal.current_event().is_none_or(|event| {
                            reject_pointer_input(&event, canvas.touch_drawing())
                        }) {
                            // Reject certain kinds of input (same behavior as canvas)
                            return;
                        }

                        match action {
                            // Double press
                            1 => canvas.engine_mut().text_select_closest_word(),
                            // Triple press
                            2 => canvas.engine_mut().text_select_closest_line(),
                            _ => unreachable!(),
                        }
                    }
                ));
            }

            // Zoom with alt + shift + drag
            {
                let zoom_begin = Rc::new(Cell::new(1_f64));
                let prev_offset = Rc::new(Cell::new(na::Vector2::<f64>::zeros()));

                self.canvas_alt_shift_drag_gesture
                    .connect_drag_begin(clone!(
                        #[strong]
                        zoom_begin,
                        #[strong]
                        prev_offset,
                        #[weak(rename_to=canvaswrapper)]
                        obj,
                        move |gesture, _, _| {
                            let modifiers = gesture.current_event_state();

                            // At the start BUTTON1_MASK is not included
                            if modifiers.contains(gdk::ModifierType::ALT_MASK)
                                && modifiers.contains(gdk::ModifierType::SHIFT_MASK)
                            {
                                gesture.set_state(EventSequenceState::Claimed);

                                // workaround for https://gitlab.gnome.org/GNOME/gtk/-/issues/187
                                canvaswrapper.imp().workaround_disable_kinetic_scrolling();

                                let current_zoom =
                                    canvaswrapper.canvas().engine_ref().camera.total_zoom();
                                zoom_begin.set(current_zoom);
                                prev_offset.set(na::Vector2::<f64>::zeros());
                            } else {
                                gesture.set_state(EventSequenceState::Denied);
                            }
                        }
                    ));

                self.canvas_alt_shift_drag_gesture
                    .connect_drag_update(clone!(
                        #[strong]
                        prev_offset,
                        #[weak(rename_to=canvaswrapper)]
                        obj,
                        move |_, offset_x, offset_y| {
                            let canvas = canvaswrapper.canvas();
                            let new_offset = na::vector![offset_x, offset_y];
                            let current_total_zoom =
                                canvaswrapper.canvas().engine_ref().camera.total_zoom();
                            // drag down zooms out, drag up zooms in
                            let new_zoom = current_total_zoom
                                * (1.0
                                    - (new_offset[1] - prev_offset.get()[1])
                                        * Camera::DRAG_ZOOM_MAGN_ZOOM_FACTOR);

                            if (Camera::ZOOM_MIN..=Camera::ZOOM_MAX).contains(&new_zoom) {
                                let viewport_center = canvas.engine_ref().camera.viewport_center();

                                let mut widget_flags = canvas.engine_mut().zoom_w_timeout(new_zoom);
                                widget_flags |= canvas
                                    .engine_mut()
                                    .camera
                                    .set_viewport_center(viewport_center);
                                widget_flags |= canvas.engine_mut().doc_expand_autoexpand();
                                canvas.emit_handle_widget_flags(widget_flags);
                            }

                            prev_offset.set(new_offset);
                        }
                    ));

                self.canvas_alt_shift_drag_gesture.connect_drag_end(clone!(
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |_, _, _| {
                        // workaround for https://gitlab.gnome.org/GNOME/gtk/-/issues/187
                        canvaswrapper.imp().workaround_restore_kinetic_scrolling();

                        let widget_flags = canvaswrapper
                            .canvas()
                            .engine_mut()
                            .update_rendering_current_viewport();
                        canvaswrapper
                            .canvas()
                            .emit_handle_widget_flags(widget_flags);
                    }
                ));
            }

            {
                // Shortcut with touch two-finger long-press.
                self.touch_two_finger_long_press_gesture
                    .connect_pressed(clone!(
                        #[weak(rename_to=canvaswrapper)]
                        obj,
                        move |_gesture, _, _| {
                            let (_, widget_flags) = canvaswrapper
                                .canvas()
                                .engine_mut()
                                .handle_pressed_shortcut_key(
                                    ShortcutKey::TouchTwoFingerLongPress,
                                    Instant::now(),
                                );
                            canvaswrapper
                                .canvas()
                                .emit_handle_widget_flags(widget_flags);
                        }
                    ));
            }

            {
                // Context menu
                self.touch_long_press_gesture.connect_pressed(clone!(
                    #[weak(rename_to=canvaswrapper)]
                    obj,
                    move |_gesture, x, y| {
                        let popover = canvaswrapper.contextmenu().popover();
                        canvaswrapper
                            .imp()
                            .last_contextmenu_pos
                            .set(Some(na::vector![x, y]));
                        popover
                            .set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 4, 4)));
                        popover.popup();
                    }
                ));
            }
        }
    }
}

glib::wrapper! {
    pub(crate) struct RnCanvasWrapper(ObjectSubclass<imp::RnCanvasWrapper>)
        @extends Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Default for RnCanvasWrapper {
    fn default() -> Self {
        Self::new()
    }
}

impl RnCanvasWrapper {
    pub(crate) fn new() -> Self {
        glib::Object::new()
    }

    #[allow(unused)]
    pub(crate) fn show_scrollbars(&self) -> bool {
        self.property::<bool>("show-scrollbars")
    }

    #[allow(unused)]
    pub(crate) fn set_show_scrollbars(&self, show_scrollbars: bool) {
        self.set_property("show-scrollbars", show_scrollbars.to_value());
    }
    #[allow(unused)]
    pub(crate) fn block_pinch_zoom(&self) -> bool {
        self.property::<bool>("block-pinch-zoom")
    }

    #[allow(unused)]
    pub(crate) fn set_block_pinch_zoom(&self, block_pinch_zoom: bool) {
        self.set_property("block-pinch-zoom", block_pinch_zoom);
    }

    #[allow(unused)]
    pub(crate) fn inertial_scrolling(&self) -> bool {
        self.property::<bool>("inertial-scrolling")
    }

    #[allow(unused)]
    pub(crate) fn set_inertial_scrolling(&self, inertial_scrolling: bool) {
        self.set_property("inertial-scrolling", inertial_scrolling);
    }

    pub(crate) fn pointer_pos(&self) -> Option<na::Vector2<f64>> {
        self.imp().pointer_pos.get()
    }

    pub(crate) fn last_contextmenu_pos(&self) -> Option<na::Vector2<f64>> {
        self.imp().last_contextmenu_pos.get()
    }

    pub(crate) fn scroller(&self) -> ScrolledWindow {
        self.imp().scroller.get()
    }

    pub(crate) fn workaround_cancel_kinetic_scrolling_for_zoom(&self) {
        self.imp().workaround_cancel_kinetic_scrolling_for_zoom();
    }

    pub(crate) fn canvas(&self) -> RnCanvas {
        self.imp().canvas.get()
    }

    pub(crate) fn contextmenu(&self) -> RnContextMenu {
        self.imp().contextmenu.get()
    }

    /// Initializes for the given appwindow. Usually `init()` is only called once,
    /// but because this widget can be moved across appwindows through tabs,
    /// this function also disconnects and replaces all existing old connections
    ///
    /// The same method of the canvas child is chained up in here.
    pub(crate) fn init_reconnect(&self, appwindow: &RnAppWindow) {
        self.imp().canvas.init_reconnect(appwindow);

        let appwindow_block_pinch_zoom_bind = appwindow
            .bind_property("block-pinch-zoom", self, "block_pinch_zoom")
            .sync_create()
            .build();

        let appwindow_show_scrollbars_bind = appwindow
            .sidebar()
            .settings_panel()
            .general_show_scrollbars_row()
            .bind_property("active", self, "show-scrollbars")
            .sync_create()
            .build();

        let appwindow_inertial_scrolling_bind = appwindow
            .sidebar()
            .settings_panel()
            .general_inertial_scrolling_row()
            .bind_property("active", self, "inertial-scrolling")
            .sync_create()
            .build();

        let appwindow_righthanded_bind = appwindow
            .bind_property("righthanded", &self.scroller(), "window-placement")
            .transform_to(|_, righthanded: bool| {
                if righthanded {
                    Some(CornerType::BottomRight)
                } else {
                    Some(CornerType::BottomLeft)
                }
            })
            .sync_create()
            .build();

        let mut connections = self.imp().connections.borrow_mut();
        if let Some(old) = connections
            .appwindow_block_pinch_zoom_bind
            .replace(appwindow_block_pinch_zoom_bind)
        {
            old.unbind()
        }
        if let Some(old) = connections
            .appwindow_show_scrollbars_bind
            .replace(appwindow_show_scrollbars_bind)
        {
            old.unbind();
        }
        if let Some(old) = connections
            .appwindow_inertial_scrolling_bind
            .replace(appwindow_inertial_scrolling_bind)
        {
            old.unbind();
        }
        if let Some(old) = connections
            .appwindow_righthanded_bind
            .replace(appwindow_righthanded_bind)
        {
            old.unbind();
        }
    }

    /// This disconnects all connections with references to external objects,
    /// to prepare moving the widget to another appwindow.
    ///
    /// The same method of the canvas child is chained up in here.
    pub(crate) fn disconnect_connections(&self) {
        self.canvas().disconnect_connections();

        let mut connections = self.imp().connections.borrow_mut();
        if let Some(old) = connections.appwindow_block_pinch_zoom_bind.take() {
            old.unbind();
        }
        if let Some(old) = connections.appwindow_show_scrollbars_bind.take() {
            old.unbind();
        }
        if let Some(old) = connections.appwindow_inertial_scrolling_bind.take() {
            old.unbind();
        }
        if let Some(old) = connections.appwindow_righthanded_bind.take() {
            old.unbind();
        }
    }

    /// When the widget is the child of a tab page, we want to connect the title, icons, ..
    ///
    /// disconnects existing connections to old tab pages.
    ///
    /// The same method of the canvas child is chained up in here.
    pub(crate) fn connect_to_tab_page(&self, page: &adw::TabPage) {
        self.canvas().connect_to_tab_page(page);
    }
}

fn widget_is_text_input_or_dialog(widget: &Widget) -> bool {
    widget.is::<gtk4::Editable>()
        || widget.is::<gtk4::TextView>()
        || widget.ancestor(gtk4::Editable::static_type()).is_some()
        || widget.ancestor(gtk4::TextView::static_type()).is_some()
        || widget.ancestor(adw::Dialog::static_type()).is_some()
        || widget.ancestor(gtk4::Popover::static_type()).is_some()
}
