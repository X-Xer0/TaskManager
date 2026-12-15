use super::theme::Palette;
use egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};

pub struct Series<'a> {
    pub data: &'a [f32],
    pub color: Color32,
}

pub fn graph_panel(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    right_label: &str,
    series: &[Series<'_>],
    max_value: f32,
) {
    let width = ui.available_width();
    let (rect, _response) = ui.allocate_exact_size(Vec2::new(width, 66.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, palette.surface.gamma_multiply(0.55));
    painter.text(
        Pos2::new(rect.left() + 8.0, rect.top() + 4.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(12.0),
        palette.text,
    );
    painter.text(
        Pos2::new(rect.right() - 8.0, rect.top() + 4.0),
        Align2::RIGHT_TOP,
        right_label,
        FontId::monospace(11.0),
        palette.muted,
    );
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + 6.0, rect.top() + 22.0),
        Pos2::new(rect.right() - 6.0, rect.bottom() - 5.0),
    );
    for step in 1..4 {
        let y = plot.top() + plot.height() * step as f32 / 4.0;
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, palette.muted.gamma_multiply(0.35)),
        );
    }
    let max = max_value.max(1.0);
    for line in series {
        if line.data.len() < 2 {
            continue;
        }
        let points: Vec<Pos2> = line
            .data
            .iter()
            .enumerate()
            .map(|(i, value)| {
                let x = plot.left() + plot.width() * i as f32 / (line.data.len() - 1).max(1) as f32;
                let y = plot.bottom() - plot.height() * (value / max).clamp(0.0, 1.0);
                Pos2::new(x, y)
            })
            .collect();
        let mut polygon = Vec::with_capacity(points.len() + 2);
        polygon.push(Pos2::new(plot.left(), plot.bottom()));
        polygon.extend(points.iter().copied());
        polygon.push(Pos2::new(plot.right(), plot.bottom()));
        painter.add(Shape::convex_polygon(
            polygon,
            line.color.gamma_multiply(0.35),
            Stroke::NONE,
        ));
        painter.add(Shape::line(points, Stroke::new(1.6, line.color)));
    }
}
