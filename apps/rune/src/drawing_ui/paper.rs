use rune::tok::{Theme, type_};
use rune::{El, Phase, SurfaceFit, col, el, row, text};

use super::{DrawingRequest, DrawingUi, Hooks, control};

pub(super) fn preview<S: 'static>(ui: &DrawingUi, t: &Theme, hooks: Hooks<S>, busy: bool) -> El {
    let panel = col().grow(1.0).min_w(0.0).h_full().gap(8.0).padding(14.0);
    let Some(sheet) = ui.sheet() else {
        return panel.child(
            text("Create or open a drawing to see its sheets")
                .font(type_::BODY)
                .color(t.text_secondary),
        );
    };
    let tabs = sheet.sheets.iter().fold(row().gap(5.0), |bar, page| {
        let id = page.id.clone();
        let selected = id == sheet.sheet.id;
        bar.child(
            control(
                t,
                format!("drawing-page-{id}"),
                &page.name,
                !busy && !selected,
                selected,
            )
            .on_press(move |s: &mut S| {
                (hooks.send)(
                    s,
                    DrawingRequest::Refresh {
                        sheet: Some(id.clone()),
                    },
                )
            }),
        )
    });
    let position = ui
        .sheet_point
        .map(|[x, y]| format!("{x:.1}, {y:.1} mm on sheet"))
        .unwrap_or_else(|| format!("{:.0} × {:.0} mm", sheet.size_mm[0], sheet.size_mm[1]));
    let mut panel = panel
        .child(tabs)
        .child(text(position).font(type_::LABEL).color(t.text_secondary));
    for status in &sheet.diagnostics {
        panel = panel.child(
            text(status)
                .wrap()
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    }
    let Some(pixels) = &ui.pixels else {
        return panel;
    };
    panel.child(
        el().key("drawing-paper")
            .role("img")
            .label("Drawing sheet preview")
            .w_full()
            .grow(1.0)
            .pixels_fit(pixels, SurfaceFit::Fit)
            .on_drag(move |s: &mut S, drag, _| {
                if busy || drag.phase != Phase::Up || drag.cancelled() {
                    return;
                }
                let ui = (hooks.state)(s);
                let Some(sheet) = ui.sheet() else { return };
                let Some(point) = paper_point([drag.x, drag.y], [drag.w, drag.h], sheet.size_mm)
                else {
                    return;
                };
                let selected = sheet
                    .views
                    .iter()
                    .rev()
                    .find(|view| {
                        view.paper_bounds.is_some_and(|[[x0, y0], [x1, y1]]| {
                            (x0..=x1).contains(&point[0]) && (y0..=y1).contains(&point[1])
                        })
                    })
                    .map(|view| view.item.id.clone());
                if selected.is_some() {
                    ui.view = selected;
                }
                ui.sheet_point = Some(point);
            }),
    )
}

fn paper_point(point: [f32; 2], rect: [f32; 2], sheet: [f64; 2]) -> Option<[f64; 2]> {
    let [width, height] = rect.map(f64::from);
    let [x, y] = point.map(f64::from);
    let [paper_width, paper_height] = sheet;
    let scale = (width / paper_width).min(height / paper_height);
    if scale <= 0.0 || !scale.is_finite() {
        return None;
    }
    let left = (width - paper_width * scale) / 2.0;
    let top = (height - paper_height * scale) / 2.0;
    let x = (x - left) / scale;
    let y = paper_height - (y - top) / scale;
    ((0.0..=paper_width).contains(&x) && (0.0..=paper_height).contains(&y)).then_some([x, y])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paper_picks_flip_y_and_ignore_letterboxing() {
        assert_eq!(
            paper_point([200.0, 100.0], [400.0, 400.0], [200.0, 100.0]),
            Some([100.0, 100.0])
        );
        assert_eq!(
            paper_point([100.0, 275.0], [400.0, 400.0], [200.0, 100.0]),
            Some([50.0, 12.5])
        );
        assert!(paper_point([200.0, 30.0], [400.0, 400.0], [200.0, 100.0]).is_none());
    }
}
