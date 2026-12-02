use rune::{
    Cx, El, Key, LineCap, Phase, Shape, TextStyle, canvas, col, el, memo, oklch, row, text,
};

use super::{Editor, style::*, viewport};
use vibeshape_workbench::display::Camera;

pub(super) fn stage(s: &Editor, cx: &mut Cx<Editor>, workspace_size: [f32; 2]) -> (El, El) {
    let p = palette();
    let size = cx.layout_size("viewport").unwrap_or([640.0, 480.0]);
    s.viewport_size.set(size);
    let preview = s.showing_print.then(|| s.print.current()).flatten();
    let lightweight = s
        .showing_lightweight
        .then(|| s.lightweight.current())
        .flatten();
    let structural = s
        .showing_structural
        .then(|| s.structural.viewport_triangles())
        .flatten();
    let before = s.assistant_host.before_frame().is_some();
    let source_scene = (s.general.active || before || s.section_frame().is_some())
        && preview.is_none()
        && lightweight.is_none()
        && structural.is_none();
    let feature_preview = crate::design_ops::preview_frame(s).is_some();
    let pickable = (source_scene
        && !before
        && !feature_preview
        && crate::recipe_host::preview_frame(s).is_none()
        && !s.showing_print
        && !s.showing_lightweight)
        || (s.showing_structural && s.structural.pick_role().is_some() && structural.is_none());
    let revision = (
        s.preview_revision,
        s.general.active,
        s.general.revision,
        s.general.selection_revision,
        (preview.is_some(), before, feature_preview),
        lightweight.is_some(),
        structural.is_some(),
        s.view.key(),
        size.map(f32::to_bits),
    );
    let model = memo("viewport-mesh", revision, || {
        if source_scene {
            return s.model_display().render(size, s.view);
        }
        let shape = if let Some(preview) = preview {
            viewport::project(
                preview.placed.meshes().flat_map(|mesh| mesh.triangles),
                size,
                s.view,
            )
        } else {
            let triangles = lightweight
                .map(|preview| preview.viewport_triangles())
                .or(structural)
                .unwrap_or_else(|| s.active_triangles());
            if !s.general.active && lightweight.is_none() && structural.is_none() {
                viewport::project_template(triangles, size, s.view)
            } else {
                viewport::project(triangles, size, s.view)
            }
        };
        canvas(shape).w_full().h_full().a11y_hidden()
    });
    let tools = navigation(s, size);
    let mut orbit_surface = col()
        .key("viewport")
        .role("img")
        .label("Solid viewport. Drag to orbit.")
        .description(if pickable {
            "Click geometry to select. Arrow keys orbit, Shift and arrows pan, Page Up and Page Down zoom, and Home resets the view."
        } else {
            "Arrow keys orbit, Shift and arrows pan, Page Up and Page Down zoom, and Home resets the view."
        })
        .focusable(true)
        .focus_ring(2.0, 0.0, p.primary)
        .grow(1.0)
        .min_h(0.0);
    if s.settings.preferences.show_build_bed
        && preview.is_none()
        && lightweight.is_none()
        && structural.is_none()
    {
        orbit_surface = orbit_surface.child(build_bed(s, size, source_scene));
    }
    orbit_surface = orbit_surface.child(model);
    if source_scene && s.general.reference_planes.contains(&true) {
        orbit_surface = orbit_surface.child(reference_planes(s, size));
    }
    let orbit_surface = orbit_surface
        .pointer_buttons([rune::PointerButton::Primary, rune::PointerButton::Secondary, rune::PointerButton::Middle])
        .on_secondary_press_local(move |s: &mut Editor, e, _| {
            if pickable {
                s.pick_selection_actions([e.x,e.y], [e.w,e.h]);
            }
        })
        .on_drag(move |s: &mut Editor, d, tx| {
            let alternate = tx.button() != rune::PointerButton::Primary;
            let before = s.view;
            let travel = d.dx.hypot(d.dy);
            match d.phase {
                Phase::Down => {
                    s.drag_start = s.view;
                    d.data = 0.0;
                }
                Phase::Up if d.cancelled() => s.view = s.drag_start,
                Phase::Up if !alternate && pickable && travel < 3.0 && d.data == 0.0 => {
                    s.pick_design([d.x, d.y], [d.w, d.h]);
                }
                Phase::Move if pickable && travel < 3.0 && d.data == 0.0 => {}
                Phase::Move | Phase::Up if s.pan_tool || alternate => {
                    d.data = 1.0;
                    s.view.pan = [
                        s.drag_start.pan[0] + f64::from(d.dx),
                        s.drag_start.pan[1] + f64::from(d.dy),
                    ];
                }
                Phase::Move | Phase::Up => {
                    d.data = 1.0;
                    s.view.angles = [
                        s.drag_start.angles[0] + f64::from(d.dx) * 0.012,
                        (s.drag_start.angles[1] + f64::from(d.dy) * 0.008).clamp(-1.5, 1.5),
                    ];
                }
            }
            if before != s.view {
                s.invalidate_picture_camera();
            }
        })
        .on_wheel(move |s: &mut Editor, e, _| {
            if e.touch || e.precise && !e.notch {
                s.view.pan[0] += f64::from(e.dx);
                s.view.pan[1] += f64::from(e.dy);
            } else {
                s.view
                    .zoom_at((f64::from(e.dy) * 0.007).exp(), [e.x, e.y], size);
            }
            s.invalidate_picture_camera();
            true
        })
        .on_magnify(move |s: &mut Editor, e, _| {
            s.view.zoom_at(1.0 + f64::from(e.delta), [e.x, e.y], size);
            s.invalidate_picture_camera();
            true
        })
        .on_key(move |s: &mut Editor, event, _| {
            if event.mods.cmd || event.mods.ctrl || event.mods.alt {
                return false;
            }
            match event.key {
                Key::Home => s.view = Default::default(),
                Key::PageUp | Key::PageDown => {
                    let scale = if event.key == Key::PageUp { 1.25 } else { 0.8 };
                    s.view.zoom_at(scale, size.map(|d| d * 0.5), size);
                }
                Key::Left if event.mods.shift => s.view.pan[0] -= 20.0,
                Key::Right if event.mods.shift => s.view.pan[0] += 20.0,
                Key::Up if event.mods.shift => s.view.pan[1] -= 20.0,
                Key::Down if event.mods.shift => s.view.pan[1] += 20.0,
                Key::Left => s.view.angles[0] -= 0.12,
                Key::Right => s.view.angles[0] += 0.12,
                Key::Up => s.view.angles[1] = (s.view.angles[1] - 0.12).max(-1.5),
                Key::Down => s.view.angles[1] = (s.view.angles[1] + 0.12).min(1.5),
                _ => return false,
            }
            s.invalidate_picture_camera();
            true
        });
    let axes = projected_axes(s.view.angles);
    let mut scene = col()
        .key("viewport-frame")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .child(orbit_surface)
        .child(gizmo(axes))
        .child(tools);
    let status = if preview.is_some() {
        Some("Print placement preview")
    } else if lightweight.is_some() {
        Some("Lightweighting preview")
    } else if structural.is_some() {
        Some("Structural optimization preview")
    } else if feature_preview {
        Some("Feature preview")
    } else if s.general.active && s.general.busy() {
        Some("Updating model…")
    } else if s.active_triangles().is_empty() {
        Some("No solids")
    } else {
        None
    };
    if let Some(status) = status {
        scene = scene.child(
            row()
                .pin(Some(8.0), Some(8.0), None, None)
                .px(8.0)
                .h(28.0)
                .center_y()
                .radius(5.0)
                .fill(p.toolbar)
                .border(1.0, p.border)
                .child(p.caption(status).role("status")),
        );
    }
    let grid = if s.settings.preferences.ground_grid_visible {
        grid_layer(axes, workspace_size)
    } else {
        el().a11y_hidden()
    };
    (scene, grid)
}

fn reference_planes(s: &Editor, size: [f32; 2]) -> El {
    let frame = s.model_display();
    let radius = frame.scene().radius.max(1.);
    let extent = if frame.scene().meshes.is_empty() {
        25.
    } else {
        radius * 0.8
    };
    let camera = frame.camera(size, s.view);
    let mut shape = Shape::new();
    for (i, (u, v)) in [(0, 1), (0, 2), (1, 2)].into_iter().enumerate() {
        if !s.general.reference_planes[i] {
            continue;
        }
        let color = palette().axes[3 - u - v];
        let points: Vec<_> = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]]
            .into_iter()
            .filter_map(|[a, b]| {
                let mut xyz = [0.; 3];
                xyz[u] = extent * a;
                xyz[v] = extent * b;
                camera
                    .to_screen(xyz.into(), size[0].into(), size[1].into(), radius)
                    .map(|(x, y, _)| [x as f32, y as f32])
            })
            .collect();
        if points.len() == 4 {
            shape = shape.fill_path(
                &rune::Path::new().polygon(points.clone()),
                color.alpha(0.08),
            );
            for j in 0..4 {
                shape = shape.line(
                    points[j],
                    points[(j + 1) % 4],
                    1.,
                    LineCap::Butt,
                    color.alpha(0.65),
                );
            }
        }
    }
    canvas(shape)
        .pin(Some(0.), Some(0.), Some(0.), Some(0.))
        .a11y_hidden()
}

fn build_bed(s: &Editor, size: [f32; 2], source_scene: bool) -> El {
    let (camera, radius) = if source_scene {
        let frame = s.model_display();
        (frame.camera(size, s.view), frame.scene().radius.max(1.0))
    } else {
        (
            viewport::template_camera(s.active_triangles().iter().flatten().copied(), size, s.view),
            1.0,
        )
    };
    let [width, depth, _, _] = s.settings.preferences.build_volume;
    let color = palette().muted;
    let points: Vec<_> = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]
        .into_iter()
        .filter_map(|[u, v]| {
            camera
                .to_screen(
                    [u * width, v * depth, 0.0].into(),
                    size[0].into(),
                    size[1].into(),
                    radius,
                )
                .map(|(x, y, _)| [x as f32, y as f32])
        })
        .collect();
    let mut shape = Shape::new();
    if points.len() == 4 {
        shape = shape.fill_path(
            &rune::Path::new().polygon(points.clone()),
            color.alpha(0.08),
        );
        for i in 0..4 {
            shape = shape.line(
                points[i],
                points[(i + 1) % 4],
                1.0,
                LineCap::Butt,
                color.alpha(0.62),
            );
        }
    }
    canvas(shape)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .clip_rounded(0.0)
        .a11y_hidden()
}

fn navigation(s: &Editor, size: [f32; 2]) -> El {
    let p = palette();
    let mut bar = row()
        .gap(2.0)
        .child(
            icon_control("view-menu", "Standard views", true, &ORBIT)
                .on_press(|s: &mut Editor| s.view_menu = !s.view_menu),
        )
        .child(
            icon_control(
                "pan-tool",
                if s.pan_tool {
                    "Orbit by dragging"
                } else {
                    "Pan by dragging"
                },
                true,
                &NAVIGATE,
            )
            .on_press(|s: &mut Editor| s.pan_tool = !s.pan_tool),
        );
    for (key, label, icon, scale) in [
        ("zoom-in", "Zoom in", &PLUS, 1.25),
        ("zoom-out", "Zoom out", &MINUS, 0.8),
    ] {
        bar = bar.child(
            icon_control(key, label, true, icon).on_press(move |s: &mut Editor| {
                s.view.zoom_at(scale, size.map(|n| n * 0.5), size);
                s.invalidate_picture_camera();
            }),
        );
    }
    bar = bar.child(
        icon_control(
            "section-view",
            if s.section.plane.is_some() {
                "Close section view"
            } else {
                "Section view"
            },
            s.section_available() && !s.general.busy(),
            &SECTION,
        )
        .on_press(crate::viewport::section::toggle),
    );
    if s.timeline_editable() && !s.general.names.is_empty() && s.timeline_position().is_none() {
        bar = bar.child(icon_control("viewport-properties", "Properties", !s.general.busy(), &EDIT)
            .on_press(super::selection::properties));
    }
    bar = bar.child(
        icon_control("fit-view", "Fit view", true, &ISO).on_press(|s: &mut Editor| {
            s.view.fit();
            s.invalidate_picture_camera();
        }),
    );
    let mut overlay = col()
        .pin(None, Some(8.0), Some(8.0), None)
        .padding(3.0)
        .gap(2.0)
        .radius(5.0)
        .fill(p.toolbar)
        .border(1.0, p.border)
        .child(bar);
    if s.section_frame().is_some() {
        overlay = overlay.child(crate::viewport::section::panel(s));
    }
    if s.view_menu {
        use std::f64::consts::{FRAC_PI_2 as Q, PI};
        for (key, label, angles) in [
            ("iso", "Isometric view", viewport::ISO),
            ("front", "Front view", [0.0, 0.0]),
            ("back", "Back view", [PI, 0.0]),
            ("top", "Top view", [0.0, Q]),
            ("bottom", "Bottom view", [0.0, -Q]),
            ("left", "Left view", [Q, 0.0]),
            ("right", "Right view", [-Q, 0.0]),
        ] {
            overlay = overlay.child(crate::button(key, label, true).on_press(
                move |s: &mut Editor| {
                    s.view.angles = angles;
                    s.invalidate_picture_camera();
                    s.view_menu = false;
                },
            ));
        }
    }
    overlay
}

fn grid_layer(axes: [[f32; 2]; 3], size: [f32; 2]) -> El {
    let p = palette();
    memo(
        "viewport-grid",
        (
            size.map(f32::to_bits),
            axes.map(|xy| xy.map(f32::to_bits)),
            p.dark,
        ),
        || {
            canvas(grid(size, axes, p))
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .clip_rounded(0.0)
                .a11y_hidden()
        },
    )
}

fn grid([width, height]: [f32; 2], [x, y, _]: [[f32; 2]; 3], p: Palette) -> Shape {
    let major = if p.dark {
        oklch(0.205, 0.018, 255.0)
    } else {
        oklch(0.89, 0.010, 258.0)
    };
    let minor = if p.dark {
        oklch(0.156, 0.013, 255.0)
    } else {
        oklch(0.918, 0.008, 258.0)
    };
    let pitch = 18.0;
    let half = [width * 0.5, height * 0.5];
    let radius = half[0].hypot(half[1]);
    let mut shape = Shape::new();
    let flat = (x[0] * y[1] - x[1] * y[0]).abs() < 0.13;
    let directions = if flat {
        [[1.0, 0.0], [0.0, 1.0]]
    } else {
        [x, y]
    };
    for [dx, dy] in directions {
        let length = dx.hypot(dy);
        let direction = [dx / length, dy / length];
        let normal = [-direction[1], direction[0]];
        let span = half[0] * normal[0].abs() + half[1] * normal[1].abs();
        let cells = (span / pitch).ceil() as i32;
        for i in -cells..=cells {
            let at = i as f32 * pitch;
            let center = [half[0] + normal[0] * at, half[1] + normal[1] * at];
            let endpoints = [-radius, radius]
                .map(|d| [center[0] + direction[0] * d, center[1] + direction[1] * d]);
            shape = shape.line(
                endpoints[0],
                endpoints[1],
                1.0,
                LineCap::Butt,
                if i % 5 == 0 { major } else { minor },
            );
        }
    }
    shape
}

fn projected_axes(angles: [f64; 2]) -> [[f32; 2]; 3] {
    let camera = Camera {
        yaw: angles[0],
        pitch: angles[1],
        ..Camera::default()
    };
    let (right, up, _) = camera.basis();
    [[right.x, -up.x], [right.y, -up.y], [right.z, -up.z]].map(|xy| xy.map(|v| v as f32))
}

fn gizmo(axes: [[f32; 2]; 3]) -> El {
    let p = palette();
    let origin = [32.0, 32.0];
    let mut vectors = Shape::new();
    let mut labels = Vec::new();
    for (i, [x, y]) in axes.into_iter().enumerate() {
        let delta = [x * 21.0, y * 21.0];
        let endpoint = [origin[0] + delta[0], origin[1] + delta[1]];
        let opposite = [origin[0] - delta[0], origin[1] - delta[1]];
        vectors = vectors
            .line(opposite, origin, 1.0, LineCap::Butt, p.axes[i].alpha(0.54))
            .line(origin, endpoint, 1.0, LineCap::Butt, p.axes[i]);
        labels.push(
            el().absolute(endpoint[0] - 7.0, endpoint[1] - 7.0)
                .size(14.0, 14.0)
                .center()
                .radius(7.0)
                .fill(p.axes[i])
                .child(
                    text(["X", "Y", "Z"][i])
                        .font(TextStyle::new(9.0, 700.0))
                        .color(p.toolbar),
                ),
        );
    }
    let mut base = col()
        .pin(Some(8.0), None, None, Some(8.0))
        .size(64.0, 64.0)
        .radius(5.0)
        .fill(p.toolbar)
        .border(1.0, p.border)
        .a11y_hidden()
        .child(canvas(vectors).size(64.0, 64.0));
    for label in labels {
        base = base.child(label);
    }
    base
}
