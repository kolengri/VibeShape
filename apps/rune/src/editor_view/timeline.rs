use super::{Editor, style::*};
use rune::{El, Key, Phase, el, row};

const SLOT: f32 = 32.0;

pub(super) fn track(s: &Editor) -> El {
    let features = &s.general.history.snapshot.features;
    let end = features.len();
    let at = s.timeline_position().map_or(end, |p| p.count);
    let enabled = !s.general.busy() && !s.file_busy;
    let mut bar = row().h(35.).center_y().gap(2.).px(6.);
    for (key, label, icon, target) in [
        ("history-first", "Roll back to the start", &FIRST, 0),
        (
            "history-back",
            "Previous History step",
            &BACK,
            at.saturating_sub(1),
        ),
        (
            "history-next",
            "Next History step",
            &NEXT,
            at.saturating_add(1).min(end),
        ),
        ("history-end", "Roll forward to the end", &LAST, end),
    ] {
        bar = bar.child(
            icon_control(key, label, enabled && target != at, icon)
                .w(26.)
                .on_press(move |s: &mut Editor| s.action(|s| s.seek_history(target))),
        );
    }
    let mut items = row().center_y();
    for (i, f) in features.iter().enumerate() {
        if i == at {
            items = items.child(marker(at, end, enabled, s.general.history_drag_offset));
        }
        let icon = match f.kind.as_str() {
            "sketch" => &SKETCH,
            "extrude" => &EXTRUDE,
            "box" => &BODY,
            "cylinder" => &CYLINDER,
            "sphere" => &SPHERE,
            "fillet" => &FILLET,
            "chamfer" => &CHAMFER,
            "plane" => &PLANE,
            _ => &MODEL,
        };
        let id = f.id;
        let label = format!("History step {} · {}", i + 1, f.name);
        items = items.child(
            control("history-step", &label, enabled)
                .key(format!("history-step-{id}"))
                .w(SLOT)
                .h(28.)
                .help(&label)
                .child(glyph(icon, 18.).opacity(if f.suppressed || i >= at { 0.5 } else { 1. }))
                .on_press(move |s: &mut Editor| {
                    s.general.history.open_feature(Some(id));
                    s.show_model_task = true;
                }),
        );
    }
    if at == end {
        items = items.child(marker(at, end, enabled, s.general.history_drag_offset));
    }
    bar.child(palette().caption(&format!("{at} / {end}")).px(4.))
        .child(items.grow(1.).min_w(0.).scroll_x())
}

fn marker(at: usize, end: usize, enabled: bool, offset: f32) -> El {
    let p = palette();
    el().key("history-marker")
        .role("slider")
        .label("History insertion point")
        .help("Drag or use the arrow keys to move the insertion point")
        .range_value(at as f64, 0.0, end as f64)
        .range_step(1.0)
        .focusable(enabled)
        .focus_ring(2.0, 0.0, p.primary)
        .offset(offset, 0.0)
        .w(12.)
        .h(28.)
        .center()
        .child(el().w(2.).h(24.).radius(1.).fill(p.primary))
        .disabled(!enabled)
        .on_set_value(move |s: &mut Editor, value, _| {
            if value.is_finite() {
                let target = value.round().clamp(0.0, end as f64) as usize;
                if target != at {
                    s.action(|s| s.seek_history(target));
                }
            }
        })
        .on_step(move |s: &mut Editor, step, _| {
            let target = at.saturating_add_signed(step as isize).min(end);
            if target != at {
                s.action(|s| s.seek_history(target));
            }
        })
        .on_key(move |s: &mut Editor, event, _| {
            if event.mods.cmd || event.mods.ctrl || event.mods.alt {
                return false;
            }
            let target = match event.key {
                Key::Home => 0,
                Key::End => end,
                Key::Left => at.saturating_sub(1),
                Key::Right => at.saturating_add(1).min(end),
                _ => return false,
            };
            if target != at {
                s.action(|s| s.seek_history(target));
            }
            true
        })
        .on_drag(move |s: &mut Editor, d, _| {
            let delta = (d.dx / SLOT).round() as isize;
            let target = at.saturating_add_signed(delta).min(end);
            s.general.history_drag_offset = match d.phase {
                Phase::Move => (target as f32 - at as f32) * SLOT,
                Phase::Down | Phase::Up => 0.0,
            };
            if d.phase == Phase::Up && !d.cancelled() && target != at {
                s.action(|s| s.seek_history(target));
            }
        })
}
