// Imports
use super::PenBehaviour;
use super::PenStyle;
use super::pensconfig::brushconfig::BrushStyle;
use crate::engine::{EngineView, EngineViewMut};
use crate::store::StrokeKey;
use crate::strokes::BrushStroke;
use crate::strokes::Stroke;
use crate::{DrawableOnDoc, WidgetFlags};
use p2d::bounding_volume::{Aabb, BoundingVolume};
use piet::RenderContext;
use rnote_compose::Constraints;
use rnote_compose::PenPath;
use rnote_compose::Style;
use rnote_compose::builders::buildable::{Buildable, BuilderCreator, BuilderProgress};
use rnote_compose::builders::{
    PenPathBuilderType, PenPathCurvedBuilder, PenPathModeledBuilder, PenPathSimpleBuilder,
};
use rnote_compose::eventresult::{EventPropagation, EventResult};
use rnote_compose::penevent::{ModifierKey, PenEvent, PenProgress};
use rnote_compose::penpath::{Element, Segment};
use rnote_compose::style::Composer;
use std::collections::HashSet;
use std::time::Instant;

#[derive(Debug)]
enum BrushState {
    Idle,
    Drawing {
        path_builder: Box<dyn Buildable<Emit = Segment>>,
        current_stroke_key: StrokeKey,
        preview_style: Style,
        /// Active straight-line segment `(anchor, current_end)` while Shift is held.
        straight_line: Option<(Element, Element)>,
    },
}

#[derive(Debug)]
pub struct Brush {
    state: BrushState,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            state: BrushState::Idle,
        }
    }
}

impl PenBehaviour for Brush {
    fn init(&mut self, _engine_view: &EngineView) -> WidgetFlags {
        WidgetFlags::default()
    }

    fn deinit(&mut self) -> WidgetFlags {
        WidgetFlags::default()
    }

    fn style(&self) -> PenStyle {
        PenStyle::Brush
    }

    fn update_state(&mut self, _engine_view: &mut EngineViewMut) -> WidgetFlags {
        WidgetFlags::default()
    }

    fn handle_event(
        &mut self,
        event: PenEvent,
        now: Instant,
        engine_view: &mut EngineViewMut,
    ) -> (EventResult<PenProgress>, WidgetFlags) {
        let mut widget_flags = WidgetFlags::default();

        let event_result = match (&mut self.state, event) {
            (
                BrushState::Idle,
                PenEvent::Down {
                    element,
                    modifier_keys,
                },
            ) => {
                if !element.filter_by_bounds(
                    engine_view
                        .document
                        .bounds()
                        .loosened(Self::INPUT_OVERSHOOT),
                ) {
                    #[cfg(feature = "ui")]
                    {
                        if engine_view.config.pens_config.brush_config.style == BrushStyle::Marker {
                            play_marker_sound(engine_view);
                        } else {
                            trigger_brush_sound(engine_view);
                        }
                    }

                    engine_view
                        .config
                        .pens_config
                        .brush_config
                        .new_style_seeds();

                    let preview_style = Self::get_preview_style(&engine_view.as_im());
                    let brushstroke =
                        Stroke::BrushStroke(BrushStroke::new(element, preview_style.clone()));

                    let current_stroke_key = engine_view.store.insert_stroke(
                        brushstroke,
                        Some(
                            engine_view
                                .config
                                .pens_config
                                .brush_config
                                .layer_for_current_options(),
                        ),
                    );

                    engine_view.store.regenerate_rendering_for_stroke(
                        current_stroke_key,
                        engine_view.camera.viewport(),
                        engine_view.camera.image_scale(),
                    );

                    let shift_held = modifier_keys.contains(&ModifierKey::KeyboardShift);

                    self.state = BrushState::Drawing {
                        path_builder: new_builder(
                            engine_view.config.pens_config.brush_config.builder_type,
                            element,
                            now,
                        ),
                        current_stroke_key,
                        preview_style,
                        straight_line: shift_held.then_some((element, element)),
                    };

                    EventResult {
                        handled: true,
                        propagate: EventPropagation::Stop,
                        progress: PenProgress::InProgress,
                    }
                } else {
                    EventResult {
                        handled: false,
                        propagate: EventPropagation::Proceed,
                        progress: PenProgress::Idle,
                    }
                }
            }
            (BrushState::Idle, _) => EventResult {
                handled: false,
                propagate: EventPropagation::Proceed,
                progress: PenProgress::Idle,
            },
            (
                BrushState::Drawing {
                    current_stroke_key,
                    straight_line,
                    ..
                },
                PenEvent::Cancel,
            ) => {
                let stroke_key = *current_stroke_key;
                if let Some((_anchor, last_end)) = straight_line.take() {
                    Self::append_segments(
                        stroke_key,
                        vec![Segment::LineTo { end: last_end }],
                        engine_view,
                        &mut widget_flags,
                    );
                }

                self.finish_stroke(stroke_key, engine_view, &mut widget_flags);

                EventResult {
                    handled: true,
                    propagate: EventPropagation::Stop,
                    progress: PenProgress::Finished,
                }
            }
            (
                BrushState::Drawing {
                    path_builder,
                    current_stroke_key,
                    straight_line,
                    ..
                },
                PenEvent::Down {
                    element,
                    modifier_keys,
                },
            ) if modifier_keys.contains(&ModifierKey::KeyboardShift) => {
                #[cfg(feature = "ui")]
                {
                    if engine_view.config.pens_config.brush_config.style != BrushStyle::Marker {
                        trigger_brush_sound(engine_view);
                    }
                }

                if let Some((_anchor, end)) = straight_line.as_mut() {
                    *end = element;
                } else {
                    // Shift was pressed mid-stroke. If freehand segments have already been
                    // emitted, flush any buffered builder points so the path stays continuous;
                    // otherwise anchor directly at the stroke's starting point.
                    let stroke_key = *current_stroke_key;
                    let has_emitted_segments = matches!(
                        engine_view.store.get_stroke_ref(stroke_key),
                        Some(Stroke::BrushStroke(bs)) if !bs.path.segments.is_empty()
                    );

                    if has_emitted_segments {
                        let flush_result = path_builder.handle_event(
                            PenEvent::Up {
                                element,
                                modifier_keys: HashSet::new(),
                            },
                            now,
                            Constraints::default(),
                        );
                        if let BuilderProgress::Finished(segments)
                        | BuilderProgress::EmitContinue(segments) = flush_result.progress
                        {
                            Self::append_segments(
                                stroke_key,
                                segments,
                                engine_view,
                                &mut widget_flags,
                            );
                        }
                    }

                    let anchor = match engine_view.store.get_stroke_ref(stroke_key) {
                        Some(Stroke::BrushStroke(bs)) => bs
                            .path
                            .segments
                            .last()
                            .map(|seg| seg.end())
                            .unwrap_or(bs.path.start),
                        _ => element,
                    };

                    *straight_line = Some((anchor, element));
                }

                EventResult {
                    handled: true,
                    propagate: EventPropagation::Stop,
                    progress: PenProgress::InProgress,
                }
            }
            (
                BrushState::Drawing {
                    current_stroke_key,
                    straight_line,
                    ..
                },
                PenEvent::Up { element, .. },
            ) if straight_line.is_some() => {
                let stroke_key = *current_stroke_key;
                let (_anchor, prev_end) = straight_line.take().unwrap();
                // Preserve the last active pressure if lifting a stylus reports zero pressure.
                let mut final_end = element;
                if final_end.pressure == 0.0 && prev_end.pressure > 0.0 {
                    final_end.pressure = prev_end.pressure;
                }

                Self::append_segments(
                    stroke_key,
                    vec![Segment::LineTo { end: final_end }],
                    engine_view,
                    &mut widget_flags,
                );
                self.finish_stroke(stroke_key, engine_view, &mut widget_flags);

                EventResult {
                    handled: true,
                    propagate: EventPropagation::Stop,
                    progress: PenProgress::Finished,
                }
            }
            (
                BrushState::Drawing {
                    path_builder,
                    current_stroke_key,
                    straight_line,
                    ..
                },
                pen_event,
            ) => {
                let stroke_key = *current_stroke_key;

                // If Shift was released mid-stroke, finalize the straight segment onto the stroke
                // and restart the freehand path builder from its endpoint before handling the event.
                if matches!(pen_event, PenEvent::Down { .. })
                    && let Some((_anchor, last_end)) = straight_line.take()
                {
                    Self::append_segments(
                        stroke_key,
                        vec![Segment::LineTo { end: last_end }],
                        engine_view,
                        &mut widget_flags,
                    );
                    *path_builder = new_builder(
                        engine_view.config.pens_config.brush_config.builder_type,
                        last_end,
                        now,
                    );
                }

                let builder_result =
                    path_builder.handle_event(pen_event, now, Constraints::default());
                let handled = builder_result.handled;
                let propagate = builder_result.propagate;

                let progress = match builder_result.progress {
                    BuilderProgress::InProgress => {
                        #[cfg(feature = "ui")]
                        {
                            if engine_view.config.pens_config.brush_config.style
                                != BrushStyle::Marker
                            {
                                trigger_brush_sound(engine_view);
                            }
                        }

                        PenProgress::InProgress
                    }
                    BuilderProgress::EmitContinue(segments) => {
                        #[cfg(feature = "ui")]
                        {
                            if engine_view.config.pens_config.brush_config.style
                                != BrushStyle::Marker
                            {
                                trigger_brush_sound(engine_view);
                            }
                        }

                        Self::append_segments(stroke_key, segments, engine_view, &mut widget_flags);

                        PenProgress::InProgress
                    }
                    BuilderProgress::Finished(segments) => {
                        Self::append_segments(stroke_key, segments, engine_view, &mut widget_flags);
                        self.finish_stroke(stroke_key, engine_view, &mut widget_flags);

                        PenProgress::Finished
                    }
                };

                EventResult {
                    handled,
                    propagate,
                    progress,
                }
            }
        };

        (event_result, widget_flags)
    }
}

impl DrawableOnDoc for Brush {
    fn bounds_on_doc(&self, engine_view: &EngineView) -> Option<Aabb> {
        let style = engine_view
            .config
            .pens_config
            .brush_config
            .style_for_current_options();

        match &self.state {
            BrushState::Idle => None,
            BrushState::Drawing {
                path_builder,
                straight_line,
                ..
            } => {
                if let Some((anchor, end)) = straight_line {
                    let pen_path =
                        PenPath::new_w_segments(*anchor, [Segment::LineTo { end: *end }]);
                    Some(pen_path.composed_bounds(&style))
                } else {
                    path_builder.bounds(&style, engine_view.camera.zoom())
                }
            }
        }
    }

    fn draw_on_doc(
        &self,
        cx: &mut piet_cairo::CairoRenderContext,
        engine_view: &EngineView,
    ) -> anyhow::Result<()> {
        cx.save().map_err(|e| anyhow::anyhow!("{e:?}"))?;

        match &self.state {
            BrushState::Idle => {}
            BrushState::Drawing {
                path_builder,
                preview_style,
                straight_line,
                ..
            } => {
                if let Some((anchor, end)) = straight_line {
                    let pen_path =
                        PenPath::new_w_segments(*anchor, [Segment::LineTo { end: *end }]);
                    let draw_style = match engine_view.config.pens_config.brush_config.style {
                        BrushStyle::Marker => engine_view
                            .config
                            .pens_config
                            .brush_config
                            .style_for_current_options(),
                        BrushStyle::Solid | BrushStyle::Textured => preview_style.clone(),
                    };
                    pen_path.draw_composed(cx, &draw_style);
                } else {
                    match engine_view.config.pens_config.brush_config.style {
                        BrushStyle::Marker => {
                            // Don't draw the marker, as the pen would render on top of other strokes, while the stroke itself would render underneath them.
                        }
                        BrushStyle::Solid | BrushStyle::Textured => {
                            path_builder.draw_styled(
                                cx,
                                preview_style,
                                engine_view.camera.total_zoom(),
                            );
                        }
                    }
                }
            }
        }

        cx.restore().map_err(|e| anyhow::anyhow!("{e:?}"))?;
        Ok(())
    }
}

impl Brush {
    const INPUT_OVERSHOOT: f64 = 30.0;

    fn append_segments(
        stroke_key: StrokeKey,
        segments: Vec<Segment>,
        engine_view: &mut EngineViewMut,
        widget_flags: &mut WidgetFlags,
    ) {
        let n_segments = segments.len();

        if n_segments != 0 {
            if let Some(Stroke::BrushStroke(brushstroke)) =
                engine_view.store.get_stroke_mut(stroke_key)
            {
                brushstroke.extend_w_segments(segments);
                widget_flags.store_modified = true;
            }

            engine_view.store.append_rendering_last_segments(
                engine_view.tasks_tx.clone(),
                stroke_key,
                n_segments,
                engine_view.camera.viewport(),
                engine_view.camera.image_scale(),
            );
        }
    }

    fn finish_stroke(
        &mut self,
        stroke_key: StrokeKey,
        engine_view: &mut EngineViewMut,
        widget_flags: &mut WidgetFlags,
    ) {
        if let Some(Stroke::BrushStroke(brushstroke)) = engine_view.store.get_stroke_mut(stroke_key)
        {
            brushstroke.style = engine_view
                .config
                .pens_config
                .brush_config
                .style_for_current_options();
        }

        // Finish up the last stroke
        engine_view.store.update_geometry_for_stroke(stroke_key);
        engine_view.store.regenerate_rendering_for_stroke_threaded(
            engine_view.tasks_tx.clone(),
            stroke_key,
            engine_view.camera.viewport(),
            engine_view.camera.image_scale(),
        );
        *widget_flags |= engine_view
            .document
            .resize_autoexpand(engine_view.store, engine_view.camera);

        self.state = BrushState::Idle;

        *widget_flags |= engine_view.store.record(Instant::now());
        widget_flags.store_modified = true;
    }

    fn get_preview_style(engine_view: &EngineView) -> Style {
        let mut style = engine_view
            .config
            .pens_config
            .brush_config
            .style_for_current_options();

        if let Some(mut stroke_color) = style.stroke_color() {
            stroke_color.a = 1.0;
            style.set_stroke_color(stroke_color);
        }

        style
    }
}

#[cfg(feature = "ui")]
fn play_marker_sound(engine_view: &mut EngineViewMut) {
    if let Some(audioplayer) = engine_view.audioplayer {
        audioplayer.play_random_marker_sound();
    }
}

#[cfg(feature = "ui")]
fn trigger_brush_sound(engine_view: &mut EngineViewMut) {
    if let Some(audioplayer) = engine_view.audioplayer.as_mut() {
        audioplayer.trigger_random_brush_sound();
    }
}

fn new_builder(
    builder_type: PenPathBuilderType,
    element: Element,
    now: Instant,
) -> Box<dyn Buildable<Emit = Segment>> {
    match builder_type {
        PenPathBuilderType::Simple => Box::new(PenPathSimpleBuilder::start(element, now)),
        PenPathBuilderType::Curved => Box::new(PenPathCurvedBuilder::start(element, now)),
        PenPathBuilderType::Modeled => Box::new(PenPathModeledBuilder::start(element, now)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;

    #[test]
    fn brush_shift_straight_line_preserves_pressure_and_undo_redo() {
        let mut engine = Engine::default();
        let _ = engine.change_pen_style(PenStyle::Brush);

        let shift: HashSet<ModifierKey> = HashSet::from([ModifierKey::KeyboardShift]);
        let start = Element::new(na::vector![10.0, 20.0], 0.6);
        let mid = Element::new(na::vector![50.0, 90.0], 0.7);
        let end_down = Element::new(na::vector![110.0, 120.0], 0.8);
        let end_up = Element::new(na::vector![110.0, 120.0], 0.0);

        let now = Instant::now();
        let _ = engine.handle_pen_event(
            PenEvent::Down {
                element: start,
                modifier_keys: shift.clone(),
            },
            None,
            now,
        );
        let _ = engine.handle_pen_event(
            PenEvent::Down {
                element: mid,
                modifier_keys: shift.clone(),
            },
            None,
            now,
        );
        let _ = engine.handle_pen_event(
            PenEvent::Down {
                element: end_down,
                modifier_keys: shift.clone(),
            },
            None,
            now,
        );
        let _ = engine.handle_pen_event(
            PenEvent::Up {
                element: end_up,
                modifier_keys: shift,
            },
            None,
            now,
        );

        let keys = engine.store.stroke_keys_as_rendered();
        assert_eq!(keys.len(), 1);
        let Some(Stroke::BrushStroke(bs)) = engine.store.get_stroke_ref(keys[0]) else {
            panic!("expected BrushStroke");
        };
        assert_eq!(bs.path.start.pos, start.pos);
        assert_eq!(bs.path.start.pressure, 0.6);
        // Only a single straight segment from start to end (intermediate freehand point ignored)
        assert_eq!(bs.path.segments.len(), 1);
        match bs.path.segments[0] {
            Segment::LineTo { end } => {
                assert_eq!(end.pos, end_up.pos);
                assert_eq!(end.pressure, 0.8);
            }
            other => panic!("expected Segment::LineTo, got {other:?}"),
        }

        // Undo removes the stroke cleanly, Redo restores it
        assert!(engine.can_undo());
        let _ = engine.undo(Instant::now());
        assert_eq!(engine.store.stroke_keys_as_rendered().len(), 0);
        assert!(engine.can_redo());
        let _ = engine.redo(Instant::now());
        assert_eq!(engine.store.stroke_keys_as_rendered().len(), 1);
    }

    #[test]
    fn brush_shift_release_mid_stroke_finalizes_segment_and_continues_freehand() {
        let mut engine = Engine::default();
        engine.config.write().pens_config.brush_config.builder_type = PenPathBuilderType::Simple;
        let _ = engine.change_pen_style(PenStyle::Brush);

        let shift: HashSet<ModifierKey> = HashSet::from([ModifierKey::KeyboardShift]);
        let no_mods: HashSet<ModifierKey> = HashSet::new();
        let start = Element::new(na::vector![10.0, 10.0], 0.5);
        let line_end = Element::new(na::vector![100.0, 10.0], 0.7);
        let freehand_pt = Element::new(na::vector![120.0, 40.0], 0.6);
        let up_pt = Element::new(na::vector![130.0, 60.0], 0.5);

        let now = Instant::now();
        let _ = engine.handle_pen_event(
            PenEvent::Down {
                element: start,
                modifier_keys: shift.clone(),
            },
            None,
            now,
        );
        let _ = engine.handle_pen_event(
            PenEvent::Down {
                element: line_end,
                modifier_keys: shift,
            },
            None,
            now,
        );
        // Release Shift mid-stroke and continue freehand
        let _ = engine.handle_pen_event(
            PenEvent::Down {
                element: freehand_pt,
                modifier_keys: no_mods.clone(),
            },
            None,
            now,
        );
        let _ = engine.handle_pen_event(
            PenEvent::Up {
                element: up_pt,
                modifier_keys: no_mods,
            },
            None,
            now,
        );

        let keys = engine.store.stroke_keys_as_rendered();
        assert_eq!(keys.len(), 1);
        let Some(Stroke::BrushStroke(bs)) = engine.store.get_stroke_ref(keys[0]) else {
            panic!("expected BrushStroke");
        };
        assert_eq!(bs.path.start.pos, start.pos);
        // First segment is the finalized straight segment to line_end, followed by freehand segments ending at up_pt
        assert!(bs.path.segments.len() >= 2);
        assert_eq!(bs.path.segments[0].end().pos, line_end.pos);
        assert_eq!(bs.path.segments[0].end().pressure, line_end.pressure);
        assert_eq!(bs.path.segments.last().unwrap().end().pos, up_pt.pos);
    }
}
