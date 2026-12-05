//! Живой график (sparkline) на DrawingArea.

use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

pub const HISTORY: usize = 60;

#[derive(Clone)]
pub struct Graph {
    pub area: gtk::DrawingArea,
    data: Rc<RefCell<Vec<VecDeque<f64>>>>,
    /// Фиксированный максимум (100 для процентов) или 0 — авто.
    max: f64,
}

/// Цвета серий: янтарь, кремовый, глубокий оранжевый.
const COLORS: [(f64, f64, f64); 3] = [
    (245.0 / 255.0, 160.0 / 255.0, 90.0 / 255.0),
    (244.0 / 255.0, 231.0 / 255.0, 218.0 / 255.0),
    (224.0 / 255.0, 123.0 / 255.0, 57.0 / 255.0),
];

impl Graph {
    pub fn new(series: usize, max: f64, height: i32) -> Self {
        let area = gtk::DrawingArea::new();
        area.set_content_height(height);
        area.set_hexpand(true);
        area.add_css_class("graph");
        let data = Rc::new(RefCell::new(vec![VecDeque::with_capacity(HISTORY); series]));
        let g = Graph { area, data, max };
        let d = g.data.clone();
        let fixed = g.max;
        g.area.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (w as f64, h as f64);
            let data = d.borrow();
            let max = if fixed > 0.0 {
                fixed
            } else {
                data.iter()
                    .flat_map(|s| s.iter().copied())
                    .fold(1.0_f64, f64::max)
                    * 1.15
            };
            // Сетка
            cr.set_source_rgba(1.0, 0.85, 0.7, 0.06);
            cr.set_line_width(1.0);
            for i in 1..4 {
                let y = (h * i as f64 / 4.0).round() + 0.5;
                cr.move_to(0.0, y);
                cr.line_to(w, y);
            }
            let _ = cr.stroke();
            for (si, s) in data.iter().enumerate() {
                if s.len() < 2 {
                    continue;
                }
                let (r, g, b) = COLORS[si % COLORS.len()];
                let step = w / (HISTORY - 1) as f64;
                let x0 = w - step * (s.len() - 1) as f64;
                let pt = |i: usize, v: f64| (x0 + step * i as f64, h - (v / max).clamp(0.0, 1.0) * (h - 4.0) - 2.0);
                // Заливка только у первой серии
                if si == 0 {
                    let (sx, _) = pt(0, 0.0);
                    cr.move_to(sx, h);
                    for (i, v) in s.iter().enumerate() {
                        let (x, y) = pt(i, *v);
                        cr.line_to(x, y);
                    }
                    cr.line_to(w, h);
                    cr.close_path();
                    let grad = gtk::cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
                    grad.add_color_stop_rgba(0.0, r, g, b, 0.35);
                    grad.add_color_stop_rgba(1.0, r, g, b, 0.0);
                    let _ = cr.set_source(&grad);
                    let _ = cr.fill();
                }
                for (i, v) in s.iter().enumerate() {
                    let (x, y) = pt(i, *v);
                    if i == 0 {
                        cr.move_to(x, y);
                    } else {
                        cr.line_to(x, y);
                    }
                }
                cr.set_source_rgba(r, g, b, if si == 0 { 0.95 } else { 0.7 });
                cr.set_line_width(if si == 0 { 2.0 } else { 1.5 });
                cr.set_line_join(gtk::cairo::LineJoin::Round);
                let _ = cr.stroke();
            }
        });
        g
    }

    pub fn push(&self, values: &[f64]) {
        {
            let mut d = self.data.borrow_mut();
            for (s, v) in d.iter_mut().zip(values) {
                if s.len() == HISTORY {
                    s.pop_front();
                }
                s.push_back(*v);
            }
        }
        self.area.queue_draw();
    }
}

/// Горизонтальная полоса заполнения (для дисков и т.п.).
pub fn bar(fraction: f64) -> gtk::LevelBar {
    let lb = gtk::LevelBar::for_interval(0.0, 1.0);
    lb.set_value(fraction.clamp(0.0, 1.0));
    lb.add_css_class("amber-bar");
    if fraction > 0.9 {
        lb.add_css_class("crit");
    }
    lb.remove_offset_value(Some(gtk::LEVEL_BAR_OFFSET_LOW));
    lb.remove_offset_value(Some(gtk::LEVEL_BAR_OFFSET_HIGH));
    lb.remove_offset_value(Some(gtk::LEVEL_BAR_OFFSET_FULL));
    lb
}
